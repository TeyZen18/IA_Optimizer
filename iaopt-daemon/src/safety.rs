//! Seguridad y reversibilidad de los cambios.
//!
//! Antes de aplicar un perfil, un ajuste manual o una intervención de la IA se
//! guarda un snapshot de los nodos que se van a tocar (con el valor anterior).
//! Si el demonio muere a mitad de la escritura, queda un marcador `pending`
//! y el arranque siguiente restaura ese snapshot y entra en modo seguro.
//!
//! La app puede deshacer el último snapshot o restablecer frecuencias de fábrica.
//! No sustituye la copia de configuración de `/api/tools/backup`: esa guarda
//! config.json, juegos y pesos; este módulo guarda el estado del kernel.

use crate::device;
use crate::journal;
use crate::state::{self, State};
use crate::tuner::{self, Report};
use iaopt_core::profiles::Action;
use iaopt_core::sysfs;
use iaopt_core::Profile;
use std::fs;


const SAFETY_DIR: &str = "/data/adb/ia_optimizer/safety";
const LAST: &str = "/data/adb/ia_optimizer/safety/last.json";
const PENDING: &str = "/data/adb/ia_optimizer/safety/pending.json";
const CFG: &str = "/data/adb/ia_optimizer/safety/safety.json";

#[derive(Clone)]
struct Item {
    path: String,
    before: String,
}

struct Last {
    device: String,
    soc: String,
    created: u64,
    reason: String,
    profile: String,
    freq_cap: f32,
    gaming: bool,
    items: Vec<Item>,
}

struct Config {
    safe_mode: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { safe_mode: false }
    }
}

fn load_cfg() -> Config {
    let s = fs::read_to_string(CFG).unwrap_or_default();
    Config {
        safe_mode: state::get_json_bool(&s, "safe_mode").unwrap_or(false),
    }
}

fn save_cfg(c: &Config) {
    let body = format!("{{\"safe_mode\":{}}}\n", c.safe_mode);
    let tmp = format!("{}.tmp", CFG);
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, CFG);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn jstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn atomic_write(path: &str, body: &str) -> Result<(), String> {
    let tmp = format!("{}.tmp", path);
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn ensure_dir() {
    let _ = fs::create_dir_all(SAFETY_DIR);
}

fn item_json(items: &[Item]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|i| format!("{{\"path\":{},\"before\":{}}}", jstr(&i.path), jstr(&i.before)))
        .collect();
    format!("[{}]", parts.join(","))
}

/// Lee el último snapshot. Acepta el formato escrito por este módulo; no usa
/// serde para mantener el binario sin dependencias.
fn read_last() -> Option<Last> {
    parse_last(&fs::read_to_string(LAST).ok()?)
}

fn parse_last(s: &str) -> Option<Last> {
    let profile = state::get_json_str(&s, "profile")?;
    let created = state::get_json_num(&s, "created").unwrap_or(0.0) as u64;
    let freq_cap = state::get_json_num(&s, "freq_cap").unwrap_or(1.0) as f32;
    let gaming = state::get_json_bool(&s, "gaming").unwrap_or(false);
    let items_start = s.find("\"items\"")? + "\"items\"".len();
    let open = s[items_start..].find('[')? + items_start;
    let close = s[open..].find(']')? + open;
    let body = &s[open + 1..close];
    let mut items = Vec::new();
    if !body.trim().is_empty() {
        // Los paths/before no contienen "},{" en sysfs; el split es estable.
        for chunk in body.split("},{") {
            let path = state::get_json_str(chunk, "path")?;
            let before = state::get_json_str(chunk, "before")?;
            items.push(Item { path, before });
        }
    }
    Some(Last {
        device: state::get_json_str(&s, "device").unwrap_or_default(),
        soc: state::get_json_str(&s, "soc").unwrap_or_default(),
        created,
        reason: state::get_json_str(&s, "reason").unwrap_or_default(),
        profile,
        freq_cap,
        gaming,
        items,
    })
}

fn write_last(last: &Last) -> Result<(), String> {
    ensure_dir();
    let body = format!(
        "{{\"version\":1,\"device\":{},\"soc\":{},\"created\":{},\"reason\":{},\"profile\":{},\"freq_cap\":{:.4},\"gaming\":{},\"items\":{}}}\n",
        jstr(&last.device),
        jstr(&last.soc),
        last.created,
        jstr(&last.reason),
        jstr(&last.profile),
        last.freq_cap,
        last.gaming,
        item_json(&last.items)
    );
    atomic_write(LAST, &body)
}

fn write_pending(reason: &str) -> Result<(), String> {
    ensure_dir();
    let last = read_last().ok_or_else(|| "no hay snapshot para marcar".to_string())?;
    let body = format!(
        "{{\"version\":1,\"created\":{},\"reason\":{},\"profile\":{},\"freq_cap\":{:.4},\"gaming\":{},\"items\":{}}}\n",
        last.created,
        jstr(reason),
        jstr(&last.profile),
        last.freq_cap,
        last.gaming,
        item_json(&last.items)
    );
    atomic_write(PENDING, &body)
}

fn clear_pending() {
    let _ = fs::remove_file(PENDING);
}

pub fn prepare(st: &State, reason: &str, actions: &[Action]) -> Result<(), String> {
    if actions.is_empty() {
        return Ok(());
    }
    let dev = device::load();
    let mut items = Vec::new();
    for a in actions {
        let p = st.sys_root.join(a.path.trim_start_matches('/'));
        let before = sysfs::read_trim(&p).unwrap_or_default();
        if before.is_empty() {
            continue;
        }
        // En nodos enum se guarda el token activo, que es lo que el kernel
                // acepta al escribir; el resto se usa el valor ya limpio. El modo de
                // potencia es un enum textual ("Default(Normal) mode"): para restaurarlo
                // hay que guardar la cifra (0/1/2/3), no el texto.
                let before = if a.path.ends_with("cpufreq_power_mode") {
                    sysfs::power_mode_value(&before).unwrap_or_else(|| sysfs::active_token(&before))
                } else {
                    sysfs::active_token(&before)
                };
        items.push(Item {
            path: a.path.clone(),
            before,
        });
    }
    if items.is_empty() {
        return Err("no hay nodos legibles para respaldar".to_string());
    }
    let profile = st.profile.lock().unwrap().as_str().to_string();
    let cap = st.user_cap();
    let gaming = st.gaming.load(std::sync::atomic::Ordering::Relaxed);
    let last = Last {
        device: dev.device,
        soc: dev.soc,
        created: now(),
        reason: reason.to_string(),
        profile,
        freq_cap: cap,
        gaming,
        items,
    };
    write_last(&last)?;
    write_pending(reason)?;
    Ok(())
}

/// Marca el snapshot como completo. Si alguna escritura falló, se deja
/// `pending` para que el próximo arranque restaure y entre en modo seguro.
pub fn commit(st: &State, reps: &[Report]) -> bool {
    let applied = reps.iter().filter(|r| r.applied).count();
    let all_or_none = applied == reps.len() || applied == 0;
    if all_or_none {
        clear_pending();
    }
    let _ = st;
    all_or_none
}

/// Deshace el último snapshot. Restaura los nodos y el perfil/techo/gaming
/// anteriores. Devuelve un JSON resumen para la API.
pub fn undo(st: &State) -> String {
    let Some(last) = read_last() else {
        return "{\"ok\":false,\"detail\":\"no hay un cambio que deshacer\"}".to_string();
    };
    let items: Vec<(String, String)> = last
        .items
        .iter()
        .map(|i| (i.path.clone(), i.before.clone()))
        .collect();
    let reps = tuner::restore(&items, &st.sys_root);
    let ok = reps.iter().all(|r| r.applied);
    let applied = reps.iter().filter(|r| r.applied).count();

    // La configuración también vuelve al estado del snapshot aunque un nodo
        // específico no se pueda reescribir (algunos del vendor son read-only o
        // los revierte). Se reporta el fallo del nodo, pero no se deja el perfil
        // nuevo con los nodos del perfil anterior.
        if let Ok(mut p) = st.profile.lock() {
            if let Some(profile) = Profile::parse(&last.profile) {
                *p = profile;
            }
        }
        st.set_user_cap(last.freq_cap);
        st.gaming.store(last.gaming, std::sync::atomic::Ordering::Relaxed);
        st.save();
        if ok {
            clear_pending();
        }

    let failures: Vec<String> = reps
        .iter()
        .filter(|r| !r.applied)
        .map(|r| format!("{} ({})", r.path, r.note))
        .collect();
    let detail = if ok {
        "último cambio deshecho".to_string()
    } else {
        format!("algunos nodos no se restauraron: {}", failures.join("; "))
    };
    let _ = fs::create_dir_all(SAFETY_DIR);
    let _ = atomic_write(
        &format!("{}/last_undo.json", SAFETY_DIR),
        &format!(
            "{{\"created\":{},\"ok\":{},\"applied\":{},\"total\":{},\"detail\":{}}}\n",
            now(),
            ok,
            applied,
            reps.len(),
            jstr(&detail)
        ),
    );
    format!(
            "{{\"ok\":{},\"config_restored\":true,\"applied\":{},\"total\":{},\"profile\":{},\"detail\":{}}}",
            ok,
            applied,
            reps.len(),
            jstr(&last.profile),
            jstr(&detail)
        )
}

/// Restablece perfil/techo/frecuencias de fábrica. Es explícito y no borra
/// la copia de configuración de la app.
pub fn reset(st: &State) -> String {
    let undo_json = undo(st);
    let undo_ok = undo_json.contains("\"ok\":true");
    crate::automode::restore_factory_freqs(st);
    st.set_user_cap(1.0);
    st.gaming.store(false, std::sync::atomic::Ordering::Relaxed);
    let reps = st.apply_profile(Profile::Balanced);
    let profile_ok = st.profile.lock().unwrap().as_str() == "balanced";
        let final_ok = profile_ok
            && (st.user_cap() - 1.0).abs() < f32::EPSILON
            && !st.gaming.load(std::sync::atomic::Ordering::Relaxed);
        let all_nodes_ok = reps.iter().all(|r| r.applied);
        let detail = if undo_ok {
            "restaurado el último cambio, frecuencias de fábrica y perfil equilibrado"
        } else {
            "deshacer parcial (un nodo no se pudo restaurar); restablecimiento aplicado con perfil equilibrado"
        };
        let failures: Vec<String> = reps
                .iter()
                .filter(|r| !r.applied)
                .map(|r| format!("{} ({})", r.path, r.note))
                .collect();
            if final_ok {
                clear_pending();
            }
            format!(
                "{{\"ok\":{},\"all_nodes_ok\":{},\"undo_ok\":{},\"applied\":{},\"total\":{},\"failures\":{},\"detail\":{}}}",
            final_ok,
            all_nodes_ok,
            undo_ok,
            reps.iter().filter(|r| r.applied).count(),
            reps.len(),
            jstr(&failures.join("; ")),
            jstr(detail)
        )
}

pub fn set_safe_mode(st: &State, enabled: bool) -> String {
    let mut c = load_cfg();
    c.safe_mode = enabled;
    save_cfg(&c);
    if enabled {
        // Modo seguro: nada automático y, si hay snapshot, se vuelve a él.
        st.ai_enabled.store(false, std::sync::atomic::Ordering::Relaxed);
        st.auto.store(false, std::sync::atomic::Ordering::Relaxed);
        if read_last().is_some() {
            let _ = undo(st);
        }
        st.save();
        journal::append_note("safety", "modo seguro activado: automático/apagado y último snapshot restaurado");
        "{\"ok\":true,\"safe_mode\":true,\"detail\":\"modo seguro activado\"}".to_string()
    } else {
        st.save();
        journal::append_note("safety", "modo seguro desactivado");
        "{\"ok\":true,\"safe_mode\":false,\"detail\":\"modo seguro desactivado\"}".to_string()
    }
}

pub fn safe_mode() -> bool {
    load_cfg().safe_mode
}

/// Al arrancar: si quedó un `pending` (caída a mitad de escritura) o el modo
/// seguro está activo, se restaura el último snapshot y se bloquea lo automático.
pub fn recover_on_start(st: &State) {
    let pending = fs::read_to_string(PENDING).ok();
    let safe = safe_mode();
    if pending.is_none() && !safe {
        return;
    }
    if let Some(_last) = read_last() {
        let _ = undo(st);
    }
    let mut c = load_cfg();
    c.safe_mode = true;
    save_cfg(&c);
    st.ai_enabled.store(false, std::sync::atomic::Ordering::Relaxed);
    st.auto.store(false, std::sync::atomic::Ordering::Relaxed);
    st.save();
    clear_pending();
    journal::append_note(
        "safety",
        if pending.is_some() {
            "arranque con escritura pendiente: se restauró el último snapshot y se activó modo seguro"
        } else {
            "arranque en modo seguro: se restauró el último snapshot y se desactivó lo automático"
        },
    );
}

pub fn status(st: &State) -> String {
    let last = read_last();
    let pending = fs::read_to_string(PENDING).ok();
    let last_json = match &last {
        Some(l) => format!(
            "{{\"created\":{},\"reason\":{},\"profile\":{},\"freq_cap\":{:.4},\"gaming\":{},\"count\":{}}}",
            l.created,
            jstr(&l.reason),
            jstr(&l.profile),
            l.freq_cap,
            l.gaming,
            l.items.len()
        ),
        None => "null".to_string(),
    };
    let undo_meta = fs::read_to_string(format!("{}/last_undo.json", SAFETY_DIR))
        .ok()
        .and_then(|s| {
            let t = state::get_json_num(&s, "created").unwrap_or(0.0) as u64;
            let d = state::get_json_str(&s, "detail").unwrap_or_default();
            Some(format!("{{\"created\":{},\"detail\":{}}}", t, jstr(&d)))
        })
        .unwrap_or_else(|| "null".to_string());
    let _ = st;
    format!(
        "{{\"ok\":true,\"safe_mode\":{},\"pending\":{},\"last\":{},\"last_undo\":{}}}",
        load_cfg().safe_mode,
        pending.is_some(),
        last_json,
        undo_meta
    )
}

pub fn handle(st: &State, body: &str) -> String {
    let action = state::get_json_str(body, "action").unwrap_or_default();
    match action.as_str() {
            "status" | "" => status(st),
            "undo" => undo(st),
        "reset" => reset(st),
        "safe_mode" => {
            let en = state::get_json_bool(body, "enabled").unwrap_or(true);
            set_safe_mode(st, en)
        }
        _ => "{\"ok\":false,\"detail\":\"accion desconocida\"}".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jstr_escapa_comillas_y_control() {
        assert_eq!(jstr("plain"), "\"plain\"");
        assert_eq!(jstr("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(jstr("a\nb\tc"), "\"a\\nb\\tc\"");
    }

    #[test]
    fn item_json_es_json_valido_para_un_item() {
        let items = vec![Item {
            path: "/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq".into(),
            before: "1200000".into(),
        }];
        let s = item_json(&items);
        assert!(s.contains("\"path\""));
        assert!(s.contains("\"before\""));
        assert!(s.contains("1200000"));
    }

    #[test]
    fn parse_items_separado_por_coma_corta() {
        // Función auxiliar real vive en read_last; aquí se comprueba el formato
        // que produce item_json con dos elementos.
        let items = vec![
            Item { path: "/a".into(), before: "1".into() },
            Item { path: "/b".into(), before: "2".into() },
        ];
        let s = item_json(&items);
        assert!(s.starts_with('[') && s.ends_with(']'));
        assert_eq!(s.matches("\"path\"").count(), 2);
    }
    #[test]
    fn parse_last_lee_items_y_campos() {
        let items = vec![
            Item { path: "/sys/a".into(), before: "1".into() },
            Item { path: "/sys/b".into(), before: "2".into() },
        ];
        let body = format!(
            "{{\"version\":1,\"device\":\"d\",\"soc\":\"s\",\"created\":7,\"reason\":\"prueba\",\"profile\":\"balanced\",\"freq_cap\":0.75,\"gaming\":true,\"items\":{}}}",
            item_json(&items)
        );
        let last = parse_last(&body).expect("parsear snapshot");
        assert_eq!(last.profile, "balanced");
        assert!((last.freq_cap - 0.75).abs() < 1e-6);
        assert!(last.gaming);
        assert_eq!(last.items.len(), 2);
        assert_eq!(last.items[1].path, "/sys/b");
        assert_eq!(last.items[1].before, "2");
    }

}
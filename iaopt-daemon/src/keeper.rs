//! Keeper de batería: calor y pausa.
//!
//! Idea propia (inspirada en los enfoques generales de gestión térmica y de
//! carga, sin copiar código de terceros):
//! - Si la batería se calienta y hay cargador, puede pasar a carga directa
//!   (bypass) y bajar el refresco; al enfriarse/restaurar, vuelve a lo original.
//! - Si la batería alcanza un porcentaje o una temperatura, pausa la carga;
//!   al bajar por debajo de los umbrales de reanudación, la reanuda.
//! - Todo es opt-in, con histéresis, verificación de efecto y restauración.
//!
//! El arranque/pausa real de carga lo hace charge.rs (mismo actuador y
//! verificación que el límite de carga). Este módulo coordina el calor, el
//! refresco y el diario/historial.

use crate::bypass;
use crate::telemetry;
use crate::warnings;
use iaopt_core::tuner::Warning;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CFG: &str = "/data/adb/ia_optimizer/keeper.json";
const REFRESH: &str = "/data/adb/ia_optimizer/keeper_refresh.json";
const HISTORY: &str = "/data/adb/ia_optimizer/keeper_history.csv";

#[derive(Clone)]
struct Config {
    enabled: bool,
    heat_enabled: bool,
    heat_temp_c: f32,
    heat_resume_c: f32,
    heat_refresh_hz: u32,
    heat_bypass: bool,
    warning_temp_c: f32,
    fast_rise_c: f32,
    fast_rise_min: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            heat_enabled: true,
            heat_temp_c: 40.0,
            heat_resume_c: 38.0,
            heat_refresh_hz: 60,
            heat_bypass: true,
            warning_temp_c: 45.0,
            fast_rise_c: 3.0,
            fast_rise_min: 300,
        }
    }
}

fn load_cfg() -> Config {
    let s = fs::read_to_string(CFG).unwrap_or_default();
    let mut c = Config {
        enabled: crate::state::get_json_bool(&s, "enabled").unwrap_or(false),
        heat_enabled: crate::state::get_json_bool(&s, "heat_enabled").unwrap_or(true),
        heat_temp_c: crate::state::get_json_num(&s, "heat_temp_c").unwrap_or(40.0) as f32,
        heat_resume_c: crate::state::get_json_num(&s, "heat_resume_c").unwrap_or(38.0) as f32,
        heat_refresh_hz: crate::state::get_json_num(&s, "heat_refresh_hz").unwrap_or(60.0) as u32,
        heat_bypass: crate::state::get_json_bool(&s, "heat_bypass").unwrap_or(true),
        warning_temp_c: crate::state::get_json_num(&s, "warning_temp_c").unwrap_or(45.0) as f32,
        fast_rise_c: crate::state::get_json_num(&s, "fast_rise_c").unwrap_or(3.0) as f32,
        fast_rise_min: crate::state::get_json_num(&s, "fast_rise_min").unwrap_or(300.0) as u64,
    };
    c.heat_temp_c = c.heat_temp_c.clamp(10.0, 60.0);
    c.heat_resume_c = c.heat_resume_c.clamp(5.0, 60.0);
    if c.heat_resume_c >= c.heat_temp_c {
        c.heat_resume_c = (c.heat_temp_c - 2.0).max(5.0);
    }
    c.heat_refresh_hz = c.heat_refresh_hz.min(240);
    c.warning_temp_c = c.warning_temp_c.clamp(10.0, 70.0);
    c.fast_rise_c = c.fast_rise_c.clamp(0.5, 15.0);
    c.fast_rise_min = c.fast_rise_min.clamp(60, 3600);
    c
}

fn save_cfg(c: &Config) {
    let body = format!(
        "{{\"enabled\":{},\"heat_enabled\":{},\"heat_temp_c\":{:.1},\"heat_resume_c\":{:.1},\"heat_refresh_hz\":{},\"heat_bypass\":{},\"warning_temp_c\":{:.1},\"fast_rise_c\":{:.1},\"fast_rise_min\":{}}}\n",
        c.enabled, c.heat_enabled, c.heat_temp_c, c.heat_resume_c, c.heat_refresh_hz,
        c.heat_bypass, c.warning_temp_c, c.fast_rise_c, c.fast_rise_min
    );
    let tmp = format!("{}.tmp", CFG);
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, CFG);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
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

fn bs(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

#[derive(Clone)]
struct Entry {
    t: u64,
    action: String,
    temp: f32,
    pct: u32,
    charging: bool,
    detail: String,
}

struct Run {
    last_action: String,
    since: u64,
    last_warning: u64,
    samples: Vec<(u64, f32)>,
    history: Vec<Entry>,
}

static RUN: OnceLock<Mutex<Run>> = OnceLock::new();

fn run() -> &'static Mutex<Run> {
    RUN.get_or_init(|| {
        Mutex::new(Run {
            last_action: "ninguno".into(),
            since: 0,
            last_warning: 0,
            samples: Vec::new(),
            history: Vec::new(),
        })
    })
}

fn set_action(
    run: &mut Run,
    action: &str,
    detail: &str,
    temp: f32,
    pct: u32,
    charging: bool,
) {
    if run.last_action == action {
        return;
    }
    run.last_action = action.to_string();
    run.since = now();
    let e = Entry {
        t: run.since,
        action: action.to_string(),
        temp,
        pct,
        charging,
        detail: detail.to_string(),
    };
    run.history.push(e.clone());
    if run.history.len() > 50 {
        run.history.remove(0);
    }
    append_history(&e);
}

fn csv_escape(s: &str) -> String {
    let s = s.replace('"', "\"\"");
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s)
    } else {
        s
    }
}

fn append_history(e: &Entry) {
    let _ = fs::create_dir_all("/data/adb/ia_optimizer");
    let new_file = !Path::new(HISTORY).exists();
    let line = format!(
        "{},{},{:.1},{},{},{}\n",
        e.t,
        csv_escape(&e.action),
        e.temp,
        e.pct,
        e.charging,
        csv_escape(&e.detail)
    );
    let mut body = if new_file {
        String::from("time,action,temp_c,pct,charging,detail\n")
    } else {
        String::new()
    };
    body.push_str(&line);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(HISTORY) {
        use std::io::Write;
        let _ = f.write_all(body.as_bytes());
    }
}

fn check_warnings(run: &mut Run, c: &Config, temp: f32, pct: u32, charging: bool) {
    let nowt = now();
    if temp >= c.warning_temp_c && nowt - run.last_warning > 600 {
        let procs = telemetry::top_processes(5);
        let top = procs
            .iter()
            .find(|p| p.name.contains('.'))
            .map(|p| p.name.as_str())
            .or_else(|| procs.first().map(|p| p.name.as_str()))
            .unwrap_or("—");
        let detail = format!(
            "batería a {:.1} °C, {}% ({}); proceso top: {}",
            temp,
            pct,
            if charging { "cargando" } else { "en uso" },
            top
        );
        warnings::record_all(&[Warning {
            path: "keeper/temperatura".into(),
            kind: "temperatura alta".into(),
            detail: detail.clone(),
        }]);
        crate::journal::append_note("keeper", &detail);
        run.last_warning = nowt;
    }
    // Subida rápida: comparar con la muestra más antigua de la ventana.
    if let Some((_, temp0)) = run.samples.iter().find(|(t, _)| nowt - *t >= c.fast_rise_min) {
        let rise = temp - temp0;
        if rise >= c.fast_rise_c && nowt - run.last_warning > 600 {
            let detail = format!(
                "la batería subió {:.1} °C en {} min (ahora {:.1} °C, {}%)",
                rise,
                c.fast_rise_min / 60,
                temp,
                pct
            );
            warnings::record_all(&[Warning {
                path: "keeper/subida".into(),
                kind: "subida rápida".into(),
                detail: detail.clone(),
            }]);
            crate::journal::append_note("keeper", &detail);
            run.last_warning = nowt;
        }
    }
    if temp < c.warning_temp_c - 3.0 {
        run.last_warning = 0;
    }
}

// ------------------------- refresco -------------------------

fn settings_get(key: &str) -> String {
    Command::new("sh")
        .arg("-c")
        .arg(format!("settings get system {} 2>/dev/null", key))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .ok()
        .filter(|s| !s.is_empty() && s != "null")
        .unwrap_or_default()
}

fn settings_put(key: &str, value: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("settings put system {} {} 2>/dev/null", key, value))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn settings_del(key: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("settings delete system {} 2>/dev/null", key))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn read_refresh() -> Option<(String, String)> {
    let s = fs::read_to_string(REFRESH).ok()?;
    let peak = crate::state::get_json_str(&s, "peak").unwrap_or_default();
    let min = crate::state::get_json_str(&s, "min").unwrap_or_default();
    Some((peak, min))
}

fn write_refresh(peak: &str, min: &str) {
    let body = format!("{{\"peak\":{},\"min\":{}}}\n", jstr(peak), jstr(min));
    let tmp = format!("{}.tmp", REFRESH);
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, REFRESH);
    }
}

fn ensure_refresh(hz: u32) -> bool {
    if read_refresh().is_none() {
        let peak = settings_get("peak_refresh_rate");
        let min = settings_get("min_refresh_rate");
        write_refresh(&peak, &min);
    }
    let v = hz.to_string();
    let ok = settings_put("peak_refresh_rate", &v) && settings_put("min_refresh_rate", &v);
    ok && settings_get("peak_refresh_rate") == v && settings_get("min_refresh_rate") == v
}

fn restore_refresh() {
    let Some((peak, min)) = read_refresh() else {
        return;
    };
    if peak.is_empty() {
        let _ = settings_del("peak_refresh_rate");
    } else {
        let _ = settings_put("peak_refresh_rate", &peak);
    }
    if min.is_empty() {
        let _ = settings_del("min_refresh_rate");
    } else {
        let _ = settings_put("min_refresh_rate", &min);
    }
    let _ = fs::remove_file(REFRESH);
}

// ------------------------- bucle -------------------------

pub fn tick() {
    let c = load_cfg();
    let tel = telemetry::sample(false);
    let temp = tel.bat_temp_c.unwrap_or(0.0);
    let pct = tel.bat_pct.unwrap_or(0);
    let charging = tel.charging.unwrap_or(false);
    let Ok(mut guard) = run().lock() else { return };
    let run = &mut *guard;

    run.samples.push((now(), temp));
    if run.samples.len() > 60 {
        run.samples.remove(0);
    }
    check_warnings(run, &c, temp, pct, charging);

    let heat_want = c.enabled && c.heat_enabled && temp >= c.heat_temp_c;
    if heat_want {
        if c.heat_bypass && charging && !bypass::keeper_override() {
            let path = bypass::best_node().map(|n| n.path).unwrap_or_default();
            let (ok, detail) = bypass::force_on(&path);
            if ok {
                set_action(run, "bypass", &detail, temp, pct, charging);
            } else {
                set_action(run, "ninguno", &detail, temp, pct, charging);
            }
        }
        if c.heat_refresh_hz > 0 {
            let _ = ensure_refresh(c.heat_refresh_hz);
        }
    } else {
        if bypass::keeper_override() {
            let (ok, detail) = bypass::release_override();
            if ok {
                set_action(run, "restaurado", &detail, temp, pct, charging);
            }
        }
        if c.heat_refresh_hz > 0 && temp >= c.heat_temp_c {
            // Calor pero sin bypass (por ejemplo, sin cargador): igualmente
            // baja el refresco si lo tiene configurado.
            let _ = ensure_refresh(c.heat_refresh_hz);
        } else {
            restore_refresh();
        }
    }

    if !c.enabled || !c.heat_enabled {
        if bypass::keeper_override() {
            let _ = bypass::release_override();
        }
        restore_refresh();
        set_action(run, "ninguno", "keeper desactivado", temp, pct, charging);
    }
}

pub fn run_loop() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(5));
        tick();
    });
}

// ------------------------- API -------------------------

pub fn status_json() -> String {
    let c = load_cfg();
    let tel = telemetry::sample(false);
    let temp = tel.bat_temp_c.unwrap_or(0.0);
    let pct = tel.bat_pct.unwrap_or(0);
    let charging = tel.charging.unwrap_or(false);
    let chg = crate::charge::status();
    let pause_enabled = crate::state::get_json_bool(&chg, "pause_enabled").unwrap_or(false);
    let pause_level = crate::state::get_json_num(&chg, "pause_level").unwrap_or(80.0) as u32;
    let pause_temp = crate::state::get_json_num(&chg, "pause_temp_c").unwrap_or(42.0) as f32;
    let pause_resume_level = crate::state::get_json_num(&chg, "pause_resume_level").unwrap_or(77.0) as u32;
    let pause_resume_temp = crate::state::get_json_num(&chg, "pause_resume_temp_c").unwrap_or(40.0) as f32;
    let holding = crate::state::get_json_bool(&chg, "holding").unwrap_or(false);
    let bypass_on = bypass::keeper_override();
    let action = if bypass_on {
        "bypass"
    } else if holding {
        "pausa"
    } else {
        "ninguno"
    };
    let node = if bypass_on {
        bypass::cfg_get("keeper_node").unwrap_or_default()
    } else {
        crate::state::get_json_str(&chg, "node").unwrap_or_default()
    };
    let run = run().lock().ok();
    let (last_action, since, history) = match run.as_ref() {
        Some(r) => (
            r.last_action.clone(),
            r.since,
            r.history
                .iter()
                .rev()
                .take(20)
                .map(|e| {
                    format!(
                        "{{\"t\":{},\"action\":{},\"temp_c\":{:.1},\"pct\":{},\"charging\":{},\"detail\":{}}}",
                        e.t,
                        jstr(&e.action),
                        e.temp,
                        e.pct,
                        e.charging,
                        jstr(&e.detail)
                    )
                })
                .collect::<Vec<_>>()
                .join(","),
        ),
        None => ("ninguno".into(), 0, String::new()),
    };
    let heat_want = c.enabled && c.heat_enabled && temp >= c.heat_temp_c;
    let mut s = String::new();
    s.push_str("{\"ok\":true,\"enabled\":");
    s.push_str(bs(c.enabled));
    s.push_str(",\"heat\":{\"enabled\":");
    s.push_str(bs(c.heat_enabled));
    s.push_str(&format!(
        ",\"temp_c\":{:.1},\"resume_c\":{:.1},\"refresh_hz\":{},\"bypass\":{},\"active\":{},\"bypass_active\":{}",
        c.heat_temp_c,
        c.heat_resume_c,
        c.heat_refresh_hz,
        bs(c.heat_bypass),
        bs(heat_want),
        bs(bypass_on)
    ));
    s.push('}');
    s.push_str(",\"pause\":{\"enabled\":");
    s.push_str(bs(pause_enabled));
    s.push_str(&format!(
        ",\"level_pct\":{},\"temp_c\":{:.1},\"resume_level_pct\":{},\"resume_temp_c\":{:.1},\"active\":{}",
        pause_level,
        pause_temp,
        pause_resume_level,
        pause_resume_temp,
        bs(holding)
    ));
    s.push('}');
    s.push_str(",\"charging\":");
    s.push_str(bs(charging));
    s.push_str(&format!(
        ",\"battery_pct\":{},\"battery_temp_c\":{:.1},\"action\":{},\"node\":{},\"since\":{},\"last_action\":{},\"history\":[{}]",
        pct,
        temp,
        jstr(action),
        jstr(&node),
        since,
        jstr(&last_action),
        history
    ));
    s.push('}');
    s
}

pub fn handle(body: &str) -> String {
    let action = crate::state::get_json_str(body, "action").unwrap_or_default();
    let mut c = load_cfg();
    if let Some(v) = crate::state::get_json_bool(body, "enabled") {
        c.enabled = v;
    }
    if let Some(v) = crate::state::get_json_bool(body, "heat_enabled") {
        c.heat_enabled = v;
    }
    if let Some(v) = crate::state::get_json_num(body, "heat_temp_c") {
        c.heat_temp_c = (v as f32).clamp(10.0, 60.0);
    }
    if let Some(v) = crate::state::get_json_num(body, "heat_resume_c") {
        c.heat_resume_c = (v as f32).clamp(5.0, 60.0);
    }
    if let Some(v) = crate::state::get_json_num(body, "heat_refresh_hz") {
        c.heat_refresh_hz = v as u32;
    }
    if let Some(v) = crate::state::get_json_bool(body, "heat_bypass") {
        c.heat_bypass = v;
    }
    if let Some(v) = crate::state::get_json_num(body, "warning_temp_c") {
        c.warning_temp_c = (v as f32).clamp(10.0, 70.0);
    }
    if let Some(v) = crate::state::get_json_num(body, "fast_rise_c") {
        c.fast_rise_c = (v as f32).clamp(0.5, 15.0);
    }
    if let Some(v) = crate::state::get_json_num(body, "fast_rise_min") {
        c.fast_rise_min = v as u64;
    }
    if c.heat_resume_c >= c.heat_temp_c {
        c.heat_resume_c = (c.heat_temp_c - 2.0).max(5.0);
    }
    if c.fast_rise_min < 60 {
        c.fast_rise_min = 60;
    }
    save_cfg(&c);

    match action.as_str() {
        "restore" => {
            let (ok, _detail) = bypass::release_override();
            if ok {
                c.heat_bypass = false;
                save_cfg(&c);
            }
            restore_refresh();
        }
        "test" => tick(),
        _ => {
            if !c.enabled || !c.heat_enabled {
                if bypass::keeper_override() {
                    let _ = bypass::release_override();
                }
                restore_refresh();
            } else if !c.heat_bypass && bypass::keeper_override() {
                let _ = bypass::release_override();
            }
        }
    }
    status_json()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_escape_comillas_comas_y_newlines() {
        assert_eq!(csv_escape("simple"), "simple");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_escape("a\nb"), "\"a\nb\"");
        assert_eq!(csv_escape("a\rb"), "\"a\rb\"");
    }

    #[test]
    fn jstr_escapa_comillas_barra_y_control() {
        assert_eq!(jstr("plain"), "\"plain\"");
        assert_eq!(jstr("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(jstr("a\nb"), "\"a\\nb\"");
        assert_eq!(jstr("a\rb\tc"), "\"a\\rb\\tc\"");
        assert_eq!(jstr("a\x01b"), "\"a\\u0001b\"");
    }
}
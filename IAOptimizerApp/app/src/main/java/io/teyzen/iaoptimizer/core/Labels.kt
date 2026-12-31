package io.teyzen.iaoptimizer.core
import io.teyzen.iaoptimizer.R
import io.teyzen.iaoptimizer.core.Str

/**
 * Traduce los nombres tecnicos del kernel a lenguaje claro para el usuario.
 * Ninguna ruta o variable de sistema should mostrarse en pantalla.
 */
object Labels {

    data class Info(
        val title: String,
        val hint: String,
        val unit: String? = null,
        val numeric: Boolean = false
    )

    private val exact: Map<String, Info> = mapOf(
        "scaling_max_freq" to Info(
            Str.get(R.string.ui006),
            Str.get(R.string.ui220),
            "MHz", numeric = true
        ),
        "scaling_min_freq" to Info(
            Str.get(R.string.ui020),
            Str.get(R.string.ui216),
            "MHz", numeric = true
        ),
        "scaling_governor" to Info(
            Str.get(R.string.ui021),
            Str.get(R.string.ui015),
            null
        ),
        "cpuinfo_max_freq" to Info(
            Str.get(R.string.ui105),
            "Tope físico del procesador; solo informativo.",
            "MHz", numeric = true
        ),
        "cpuinfo_min_freq" to Info(
            Str.get(R.string.ui107),
            "Mínimo físico del procesador; solo informativo.",
            "MHz", numeric = true
        ),
        "scaling_cur_freq" to Info(
            Str.get(R.string.ui101),
            "Velocidad en este momento; solo lectura.",
            "MHz", numeric = true
        ),
        "scaling_available_governors" to Info(
            Str.get(R.string.ui112),
            Str.get(R.string.ui095),
            null
        ),
        "scheduler" to Info(
            "Planificador de disco (E/S)",
            Str.get(R.string.ui161),
            null
        ),
        "comp_algorithm" to Info(
            Str.get(R.string.ui039),
            Str.get(R.string.ui069),
            null
        ),
        "gpu_max_freq" to Info(
            Str.get(R.string.ui104),
            Str.get(R.string.ui211),
            "MHz", numeric = true
        ),
        "gpu_min_freq" to Info(
            Str.get(R.string.ui106),
            Str.get(R.string.ui217),
            "MHz", numeric = true
        ),
        "gpu_clk" to Info(
            Str.get(R.string.ui019),
            Str.get(R.string.ui218),
            "MHz", numeric = true
        ),
        "refresh_rate" to Info(
            Str.get(R.string.ui205),
            Str.get(R.string.ui031),
            "Hz", numeric = true
        ),
        "density" to Info(
            Str.get(R.string.ui074),
            Str.get(R.string.ui201),
            "dpi", numeric = true
        ),
        "resolution" to Info(
            Str.get(R.string.ui184),
            Str.get(R.string.ui011),
            null
        ),
        "tcp_congestion_control" to Info(
            Str.get(R.string.ui014),
            Str.get(R.string.ui016),
            null
        ),
        "zram" to Info(
            Str.get(R.string.ui007),
            Str.get(R.string.ui058),
            null
        ),
        "swappiness" to Info(
            Str.get(R.string.ui129),
            Str.get(R.string.ui026),
            null, numeric = true
        ),
        "cpufreq_power_mode" to Info(
            Str.get(R.string.ui148),
            Str.get(R.string.ui169),
            null
        ),
        "hard_userlimit_max_cpu_freq" to Info(
            Str.get(R.string.ui139),
            Str.get(R.string.ui206),
            "MHz", numeric = true
        ),
        "bypass" to Info(
            Str.get(R.string.ui051),
            Str.get(R.string.ui127),
            null
        ),
        "sched_latency_ns" to Info(
            Str.get(R.string.ui133),
            Str.get(R.string.ui221),
            "ns", numeric = true
        ),
        "sched_min_granularity_ns" to Info(
            Str.get(R.string.ui177),
            Str.get(R.string.ui068),
            "ns", numeric = true
        ),
        "sched_wakeup_granularity_ns" to Info(
            Str.get(R.string.ui191),
            Str.get(R.string.ui182),
            "ns", numeric = true
        ),
        "rmem_max" to Info(
            Str.get(R.string.ui144),
            Str.get(R.string.ui203),
            null, numeric = true
        ),
        "wmem_max" to Info(
            Str.get(R.string.ui143),
            Str.get(R.string.ui202),
            null, numeric = true
        ),
        "dirty_background_ratio" to Info(
            Str.get(R.string.ui091),
            Str.get(R.string.ui175),
            "%", numeric = true
        ),
        "dirty_ratio" to Info(
            Str.get(R.string.ui212),
            Str.get(R.string.ui174),
            "%", numeric = true
        ),
        "tcp_congestion_control" to Info(
            Str.get(R.string.ui014),
            Str.get(R.string.ui016),
            null
        )
    )

    fun knob(domain: String, path: String): Info {
        val leaf = path.substringAfterLast('/')
        val base = exact[leaf] ?: exact[path] ?: fallback(domain, path, leaf)
        // El mismo nodo existe en varios clústeres de CPU: el título los
        // diferencia para que no parezcan controles duplicados.
        val cluster = Regex("policy(\\d+)").find(path)?.groupValues?.get(1)
        if (cluster != null && leaf in setOf(
                "scaling_max_freq", "scaling_min_freq",
                "scaling_governor", "scaling_available_governors"
            )
        ) {
            return base.copy(title = "${base.title} · clúster $cluster")
        }
        // Varios discos reales comparten el mismo nodo "scheduler": el título
        // lleva el dispositivo para distinguirlos (sda, sdb, sdc).
        if (leaf == "scheduler") {
            val dev = Regex("/sys/block/([^/]+)/").find(path)?.groupValues?.get(1)
            if (dev != null) return base.copy(title = "Planificador de disco · $dev")
        }
        return base
    }

    private fun fallback(domain: String, path: String, leaf: String): Info {
        return when {
            leaf.endsWith("scaling_governor") || domain.equals("cpu_governor", true) ->
                Info(Str.get(R.string.ui021), Str.get(R.string.ui015))
            leaf.endsWith("scaling_max_freq") ->
                Info(Str.get(R.string.ui006), Str.get(R.string.ui032), "MHz", true)
            leaf.endsWith("scaling_min_freq") ->
                Info(Str.get(R.string.ui020), Str.get(R.string.ui215), "MHz", true)
            leaf.contains("scheduler") || path.contains("queue/") -> {
                val dev = Regex("/sys/block/([^/]+)/").find(path)?.groupValues?.get(1)
                Info(
                    if (dev != null) "Planificador de disco · $dev" else "Planificador de disco (E/S)",
                    Str.get(R.string.ui160)
                )
            }
            path.contains("kgsl") || path.contains("mali") || path.contains("devfreq") ||
                domain.equals("gpu", true) ->
                Info(Str.get(R.string.ui019), Str.get(R.string.ui219), "MHz", true)
            path.contains("thermal") || domain.equals("thermal", true) ->
                Info(Str.get(R.string.ui005), Str.get(R.string.ui140))
            path.contains("zram") ->
                Info(Str.get(R.string.ui007), Str.get(R.string.ui153))
            path.contains("swappiness") || path.contains("swap") ->
                Info(Str.get(R.string.ui128), Str.get(R.string.ui026), null, true)
            path.contains("tcp") || path.contains("network") ->
                Info("Red", Str.get(R.string.ui038))
            path.contains("ppm") || path.contains("mtk") ->
                Info(Str.get(R.string.ui110), Str.get(R.string.ui150))
            path.contains("battery") || path.contains("charger") ->
                Info(Str.get(R.string.ui049), Str.get(R.string.ui057))
            else -> Info(
                leaf.replace('_', ' ')
                    .replaceFirstChar { it.uppercase() },
                Str.get(R.string.ui037)
            )
        }
    }

    /** Secciones con nombre claro (nunca el nombre interno del dominio). */
    fun domain(domain: String): String = when (domain.lowercase()) {
        "cpu", "cpu_governor", "cpu_freq" -> Str.get(R.string.ui180)
        "gpu", "devfreq", "kgsl", "mali" -> Str.get(R.string.ui118)
        "memory", "io", "scheduler", "zram", "swap" -> Str.get(R.string.ui145)
        "display", "screen", "panel" -> "Pantalla"
        "network", "net", "wifi" -> "Red"
        "thermal", "temperature", "battery", "charger" -> Str.get(R.string.ui085)
        "ppm", "mtk", "platform" -> Str.get(R.string.ui111)
        else -> domain.replace('_', ' ').replaceFirstChar { it.uppercase() }
    }

    /** Valor de un control enumerado en lenguaje claro (gobernadores, modos, etc.). */
    fun choice(domain: String, path: String, raw: String): String {
        val leaf = path.substringAfterLast('/')
        return when {
            leaf.endsWith("scaling_governor") -> when (raw) {
                "performance" -> Str.get(R.string.ui008)
                "powersave" -> Str.get(R.string.ui003)
                "schedutil" -> "Adaptativo"
                "walt" -> "Adaptativo"
                "ondemand" -> Str.get(R.string.ui190)
                "conservative" -> "Conservador"
                "interactive" -> "Interactivo"
                "userspace" -> "Manual"
                else -> raw
            }
            leaf.contains("scheduler") -> when (raw) {
                "none" -> "Ninguno"
                "noop" -> Str.get(R.string.ui199)
                "deadline" -> Str.get(R.string.ui171)
                "mq-deadline" -> Str.get(R.string.ui172)
                "kyber" -> "Kyber"
                "cfq" -> "CFQ"
                "bfq" -> "BFQ"
                else -> raw
            }
            leaf == "cpufreq_power_mode" -> when (raw.trim()) {
                "0" -> "Normal"
                "1" -> Str.get(R.string.ui003)
                "2" -> Str.get(R.string.ui149)
                "3" -> Str.get(R.string.ui008)
                else -> {
                    val v = raw.lowercase()
                    when {
                        v.contains("default") || v.contains("normal") -> "Normal"
                        v.contains("low") -> Str.get(R.string.ui003)
                        v.contains("perf") || v.contains("high") -> Str.get(R.string.ui008)
                        v.contains("save") -> Str.get(R.string.ui003)
                        else -> raw
                    }
                }
            }
            leaf.contains("congestion") -> when (raw) {
                "cubic" -> "Cubic"
                "bic" -> "BIC"
                "reno" -> "Reno"
                "westwood" -> "Westwood"
                "vegas" -> "Vegas"
                else -> raw
            }
            else -> raw
        }
    }

    /** Resumen del motor en lenguaje claro. */
    fun reason(raw: String): String {
        val t = raw.trim()
        if (t.isEmpty() || t == "-") return Str.get(R.string.ui198)
        return when {
            t.contains(Str.get(R.string.ui224), true) ->
                Str.get(R.string.ui188)
            t.contains(Str.get(R.string.ui226), true) || t.contains(Str.get(R.string.ui192), true) ->
                Str.get(R.string.ui154)
            t.contains(Str.get(R.string.ui225), true) ->
                Str.get(R.string.ui165)
            t.contains(Str.get(R.string.ui200), true) ->
                Str.get(R.string.ui082)
            t.contains(Str.get(R.string.ui223), true) ->
                Str.get(R.string.ui132)
            t.contains("equilibrio", true) ->
                Str.get(R.string.ui089)
            else -> t.replaceFirstChar { it.uppercase() }
        }
    }

    /** Texto claro de lo que hace cada modo. */
    fun mode(profile: String): Info = when (profile) {
        "eco" -> Info(
            "Eco",
            Str.get(R.string.ui036)
        )
        "performance" -> Info(
            "Rendimiento",
            Str.get(R.string.ui075)
        )
        else -> Info(
            "Balanceado",
            Str.get(R.string.ui088)
        )
    }
}

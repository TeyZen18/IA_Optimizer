package io.teyzen.iaoptimizer.ui
import io.teyzen.iaoptimizer.core.Str

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import androidx.fragment.app.Fragment
import com.google.android.material.button.MaterialButton
import com.google.android.material.button.MaterialButtonToggleGroup
import io.teyzen.iaoptimizer.BuildConfig
import io.teyzen.iaoptimizer.R
import io.teyzen.iaoptimizer.core.RustBridge
import io.teyzen.iaoptimizer.core.UpdateChecker
import io.teyzen.iaoptimizer.core.UpdateInfo
import io.teyzen.iaoptimizer.databinding.FragmentSettingsBinding
import org.json.JSONArray
import org.json.JSONObject
import kotlin.concurrent.thread

/**
 * Ajustes: solo Registro y Acerca de.
 * Pantalla, HUD y tema se movieron a IA Motors (solapas Pantalla y Sistema).
 */
class SettingsFragment : Fragment(), io.teyzen.iaoptimizer.VisibleTab {

    private var _binding: FragmentSettingsBinding? = null
    private val binding get() = _binding!!
    private val bridge = RustBridge

    override fun onCreateView(
        inflater: LayoutInflater, container: ViewGroup?, savedInstanceState: Bundle?
    ): View {
        _binding = FragmentSettingsBinding.inflate(inflater, container, false)
        return binding.root
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        binding.setTabs.addOnTabSelectedListener(object : com.google.android.material.tabs.TabLayout.OnTabSelectedListener {
            override fun onTabSelected(tab: com.google.android.material.tabs.TabLayout.Tab) {
                binding.setPanes.displayedChild = tab.position
                if (tab.position == 3) checkUpdate(auto = true)
            }
            override fun onTabUnselected(tab: com.google.android.material.tabs.TabLayout.Tab) {}
            override fun onTabReselected(tab: com.google.android.material.tabs.TabLayout.Tab) {}
        })
        listOf(
            getString(R.string.tab_registro),
            getString(R.string.tab_acerca),
            getString(R.string.tab_idioma),
            getString(R.string.tab_actualizar)
        ).forEach {
            binding.setTabs.addTab(binding.setTabs.newTab().setText(it))
        }
        binding.setTabs.getTabAt(0)?.select()

        val langToggle: MaterialButtonToggleGroup? = binding.root.findViewById(R.id.langToggle)
        langToggle?.let { group ->
            group.setSingleSelection(true)
            group.check(anchorForLanguage(currentLanguageTag()))
            group.addOnButtonCheckedListener(
                object : MaterialButtonToggleGroup.OnButtonCheckedListener {
                    override fun onButtonChecked(
                        group: MaterialButtonToggleGroup,
                        checkedId: Int,
                        isChecked: Boolean
                    ) {
                        if (!isChecked) return
                        val tag = languageTagFor(checkedId) ?: return
                        if (tag != currentLanguageTag()) {
                            AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tag))
                        }
                    }
                }
            )
        }

        binding.root.findViewById<View>(R.id.btnSelftest)?.setOnClickListener {
            thread {
                val r = bridge.selftest()
                activity?.runOnUiThread {
                    if (_binding == null) return@runOnUiThread
                    Toast.makeText(requireContext(), r.ifEmpty { Str.get(R.string.ui004) }, Toast.LENGTH_SHORT).show()
                    refreshRegistro()
                }
            }
        }
        binding.root.findViewById<View>(R.id.btnRescan)?.setOnClickListener {
            thread {
                val r = bridge.rescan()
                activity?.runOnUiThread {
                    if (_binding == null) return@runOnUiThread
                    // /api/scan devuelve un array: contar con JSONObject daba 0.
                    val n = try { JSONArray(r).length() } catch (e: Exception) { 0 }
                    Toast.makeText(requireContext(), requireContext().getString(R.string.log_controls, n), Toast.LENGTH_SHORT).show()
                }
            }
        }
        refreshRegistro()
        paintVersion()
        paintUpdateVersions()

        binding.root.findViewById<MaterialButton>(R.id.btnCheckUpdate)?.setOnClickListener {
            checkUpdate(auto = false)
        }
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateApk)?.setOnClickListener {
            currentUpdate?.apkUrl?.let { startDownload(it, "IAOptimizer.apk", apk = true) }
        }
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateZip)?.setOnClickListener {
            currentUpdate?.zipUrl?.let { startDownload(it, "IA_Optimizer.zip", apk = false) }
        }
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateBrowser)?.setOnClickListener {
            currentUpdate?.pageUrl?.takeIf { it.isNotBlank() }?.let {
                try {
                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(it)))
                } catch (e: Exception) {
                    Toast.makeText(requireContext(), Str.get(R.string.ui024), Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    override fun onTabVisible() {
        refreshRegistro()
        paintUpdateVersions()
        if (binding.setTabs.selectedTabPosition == 3) checkUpdate(auto = true)
    }

    private var currentUpdate: UpdateInfo? = null

    private fun paintUpdateVersions() {
        val tv = binding.root.findViewById<TextView>(R.id.updateVersions) ?: return
        val app = BuildConfig.VERSION_NAME
        val ctx = requireContext()
        thread {
            val mod = currentModuleVersion()?.removePrefix("v") ?: "—"
            view?.post {
                if (_binding == null) return@post
                tv.text = ctx.getString(R.string.version_pair_fmt, app, mod)
            }
        }
    }

    private fun currentModuleVersion(): String? =
        runCatching {
            JSONObject(RustBridge.stateJson()).optString("version").ifEmpty { null }
        }.getOrNull()

    private fun currentLanguageTag(): String {
        val locales = AppCompatDelegate.getApplicationLocales()
        val tag = if (locales.isEmpty()) null else locales.get(0)?.language
        return when (tag) {
            "en" -> "en"
            "pt" -> "pt"
            "fr" -> "fr"
            else -> "es"
        }
    }

    private fun anchorForLanguage(tag: String): Int = when (tag) {
        "en" -> R.id.langEng
        "pt" -> R.id.langPor
        "fr" -> R.id.langFra
        else -> R.id.langEsp
    }

    private fun languageTagFor(id: Int): String? = when (id) {
        R.id.langEng -> "en"
        R.id.langPor -> "pt"
        R.id.langFra -> "fr"
        R.id.langEsp -> "es"
        else -> null
    }

    private fun checkUpdate(auto: Boolean) {
        val status = binding.root.findViewById<TextView>(R.id.updateStatus) ?: return
        val content = binding.root.findViewById<LinearLayout>(R.id.updateContent) ?: return
        if (auto) {
            val prefs = requireContext().getSharedPreferences("update_check", Context.MODE_PRIVATE)
            if (System.currentTimeMillis() - prefs.getLong("auto_last", 0L) < 10 * 60 * 1000) return
            prefs.edit().putLong("auto_last", System.currentTimeMillis()).apply()
        }
        status.text = requireContext().getString(R.string.checking)
        content.visibility = View.GONE
        Thread {
            val update = try { UpdateChecker.latest() } catch (e: Exception) { null }
            requireActivity().runOnUiThread {
                if (_binding == null) return@runOnUiThread
                if (update == null) {
                    status.text = requireContext().getString(R.string.check_failed)
                    return@runOnUiThread
                }
                renderUpdate(update)
            }
        }.start()
    }

    private fun renderUpdate(update: UpdateInfo) {
        val status = binding.root.findViewById<TextView>(R.id.updateStatus) ?: return
        val content = binding.root.findViewById<LinearLayout>(R.id.updateContent) ?: return
        val appNew = UpdateChecker.isNew(update.appVersion, BuildConfig.VERSION_NAME)
        val modNew = UpdateChecker.isNew(update.moduleVersion, currentModuleVersion())

        if (!appNew && !modNew) {
            content.visibility = View.GONE
            val ctx = requireContext()
            status.text = ctx.getString(R.string.version_pair_fmt, BuildConfig.VERSION_NAME,
                currentModuleVersion()?.removePrefix("v") ?: "—")
            return
        }

        currentUpdate = update
        content.visibility = View.VISIBLE
        val ctx = requireContext()
        status.text = when {
            appNew && modNew -> ctx.getString(R.string.update_new_both)
            appNew -> ctx.getString(R.string.update_new_app)
            else -> ctx.getString(R.string.update_new_module)
        }

        binding.root.findViewById<TextView>(R.id.updateTarget)?.text =
            if (appNew && modNew) ctx.getString(R.string.update_target_both)
            else if (appNew) ctx.getString(R.string.update_target_app)
            else ctx.getString(R.string.update_target_module)

        binding.root.findViewById<TextView>(R.id.updateVersionsNew)?.text =
            ctx.getString(R.string.update_versions_fmt,
                update.appVersion ?: "—", update.moduleVersion ?: "—")

        binding.root.findViewById<TextView>(R.id.updateNotes)?.text =
            if (update.notes.isBlank()) ctx.getString(R.string.update_notes_empty) else update.notes

        val hasApk = appNew && update.apkUrl != null
        val hasZip = modNew && update.zipUrl != null
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateApk)?.visibility =
            if (hasApk) View.VISIBLE else View.GONE
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateZip)?.visibility =
            if (hasZip) View.VISIBLE else View.GONE
        binding.root.findViewById<MaterialButton>(R.id.btnUpdateBrowser)?.visibility =
            if (update.pageUrl.isNotBlank()) View.VISIBLE else View.GONE
    }

    private fun startDownload(url: String, fallback: String, apk: Boolean) {
        val name = UpdateChecker.filenameFromUrl(url, fallback)
        UpdateChecker.download(requireContext(), url, name)
        val ctx = requireContext()
        Toast.makeText(
            ctx,
            if (apk) ctx.getString(R.string.download_started_apk, name)
            else ctx.getString(R.string.download_started_zip, name),
            Toast.LENGTH_LONG
        ).show()
    }

    /** Versiones reales: la del modulo (daemon) y la de esta app. */
    private fun paintVersion() {
        val ctx = requireContext()
        var installed = ""
        val app = try {
            val info = ctx.packageManager.getPackageInfo(ctx.packageName, 0)
            installed = java.text.SimpleDateFormat("dd/MM/yyyy", java.util.Locale.getDefault())
                .format(java.util.Date(info.firstInstallTime))
            info.versionName ?: "?"
        } catch (e: Exception) {
            "?"
        }
        Thread {
            val mod = try {
                JSONObject(RustBridge.stateJson()).optString("version", "")
            } catch (e: Exception) {
                ""
            }
            val text = when {
                mod.isEmpty() -> if (installed.isEmpty()) "App v$app" else "App v$app · instalada el $installed"
                installed.isEmpty() -> ctx.getString(R.string.version_pair_fmt, app, mod)
                else -> ctx.getString(R.string.version_installed_fmt, app, mod, installed)
            }
            view?.post {
                if (_binding == null) return@post
                binding.root.findViewById<TextView>(R.id.aboutVersion)?.text = text
            }
        }.start()
    }

    private fun refreshRegistro() {
        thread {
            val agent = bridge.agentJson()
            activity?.runOnUiThread {
                if (_binding == null) return@runOnUiThread
                val ctx = requireContext()
                val box = binding.root.findViewById<LinearLayout>(R.id.registroBox) ?: return@runOnUiThread
                box.removeAllViews()
                try {
                    val o = JSONObject(agent)
                    header(box, ctx.getString(R.string.log_unresolved))
                    val ua = o.optJSONArray("unresolved_errors")
                    if (ua == null || ua.length() == 0) {
                        row(box, ctx.getString(R.string.log_status), ctx.getString(R.string.log_clean))
                    } else {
                        for (i in 0 until ua.length()) {
                            val u = ua.optJSONObject(i) ?: continue
                            row(box, u.optString("kind"), u.optString("path") + " · " + u.optString("reason"))
                        }
                    }
                    header(box, ctx.getString(R.string.log_engine))
                    row(box, ctx.getString(R.string.log_applied), o.optInt("applied_count", 0).toString())
                    row(box, ctx.getString(R.string.log_failed), o.optInt("failed_count", 0).toString())
                } catch (e: Exception) {
                    row(box, ctx.getString(R.string.log_register), ctx.getString(R.string.log_no_data))
                }
            }
        }
    }

    private fun header(parent: LinearLayout, text: String) {
        val tv = TextView(requireContext()).apply {
            this.text = text
            setTextColor(resources.getColor(R.color.primary, null))
            textSize = 12f
            letterSpacing = 0.08f
            setPadding(14, 16, 14, 6)
        }
        parent.addView(tv)
    }

    private fun row(parent: LinearLayout, title: String, value: String) {
        val v = layoutInflater.inflate(R.layout.item_row, parent, false)
        v.findViewById<TextView>(R.id.rowTitle).text = title
        v.findViewById<TextView>(R.id.rowValue).text = value
        parent.addView(v)
    }

    override fun onDestroyView() {
        super.onDestroyView()
        _binding = null
    }
}

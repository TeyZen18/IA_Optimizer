package io.teyzen.iaoptimizer.core
import io.teyzen.iaoptimizer.core.Str

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.teyzen.iaoptimizer.BuildConfig
import io.teyzen.iaoptimizer.R
import org.json.JSONObject

object UpdateFlow {

    private const val PREFS = "update_check"
    private const val KEY_LAST = "last_check_ms"
    private const val KEY_DISMISSED = "dismissed_key"
    private const val INTERVAL_MS = 6L * 3600 * 1000

    /** Chequeo silencioso al abrir la app; avisa solo si hay algo nuevo. */
    fun maybeShow(activity: Activity) {
        val app = activity.applicationContext
        val prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        if (now - prefs.getLong(KEY_LAST, 0L) < INTERVAL_MS) return

        Thread {
            val update = try {
                UpdateChecker.latest()
            } catch (e: Exception) {
                null
            }
            prefs.edit().putLong(KEY_LAST, now).apply()
            if (update == null) return@Thread

            val appNew = UpdateChecker.isNew(update.appVersion, BuildConfig.VERSION_NAME)
            val modNew = UpdateChecker.isNew(update.moduleVersion, currentModuleVersion())
            if (!appNew && !modNew) return@Thread

            val key = "${update.appVersion ?: ""}|${update.moduleVersion ?: ""}"
            if (prefs.getString(KEY_DISMISSED, null) == key) return@Thread

            activity.runOnUiThread { show(activity, update, appNew, modNew, key) }
        }.start()
    }

    fun show(activity: Activity, update: UpdateInfo, appNew: Boolean, modNew: Boolean, key: String) {
        val view = activity.layoutInflater.inflate(R.layout.dialog_update, null)
        val versions = view.findViewById<android.widget.TextView>(R.id.dlgVersions)
        val notes = view.findViewById<android.widget.TextView>(R.id.dlgNotes)
        val btnApk = view.findViewById<com.google.android.material.button.MaterialButton>(R.id.dlgApk)
        val btnZip = view.findViewById<com.google.android.material.button.MaterialButton>(R.id.dlgZip)
        val btnBrowser = view.findViewById<com.google.android.material.button.MaterialButton>(R.id.dlgBrowser)

        versions.text = "App ${update.appVersion ?: "—"}  ·  Módulo ${update.moduleVersion ?: "—"}"
        notes.text = if (update.notes.isBlank()) "Sin detalles en la release." else update.notes

        val hasApk = appNew && update.apkUrl != null
        val hasZip = modNew && update.zipUrl != null
        btnApk.visibility = if (hasApk) android.view.View.VISIBLE else android.view.View.GONE
        btnZip.visibility = if (hasZip) android.view.View.VISIBLE else android.view.View.GONE
        btnBrowser.visibility = if (update.pageUrl.isNotBlank()) android.view.View.VISIBLE else android.view.View.GONE

        fun download(url: String, fallback: String, success: String) {
            val name = UpdateChecker.filenameFromUrl(url, fallback)
            UpdateChecker.download(activity, url, name)
            Toast.makeText(activity, "Descarga iniciada: $name\n$success", Toast.LENGTH_LONG).show()
        }

        btnApk.setOnClickListener { download(update.apkUrl!!, "IAOptimizer.apk", "Se guardará en Downloads. Ábrela para instalar.") }
        btnZip.setOnClickListener { download(update.zipUrl!!, "IA_Optimizer.zip", "Se guardará en Downloads. Flashea el ZIP en Magisk/KernelSU.") }
        btnBrowser.setOnClickListener {
            try {
                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(update.pageUrl)))
            } catch (e: Exception) {
                Toast.makeText(activity, Str.get(R.string.ui024), Toast.LENGTH_SHORT).show()
            }
        }

        val prefs = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        MaterialAlertDialogBuilder(activity)
            .setView(view)
            .setNegativeButton("Ahora no") { _, _ ->
                prefs.edit().putString(KEY_DISMISSED, key).apply()
            }
            .show()
    }

    private fun currentModuleVersion(): String? =
        runCatching {
            JSONObject(RustBridge.stateJson()).optString("version").ifEmpty { null }
        }.getOrNull()
}
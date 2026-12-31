package io.teyzen.iaoptimizer.core
import io.teyzen.iaoptimizer.R
import io.teyzen.iaoptimizer.core.Str

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.Environment
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

data class SemVer(val major: Int, val minor: Int, val patch: Int) {
    operator fun compareTo(other: SemVer): Int {
        if (major != other.major) return major.compareTo(other.major)
        if (minor != other.minor) return minor.compareTo(other.minor)
        return patch.compareTo(other.patch)
    }
}

data class UpdateInfo(
    val appVersion: String?,
    val moduleVersion: String?,
    val notes: String,
    val apkUrl: String?,
    val zipUrl: String?,
    val pageUrl: String
)

object UpdateChecker {

    private const val API = "https://api.github.com/repos/TeyZen18/IA_Optimizer/releases/latest"

    @Throws(IOException::class)
    fun latest(): UpdateInfo {
        val conn = URL(API).openConnection() as HttpURLConnection
        try {
            conn.requestMethod = "GET"
            conn.setRequestProperty("Accept", "application/vnd.github+json")
            conn.setRequestProperty("User-Agent", "IA-Optimizer-App")
            conn.connectTimeout = 8000
            conn.readTimeout = 8000

            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val body = stream?.bufferedReader()?.use { it.readText() } ?: ""
            if (code !in 200..299) throw IOException("GitHub HTTP $code")

            val o = JSONObject(body)
            val assets = o.optJSONArray("assets") ?: JSONArray()
            var apkName: String? = null
            var apkUrl: String? = null
            var zipName: String? = null
            var zipUrl: String? = null

            for (i in 0 until assets.length()) {
                val a = assets.optJSONObject(i) ?: continue
                val name = a.optString("name")
                val url = a.optString("browser_download_url")
                when {
                    name.endsWith(".apk", true) && apkUrl == null -> {
                        apkName = name
                        apkUrl = url
                    }
                    name.endsWith(".zip", true) && zipUrl == null -> {
                        zipName = name
                        zipUrl = url
                    }
                }
            }

            return UpdateInfo(
                appVersion = apkName?.let { versionFromAsset(it, "IAOptimizer-v") },
                moduleVersion = zipName?.let { versionFromAsset(it, "IA_Optimizer-v") },
                notes = cleanNotes(o.optString("body")),
                apkUrl = apkUrl,
                zipUrl = zipUrl,
                pageUrl = o.optString("html_url")
            )
        } finally {
            conn.disconnect()
        }
    }

    fun versionFromAsset(name: String, prefix: String): String? {
        val i = name.indexOf(prefix)
        if (i < 0) return null
        val rest = name.substring(i + prefix.length)
        return Regex("^(\\d+\\.\\d+\\.\\d+)").find(rest)?.groupValues?.get(1)
    }

    fun parseSemver(value: String?): SemVer? {
        if (value == null) return null
        val m = Regex("(\\d+)\\.(\\d+)\\.(\\d+)").find(value.removePrefix("v").trim())
            ?: return null
        val g = m.groupValues
        return SemVer(g[1].toInt(), g[2].toInt(), g[3].toInt())
    }

    fun isNew(candidate: String?, current: String?): Boolean {
        val c = parseSemver(candidate) ?: return false
        val cur = parseSemver(current) ?: return false
        return c > cur
    }

    private fun cleanNotes(raw: String): String =
        raw.replace(Regex("<br\\s*/?>", RegexOption.IGNORE_CASE), "\n")
            .replace(Regex("</?[a-zA-Z][^>]*>"), "")
            .trim()

    fun download(context: Context, url: String, filename: String) {
        val dm = context.getSystemService(DownloadManager::class.java) ?: return
        val req = DownloadManager.Request(Uri.parse(url)).apply {
            setTitle(filename)
            setDescription(Str.get(R.string.ui126))
            setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, filename)
        }
        dm.enqueue(req)
    }

    fun filenameFromUrl(url: String, fallback: String): String =
        Uri.parse(url).lastPathSegment?.takeIf { it.isNotEmpty() && it.contains('.') } ?: fallback
}
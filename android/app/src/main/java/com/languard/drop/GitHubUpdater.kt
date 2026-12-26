package com.languard.drop

import android.content.Context
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL

object GitHubUpdater {
    private const val RELEASES_API = "https://api.github.com/repos/tammam2/LanGuard/releases?per_page=15"

    private val _state = MutableStateFlow(AndroidUpdateState())
    val state: StateFlow<AndroidUpdateState> = _state.asStateFlow()

    private fun parseSemver(v: String): Triple<Long, Long, Long> {
        val clean = v.trim().removePrefix("v").removePrefix("V").substringBefore("-")
        val parts = clean.split(".").map { it.toLongOrNull() ?: 0L }
        return Triple(
            parts.getOrElse(0) { 0L },
            parts.getOrElse(1) { 0L },
            parts.getOrElse(2) { 0L }
        )
    }

    /**
     * Extracts version X.Y.Z directly from an APK asset filename such as
     * `LanGuard-Android-v2.0.1.apk`.
     */
    private fun extractVersionFromApkName(name: String): String? {
        val lower = name.lowercase()
        if (!lower.endsWith(".apk")) return null
        val idx = lower.indexOf("-v")
        if (idx < 0) return null
        val after = name.substring(idx + 2)
        val ver = after.takeWhile { it.isDigit() || it == '.' }.trimEnd('.')
        return if (ver.contains('.') && ver.firstOrNull()?.isDigit() == true) ver else null
    }

    private fun isNewer(remote: String, local: String): Boolean {
        val r = parseSemver(remote)
        val l = parseSemver(local)
        if (r.first != l.first) return r.first > l.first
        if (r.second != l.second) return r.second > l.second
        return r.third > l.third
    }

    suspend fun checkForUpdates(silent: Boolean = true) = withContext(Dispatchers.IO) {
        _state.value = _state.value.copy(
            checking = true,
            error = null,
            statusMessage = if (!silent) "Checking GitHub releases..." else _state.value.statusMessage
        )
        try {
            val conn = (URL(RELEASES_API).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 10_000
                readTimeout = 10_000
                setRequestProperty("User-Agent", "LanGuard-Android/$APP_VERSION")
                setRequestProperty("Accept", "application/vnd.github+json")
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                _state.value = _state.value.copy(
                    checking = false,
                    error = if (!silent) (if (code == 404) "HTTP 404: Repo is private or no release published yet." else "GitHub returned HTTP $code") else null
                )
                return@withContext
            }
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val releases = JSONArray(body)

            var bestInfo: AndroidUpdateInfo? = null
            var bestVer = APP_VERSION

            for (i in 0 until releases.length()) {
                val rel = releases.getJSONObject(i)
                if (rel.optBoolean("draft", false) || rel.optBoolean("prerelease", false)) continue
                val htmlUrl = rel.optString("html_url", "")
                val assets = rel.optJSONArray("assets") ?: continue
                for (j in 0 until assets.length()) {
                    val a = assets.getJSONObject(j)
                    val name = a.optString("name", "")
                    val apkUrl = a.optString("browser_download_url", "")
                    if (apkUrl.isEmpty()) continue
                    val apkVer = extractVersionFromApkName(name) ?: continue
                    if (isNewer(apkVer, bestVer)) {
                        bestVer = apkVer
                        bestInfo = AndroidUpdateInfo(apkVer, apkUrl, name, htmlUrl)
                    }
                }
            }

            if (bestInfo == null) {
                _state.value = _state.value.copy(
                    checking = false,
                    available = null,
                    statusMessage = if (!silent) "Up to date (v$APP_VERSION)." else null
                )
                return@withContext
            }

            _state.value = _state.value.copy(
                checking = false,
                available = bestInfo,
                statusMessage = "Update v${bestInfo.version} available!"
            )
        } catch (e: Exception) {
            _state.value = _state.value.copy(
                checking = false,
                error = if (!silent) "Update check failed: ${e.message}" else null
            )
        }
    }

    suspend fun downloadAndInstall(context: Context) = withContext(Dispatchers.IO) {
        val info = _state.value.available ?: return@withContext
        if (_state.value.downloading) return@withContext
        _state.value = _state.value.copy(
            downloading = true,
            progressPct = 0,
            error = null,
            statusMessage = "Downloading ${info.assetName}..."
        )
        try {
            val conn = (URL(info.downloadUrl).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                instanceFollowRedirects = true
                connectTimeout = 15_000
                readTimeout = 30_000
                setRequestProperty("User-Agent", "LanGuard-Android/$APP_VERSION")
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                _state.value = _state.value.copy(
                    downloading = false,
                    error = "Download failed (HTTP $code)"
                )
                return@withContext
            }
            val total = conn.contentLengthLong.coerceAtLeast(0L)
            val outDir = File(context.cacheDir, "updates").apply { mkdirs() }
            val outFile = File(outDir, info.assetName)
            var downloaded = 0L
            var lastPct = 0

            conn.inputStream.use { input ->
                FileOutputStream(outFile).use { output ->
                    val buf = ByteArray(32 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        output.write(buf, 0, n)
                        downloaded += n
                        if (total > 0) {
                            val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
                            if (pct != lastPct) {
                                lastPct = pct
                                _state.value = _state.value.copy(
                                    progressPct = pct,
                                    statusMessage = "Downloading ${info.assetName} ($pct%)..."
                                )
                            }
                        }
                    }
                    output.flush()
                }
            }

            _state.value = _state.value.copy(
                downloading = false,
                progressPct = 100,
                statusMessage = "Opening Android installer..."
            )

            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                outFile
            )
            val intent = android.content.Intent(android.content.Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
                addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(intent)
        } catch (e: Exception) {
            _state.value = _state.value.copy(
                downloading = false,
                error = "Install failed: ${e.message}"
            )
        }
    }
}

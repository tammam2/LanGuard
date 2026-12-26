package com.languard.drop

import android.content.Context
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL

object GitHubUpdater {
    private const val LATEST_API = "https://api.github.com/repos/tammam2/LanGuard/releases/latest"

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
            val conn = (URL(LATEST_API).openConnection() as HttpURLConnection).apply {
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
            val json = JSONObject(body)
            val remoteVer = json.optString("tag_name", "").removePrefix("v").removePrefix("V")
            val htmlUrl = json.optString("html_url", "")
            if (remoteVer.isEmpty() || !isNewer(remoteVer, APP_VERSION)) {
                _state.value = _state.value.copy(
                    checking = false,
                    available = null,
                    statusMessage = if (!silent) "Up to date (v$APP_VERSION)." else null
                )
                return@withContext
            }

            val assets = json.optJSONArray("assets")
            var apkName: String? = null
            var apkUrl: String? = null
            if (assets != null) {
                for (i in 0 until assets.length()) {
                    val a = assets.getJSONObject(i)
                    val name = a.optString("name", "")
                    if (name.endsWith(".apk", ignoreCase = true)) {
                        apkName = name
                        apkUrl = a.optString("browser_download_url", "")
                        break
                    }
                }
            }

            if (apkName == null || apkUrl.isNullOrEmpty()) {
                _state.value = _state.value.copy(
                    checking = false,
                    statusMessage = if (!silent) "v$remoteVer found, waiting for APK asset." else null
                )
                return@withContext
            }

            _state.value = _state.value.copy(
                checking = false,
                available = AndroidUpdateInfo(remoteVer, apkUrl, apkName, htmlUrl),
                statusMessage = "Update v$remoteVer available!"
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
                instanceFollowRedirects = true
                connectTimeout = 15_000
                readTimeout = 30_000
                setRequestProperty("User-Agent", "LanGuard-Android/$APP_VERSION")
            }
            val total = conn.contentLengthLong
            val outDir = File(context.cacheDir, "updates").apply { mkdirs() }
            val outFile = File(outDir, info.assetName)
            conn.inputStream.use { input ->
                FileOutputStream(outFile).use { output ->
                    val buf = ByteArray(64 * 1024)
                    var downloaded = 0L
                    var lastPct = 0
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        output.write(buf, 0, n)
                        downloaded += n
                        if (total > 0L) {
                            val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
                            if (pct != lastPct) {
                                lastPct = pct
                                _state.value = _state.value.copy(progressPct = pct)
                            }
                        }
                    }
                    output.flush()
                }
            }
            _state.value = _state.value.copy(
                downloading = false,
                progressPct = 100,
                statusMessage = "Launching installer..."
            )
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                outFile
            )
            ApkInstaller.installApkOrBundle(context, uri, info.assetName)
        } catch (e: Exception) {
            _state.value = _state.value.copy(
                downloading = false,
                error = "Download failed: ${e.message}"
            )
        }
    }
}

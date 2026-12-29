package com.languard.drop

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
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

    private class HttpStatusException(val code: Int) : RuntimeException("GitHub returned HTTP $code")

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
     * `LanGuard-Android-v2.0.2.apk` or `LanGuard-TV-v2.0.2.apk`.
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

    private fun userAgent(): String =
        if (BuildConfig.IS_TV) "LanGuard-TV/$APP_VERSION" else "LanGuard-Android/$APP_VERSION"

    internal suspend fun fetchLatestAsset(prefix: String): AndroidUpdateInfo? = withContext(Dispatchers.IO) {
        val conn = (URL(RELEASES_API).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 10_000
            readTimeout = 10_000
            setRequestProperty("User-Agent", userAgent())
            setRequestProperty("Accept", "application/vnd.github+json")
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) {
                throw HttpStatusException(code)
            }
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val releases = JSONArray(body)
            val prefixLower = prefix.lowercase()
            var bestInfo: AndroidUpdateInfo? = null

            for (i in 0 until releases.length()) {
                val rel = releases.getJSONObject(i)
                if (rel.optBoolean("draft", false) || rel.optBoolean("prerelease", false)) continue
                val htmlUrl = rel.optString("html_url", "")
                val assets = rel.optJSONArray("assets") ?: continue
                for (j in 0 until assets.length()) {
                    val a = assets.getJSONObject(j)
                    val name = a.optString("name", "")
                    val lower = name.lowercase()
                    if (!lower.startsWith(prefixLower) || !lower.endsWith(".apk")) continue
                    val apkUrl = a.optString("browser_download_url", "")
                    if (apkUrl.isEmpty()) continue
                    val apkVer = extractVersionFromApkName(name) ?: continue
                    if (bestInfo == null || isNewer(apkVer, bestInfo.version)) {
                        bestInfo = AndroidUpdateInfo(apkVer, apkUrl, name, htmlUrl)
                    }
                }
            }
            bestInfo
        } finally {
            conn.disconnect()
        }
    }

    internal suspend fun downloadAssetToCache(
        context: Context,
        info: AndroidUpdateInfo,
        subDir: String,
        onProgress: ((Int, String) -> Unit)? = null
    ): File = withContext(Dispatchers.IO) {
        val conn = (URL(info.downloadUrl).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            instanceFollowRedirects = true
            connectTimeout = 15_000
            readTimeout = 30_000
            setRequestProperty("User-Agent", userAgent())
        }
        val outDir = File(context.cacheDir, subDir).apply { mkdirs() }
        val outFile = File(outDir, info.assetName)
        val partFile = File(outDir, "${info.assetName}.part")
        try {
            val code = conn.responseCode
            if (code !in 200..299) {
                throw IllegalStateException("Download failed (HTTP $code)")
            }
            val total = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                conn.contentLengthLong.coerceAtLeast(0L)
            } else {
                conn.getHeaderField("Content-Length")?.toLongOrNull()?.coerceAtLeast(0L)
                    ?: conn.contentLength.toLong().coerceAtLeast(0L)
            }
            var downloaded = 0L
            var lastPct = 0

            conn.inputStream.use { input ->
                FileOutputStream(partFile).use { output ->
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
                                onProgress?.invoke(pct, "Downloading ${info.assetName} ($pct%)...")
                            }
                        }
                    }
                    output.flush()
                }
            }
            if (outFile.exists()) outFile.delete()
            if (!partFile.renameTo(outFile)) {
                partFile.copyTo(outFile, overwrite = true)
                partFile.delete()
            }
            outFile
        } catch (e: Exception) {
            partFile.delete()
            throw e
        } finally {
            conn.disconnect()
        }
    }

    suspend fun checkForUpdates(silent: Boolean = true) = withContext(Dispatchers.IO) {
        _state.value = _state.value.copy(
            checking = true,
            error = null,
            statusMessage = if (!silent) "Checking GitHub releases..." else _state.value.statusMessage
        )
        try {
            val candidate = fetchLatestAsset(BuildConfig.APK_ASSET_PREFIX)
            val bestInfo = candidate?.takeIf { isNewer(it.version, APP_VERSION) }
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
        } catch (e: HttpStatusException) {
            _state.value = _state.value.copy(
                checking = false,
                error = if (!silent) {
                    if (e.code == 404) "HTTP 404: Repo is private or no release published yet." else "GitHub returned HTTP ${e.code}"
                } else null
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
            val outFile = downloadAssetToCache(context, info, "updates") { pct, msg ->
                _state.value = _state.value.copy(progressPct = pct, statusMessage = msg)
            }

            _state.value = _state.value.copy(
                downloading = false,
                progressPct = 100,
                statusMessage = "Opening Android installer..."
            )

            val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                FileProvider.getUriForFile(
                    context,
                    "${context.packageName}.fileprovider",
                    outFile
                )
            } else {
                val extCache = context.externalCacheDir
                val readableFile = if (extCache != null) {
                    File(extCache, outFile.name).also { outFile.copyTo(it, overwrite = true) }
                } else {
                    outFile
                }
                readableFile.setReadable(true, false)
                Uri.fromFile(readableFile)
            }
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            }
            context.startActivity(intent)
        } catch (e: Exception) {
            _state.value = _state.value.copy(
                downloading = false,
                error = if (e is IllegalStateException) e.message else "Install failed: ${e.message}"
            )
        }
    }
}

package com.languard.drop

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.widget.Toast
import androidx.core.content.FileProvider
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.MultiFormatWriter
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.BufferedReader
import java.io.File
import java.io.FileInputStream
import java.io.InputStreamReader
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket

data class SelfShareState(
    val running: Boolean = false,
    val url: String? = null,
    val filename: String = SelfShareServer.APK_DOWNLOAD_NAME,
    val sizeBytes: Long = 0L
)

class SelfShareServer(
    private val context: Context,
    private val scope: CoroutineScope
) {
    companion object {
        const val SELF_SHARE_PORT = 45458
        val APK_DOWNLOAD_NAME: String
            get() = "${BuildConfig.APK_DOWNLOAD_PREFIX}$APP_VERSION.apk"

        private val TV_UA_KEYWORDS = listOf(
            "smart-tv", "smarttv", "googletv", "android tv", "aft",
            "mxq", "amlogic", "rockchip", "leanback", "kodi", "tizen", "webos", "tv"
        )

        private fun isTvUserAgent(userAgent: String): Boolean {
            if (userAgent.isBlank()) return false
            val lower = userAgent.lowercase()
            return TV_UA_KEYWORDS.any { lower.contains(it) }
        }

        fun generateQrBitmap(content: String, sizePx: Int = 512): Bitmap? {
            return try {
                val hints = mapOf(
                    EncodeHintType.MARGIN to 1,
                    EncodeHintType.CHARACTER_SET to "UTF-8"
                )
                val matrix = MultiFormatWriter().encode(
                    content,
                    BarcodeFormat.QR_CODE,
                    sizePx,
                    sizePx,
                    hints
                )
                val width = matrix.width
                val height = matrix.height
                val pixels = IntArray(width * height)
                for (y in 0 until height) {
                    val offset = y * width
                    for (x in 0 until width) {
                        pixels[offset + x] = if (matrix.get(x, y)) Color.BLACK else Color.WHITE
                    }
                }
                Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).apply {
                    setPixels(pixels, 0, width, 0, 0, width, height)
                }
            } catch (_: Exception) {
                null
            }
        }

        fun shareApkViaSystemSheet(context: Context) {
            try {
                val srcPath = context.applicationInfo.publicSourceDir
                    ?: context.applicationInfo.sourceDir
                    ?: throw IllegalStateException("APK source path unavailable")
                val srcFile = File(srcPath)
                val destFile = File(context.cacheDir, APK_DOWNLOAD_NAME)
                srcFile.copyTo(destFile, overwrite = true)

                val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    FileProvider.getUriForFile(
                        context,
                        "${context.packageName}.fileprovider",
                        destFile
                    )
                } else {
                    val extCache = context.externalCacheDir
                    val readableFile = if (extCache != null) {
                        File(extCache, APK_DOWNLOAD_NAME).also { srcFile.copyTo(it, overwrite = true) }
                    } else {
                        destFile
                    }
                    readableFile.setReadable(true, false)
                    Uri.fromFile(readableFile)
                }
                val appTitle = if (BuildConfig.IS_TV) "LanGuard TV" else "LanGuard Drop"
                val shareIntent = Intent(Intent.ACTION_SEND).apply {
                    type = "application/vnd.android.package-archive"
                    putExtra(Intent.EXTRA_STREAM, uri)
                    putExtra(Intent.EXTRA_SUBJECT, "$appTitle v$APP_VERSION")
                    putExtra(Intent.EXTRA_TEXT, "Install $appTitle for offline LAN file sharing.")
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                val chooser = Intent.createChooser(shareIntent, "Share $appTitle APK")
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                context.startActivity(chooser)
            } catch (e: Exception) {
                Toast.makeText(
                    context,
                    "Could not share APK: ${e.message ?: "Unknown error"}",
                    Toast.LENGTH_SHORT
                ).show()
            }
        }
    }

    private val _state = MutableStateFlow(SelfShareState())
    val state: StateFlow<SelfShareState> = _state.asStateFlow()

    private var serverSocket: ServerSocket? = null
    private var serverJob: Job? = null

    fun start(localIp: String) {
        stop()
        val apkPath = context.applicationInfo.publicSourceDir ?: context.applicationInfo.sourceDir
        val apkFile = if (apkPath != null) File(apkPath) else null
        val sizeBytes = apkFile?.takeIf { it.exists() }?.length() ?: 0L
        val cleanIp = if (localIp.isBlank() || localIp.contains("No Wi-Fi", ignoreCase = true) || localIp.contains("Detecting", ignoreCase = true)) {
            "127.0.0.1"
        } else {
            localIp.trim()
        }
        val url = "http://$cleanIp:$SELF_SHARE_PORT"

        serverJob = scope.launch(Dispatchers.IO) {
            try {
                val srv = ServerSocket().apply {
                    reuseAddress = true
                    bind(InetSocketAddress(SELF_SHARE_PORT))
                }
                serverSocket = srv
                _state.value = SelfShareState(
                    running = true,
                    url = url,
                    filename = APK_DOWNLOAD_NAME,
                    sizeBytes = sizeBytes
                )
                while (isActive && !srv.isClosed) {
                    val client = srv.accept()
                    scope.launch(Dispatchers.IO) {
                        handleHttpClient(client, apkFile)
                    }
                }
            } catch (_: Exception) {
                _state.value = SelfShareState(running = false)
            }
        }
    }

    fun stop() {
        serverJob?.cancel()
        serverJob = null
        try { serverSocket?.close() } catch (_: Exception) {}
        serverSocket = null
        _state.value = SelfShareState(running = false)
    }

    private fun handleHttpClient(socket: Socket, apkFile: File?) {
        try {
            socket.soTimeout = 15_000
            val reader = BufferedReader(InputStreamReader(socket.getInputStream(), Charsets.UTF_8))
            val requestLine = reader.readLine() ?: return
            val rawPath = requestLine.split(" ").getOrNull(1) ?: "/"
            val path = rawPath.substringBefore('?')

            var userAgent = ""
            while (true) {
                val line = reader.readLine() ?: break
                if (line.isEmpty()) break
                if (line.startsWith("user-agent:", ignoreCase = true)) {
                    userAgent = line.substringAfter(':').trim()
                }
            }

            val out = BufferedOutputStream(socket.getOutputStream(), 128 * 1024)
            val ownApk = apkFile?.takeIf { it.exists() }
            val tvApk = if (BuildConfig.IS_TV) ownApk else TvApkCache.cachedTvApk(context)
            val phoneApk = if (!BuildConfig.IS_TV) ownApk else null

            when {
                path == "/tv" || path == "/tv/" -> {
                    writeHtmlResponse(out, "200 OK", buildTvLandingHtml(tvApk))
                }
                path == "/download/phone" || path.startsWith("/download/phone/") -> {
                    if (phoneApk != null) {
                        streamFileResponse(out, phoneApk, APK_DOWNLOAD_NAME)
                    } else {
                        writeMessagePage(out, "404 Not Found", "Mobile APK Unavailable", "Open LanGuard on an Android phone to download the Mobile APK.")
                    }
                }
                path == "/download/tv" || path.startsWith("/download/tv/") -> {
                    if (tvApk != null) {
                        val dlName = if (BuildConfig.IS_TV) APK_DOWNLOAD_NAME else tvApk.name
                        streamFileResponse(out, tvApk, dlName)
                    } else {
                        writeMessagePage(out, "404 Not Found", "TV APK Not Cached Yet", "Tap \"Download TV APK\" on your phone in LanGuard Settings, then refresh this page.")
                    }
                }
                path.startsWith("/download") -> {
                    if (ownApk != null) {
                        streamFileResponse(out, ownApk, APK_DOWNLOAD_NAME)
                    } else {
                        writeMessagePage(out, "404 Not Found", "APK Unavailable", "Could not locate the installed APK on this device.")
                    }
                }
                else -> {
                    val html = buildLandingHtml(phoneApk, tvApk, isTvUserAgent(userAgent))
                    writeHtmlResponse(out, "200 OK", html)
                }
            }
        } catch (_: Exception) {
        } finally {
            try { socket.close() } catch (_: Exception) {}
        }
    }

    private fun streamFileResponse(out: BufferedOutputStream, file: File, downloadName: String) {
        val safeName = downloadName.replace("\"", "")
        val headers = buildString {
            append("HTTP/1.1 200 OK\r\n")
            append("Content-Type: application/vnd.android.package-archive\r\n")
            append("Content-Disposition: attachment; filename=\"$safeName\"\r\n")
            append("Content-Length: ${file.length()}\r\n")
            append("Connection: close\r\n\r\n")
        }
        out.write(headers.toByteArray(Charsets.UTF_8))
        val buf = ByteArray(128 * 1024)
        BufferedInputStream(FileInputStream(file), 128 * 1024).use { fis ->
            while (true) {
                val n = fis.read(buf)
                if (n <= 0) break
                out.write(buf, 0, n)
            }
        }
        out.flush()
    }

    private fun writeHtmlResponse(out: BufferedOutputStream, status: String, html: String) {
        val bytes = html.toByteArray(Charsets.UTF_8)
        val headers = buildString {
            append("HTTP/1.1 $status\r\n")
            append("Content-Type: text/html; charset=utf-8\r\n")
            append("Content-Length: ${bytes.size}\r\n")
            append("Connection: close\r\n\r\n")
        }
        out.write(headers.toByteArray(Charsets.UTF_8))
        out.write(bytes)
        out.flush()
    }

    private fun writeMessagePage(out: BufferedOutputStream, status: String, title: String, message: String) {
        val html = """
            <!DOCTYPE html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" />
            <title>$title</title><style>body{margin:0;font-family:sans-serif;background:#090d16;color:#f8fafc;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:20px;box-sizing:border-box}.card{max-width:420px;width:100%;background:#111827;border:1px solid #1f2937;border-radius:18px;padding:24px;text-align:center}p{color:#94a3b8;font-size:14px;line-height:1.5}a{display:inline-block;margin-top:12px;color:#34d399;text-decoration:none;font-weight:700}</style></head>
            <body><div class="card"><h2>$title</h2><p>$message</p><a href="/">Back to downloads</a></div></body></html>
        """.trimIndent()
        writeHtmlResponse(out, status, html)
    }

    private fun buildTvLandingHtml(tvApk: File?): String {
        val actionBlock = if (tvApk != null) {
            val name = if (BuildConfig.IS_TV) APK_DOWNLOAD_NAME else tvApk.name
            """<a class="btn" href="/download/tv">Download LanGuard TV APK (${formatBytes(tvApk.length())})</a><div class="meta">$name</div>"""
        } else {
            """<div class="note">TV APK is not cached yet. Tap "Download TV APK" in Settings → TV Box App on your phone, then refresh this page.</div>"""
        }
        return wrapCardHtml(
            title = "LanGuard TV — Box Download",
            body = """
                <div class="badge tv-badge">Android TV / MXQ 4K • Android 5.0+</div>
                <h1>LanGuard TV</h1>
                <p>Download the remote-friendly TV Box app directly over your local Wi-Fi network.</p>
                $actionBlock
                <a class="btn btn-sec" href="/">All Downloads</a>
                <div class="credit">by Tammam Jahjah</div>
            """.trimIndent()
        )
    }

    private fun wrapCardHtml(title: String, body: String): String = """
        <!DOCTYPE html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>$title</title>
        <style>
        body{margin:0;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#090d16;color:#f8fafc;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:20px;box-sizing:border-box}
        .card{max-width:430px;width:100%;background:#111827;border:1px solid #1f2937;border-radius:20px;padding:28px 24px;text-align:center;box-shadow:0 20px 50px rgba(0,0,0,.45)}
        .badge{display:inline-block;background:rgba(16,185,129,.16);color:#34d399;border:1px solid rgba(16,185,129,.4);border-radius:999px;font-size:12px;font-weight:700;padding:4px 12px;margin:0 4px 14px}
        .tv-badge{background:rgba(245,158,11,.16);color:#fbbf24;border-color:rgba(245,158,11,.45)}
        h1{margin:0 0 8px;font-size:24px}p{margin:0 0 20px;color:#94a3b8;font-size:14px;line-height:1.5}
        .btn{display:block;background:#10b981;color:#090d16;text-decoration:none;font-weight:800;font-size:16px;padding:14px 18px;border-radius:14px;margin-top:12px}
        .btn-sec{background:#161f31;color:#e2e8f0;border:1px solid #334155}
        .meta{margin-top:6px;font-family:monospace;font-size:12px;color:#64748b}
        .note{margin-top:12px;padding:10px 12px;border-radius:12px;background:#0f172a;border:1px dashed #334155;color:#94a3b8;font-size:12px;line-height:1.4}
        .credit{margin-top:22px;font-size:11px;color:rgba(148,163,184,.45)}
        </style></head><body><div class="card">$body</div></body></html>
    """.trimIndent()

    private fun buildLandingHtml(phoneApk: File?, tvApk: File?, isTvClient: Boolean): String {
        val phoneBlock = if (phoneApk != null) {
            val cls = if (isTvClient) "btn btn-sec" else "btn"
            """<a class="$cls" href="/download/phone">Mobile APK (${formatBytes(phoneApk.length())})</a><div class="meta">$APK_DOWNLOAD_NAME</div>"""
        } else {
            """<div class="note">Mobile APK not hosted on TV — open LanGuard on an Android phone.</div>"""
        }
        val tvBlock = if (tvApk != null) {
            val cls = if (isTvClient || BuildConfig.IS_TV) "btn" else "btn btn-sec"
            val name = if (BuildConfig.IS_TV) APK_DOWNLOAD_NAME else tvApk.name
            """<a class="$cls" href="/download/tv">TV Box APK (${formatBytes(tvApk.length())})</a><div class="meta">$name</div>"""
        } else {
            """<div class="note">TV Box APK not cached yet — tap "Download TV APK" in Settings → TV Box App on your phone.</div>"""
        }
        val tvBadge = if (isTvClient) """<div class="badge tv-badge">TV Browser Detected</div>""" else ""
        val firstBlock = if (isTvClient) "$tvBlock$phoneBlock" else "$phoneBlock$tvBlock"
        val title = if (BuildConfig.IS_TV) "LanGuard TV" else "LanGuard Drop"
        return wrapCardHtml(
            title = "$title v$APP_VERSION — Direct LAN Download",
            body = """
                <div class="badge">0 B Internet • Local Wi-Fi Transfer</div>$tvBadge
                <h1>$title v$APP_VERSION</h1>
                <p>Download LanGuard directly over your local Wi-Fi network.</p>
                $firstBlock
                <div class="credit">by Tammam Jahjah</div>
            """.trimIndent()
        )
    }
}

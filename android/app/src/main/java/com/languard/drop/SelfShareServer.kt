package com.languard.drop

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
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
    val filename: String = "LanGuard-Drop-v$APP_VERSION.apk",
    val sizeBytes: Long = 0L
)

class SelfShareServer(
    private val context: Context,
    private val scope: CoroutineScope
) {
    companion object {
        const val SELF_SHARE_PORT = 45458
        const val APK_DOWNLOAD_NAME = "LanGuard-Drop-v$APP_VERSION.apk"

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

                val uri = FileProvider.getUriForFile(
                    context,
                    "${context.packageName}.fileprovider",
                    destFile
                )
                val shareIntent = Intent(Intent.ACTION_SEND).apply {
                    type = "application/vnd.android.package-archive"
                    putExtra(Intent.EXTRA_STREAM, uri)
                    putExtra(Intent.EXTRA_SUBJECT, "LanGuard Drop v$APP_VERSION")
                    putExtra(Intent.EXTRA_TEXT, "Install LanGuard Drop for offline LAN file sharing.")
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                val chooser = Intent.createChooser(shareIntent, "Share LanGuard Drop APK")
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
            val parts = requestLine.split(" ")
            val path = parts.getOrNull(1) ?: "/"

            // Drain request headers
            while (true) {
                val line = reader.readLine() ?: break
                if (line.isEmpty()) break
            }

            val out = BufferedOutputStream(socket.getOutputStream(), 128 * 1024)
            if (path.startsWith("/download") && apkFile != null && apkFile.exists()) {
                val len = apkFile.length()
                val headers = buildString {
                    append("HTTP/1.1 200 OK\r\n")
                    append("Content-Type: application/vnd.android.package-archive\r\n")
                    append("Content-Disposition: attachment; filename=\"$APK_DOWNLOAD_NAME\"\r\n")
                    append("Content-Length: $len\r\n")
                    append("Connection: close\r\n\r\n")
                }
                out.write(headers.toByteArray(Charsets.UTF_8))
                val buf = ByteArray(128 * 1024)
                BufferedInputStream(FileInputStream(apkFile), 128 * 1024).use { fis ->
                    while (true) {
                        val n = fis.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
            } else {
                val sizeLabel = if (apkFile != null && apkFile.exists()) formatBytes(apkFile.length()) else "APK"
                val html = """
                    <!DOCTYPE html>
                    <html lang="en">
                    <head>
                      <meta charset="utf-8" />
                      <meta name="viewport" content="width=device-width, initial-scale=1" />
                      <title>LanGuard Drop v$APP_VERSION — Direct LAN Download</title>
                      <style>
                        body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: #090d16; color: #f8fafc; min-height: 100vh; display: flex; align-items: center; justify-content: center; padding: 20px; box-sizing: border-box; }
                        .card { max-width: 420px; width: 100%; background: #111827; border: 1px solid #1f2937; border-radius: 20px; padding: 28px 24px; text-align: center; box-shadow: 0 20px 50px rgba(0,0,0,0.45); }
                        .badge { display: inline-block; background: rgba(16,185,129,0.16); color: #34d399; border: 1px solid rgba(16,185,129,0.4); border-radius: 999px; font-size: 12px; font-weight: 700; padding: 4px 12px; margin-bottom: 14px; }
                        h1 { margin: 0 0 8px; font-size: 24px; }
                        p { margin: 0 0 22px; color: #94a3b8; font-size: 14px; line-height: 1.5; }
                        .btn { display: block; background: #10b981; color: #090d16; text-decoration: none; font-weight: 800; font-size: 16px; padding: 14px 18px; border-radius: 14px; }
                        .meta { margin-top: 14px; font-family: monospace; font-size: 12px; color: #64748b; }
                        .credit { margin-top: 22px; font-size: 11px; color: rgba(148,163,184,0.45); }
                      </style>
                    </head>
                    <body>
                      <div class="card">
                        <div class="badge">0 B Internet • Local Wi-Fi Transfer</div>
                        <h1>LanGuard Drop v$APP_VERSION</h1>
                        <p>Download the Android app directly from this device over your local Wi-Fi network.</p>
                        <a class="btn" href="/download/LanGuard-Drop.apk">Download APK ($sizeLabel)</a>
                        <div class="meta">$APK_DOWNLOAD_NAME</div>
                        <div class="credit">by Tammam Jahjah</div>
                      </div>
                    </body>
                    </html>
                """.trimIndent().toByteArray(Charsets.UTF_8)

                val headers = buildString {
                    append("HTTP/1.1 200 OK\r\n")
                    append("Content-Type: text/html; charset=utf-8\r\n")
                    append("Content-Length: ${html.size}\r\n")
                    append("Connection: close\r\n\r\n")
                }
                out.write(headers.toByteArray(Charsets.UTF_8))
                out.write(html)
                out.flush()
            }
        } catch (_: Exception) {
        } finally {
            try { socket.close() } catch (_: Exception) {}
        }
    }
}

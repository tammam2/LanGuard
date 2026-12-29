package com.languard.drop

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.BufferedInputStream
import java.util.zip.ZipInputStream

object ApkInstaller {
    private const val BUF_SIZE = 256 * 1024

    /**
     * Installs either a standard .apk or a split-APK .apks bundle using Android's PackageInstaller.
     */
    suspend fun installApkOrBundle(context: Context, uri: Uri, filename: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            withContext(Dispatchers.Main) {
                Toast.makeText(
                    context,
                    "Allow 'Install unknown apps' for LanGuard Drop, then tap Install again.",
                    Toast.LENGTH_LONG
                ).show()
                val intent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}")
                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                context.startActivity(intent)
            }
            return
        }

        withContext(Dispatchers.IO) {
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL
            )
            val sessionId = installer.createSession(params)
            val session = installer.openSession(sessionId)
            try {
                val buf = ByteArray(BUF_SIZE)
                if (filename.lowercase().endsWith(".apks")) {
                    context.contentResolver.openInputStream(uri)?.use { raw ->
                        ZipInputStream(BufferedInputStream(raw, BUF_SIZE)).use { zis ->
                            var idx = 0
                            while (true) {
                                val entry = zis.nextEntry ?: break
                                if (!entry.isDirectory && entry.name.lowercase().endsWith(".apk")) {
                                    val splitName = "split_${idx++}.apk"
                                    session.openWrite(splitName, 0, -1).use { out ->
                                        while (true) {
                                            val n = zis.read(buf)
                                            if (n <= 0) break
                                            out.write(buf, 0, n)
                                        }
                                        session.fsync(out)
                                    }
                                }
                                zis.closeEntry()
                            }
                        }
                    } ?: throw IllegalStateException("Cannot read .apks bundle")
                } else {
                    context.contentResolver.openInputStream(uri)?.use { raw ->
                        session.openWrite("base.apk", 0, -1).use { out ->
                            while (true) {
                                val n = raw.read(buf)
                                if (n <= 0) break
                                out.write(buf, 0, n)
                            }
                            session.fsync(out)
                        }
                    } ?: throw IllegalStateException("Cannot read .apk file")
                }

                val callbackIntent = Intent(context, InstallResultReceiver::class.java)
                val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
                } else {
                    PendingIntent.FLAG_UPDATE_CURRENT
                }
                val pendingIntent = PendingIntent.getBroadcast(
                    context,
                    sessionId,
                    callbackIntent,
                    flags
                )
                session.commit(pendingIntent.intentSender)
            } catch (e: Exception) {
                session.abandon()
                withContext(Dispatchers.Main) {
                    Toast.makeText(context, "Install failed: ${e.message}", Toast.LENGTH_LONG).show()
                }
            } finally {
                session.close()
            }
        }
    }

    fun openFile(context: Context, uri: Uri, filename: String) {
        try {
            val mime = context.contentResolver.getType(uri) ?: when {
                filename.endsWith(".jpg", true) || filename.endsWith(".jpeg", true) -> "image/jpeg"
                filename.endsWith(".png", true) -> "image/png"
                filename.endsWith(".mp4", true) -> "video/mp4"
                filename.endsWith(".pdf", true) -> "application/pdf"
                else -> "*/*"
            }
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(Intent.createChooser(intent, "Open $filename"))
        } catch (e: Exception) {
            Toast.makeText(context, "Saved in Downloads/LanGuard Drops/", Toast.LENGTH_SHORT).show()
        }
    }
}

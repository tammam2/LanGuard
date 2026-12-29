package com.languard.drop

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.widget.Toast
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

internal suspend fun ensureTvApkFile(context: Context): File? {
    TvApkCache.cachedTvApk(context)?.let { return it }
    withContext(Dispatchers.Main) {
        Toast.makeText(context, "Downloading latest TV APK...", Toast.LENGTH_SHORT).show()
    }
    val result = TvApkCache.downloadLatestTvApk(context)
    return result.getOrElse { err ->
        withContext(Dispatchers.Main) {
            Toast.makeText(
                context,
                "TV APK download failed: ${err.message ?: "Unknown error"}",
                Toast.LENGTH_LONG
            ).show()
        }
        null
    }
}

internal suspend fun sendTvApkToPeer(
    context: Context,
    fileDrop: FileDropEngine,
    peerIp: String,
    peerName: String
) {
    val tvApk = ensureTvApkFile(context) ?: return
    val uri = FileProvider.getUriForFile(
        context,
        "${context.packageName}.fileprovider",
        tvApk
    )
    fileDrop.sendSingleUri(peerIp, peerName, uri)
}

internal suspend fun shareTvApkViaSystemSheet(context: Context) {
    val tvApk = ensureTvApkFile(context) ?: return
    withContext(Dispatchers.Main) {
        try {
            val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                FileProvider.getUriForFile(
                    context,
                    "${context.packageName}.fileprovider",
                    tvApk
                )
            } else {
                val extCache = context.externalCacheDir
                val readableFile = if (extCache != null) {
                    File(extCache, tvApk.name).also { tvApk.copyTo(it, overwrite = true) }
                } else {
                    tvApk
                }
                readableFile.setReadable(true, false)
                Uri.fromFile(readableFile)
            }
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = "application/vnd.android.package-archive"
                putExtra(Intent.EXTRA_STREAM, uri)
                putExtra(Intent.EXTRA_SUBJECT, "LanGuard TV")
                putExtra(Intent.EXTRA_TEXT, "Install LanGuard TV (Android 5.0+ TV Box) for offline LAN file sharing.")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(shareIntent, "Share LanGuard TV APK")
            chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(chooser)
        } catch (e: Exception) {
            Toast.makeText(
                context,
                "Could not share TV APK: ${e.message ?: "Unknown error"}",
                Toast.LENGTH_SHORT
            ).show()
        }
    }
}

package com.languard.drop

import android.net.Uri

val APP_VERSION: String
    get() = BuildConfig.VERSION_NAME

data class PeerDevice(
    val peerId: String,
    val username: String,
    val hostname: String,
    val ip: String,
    val pingMs: Long? = null,
    val lastSeenMs: Long = System.currentTimeMillis(),
    val deviceType: String = "phone",
    val tlsPort: Int? = null,
    val certFingerprint: String? = null
)

fun PeerDevice.isTv(): Boolean = deviceType.equals("tv", ignoreCase = true)

fun PeerDevice.deviceBadgeLabel(): String = when {
    isTv() -> "TV"
    deviceType.equals("desktop", ignoreCase = true) || !hostname.equals("Android", ignoreCase = true) -> "PC"
    else -> "Phone"
}

data class PendingIncomingTransfer(
    val transferId: String,
    val batchId: String? = null,
    val batchTotal: Long? = null,
    val filename: String,
    val isFolder: Boolean,
    val totalBytes: Long,
    val fileCount: Long,
    val senderName: String,
    val senderIp: String
)

data class TransferItem(
    val transferId: String,
    val batchId: String? = null,
    val batchTotal: Long? = null,
    val filename: String,
    val isFolder: Boolean = false,
    val isText: Boolean = false,
    val textContent: String? = null,
    val filesTransferred: Long = 0,
    val totalFiles: Long = 1,
    val peerName: String,
    val peerIp: String,
    val direction: String, // "send" | "receive"
    val bytesTransferred: Long = 0,
    val totalBytes: Long = 0,
    val speedBps: Long = 0,
    val etaSecs: Long? = null,
    val status: String = "transferring", // "connecting" | "waiting_approval" | "transferring" | "paused" | "completed" | "rejected" | "cancelled" | "failed"
    val savedUri: Uri? = null,
    val errorMessage: String? = null,
    val paused: Boolean = false,
    val peerPaused: Boolean = false,
    val canRetry: Boolean = false,
    val sourceUri: Uri? = null,
    val sha256Verified: Boolean? = null
)

data class AndroidUpdateInfo(
    val version: String,
    val downloadUrl: String,
    val assetName: String,
    val htmlUrl: String
)

data class AndroidUpdateState(
    val checking: Boolean = false,
    val available: AndroidUpdateInfo? = null,
    val downloading: Boolean = false,
    val progressPct: Int = 0,
    val statusMessage: String? = null,
    val error: String? = null
)

data class InstalledAppInfo(
    val label: String,
    val packageName: String,
    val sourceApkPath: String,
    val splitApkPaths: List<String>,
    val totalSizeBytes: Long
) {
    val isSplit: Boolean get() = splitApkPaths.isNotEmpty()
}

fun formatBytes(bytes: Long): String {
    if (bytes < 1024L) return "$bytes B"
    val kb = bytes / 1024.0
    if (kb < 1024.0) return String.format("%.1f KB", kb)
    val mb = kb / 1024.0
    if (mb < 1024.0) return String.format("%.2f MB", mb)
    val gb = mb / 1024.0
    return String.format("%.2f GB", gb)
}

fun formatSpeed(bps: Long): String {
    if (bps <= 0L) return ""
    if (bps < 1024L) return "$bps B/s"
    val kb = bps / 1024.0
    if (kb < 1024.0) return String.format("%.1f KB/s", kb)
    val mb = kb / 1024.0
    return String.format("%.2f MB/s", mb)
}

fun formatEta(secs: Long?): String {
    if (secs == null || secs <= 0L) return ""
    if (secs < 60L) return "${secs}s left"
    val m = secs / 60L
    val s = secs % 60L
    if (m < 60L) return "${m}m ${s}s left"
    val h = m / 60L
    return "${h}h ${m % 60L}m left"
}

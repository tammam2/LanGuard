package com.languard.drop

import android.net.Uri

data class PeerDevice(
    val peerId: String,
    val username: String,
    val hostname: String,
    val ip: String,
    val pingMs: Long? = null,
    val lastSeenMs: Long = System.currentTimeMillis()
)

data class PendingIncomingTransfer(
    val transferId: String,
    val filename: String,
    val isFolder: Boolean,
    val totalBytes: Long,
    val fileCount: Long,
    val senderName: String,
    val senderIp: String
)

data class TransferItem(
    val transferId: String,
    val filename: String,
    val isFolder: Boolean = false,
    val filesTransferred: Long = 0,
    val totalFiles: Long = 1,
    val peerName: String,
    val peerIp: String,
    val direction: String, // "send" | "receive"
    val bytesTransferred: Long = 0,
    val totalBytes: Long = 0,
    val status: String = "transferring", // "connecting" | "waiting_approval" | "transferring" | "completed" | "rejected" | "failed"
    val savedUri: Uri? = null,
    val errorMessage: String? = null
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

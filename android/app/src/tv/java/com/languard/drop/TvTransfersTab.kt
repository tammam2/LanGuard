package com.languard.drop

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Android
import androidx.compose.material.icons.filled.Cancel
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.InstallMobile
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.TextSnippet
import androidx.compose.material.icons.filled.VideoFile
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import java.io.File

@Composable
internal fun TvTransfersTab(
    transfers: List<TransferItem>,
    scope: CoroutineScope,
    onCancel: (String) -> Unit,
    onTogglePause: (String) -> Unit,
    onRetry: (String) -> Unit,
    onClearHistory: () -> Unit
) {
    val context = LocalContext.current
    var filter by remember { mutableStateOf(TvTransferFilter.ALL) }
    val filtered = remember(transfers, filter) {
        when (filter) {
            TvTransferFilter.ALL -> transfers
            TvTransferFilter.ACTIVE -> transfers.filter {
                it.status == "transferring" || it.status == "paused" ||
                    it.status == "connecting" || it.status == "waiting_approval"
            }
            TvTransferFilter.RECEIVED -> transfers.filter { it.direction == "receive" }
            TvTransferFilter.SENT -> transfers.filter { it.direction == "send" }
        }
    }

    Column(modifier = Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Text("Transfers (${filtered.size})", color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
            TvFilterChip("All", filter == TvTransferFilter.ALL, Emerald) { filter = TvTransferFilter.ALL }
            TvFilterChip("Active", filter == TvTransferFilter.ACTIVE, Amber) { filter = TvTransferFilter.ACTIVE }
            TvFilterChip("Received", filter == TvTransferFilter.RECEIVED, Sky) { filter = TvTransferFilter.RECEIVED }
            TvFilterChip("Sent", filter == TvTransferFilter.SENT, Violet) { filter = TvTransferFilter.SENT }
            if (transfers.isNotEmpty()) {
                TvActionButton("Clear", icon = Icons.Default.DeleteSweep, accent = Rose, filled = false, onClick = onClearHistory)
            }
        }

        if (filtered.isEmpty()) {
            Box(
                modifier = Modifier.fillMaxWidth().weight(1f).clip(RoundedCornerShape(16.dp)).background(CardDark).border(1.dp, CardBorder, RoundedCornerShape(16.dp)),
                contentAlignment = Alignment.Center
            ) {
                Text("No transfers in this view yet.", color = TextSecondary, fontSize = 16.sp)
            }
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                contentPadding = PaddingValues(bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                items(filtered, key = { it.transferId }) { item ->
                    TvTransferCard(
                        item = item,
                        onCancel = onCancel,
                        onTogglePause = onTogglePause,
                        onRetry = onRetry,
                        onCopyText = { copyTextToClipboard(context, it) },
                        onOpenUrl = { openUrlSafely(context, it) },
                        onOpenOrInstall = { openOrInstallTransfer(context, item, scope) }
                    )
                }
            }
        }
    }
}

@Composable
private fun TvFilterChip(label: String, selected: Boolean, accent: Color, onClick: () -> Unit) {
    TvFocusableCard(
        accent = accent,
        baseColor = if (selected) accent.copy(alpha = 0.2f) else CardDark,
        focusedColor = accent.copy(alpha = 0.26f),
        selected = selected,
        cornerRadius = 10.dp,
        focusScale = 1.04f,
        onClick = onClick
    ) { isFocused ->
        Text(
            text = label,
            color = if (selected || isFocused) Color.White else TextSecondary,
            fontSize = 13.sp,
            fontWeight = if (selected || isFocused) FontWeight.Bold else FontWeight.Medium,
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 9.dp)
        )
    }
}

@Composable
private fun TvTransferCard(
    item: TransferItem,
    onCancel: (String) -> Unit,
    onTogglePause: (String) -> Unit,
    onRetry: (String) -> Unit,
    onCopyText: (String) -> Unit,
    onOpenUrl: (String) -> Unit,
    onOpenOrInstall: () -> Unit
) {
    val pct = if (item.totalBytes > 0L) (item.bytesTransferred.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f) else if (item.status == "completed") 1f else 0f
    val lower = item.filename.lowercase()
    val isApk = isApkFilename(item.filename)
    val isVideo = lower.endsWith(".mp4") || lower.endsWith(".mkv") || lower.endsWith(".mov")
    val isImage = lower.endsWith(".jpg") || lower.endsWith(".jpeg") || lower.endsWith(".png") || lower.endsWith(".webp")
    val isRecv = item.direction == "receive"
    val isActive = item.status == "transferring" || item.status == "paused" || item.status == "connecting" || item.status == "waiting_approval"
    val isPeerPaused = item.peerPaused && !item.paused
    val textContent = item.textContent

    val icon = when {
        item.isText -> if (isHttpUrl(textContent)) Icons.Default.Link else Icons.Default.TextSnippet
        item.isFolder -> Icons.Default.Folder
        isApk -> Icons.Default.Android
        isVideo -> Icons.Default.VideoFile
        isImage -> Icons.Default.Image
        else -> Icons.Default.InsertDriveFile
    }
    val iconColor = when {
        item.isText || isApk -> Violet
        item.isFolder -> Amber
        isVideo || isImage -> Sky
        else -> Emerald
    }
    val statusColor = when {
        item.status == "failed" || item.status == "rejected" -> Rose
        item.status == "cancelled" || item.status == "waiting_approval" || item.status == "paused" || isPeerPaused -> Amber
        else -> Emerald
    }
    val statusLabel = when {
        isPeerPaused -> "Peer Paused"
        item.status == "waiting_approval" -> "Waiting..."
        item.status == "rejected" -> "Rejected"
        item.status == "cancelled" -> "Cancelled"
        item.status == "paused" -> "Paused"
        item.status == "failed" -> "Failed"
        else -> "${(pct * 100).toInt()}%"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(16.dp))
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(
                modifier = Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(iconColor.copy(alpha = 0.16f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(icon, contentDescription = null, tint = iconColor, modifier = Modifier.size(24.dp))
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(item.filename, color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    text = buildString {
                        append(if (isRecv) "From ${item.peerName}" else "To ${item.peerName}")
                        if (!item.isText) append(" • ${formatBytes(item.totalBytes)}")
                        if ((item.batchTotal ?: 1L) > 1L) append(" • Batch of ${item.batchTotal}")
                        if (item.sha256Verified == true) append(" • SHA-256 ✓")
                    },
                    color = if (isRecv) Sky else Violet,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Text(statusLabel, color = statusColor, fontFamily = FontFamily.Monospace, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }

        if (item.isText && !textContent.isNullOrBlank()) {
            Text(
                text = textContent,
                color = Color(0xFFE2E8F0),
                fontFamily = FontFamily.Monospace,
                fontSize = 13.sp,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(BgDark).padding(12.dp)
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                TvActionButton("Copy", icon = Icons.Default.ContentCopy, accent = Emerald, filled = true) { onCopyText(textContent) }
                if (isHttpUrl(textContent)) {
                    TvActionButton("Open Link", icon = Icons.Default.OpenInNew, accent = Sky, filled = false) { onOpenUrl(textContent) }
                }
            }
        } else {
            LinearProgressIndicator(
                progress = { pct },
                modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
                color = statusColor,
                trackColor = Color(0xFF1E293B)
            )
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                val spd = if (item.status == "transferring") formatSpeedWithEta(item.speedBps, item.etaSecs) else ""
                Text(
                    text = item.errorMessage ?: buildString {
                        if (spd.isNotEmpty()) append("$spd • ")
                        if (item.isFolder) append("${item.filesTransferred}/${item.totalFiles} files • ")
                        append("${formatBytes(item.bytesTransferred)} / ${formatBytes(item.totalBytes)}")
                    },
                    color = if (item.status == "failed" || item.status == "rejected") Rose else TextSecondary,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                if ((item.status == "transferring" || item.status == "paused") && !isPeerPaused) {
                    val paused = item.paused || item.status == "paused"
                    TvActionButton(if (paused) "Resume" else "Pause", icon = if (paused) Icons.Default.PlayArrow else Icons.Default.Pause, accent = Amber, filled = false) {
                        onTogglePause(item.transferId)
                    }
                }
                if (isActive) {
                    TvActionButton("Cancel", icon = Icons.Default.Cancel, accent = Rose, filled = false) { onCancel(item.transferId) }
                }
                if (item.canRetry && !isRecv && item.sourceUri != null) {
                    TvActionButton("Retry", icon = Icons.Default.Refresh, accent = Sky, filled = true) { onRetry(item.transferId) }
                }
                if (isRecv && item.status == "completed" && item.savedUri != null && !item.isFolder) {
                    TvActionButton(
                        label = if (isApk) "Install APK" else "Open",
                        icon = if (isApk) Icons.Default.InstallMobile else Icons.Default.OpenInNew,
                        accent = if (isApk) Violet else Sky,
                        filled = true,
                        onClick = onOpenOrInstall
                    )
                }
            }
        }
    }
}

private fun resolveIntentUri(context: Context, uri: Uri): Uri {
    val path = uri.path
    if (uri.scheme.equals("file", ignoreCase = true) && !path.isNullOrBlank()) {
        val file = File(path)
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            try { FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file) } catch (_: Exception) { uri }
        } else {
            Uri.fromFile(file)
        }
    }
    return uri
}

private fun openOrInstallTransfer(context: Context, item: TransferItem, scope: CoroutineScope) {
    val rawUri = item.savedUri ?: return
    if (isApkFilename(item.filename)) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O || item.filename.lowercase().endsWith(".apks")) {
            scope.launch { ApkInstaller.installApkOrBundle(context, rawUri, item.filename) }
        } else {
            try {
                val launchUri = resolveIntentUri(context, rawUri)
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(launchUri, "application/vnd.android.package-archive")
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                context.startActivity(intent)
            } catch (_: Exception) {
                Toast.makeText(context, "Saved in Downloads/LanGuard Drops/", Toast.LENGTH_LONG).show()
            }
        }
    } else {
        try {
            val launchUri = resolveIntentUri(context, rawUri)
            val mime = context.contentResolver.getType(rawUri) ?: guessMime(item.filename)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(launchUri, mime)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(Intent.createChooser(intent, "Open ${item.filename}").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: Exception) {
            Toast.makeText(context, "Saved in Downloads/LanGuard Drops/", Toast.LENGTH_LONG).show()
        }
    }
}

private fun guessMime(filename: String): String = when {
    filename.endsWith(".jpg", true) || filename.endsWith(".jpeg", true) -> "image/jpeg"
    filename.endsWith(".png", true) -> "image/png"
    filename.endsWith(".webp", true) -> "image/webp"
    filename.endsWith(".mp4", true) || filename.endsWith(".mkv", true) -> "video/*"
    filename.endsWith(".mp3", true) -> "audio/mpeg"
    filename.endsWith(".pdf", true) -> "application/pdf"
    else -> "*/*"
}

private fun openUrlSafely(context: Context, rawUrl: String) {
    try {
        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(rawUrl.trim())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: Exception) {
        Toast.makeText(context, "No browser installed on this TV box", Toast.LENGTH_SHORT).show()
    }
}

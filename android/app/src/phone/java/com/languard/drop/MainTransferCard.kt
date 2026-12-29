package com.languard.drop

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Android
import androidx.compose.material.icons.filled.Cancel
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.InstallMobile
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.TextSnippet
import androidx.compose.material.icons.filled.VideoFile
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun TransferCard(
    item: TransferItem,
    onInstall: (Uri) -> Unit,
    onOpen: (Uri) -> Unit,
    onCancel: (String) -> Unit,
    onTogglePause: (String) -> Unit = {},
    onRetry: (String) -> Unit = {},
    onCopyText: (String) -> Unit,
    onOpenUrl: (String) -> Unit
) {
    val pct = if (item.totalBytes > 0L) {
        (item.bytesTransferred.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (item.status == "completed") 1f else 0f

    val lower = item.filename.lowercase()
    val isApk = isApkFilename(item.filename)
    val isVideo = lower.endsWith(".mp4") || lower.endsWith(".mkv") || lower.endsWith(".mov")
    val isImage = lower.endsWith(".jpg") || lower.endsWith(".jpeg") || lower.endsWith(".png") || lower.endsWith(".webp")
    val isRecv = item.direction == "receive"
    val isActive = item.status == "transferring" || item.status == "paused" || item.status == "connecting" || item.status == "waiting_approval"

    val icon = when {
        item.isText -> if (isHttpUrl(item.textContent)) Icons.Default.Link else Icons.Default.TextSnippet
        item.isFolder -> Icons.Default.Folder
        isApk -> Icons.Default.Android
        isVideo -> Icons.Default.VideoFile
        isImage -> Icons.Default.Image
        else -> Icons.Default.InsertDriveFile
    }
    val iconColor = when {
        item.isText -> Violet
        item.isFolder -> Amber
        isApk -> Violet
        isVideo || isImage -> Sky
        else -> Emerald
    }

    val isPeerPaused = item.peerPaused && !item.paused
    val statusColor = when {
        item.status == "failed" || item.status == "rejected" -> Rose
        item.status == "cancelled" || item.status == "waiting_approval" || item.status == "paused" || isPeerPaused -> Amber
        else -> Emerald
    }
    val statusText = when {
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
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(iconColor.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(icon, contentDescription = null, tint = iconColor, modifier = Modifier.size(20.dp))
            }

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.filename,
                    color = Color.White,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = if (isRecv) "From: ${item.peerName}" else "To: ${item.peerName}",
                        color = if (isRecv) Sky else Violet,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    if (!item.isText) {
                        Text(
                            text = "• ${formatBytes(item.totalBytes)}",
                            color = TextSecondary,
                            fontSize = 11.sp,
                            maxLines = 1
                        )
                    }
                }
            }

            if (isActive) {
                IconButton(
                    onClick = { onCancel(item.transferId) },
                    modifier = Modifier.size(28.dp)
                ) {
                    Icon(Icons.Default.Cancel, contentDescription = "Cancel", tint = Rose, modifier = Modifier.size(20.dp))
                }
            }

            Text(
                text = statusText,
                color = statusColor,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold
            )
        }

        if (item.isText && !item.textContent.isNullOrBlank()) {
            TransferTextContent(
                textContent = item.textContent,
                onCopyText = onCopyText,
                onOpenUrl = onOpenUrl
            )
        } else {
            LinearProgressIndicator(
                progress = { pct },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(5.dp)
                    .clip(CircleShape),
                color = statusColor,
                trackColor = Color(0xFF1E293B)
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val speedText = if (item.status == "transferring") {
                    formatSpeedWithEta(item.speedBps, item.etaSecs)
                } else ""

                val footerText = item.errorMessage ?: buildString {
                    if (speedText.isNotEmpty()) {
                        append("$speedText • ")
                    }
                    if (item.isFolder) {
                        append("${item.filesTransferred}/${item.totalFiles} files • ")
                    }
                    append("${formatBytes(item.bytesTransferred)} / ${formatBytes(item.totalBytes)}")
                }
                Text(
                    text = footerText,
                    color = when (item.status) {
                        "failed", "rejected" -> Rose
                        "cancelled" -> Amber
                        "transferring" -> if (speedText.isNotEmpty()) Emerald else TextSecondary
                        else -> TextSecondary
                    },
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )

                if (item.sha256Verified == true) {
                    Text(
                        text = "SHA-256 ✓",
                        color = Emerald,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(end = 6.dp)
                    )
                }
                if (item.status == "transferring" || item.status == "paused") {
                    if (isPeerPaused) {
                        Text(
                            text = "Paused by peer",
                            color = Amber,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .padding(end = 6.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .background(Amber.copy(alpha = 0.14f))
                                .border(1.dp, Amber.copy(alpha = 0.35f), RoundedCornerShape(6.dp))
                                .padding(horizontal = 8.dp, vertical = 3.dp)
                        )
                    } else {
                        OutlinedButton(
                            onClick = { onTogglePause(item.transferId) },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                            modifier = Modifier.height(28.dp).padding(end = 4.dp)
                        ) {
                            Text(
                                if (item.paused || item.status == "paused") "Resume" else "Pause",
                                color = Amber,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                }
                if (item.canRetry && !isRecv && item.sourceUri != null) {
                    Button(
                        onClick = { onRetry(item.transferId) },
                        colors = ButtonDefaults.buttonColors(containerColor = Sky),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp),
                        modifier = Modifier.height(28.dp).padding(end = 4.dp)
                    ) {
                        Text("Retry", color = BgDark, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    }
                }
                if (isRecv && item.status == "completed" && item.savedUri != null) {
                    Spacer(Modifier.width(8.dp))
                    if (isApk) {
                        Button(
                            onClick = { onInstall(item.savedUri) },
                            colors = ButtonDefaults.buttonColors(containerColor = Violet),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(Icons.Default.InstallMobile, contentDescription = null, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Install", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                        }
                    } else if (!item.isFolder) {
                        Button(
                            onClick = { onOpen(item.savedUri) },
                            colors = ButtonDefaults.buttonColors(containerColor = Sky),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(Icons.Default.OpenInNew, contentDescription = null, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Open", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TransferTextContent(
    textContent: String,
    onCopyText: (String) -> Unit,
    onOpenUrl: (String) -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(BgDark)
            .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Text(
            text = textContent,
            color = Color(0xFFE2E8F0),
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
            maxLines = 4,
            overflow = TextOverflow.Ellipsis
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = { onCopyText(textContent) },
                colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                modifier = Modifier.height(30.dp)
            ) {
                Icon(Icons.Default.ContentCopy, contentDescription = null, tint = BgDark, modifier = Modifier.size(14.dp))
                Spacer(Modifier.width(4.dp))
                Text("Copy", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
            }
            if (isHttpUrl(textContent)) {
                Button(
                    onClick = { onOpenUrl(textContent) },
                    colors = ButtonDefaults.buttonColors(containerColor = Sky),
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                    modifier = Modifier.height(30.dp)
                ) {
                    Icon(Icons.Default.OpenInNew, contentDescription = null, tint = BgDark, modifier = Modifier.size(14.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Open Link", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

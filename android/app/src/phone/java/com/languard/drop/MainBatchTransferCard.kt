package com.languard.drop

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Cancel
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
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
internal fun BatchTransferCard(
    items: List<TransferItem>,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onInstall: (TransferItem, Uri) -> Unit,
    onOpen: (TransferItem, Uri) -> Unit,
    onCancel: (String) -> Unit
) {
    val first = items.firstOrNull() ?: return
    val isRecv = first.direction == "receive"
    val totalBytes = items.sumOf { it.totalBytes }
    val transferredBytes = items.sumOf { it.bytesTransferred }
    val expectedTotal = maxOf(items.size.toLong(), first.batchTotal ?: items.size.toLong())
    val completedCount = items.count { it.status == "completed" }
    val activeItem = items.firstOrNull {
        it.status == "transferring" || it.status == "connecting" || it.status == "waiting_approval"
    }
    val hasFailed = items.any { it.status == "failed" || it.status == "rejected" }
    val allCancelled = items.all { it.status == "cancelled" }

    val pct = if (totalBytes > 0L) {
        (transferredBytes.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (completedCount == items.size) 1f else 0f

    val statusColor = when {
        activeItem != null -> Emerald
        hasFailed -> Rose
        allCancelled -> Amber
        else -> Emerald
    }
    val statusText = when {
        activeItem != null -> "${(pct * 100).toInt()}%"
        hasFailed -> "$completedCount/$expectedTotal"
        allCancelled -> "Cancelled"
        else -> "100%"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, if (expanded) Emerald.copy(alpha = 0.45f) else CardBorder, RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        // Collapsible batch header row
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onToggleExpand),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background((if (isRecv) Sky else Emerald).copy(alpha = 0.16f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    Icons.Default.Layers,
                    contentDescription = null,
                    tint = if (isRecv) Sky else Emerald,
                    modifier = Modifier.size(20.dp)
                )
            }

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = if (isRecv) "Received Batch ($expectedTotal files)" else "Sent Batch ($expectedTotal files)",
                    color = Color.White,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = if (isRecv) "From: ${first.peerName}" else "To: ${first.peerName}",
                        color = if (isRecv) Sky else Violet,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = "• $completedCount/$expectedTotal done • ${formatBytes(totalBytes)}",
                        color = TextSecondary,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            Text(
                text = statusText,
                color = statusColor,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold
            )

            Icon(
                if (expanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore,
                contentDescription = if (expanded) "Collapse" else "Expand",
                tint = TextSecondary,
                modifier = Modifier.size(20.dp)
            )
        }

        LinearProgressIndicator(
            progress = { pct },
            modifier = Modifier
                .fillMaxWidth()
                .height(5.dp)
                .clip(CircleShape),
            color = statusColor,
            trackColor = Color(0xFF1E293B)
        )

        if (!expanded) {
            val activeSpeed = activeItem?.let {
                formatSpeedWithEta(it.speedBps, it.etaSecs).ifEmpty { null }
            }
            Text(
                text = activeSpeed ?: "Tap to view all ${items.size} files individually",
                color = if (activeSpeed != null) Emerald else TextMuted,
                fontSize = 11.sp,
                modifier = Modifier.clickable(onClick = onToggleExpand)
            )
        } else {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(BgDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                    .padding(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                items.forEach { child ->
                    BatchChildRow(
                        child = child,
                        isRecv = isRecv,
                        onInstall = onInstall,
                        onOpen = onOpen,
                        onCancel = onCancel
                    )
                }
            }
        }
    }
}

@Composable
private fun BatchChildRow(
    child: TransferItem,
    isRecv: Boolean,
    onInstall: (TransferItem, Uri) -> Unit,
    onOpen: (TransferItem, Uri) -> Unit,
    onCancel: (String) -> Unit
) {
    val isApk = isApkFilename(child.filename)
    val childActive = child.status == "transferring" || child.status == "connecting" || child.status == "waiting_approval"
    val childPct = if (child.totalBytes > 0L) {
        ((child.bytesTransferred * 100L) / child.totalBytes).coerceIn(0L, 100L)
    } else if (child.status == "completed") 100L else 0L

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(CardDark)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = child.filename,
                color = Color.White,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            val sub = buildString {
                append(formatBytes(child.totalBytes))
                if (childActive && child.speedBps > 0L) {
                    append(" • ${formatSpeed(child.speedBps)}")
                } else {
                    append(" • ")
                    append(
                        when (child.status) {
                            "completed" -> "Done"
                            "failed" -> child.errorMessage ?: "Failed"
                            "rejected" -> "Rejected"
                            "cancelled" -> "Cancelled"
                            else -> "$childPct%"
                        }
                    )
                }
            }
            Text(
                text = sub,
                color = when (child.status) {
                    "failed", "rejected" -> Rose
                    "cancelled" -> Amber
                    "transferring" -> Emerald
                    else -> TextSecondary
                },
                fontSize = 10.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }

        if (childActive) {
            IconButton(
                onClick = { onCancel(child.transferId) },
                modifier = Modifier.size(26.dp)
            ) {
                Icon(Icons.Default.Cancel, contentDescription = "Cancel", tint = Rose, modifier = Modifier.size(18.dp))
            }
        } else if (isRecv && child.status == "completed" && child.savedUri != null) {
            if (isApk) {
                Button(
                    onClick = { onInstall(child, child.savedUri) },
                    colors = ButtonDefaults.buttonColors(containerColor = Violet),
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                    modifier = Modifier.height(26.dp)
                ) {
                    Text("Install", fontSize = 10.sp, color = BgDark, fontWeight = FontWeight.Bold)
                }
            } else if (!child.isFolder) {
                Button(
                    onClick = { onOpen(child, child.savedUri) },
                    colors = ButtonDefaults.buttonColors(containerColor = Sky),
                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                    modifier = Modifier.height(26.dp)
                ) {
                    Text("Open", fontSize = 10.sp, color = BgDark, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

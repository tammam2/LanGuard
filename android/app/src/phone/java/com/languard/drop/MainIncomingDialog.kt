package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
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
internal fun IncomingTransferDialog(
    activeIncoming: PendingIncomingTransfer,
    onRespond: (transferId: String, accept: Boolean, trustSender5Min: Boolean) -> Unit
) {
    AlertDialog(
        onDismissRequest = { /* Require explicit Allow or Reject */ },
        containerColor = CardElevated,
        shape = RoundedCornerShape(18.dp),
        title = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(Emerald.copy(alpha = 0.16f)),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        if (activeIncoming.isFolder) Icons.Default.Folder
                        else if ((activeIncoming.batchTotal ?: 1L) > 1L) Icons.Default.Layers
                        else Icons.Default.InsertDriveFile,
                        contentDescription = null,
                        tint = if (activeIncoming.isFolder) Amber else Emerald,
                        modifier = Modifier.size(20.dp)
                    )
                }
                Spacer(Modifier.width(10.dp))
                Text(
                    if ((activeIncoming.batchTotal ?: 1L) > 1L) "Incoming Batch (${activeIncoming.batchTotal} files)"
                    else "Incoming Transfer",
                    color = Color.White,
                    fontWeight = FontWeight.Bold,
                    fontSize = 17.sp
                )
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    "${activeIncoming.senderName} (${activeIncoming.senderIp}) wants to send you:",
                    color = TextLight,
                    fontSize = 13.sp
                )
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(BgDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    Text(
                        activeIncoming.filename,
                        color = Color.White,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 14.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    val meta = buildString {
                        append(formatBytes(activeIncoming.totalBytes))
                        if (activeIncoming.isFolder) {
                            append(" • Folder (${activeIncoming.fileCount} files)")
                        } else if ((activeIncoming.batchTotal ?: 1L) > 1L) {
                            append(" • First of ${activeIncoming.batchTotal} files (Allow accepts all)")
                        }
                    }
                    Text(
                        meta,
                        color = Emerald,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp
                    )
                }
                OutlinedButton(
                    onClick = {
                        onRespond(activeIncoming.transferId, true, true)
                    },
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text(
                        "Allow & Auto-Accept from ${activeIncoming.senderName} (5 min)",
                        color = Sky,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    onRespond(activeIncoming.transferId, true, false)
                },
                colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                shape = RoundedCornerShape(10.dp)
            ) {
                Text("Allow", color = BgDark, fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            OutlinedButton(
                onClick = {
                    onRespond(activeIncoming.transferId, false, false)
                },
                shape = RoundedCornerShape(10.dp)
            ) {
                Text("Reject", color = Rose, fontWeight = FontWeight.SemiBold)
            }
        }
    )
}

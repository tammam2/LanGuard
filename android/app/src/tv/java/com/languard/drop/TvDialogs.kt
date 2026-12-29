package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.VerifiedUser
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay

@Composable
internal fun TvIncomingDialog(
    incoming: PendingIncomingTransfer,
    onRespond: (transferId: String, accept: Boolean, trustSender5Min: Boolean) -> Unit
) {
    val acceptFocus = remember { FocusRequester() }
    LaunchedEffect(incoming.transferId) {
        delay(80)
        try { acceptFocus.requestFocus() } catch (_: Exception) {}
    }

    Dialog(
        onDismissRequest = { onRespond(incoming.transferId, false, false) },
        properties = DialogProperties(
            dismissOnBackPress = true,
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false
        )
    ) {
        Column(
            modifier = Modifier
                .widthIn(min = 420.dp, max = 640.dp)
                .fillMaxWidth(0.76f)
                .clip(RoundedCornerShape(20.dp))
                .background(CardElevated)
                .border(2.dp, Emerald.copy(alpha = 0.65f), RoundedCornerShape(20.dp))
                .padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier.size(48.dp).clip(RoundedCornerShape(14.dp)).background(Emerald.copy(alpha = 0.18f)),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        imageVector = when {
                            incoming.isFolder -> Icons.Default.Folder
                            (incoming.batchTotal ?: 1L) > 1L -> Icons.Default.Layers
                            else -> Icons.Default.InsertDriveFile
                        },
                        contentDescription = null,
                        tint = if (incoming.isFolder) Amber else Emerald,
                        modifier = Modifier.size(28.dp)
                    )
                }
                Spacer(Modifier.width(14.dp))
                Column {
                    Text(
                        text = if ((incoming.batchTotal ?: 1L) > 1L) "Incoming Batch (${incoming.batchTotal} files)" else "Incoming Transfer",
                        color = Color.White,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold
                    )
                    Text("From ${incoming.senderName} (${incoming.senderIp})", color = TextLight, fontSize = 14.sp)
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(BgDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Text(
                    text = incoming.filename,
                    color = Color.White,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
                val meta = buildString {
                    append(formatBytes(incoming.totalBytes))
                    if (incoming.isFolder) append(" • Folder (${incoming.fileCount} files)")
                    else if ((incoming.batchTotal ?: 1L) > 1L) append(" • First of ${incoming.batchTotal} files")
                }
                Text(meta, color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 14.sp)
            }

            Text("Press OK to Accept, or Back on your remote to Reject.", color = TextMuted, fontSize = 12.sp)

            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                TvActionButton(
                    label = "Reject",
                    icon = Icons.Default.Close,
                    accent = Rose,
                    filled = false,
                    modifier = Modifier.weight(1f),
                    onClick = { onRespond(incoming.transferId, false, false) }
                )
                TvActionButton(
                    label = "Trust 5 min",
                    icon = Icons.Default.VerifiedUser,
                    accent = Sky,
                    filled = false,
                    modifier = Modifier.weight(1.2f),
                    onClick = { onRespond(incoming.transferId, true, true) }
                )
                TvActionButton(
                    label = "Accept",
                    icon = Icons.Default.Check,
                    accent = Emerald,
                    filled = true,
                    focusRequester = acceptFocus,
                    modifier = Modifier.weight(1.1f),
                    onClick = { onRespond(incoming.transferId, true, false) }
                )
            }
        }
    }
}

@Composable
internal fun TvSendTextDialog(
    targetLabel: String,
    initialText: String,
    onDismiss: () -> Unit,
    onPasteClipboard: () -> String,
    onSend: (String) -> Unit
) {
    var draft by remember { mutableStateOf(initialText) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            dismissOnBackPress = true,
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false
        )
    ) {
        Column(
            modifier = Modifier
                .widthIn(min = 420.dp, max = 640.dp)
                .fillMaxWidth(0.76f)
                .clip(RoundedCornerShape(20.dp))
                .background(CardElevated)
                .border(2.dp, Sky.copy(alpha = 0.55f), RoundedCornerShape(20.dp))
                .padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Text("Send Text or Link", color = Color.White, fontSize = 21.sp, fontWeight = FontWeight.Bold)
            Text("Target: $targetLabel", color = Sky, fontSize = 14.sp)
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                placeholder = { Text("Type or paste URL / text...", color = TextMuted) },
                minLines = 3,
                maxLines = 5,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.fillMaxWidth(),
                colors = tvTextFieldColors(focusedBorderColor = Sky)
            )
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                TvActionButton(
                    label = "Paste",
                    icon = Icons.Default.ContentPaste,
                    accent = Violet,
                    filled = false,
                    onClick = {
                        val clip = onPasteClipboard()
                        if (clip.isNotBlank()) draft = clip
                    }
                )
                Spacer(Modifier.weight(1f))
                TvActionButton(label = "Cancel", accent = TextSecondary, filled = false, onClick = onDismiss)
                TvActionButton(
                    label = "Send",
                    icon = Icons.Default.Send,
                    accent = Emerald,
                    filled = true,
                    enabled = draft.isNotBlank(),
                    onClick = {
                        val clean = draft.trim()
                        if (clean.isNotEmpty()) onSend(clean)
                    }
                )
            }
        }
    }
}

@Composable
internal fun TvPeerPickerDialog(
    title: String,
    peers: List<PeerDevice>,
    selectedIp: String,
    onDismiss: () -> Unit,
    onPickPeer: (PeerDevice) -> Unit
) {
    val firstFocus = remember { FocusRequester() }
    LaunchedEffect(peers.isEmpty()) {
        delay(80)
        try { firstFocus.requestFocus() } catch (_: Exception) {}
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            dismissOnBackPress = true,
            dismissOnClickOutside = true,
            usePlatformDefaultWidth = false
        )
    ) {
        Column(
            modifier = Modifier
                .widthIn(min = 420.dp, max = 600.dp)
                .fillMaxWidth(0.72f)
                .clip(RoundedCornerShape(20.dp))
                .background(CardElevated)
                .border(2.dp, Emerald.copy(alpha = 0.5f), RoundedCornerShape(20.dp))
                .padding(22.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Text(title, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold)
            if (peers.isEmpty()) {
                Text(
                    "No nearby LanGuard devices found yet. Open LanGuard on your phone or PC on the same Wi-Fi.",
                    color = TextSecondary,
                    fontSize = 14.sp
                )
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TvActionButton(label = "Close", accent = Emerald, filled = true, focusRequester = firstFocus, onClick = onDismiss)
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 300.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    itemsIndexed(peers, key = { _, p -> p.peerId }) { idx, peer ->
                        val isSelected = peer.ip == selectedIp
                        TvFocusableCard(
                            modifier = Modifier.fillMaxWidth(),
                            selected = isSelected,
                            focusRequester = if (idx == 0) firstFocus else null,
                            onClick = { onPickPeer(peer) }
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp)
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Text(
                                            text = peer.username,
                                            color = Color.White,
                                            fontWeight = FontWeight.Bold,
                                            fontSize = 15.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                        TvDeviceBadge(badgeLabel = peer.deviceBadgeLabel(), isTv = peer.isTv())
                                    }
                                    Text(
                                        text = if (peer.pingMs != null) "${peer.ip} • ${peer.pingMs} ms" else peer.ip,
                                        color = TextSecondary,
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 12.sp
                                    )
                                }
                                if (isSelected) {
                                    Icon(Icons.Default.Check, contentDescription = "Selected", tint = Emerald, modifier = Modifier.size(20.dp))
                                }
                            }
                        }
                    }
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TvActionButton(label = "Cancel", accent = TextSecondary, filled = false, onClick = onDismiss)
                }
            }
        }
    }
}

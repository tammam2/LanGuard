package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Devices
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.TextSnippet
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun TvDropTab(
    settings: AppSettingsData,
    localIp: String,
    peers: List<PeerDevice>,
    transfers: List<TransferItem>,
    selectedIp: String,
    pendingSharedCount: Int,
    updateAvailableVersion: String?,
    onSelectPeer: (PeerDevice) -> Unit,
    onSendTextClick: () -> Unit,
    onPickFileClick: () -> Unit,
    onSendAppsClick: () -> Unit,
    onRefreshClick: () -> Unit,
    onSendPendingShared: () -> Unit,
    onClearShared: () -> Unit,
    onViewTransfersClick: () -> Unit,
    onOpenUpdateSettings: () -> Unit
) {
    val peerRows = remember(peers) { peers.chunked(2) }
    val activeTransfers = remember(transfers) {
        transfers.filter {
            it.status == "transferring" || it.status == "connecting" ||
                it.status == "waiting_approval" || it.status == "paused"
        }.take(3)
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp)
    ) {
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(18.dp))
                    .background(CardDark)
                    .border(1.dp, Emerald.copy(alpha = 0.3f), RoundedCornerShape(18.dp))
                    .padding(20.dp),
                horizontalArrangement = Arrangement.spacedBy(20.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(Icons.Default.Wifi, contentDescription = null, tint = Emerald, modifier = Modifier.size(20.dp))
                        Text("OFFLINE LAN DROP • READY", color = Emerald, fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 1.sp)
                    }
                    Text(settings.deviceName, color = Color.White, fontSize = 26.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(localIp, color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                        Text("• ${peers.size} device${if (peers.size == 1) "" else "s"} online", color = TextSecondary, fontSize = 13.sp)
                    }
                    if (!updateAvailableVersion.isNullOrBlank()) {
                        TvActionButton("Update v$updateAvailableVersion Available", accent = Amber, filled = false, onClick = onOpenUpdateSettings)
                    }
                }
                Column(modifier = Modifier.width(340.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        TvQuickActionTile("Send Text", Icons.Default.TextSnippet, Sky, Modifier.weight(1f), onSendTextClick)
                        TvQuickActionTile("Pick File", Icons.Default.AttachFile, Emerald, Modifier.weight(1f), onPickFileClick)
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        TvQuickActionTile("Send Apps", Icons.Default.Apps, Violet, Modifier.weight(1f), onSendAppsClick)
                        TvQuickActionTile("Refresh", Icons.Default.Refresh, Amber, Modifier.weight(1f), onRefreshClick)
                    }
                }
            }
        }

        if (pendingSharedCount > 0) {
            item {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(Sky.copy(alpha = 0.14f))
                        .border(1.5.dp, Sky.copy(alpha = 0.6f), RoundedCornerShape(14.dp))
                        .padding(horizontal = 18.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    Text("$pendingSharedCount shared item(s) waiting to send", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, modifier = Modifier.weight(1f))
                    TvActionButton("Send Now", icon = Icons.Default.Send, accent = Emerald, filled = true, onClick = onSendPendingShared)
                    TvActionButton("Clear", icon = Icons.Default.Close, accent = Rose, filled = false, onClick = onClearShared)
                }
            }
        }

        item {
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                Text("Nearby LAN Devices (${peers.size})", color = Color.White, fontSize = 19.sp, fontWeight = FontWeight.Bold)
                Text("Select a target with OK", color = TextMuted, fontSize = 13.sp)
            }
        }

        if (peers.isEmpty()) {
            item {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(CardDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(16.dp))
                        .padding(24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(16.dp)
                ) {
                    Icon(Icons.Default.Devices, contentDescription = null, tint = TextMuted, modifier = Modifier.size(38.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Scanning for LanGuard devices...", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                        Text("Open LanGuard on your Phone or PC connected to the same Wi-Fi or Ethernet router.", color = TextSecondary, fontSize = 13.sp)
                    }
                    TvActionButton("Scan Again", icon = Icons.Default.Refresh, accent = Emerald, filled = false, onClick = onRefreshClick)
                }
            }
        } else {
            items(peerRows, key = { row -> row.joinToString("_") { it.peerId } }) { row ->
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    for (peer in row) {
                        TvPeerCard(peer, peer.ip == selectedIp, Modifier.weight(1f)) { onSelectPeer(peer) }
                    }
                    if (row.size == 1) Spacer(modifier = Modifier.weight(1f))
                }
            }
        }

        if (activeTransfers.isNotEmpty()) {
            item {
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("Active Transfers (${activeTransfers.size})", color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    TvActionButton("View All", accent = Sky, filled = false, onClick = onViewTransfersClick)
                }
            }
            items(activeTransfers, key = { it.transferId }) { item ->
                val pct = if (item.totalBytes > 0L) (item.bytesTransferred.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f) else 0f
                val spd = formatSpeedWithEta(item.speedBps, item.etaSecs)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(CardDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        Text(item.filename, color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        Text(if (spd.isNotEmpty()) spd else "${(pct * 100).toInt()}%", color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                    }
                    LinearProgressIndicator(
                        progress = { pct },
                        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
                        color = if (item.status == "paused" || item.peerPaused) Amber else Emerald,
                        trackColor = Color(0xFF1E293B)
                    )
                }
            }
        }
    }
}

@Composable
private fun TvQuickActionTile(
    title: String,
    icon: ImageVector,
    accent: Color,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    TvFocusableCard(
        modifier = modifier.height(62.dp),
        accent = accent,
        baseColor = CardElevated,
        focusedColor = accent.copy(alpha = 0.22f),
        cornerRadius = 12.dp,
        focusScale = 1.04f,
        onClick = onClick
    ) { isFocused ->
        Row(
            modifier = Modifier.fillMaxSize().padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Center
        ) {
            Icon(icon, contentDescription = title, tint = if (isFocused) Color.White else accent, modifier = Modifier.size(22.dp))
            Spacer(Modifier.width(8.dp))
            Text(title, color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun TvPeerCard(
    peer: PeerDevice,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    TvFocusableCard(
        modifier = modifier,
        accent = if (peer.isTv()) Amber else Emerald,
        selected = selected,
        onClick = onClick
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(peer.username, color = Color.White, fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    TvDeviceBadge(badgeLabel = peer.deviceBadgeLabel(), isTv = peer.isTv())
                }
                Text(
                    text = if (peer.pingMs != null) "${peer.ip} • ${peer.pingMs} ms" else peer.ip,
                    color = TextSecondary,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp
                )
            }
            if (selected) {
                Icon(Icons.Default.CheckCircle, contentDescription = "Target Selected", tint = Emerald, modifier = Modifier.size(24.dp))
            }
        }
    }
}

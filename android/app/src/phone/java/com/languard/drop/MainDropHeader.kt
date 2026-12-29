package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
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
internal fun GitHubUpdateBanner(
    available: AndroidUpdateInfo,
    updateState: AndroidUpdateState,
    onUpdateClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Sky.copy(alpha = 0.14f))
            .border(1.dp, Sky, RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = "Update v${available.version} Available",
                color = Color.White,
                fontWeight = FontWeight.Bold,
                fontSize = 13.sp
            )
            Text(
                text = updateState.error ?: updateState.statusMessage ?: available.assetName,
                color = TextSecondary,
                fontSize = 11.sp
            )
        }
        Spacer(Modifier.width(8.dp))
        Button(
            onClick = onUpdateClick,
            colors = ButtonDefaults.buttonColors(containerColor = Emerald),
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
        ) {
            Text(
                text = if (updateState.downloading) "${updateState.progressPct}%" else "Update",
                color = BgDark,
                fontWeight = FontWeight.Bold,
                fontSize = 12.sp
            )
        }
    }
}

@Composable
internal fun DropHeader(
    deviceName: String,
    localIp: String,
    onRefresh: () -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Box(
            modifier = Modifier
                .size(42.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Emerald.copy(alpha = 0.16f))
                .border(1.dp, Emerald.copy(alpha = 0.45f), RoundedCornerShape(12.dp)),
            contentAlignment = Alignment.Center
        ) {
            Icon(Icons.Default.Shield, contentDescription = null, tint = Emerald)
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                "LanGuard Drop",
                color = Color.White,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp,
                maxLines = 1
            )
            Text(
                "$deviceName • $localIp",
                color = Emerald,
                fontFamily = FontFamily.Monospace,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        IconButton(
            onClick = onRefresh,
            modifier = Modifier
                .size(42.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(CardElevated)
                .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
        ) {
            Icon(Icons.Default.Refresh, contentDescription = "Refresh", tint = Color.White)
        }
    }
}

@Composable
internal fun PendingShareBanner(
    count: Int,
    onSend: () -> Unit,
    onDismiss: () -> Unit
) {
    Surface(
        color = Emerald.copy(alpha = 0.15f),
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier
            .fillMaxWidth()
            .border(1.dp, Emerald.copy(alpha = 0.5f), RoundedCornerShape(14.dp))
    ) {
        Row(
            modifier = Modifier.padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    "$count shared item(s) ready",
                    color = Color.White,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp
                )
                Text(
                    "Pick a target device below and tap Send",
                    color = Color(0xFFA7F3D0),
                    fontSize = 11.sp
                )
            }
            Button(
                onClick = onSend,
                colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
            ) {
                Icon(Icons.Default.Send, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Send", fontSize = 12.sp, color = BgDark, fontWeight = FontWeight.Bold)
            }
            IconButton(onClick = onDismiss) {
                Icon(Icons.Default.Close, contentDescription = "Dismiss", tint = Color.LightGray)
            }
        }
    }
}

@Composable
internal fun NearbyPeersSection(
    peers: List<PeerDevice>,
    targetIp: String,
    onTargetIpChange: (String) -> Unit,
    onSelectPeer: (PeerDevice) -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Nearby LAN Devices (${peers.size})",
            color = TextSecondary,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold
        )
        if (peers.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(CardDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                    .padding(14.dp)
            ) {
                Text(
                    "Scanning Wi-Fi / LAN for LanGuard PCs or Phones... You can also type an IP below.",
                    color = TextSecondary,
                    fontSize = 12.sp
                )
            }
        } else {
            LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                items(peers, key = { it.peerId }) { peer ->
                    val selected = targetIp == peer.ip
                    val isTv = peer.isTv()
                    val isAndroid = peer.hostname.equals("Android", ignoreCase = true)
                    Column(
                        modifier = Modifier
                            .width(184.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(if (selected) Emerald.copy(alpha = 0.16f) else CardDark)
                            .border(
                                if (selected) 1.5.dp else 1.dp,
                                if (selected) Emerald else CardBorder,
                                RoundedCornerShape(14.dp)
                            )
                            .clickable { onSelectPeer(peer) }
                            .padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(3.dp)
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(
                                when {
                                    isTv -> Icons.Default.Tv
                                    isAndroid -> Icons.Default.PhoneAndroid
                                    else -> Icons.Default.Computer
                                },
                                contentDescription = null,
                                tint = when {
                                    selected -> Emerald
                                    isTv -> Amber
                                    else -> Sky
                                },
                                modifier = Modifier.size(18.dp)
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(
                                peer.username,
                                color = Color.White,
                                fontWeight = FontWeight.Bold,
                                fontSize = 13.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f)
                            )
                            Spacer(Modifier.width(4.dp))
                            PeerDeviceBadge(peer = peer)
                        }
                        Text(
                            peer.ip,
                            color = TextLight,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 11.sp
                        )
                        Text(
                            if (peer.pingMs != null) "${peer.pingMs} ms • Ready" else "Online",
                            color = Emerald,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium
                        )
                    }
                }
            }
        }

        OutlinedTextField(
            value = targetIp,
            onValueChange = onTargetIpChange,
            label = { Text("Target Device IP", fontSize = 12.sp) },
            placeholder = { Text("e.g. 192.168.137.1", fontSize = 12.sp) },
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            modifier = Modifier.fillMaxWidth(),
            colors = darkTextFieldColors(focusedBorderColor = Emerald)
        )
    }
}

@Composable
internal fun PeerDeviceBadge(peer: PeerDevice) {
    val label = peer.deviceBadgeLabel()
    val accent = when (label) {
        "TV" -> Amber
        "Phone" -> Violet
        else -> Sky
    }
    Text(
        text = label,
        color = accent,
        fontSize = 9.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(accent.copy(alpha = 0.18f))
            .border(1.dp, accent.copy(alpha = 0.45f), RoundedCornerShape(4.dp))
            .padding(horizontal = 4.dp, vertical = 1.dp)
    )
}

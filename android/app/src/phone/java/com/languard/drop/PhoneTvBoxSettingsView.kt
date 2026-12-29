package com.languard.drop

import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

@Composable
internal fun PhoneTvBoxSettingsView(
    modifier: Modifier = Modifier,
    selfShareState: SelfShareState,
    peers: List<PeerDevice>,
    onStartSelfShare: () -> Unit,
    onStopSelfShare: () -> Unit,
    onCopyUrl: (String) -> Unit,
    onSendTvApkToPeer: (PeerDevice) -> Unit,
    onBack: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val tvState by TvApkCache.state.collectAsState()
    val cachedTvApk = remember(tvState.downloading, tvState.statusMessage, tvState.error) {
        TvApkCache.cachedTvApk(context)
    }
    val tvUrl = remember(selfShareState.url) { selfShareState.url?.let { "${it.trimEnd('/')}/tv" } }
    val tvQrBitmap = remember(tvUrl) { tvUrl?.let { SelfShareServer.generateQrBitmap(it, 480) } }
    val sortedPeers = remember(peers) {
        peers.sortedWith(compareByDescending<PeerDevice> { it.isTv() }.thenBy { it.username.lowercase() })
    }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(top = 12.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(10.dp))
                        .background(CardDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                        .clickable(onClick = onBack)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Emerald, modifier = Modifier.size(16.dp))
                    Text("Back to Settings", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
                }
                Spacer(Modifier.height(2.dp))
                Text("TV Box App", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 20.sp)
                Text(
                    "LanGuard TV (com.languard.drop.tv) • MXQ 4K & Android 5.0+ TV boxes",
                    color = TextSecondary,
                    fontSize = 12.sp
                )
            }
        }

        item {
            SettingsCard(
                title = "TV Box APK Cache",
                subtitle = "Download the Android 5.0+ TV APK once so QR /tv and peer sends work offline."
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(BgDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                        .padding(10.dp)
                ) {
                    Text(
                        text = if (cachedTvApk != null) "${cachedTvApk.name} (${formatBytes(cachedTvApk.length())})"
                        else "Not cached yet — download to enable /tv and sending",
                        color = if (cachedTvApk != null) Emerald else TextSecondary,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                if (tvState.downloading) {
                    LinearProgressIndicator(
                        progress = { (tvState.progressPct.coerceIn(0, 100)) / 100f },
                        modifier = Modifier.fillMaxWidth().height(5.dp).clip(CircleShape),
                        color = Amber,
                        trackColor = Color(0xFF1E293B)
                    )
                }
                val statusMsg = tvState.error ?: tvState.statusMessage
                if (!statusMsg.isNullOrBlank()) {
                    Text(statusMsg, color = if (tvState.error != null) Rose else Sky, fontSize = 11.sp)
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        enabled = !tvState.downloading,
                        onClick = { scope.launch { TvApkCache.downloadLatestTvApk(context) } },
                        colors = ButtonDefaults.buttonColors(containerColor = Amber),
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.weight(1f)
                    ) {
                        Icon(Icons.Default.Download, contentDescription = null, tint = BgDark, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(
                            when {
                                tvState.downloading -> "${tvState.progressPct}%"
                                cachedTvApk != null -> "Refresh TV APK"
                                else -> "Download TV APK"
                            },
                            color = BgDark,
                            fontWeight = FontWeight.Bold,
                            fontSize = 12.sp,
                            maxLines = 1
                        )
                    }
                    OutlinedButton(
                        enabled = !tvState.downloading,
                        onClick = { scope.launch { shareTvApkViaSystemSheet(context) } },
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Icon(Icons.Default.Share, contentDescription = null, tint = Sky, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Share TV APK", color = Color.White, fontSize = 12.sp, maxLines = 1)
                    }
                }
            }
        }

        item {
            SettingsCard(
                title = "TV Box QR Code (/tv)",
                subtitle = "Open this URL on your TV box browser to download LanGuard TV over Wi-Fi."
            ) {
                if (selfShareState.running && tvUrl != null) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(BgDark)
                            .border(1.dp, Amber.copy(alpha = 0.45f), RoundedCornerShape(12.dp))
                            .padding(14.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        if (tvQrBitmap != null) {
                            Box(modifier = Modifier.clip(RoundedCornerShape(12.dp)).background(Color.White).padding(10.dp)) {
                                Image(
                                    bitmap = tvQrBitmap.asImageBitmap(),
                                    contentDescription = "Scan to open LanGuard TV download page",
                                    modifier = Modifier.size(180.dp)
                                )
                            }
                        }
                        Text(
                            "Scan or type this address in your TV browser (same Wi-Fi):",
                            color = TextSecondary,
                            fontSize = 11.sp,
                            textAlign = TextAlign.Center
                        )
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .background(CardDark)
                                .border(1.dp, CardBorder, RoundedCornerShape(8.dp))
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = tvUrl,
                                color = Amber,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f)
                            )
                            IconButton(onClick = { onCopyUrl(tvUrl) }, modifier = Modifier.size(28.dp)) {
                                Icon(Icons.Default.ContentCopy, contentDescription = "Copy /tv URL", tint = Sky, modifier = Modifier.size(16.dp))
                            }
                        }
                    }
                    OutlinedButton(onClick = onStopSelfShare, shape = RoundedCornerShape(10.dp), modifier = Modifier.fillMaxWidth()) {
                        Icon(Icons.Default.Stop, contentDescription = null, tint = Rose, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Stop TV Share Server", color = Rose, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
                    }
                } else {
                    Button(
                        onClick = onStartSelfShare,
                        colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(Icons.Default.QrCode2, contentDescription = null, tint = BgDark, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Start TV Share Server & QR", color = BgDark, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                    }
                }
            }
        }

        item {
            Text(
                "Send TV APK to Peer (${sortedPeers.size})",
                color = TextSecondary,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold
            )
        }
        if (sortedPeers.isEmpty()) {
            item {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(CardDark)
                        .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                        .padding(16.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        "No nearby LAN peers discovered yet. Start LanGuard on a TV or phone on the same Wi-Fi.",
                        color = TextMuted,
                        fontSize = 12.sp,
                        textAlign = TextAlign.Center
                    )
                }
            }
        } else {
            items(sortedPeers, key = { it.peerId }) { peer ->
                TvPeerSendRow(peer = peer, enabled = !tvState.downloading, onSend = { onSendTvApkToPeer(peer) })
            }
        }

        item { CreatorWatermark() }
    }
}

@Composable
private fun TvPeerSendRow(peer: PeerDevice, enabled: Boolean, onSend: () -> Unit) {
    val isTv = peer.isTv()
    val accent = when (peer.deviceBadgeLabel()) {
        "TV" -> Amber
        "Phone" -> Violet
        else -> Sky
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(CardDark)
            .border(1.dp, if (isTv) Amber.copy(alpha = 0.45f) else CardBorder, RoundedCornerShape(12.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Icon(
            when {
                isTv -> Icons.Default.Tv
                peer.hostname.equals("Android", ignoreCase = true) -> Icons.Default.PhoneAndroid
                else -> Icons.Default.Computer
            },
            contentDescription = null,
            tint = accent,
            modifier = Modifier.size(20.dp)
        )
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    peer.username,
                    color = Color.White,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false)
                )
                PeerDeviceBadge(peer = peer)
            }
            Text(peer.ip, color = TextSecondary, fontFamily = FontFamily.Monospace, fontSize = 11.sp)
        }
        Button(
            enabled = enabled,
            onClick = onSend,
            colors = ButtonDefaults.buttonColors(containerColor = if (isTv) Amber else Emerald),
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
            shape = RoundedCornerShape(8.dp)
        ) {
            Icon(Icons.Default.Send, contentDescription = null, tint = BgDark, modifier = Modifier.size(14.dp))
            Spacer(Modifier.width(4.dp))
            Text("Send", color = BgDark, fontWeight = FontWeight.Bold, fontSize = 11.sp)
        }
    }
}

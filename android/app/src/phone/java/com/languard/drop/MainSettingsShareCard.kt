package com.languard.drop

import android.graphics.Bitmap
import androidx.compose.foundation.Image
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
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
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
internal fun SettingsUpdateControls() {
    val upd by GitHubUpdater.state.collectAsState()
    val ctx = LocalContext.current
    val updScope = rememberCoroutineScope()
    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        OutlinedButton(
            onClick = { updScope.launch { GitHubUpdater.checkForUpdates(silent = false) } }
        ) {
            Text(
                if (upd.checking) "Checking..." else "Check GitHub Updates",
                color = Sky,
                fontSize = 12.sp
            )
        }
        val av = upd.available
        if (av != null) {
            Button(
                onClick = {
                    if (!upd.downloading) {
                        updScope.launch { GitHubUpdater.downloadAndInstall(ctx) }
                    }
                },
                colors = ButtonDefaults.buttonColors(containerColor = Emerald)
            ) {
                Text(
                    if (upd.downloading) "Downloading ${upd.progressPct}%..." else "Install v${av.version}",
                    color = BgDark,
                    fontWeight = FontWeight.Bold,
                    fontSize = 12.sp
                )
            }
        }
    }
    val uMsg = upd.error ?: upd.statusMessage
    if (!uMsg.isNullOrBlank()) {
        Text(
            uMsg,
            color = if (upd.error != null) Rose else Emerald,
            fontSize = 11.sp
        )
    }
}

@Composable
internal fun SelfShareSettingsCard(
    selfShareState: SelfShareState,
    qrBitmap: Bitmap?,
    onStartSelfShare: () -> Unit,
    onStopSelfShare: () -> Unit,
    onCopySelfShareUrl: (String) -> Unit,
    onShareApkSystem: () -> Unit
) {
    SettingsCard(
        title = "Share LanGuard App (0 B Internet)",
        subtitle = "Send LanGuard Drop to friends who don't have it yet via QR Wi-Fi link or Bluetooth / Nearby."
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (selfShareState.running) {
                Button(
                    onClick = onStopSelfShare,
                    colors = ButtonDefaults.buttonColors(containerColor = Rose),
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Default.Stop, contentDescription = null, tint = Color.White, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Stop QR Share", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                }
            } else {
                Button(
                    onClick = onStartSelfShare,
                    colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(Icons.Default.QrCode2, contentDescription = null, tint = BgDark, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("QR Wi-Fi Link", color = BgDark, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                }
            }

            OutlinedButton(
                onClick = onShareApkSystem,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.weight(1f)
            ) {
                Icon(Icons.Default.Share, contentDescription = null, tint = Sky, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Share APK", color = Color.White, fontSize = 12.sp)
            }
        }

        if (selfShareState.running && selfShareState.url != null) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(BgDark)
                    .border(1.dp, Emerald.copy(alpha = 0.45f), RoundedCornerShape(12.dp))
                    .padding(14.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                if (qrBitmap != null) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color.White)
                            .padding(10.dp)
                    ) {
                        Image(
                            bitmap = qrBitmap.asImageBitmap(),
                            contentDescription = "Scan to download LanGuard Drop APK",
                            modifier = Modifier.size(180.dp)
                        )
                    }
                }
                Text(
                    "Scan with any phone camera on the same Wi-Fi or open:",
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
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(
                        text = selfShareState.url,
                        color = Emerald,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(
                        onClick = { onCopySelfShareUrl(selfShareState.url) },
                        modifier = Modifier.size(28.dp)
                    ) {
                        Icon(Icons.Default.ContentCopy, contentDescription = "Copy URL", tint = Sky, modifier = Modifier.size(16.dp))
                    }
                }
            }
        }
    }
}

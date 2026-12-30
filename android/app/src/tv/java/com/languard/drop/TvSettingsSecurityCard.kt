package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.filled.Speed
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun TvSettingsSecurityCard(
    settings: AppSettingsData,
    onSpeedCapChange: (Int?) -> Unit,
    onCompressionModeChange: (String) -> Unit,
    onLegacyPlaintextChange: (Boolean) -> Unit
) {
    val context = LocalContext.current
    var identity by remember { mutableStateOf<LanTlsManager.IdentitySummary?>(null) }

    LaunchedEffect(Unit) {
        identity = withContext(Dispatchers.IO) {
            try {
                LanTlsManager.getPairingSummary(context)
            } catch (_: Exception) {
                null
            }
        }
    }

    val speedOptions = remember {
        listOf<Pair<Int?, String>>(
            null to "Unlimited",
            5 to "5 MB/s",
            10 to "10 MB/s",
            25 to "25 MB/s",
            50 to "50 MB/s"
        )
    }
    val compressionAuto = !settings.compressionMode.equals("off", ignoreCase = true)

    TvSectionCard(
        title = "Transfer & TLS Security",
        subtitle = "Bandwidth cap, smart deflate compression, and encrypted LAN pairing."
    ) {
        // Speed Cap
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Icon(Icons.Default.Speed, contentDescription = null, tint = Sky, modifier = Modifier.size(18.dp))
            Text("Speed Cap", color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            speedOptions.forEach { (capMbps, label) ->
                val selected = settings.maxTransferMbps == capMbps
                TvFocusableCard(
                    modifier = Modifier.weight(1f),
                    accent = Emerald,
                    baseColor = if (selected) Emerald.copy(alpha = 0.16f) else BgDark,
                    selected = selected,
                    cornerRadius = 10.dp,
                    focusScale = 1.03f,
                    onClick = { onSpeedCapChange(capMbps) }
                ) { isFocused ->
                    Text(
                        text = label,
                        color = if (selected || isFocused) Color.White else TextSecondary,
                        fontSize = 13.sp,
                        fontWeight = if (selected || isFocused) FontWeight.Bold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .align(Alignment.Center)
                            .padding(horizontal = 8.dp, vertical = 11.dp)
                    )
                }
            }
        }

        // Compression toggle
        TvToggleCard(
            title = "Smart Compression (${if (compressionAuto) "Auto" else "Off"})",
            subtitle = "Compresses compressible files over LAN; skips videos, images, APKs, and archives.",
            checked = compressionAuto,
            onToggle = { onCompressionModeChange(if (compressionAuto) "off" else "auto") }
        )

        // Legacy plaintext peers toggle
        TvToggleCard(
            title = "Allow Legacy Plaintext Peers",
            subtitle = "Keep ON to communicate with older LanGuard devices on port 45457 without TLS.",
            checked = settings.allowLegacyPlaintext,
            onToggle = { onLegacyPlaintextChange(!settings.allowLegacyPlaintext) }
        )

        // Pairing identity readout
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .background(BgDark)
                .border(1.dp, Emerald.copy(alpha = 0.38f), RoundedCornerShape(12.dp))
                .padding(horizontal = 14.dp, vertical = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(Icons.Default.Security, contentDescription = null, tint = Emerald, modifier = Modifier.size(26.dp))
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    text = "TLS Certificate Fingerprint (Port ${LanTlsManager.TLS_DROP_PORT})",
                    color = TextLight,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold
                )
                val fpShort = identity?.fingerprint
                    ?.take(16)
                    ?.uppercase()
                    ?.chunked(4)
                    ?.joinToString(" ")
                    ?: "Initializing..."
                Text(
                    text = fpShort,
                    color = TextSecondary,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Column(horizontalAlignment = Alignment.End) {
                Text("Pairing Code", color = TextMuted, fontSize = 11.sp)
                Text(
                    text = identity?.pairingCode ?: "----",
                    color = Emerald,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold
                )
            }
        }
    }
}

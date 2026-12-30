package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
internal fun PhoneTransferSettingsCard(settings: AppSettingsData) {
    val context = LocalContext.current
    val settingsStore = remember(context) {
        (context.applicationContext as? LanGuardApp)?.settingsStore
    }
    var tlsLoading by remember { mutableStateOf(true) }
    var tlsSummary by remember { mutableStateOf<LanTlsManager.IdentitySummary?>(null) }

    LaunchedEffect(context) {
        val cachedCode = LanTlsManager.pairingCode
        val cachedFp = LanTlsManager.fingerprint
        if (cachedCode != null && cachedFp != null) {
            tlsSummary = LanTlsManager.IdentitySummary(cachedFp, cachedCode)
            tlsLoading = false
        } else {
            tlsSummary = withContext(Dispatchers.IO) {
                LanTlsManager.getPairingSummary(context.applicationContext)
            }
            tlsLoading = false
        }
    }

    SettingsCard(
        title = "Transfer & Security",
        subtitle = "Speed cap, smart compression, and encrypted LAN TLS pairing."
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Speed Cap", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(null to "Unlimited", 5 to "5 MB/s", 10 to "10 MB/s").forEach { (mbps, label) ->
                    TransferFilterChip(
                        modifier = Modifier.weight(1f),
                        label = label,
                        selected = settings.maxTransferMbps == mbps,
                        accent = Emerald,
                        onClick = { settingsStore?.update { it.copy(maxTransferMbps = mbps) } }
                    )
                }
            }
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(25 to "25 MB/s", 50 to "50 MB/s").forEach { (mbps, label) ->
                    TransferFilterChip(
                        modifier = Modifier.weight(1f),
                        label = label,
                        selected = settings.maxTransferMbps == mbps,
                        accent = Emerald,
                        onClick = { settingsStore?.update { it.copy(maxTransferMbps = mbps) } }
                    )
                }
            }
        }

        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Compression", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf("auto" to "Auto (Smart)", "off" to "Off").forEach { (mode, label) ->
                    TransferFilterChip(
                        modifier = Modifier.weight(1f),
                        label = label,
                        selected = settings.compressionMode == mode,
                        accent = Sky,
                        onClick = { settingsStore?.update { it.copy(compressionMode = mode) } }
                    )
                }
            }
        }

        SettingsToggleRow(
            title = "Allow Legacy Plaintext Peers",
            subtitle = "Accept older unencrypted LAN peers on port 45457.",
            checked = settings.allowLegacyPlaintext,
            onCheckedChange = { enabled ->
                settingsStore?.update { it.copy(allowLegacyPlaintext = enabled) }
            }
        )

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .background(BgDark)
                .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                .padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Text("This Device TLS Identity", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
            val summary = tlsSummary
            when {
                summary != null -> {
                    val shortFp = if (summary.fingerprint.length > 20) {
                        "${summary.fingerprint.take(20)}…"
                    } else {
                        summary.fingerprint
                    }
                    Text(
                        text = "Pairing Code: ${summary.pairingCode}",
                        color = Emerald,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Bold,
                        fontSize = 13.sp
                    )
                    Text(
                        text = "Fingerprint: $shortFp",
                        color = TextSecondary,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                tlsLoading -> {
                    Text("Initializing LAN TLS identity…", color = TextSecondary, fontSize = 11.sp)
                }
                else -> {
                    Text("LAN TLS identity unavailable on this device.", color = TextMuted, fontSize = 11.sp)
                }
            }
        }
    }
}

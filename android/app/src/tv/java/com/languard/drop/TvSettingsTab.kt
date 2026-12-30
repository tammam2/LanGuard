package com.languard.drop

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Save
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.SystemUpdate
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

@Composable
internal fun TvSettingsTab(
    settings: AppSettingsData,
    selfShareState: SelfShareState,
    onStartSelfShare: () -> Unit,
    onStopSelfShare: () -> Unit,
    onCopyUrl: (String) -> Unit,
    onSaveDeviceName: (String) -> Unit,
    onReceivePolicyChange: (String) -> Unit,
    onDuplicatePolicyChange: (String) -> Unit,
    onAutoSortChange: (Boolean) -> Unit,
    onKeepScreenAwakeChange: (Boolean) -> Unit,
    onSpeedCapChange: (Int?) -> Unit,
    onCompressionModeChange: (String) -> Unit,
    onLegacyPlaintextChange: (Boolean) -> Unit,
    onExitClick: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val updateState by GitHubUpdater.state.collectAsState()
    var nameDraft by remember(settings.deviceName) { mutableStateOf(settings.deviceName) }
    val shareUrl = selfShareState.url
    val qrBitmap = remember(shareUrl) {
        shareUrl?.let { SelfShareServer.generateQrBitmap(it, 480) }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("Settings", color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                Text("LanGuard TV v$APP_VERSION • Receive folder: ${settings.receiveFolderLabel}", color = TextSecondary, fontSize = 13.sp)
            }
        }

        item {
            TvSectionCard("TV App Updates (GitHub)", "Checks GitHub releases for LanGuard-TV-v*.apk updates.") {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    TvActionButton(
                        label = if (updateState.checking) "Checking..." else "Check Updates",
                        icon = Icons.Default.SystemUpdate,
                        accent = Sky,
                        filled = false,
                        enabled = !updateState.checking,
                        onClick = { scope.launch { GitHubUpdater.checkForUpdates(silent = false) } }
                    )
                    val available = updateState.available
                    if (available != null) {
                        TvActionButton(
                            label = if (updateState.downloading) "Downloading ${updateState.progressPct}%..." else "Install v${available.version}",
                            accent = Emerald,
                            filled = true,
                            enabled = !updateState.downloading,
                            onClick = { scope.launch { GitHubUpdater.downloadAndInstall(context) } }
                        )
                    }
                }
                val msg = updateState.error ?: updateState.statusMessage
                if (!msg.isNullOrBlank()) {
                    Text(msg, color = if (updateState.error != null) Rose else Emerald, fontSize = 13.sp)
                }
            }
        }

        item {
            TvSectionCard("Share LanGuard TV (QR Wi-Fi Link)", "Host this TV APK directly over your local Wi-Fi (0 B Internet).") {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (selfShareState.running) {
                        TvActionButton("Stop QR Share", icon = Icons.Default.Stop, accent = Rose, filled = true, onClick = onStopSelfShare)
                        if (shareUrl != null) {
                            TvActionButton("Copy URL", icon = Icons.Default.ContentCopy, accent = Sky, filled = false) { onCopyUrl(shareUrl) }
                        }
                    } else {
                        TvActionButton("Start QR Share", icon = Icons.Default.QrCode2, accent = Emerald, filled = true, onClick = onStartSelfShare)
                    }
                }
                if (selfShareState.running && shareUrl != null) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(14.dp))
                            .background(BgDark)
                            .border(1.dp, Emerald.copy(alpha = 0.45f), RoundedCornerShape(14.dp))
                            .padding(16.dp),
                        horizontalArrangement = Arrangement.spacedBy(20.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        if (qrBitmap != null) {
                            Box(modifier = Modifier.clip(RoundedCornerShape(12.dp)).background(Color.White).padding(10.dp)) {
                                Image(bitmap = qrBitmap.asImageBitmap(), contentDescription = "Scan to download LanGuard TV APK", modifier = Modifier.size(180.dp))
                            }
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("Scan from a phone or open on another TV browser:", color = TextLight, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                            Text(shareUrl, color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                            Text(selfShareState.filename, color = TextMuted, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
                        }
                    }
                }
            }
        }

        item {
            TvSectionCard("Device Name", "Shown to nearby phones and PCs on the local network.") {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = nameDraft,
                        onValueChange = { nameDraft = it },
                        singleLine = true,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.weight(1f),
                        colors = tvTextFieldColors(focusedBorderColor = Emerald)
                    )
                    TvActionButton(
                        label = "Save Name",
                        icon = Icons.Default.Save,
                        accent = Emerald,
                        filled = true,
                        enabled = nameDraft.isNotBlank() && nameDraft.trim() != settings.deviceName,
                        onClick = { onSaveDeviceName(nameDraft.trim()) }
                    )
                }
            }
        }

        item {
            TvSectionCard("Incoming Transfer Policy", "Choose whether incoming files require pressing Accept on your remote.") {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    listOf(
                        Triple("always_ask", "Always Ask", "Prompt on every transfer"),
                        Triple("auto_trusted", "Auto Trusted", "Trust 5-min senders"),
                        Triple("auto_all", "Auto-Accept All", "Accept instantly")
                    ).forEach { (id, title, desc) ->
                        TvChoiceCard(title, desc, settings.receivePolicy == id, Modifier.weight(1f)) { onReceivePolicyChange(id) }
                    }
                }
            }
        }

        item {
            TvSectionCard("Duplicate File Handling", "Behavior when an incoming filename already exists.") {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvChoiceCard("Auto-Rename", "Keep both (file (1).mp4)", settings.duplicatePolicy == "auto_rename", Modifier.weight(1f)) { onDuplicatePolicyChange("auto_rename") }
                    TvChoiceCard("Overwrite", "Replace existing file", settings.duplicatePolicy == "overwrite", Modifier.weight(1f)) { onDuplicatePolicyChange("overwrite") }
                }
            }
        }

        item {
            TvSettingsSecurityCard(
                settings = settings,
                onSpeedCapChange = onSpeedCapChange,
                onCompressionModeChange = onCompressionModeChange,
                onLegacyPlaintextChange = onLegacyPlaintextChange
            )
        }

        item {
            TvSectionCard("Behavior & Power") {
                TvToggleCard("Auto-Sort into Subfolders", "Organize single files into Images/, Videos/, APKs/, Files/.", settings.autoSortSubfolders) {
                    onAutoSortChange(!settings.autoSortSubfolders)
                }
                TvToggleCard("Keep Screen Awake", "Prevents TV sleep or Wi-Fi throttling during big transfers.", settings.keepScreenAwake) {
                    onKeepScreenAwakeChange(!settings.keepScreenAwake)
                }
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Text("by Tammam Jahjah", color = TextMuted.copy(alpha = 0.6f), fontSize = 12.sp)
                    TvActionButton("Exit LanGuard TV", icon = Icons.Default.PowerSettingsNew, accent = Rose, filled = false, onClick = onExitClick)
                }
            }
        }
    }
}

@Composable
private fun TvChoiceCard(
    title: String,
    subtitle: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    TvFocusableCard(modifier = modifier, baseColor = BgDark, selected = selected, cornerRadius = 12.dp, onClick = onClick) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(title, color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(subtitle, color = TextSecondary, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (selected) Icon(Icons.Default.Check, contentDescription = null, tint = Emerald, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
internal fun TvToggleCard(
    title: String,
    subtitle: String,
    checked: Boolean,
    onToggle: () -> Unit
) {
    TvFocusableCard(modifier = Modifier.fillMaxWidth(), baseColor = BgDark, selected = checked, cornerRadius = 12.dp, focusScale = 1.02f, onClick = onToggle) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(title, color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                Text(subtitle, color = TextSecondary, fontSize = 12.sp)
            }
            Text(
                text = if (checked) "ON" else "OFF",
                color = if (checked) BgDark else TextSecondary,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(if (checked) Emerald else CardElevated)
                    .padding(horizontal = 12.dp, vertical = 4.dp)
            )
        }
    }
}

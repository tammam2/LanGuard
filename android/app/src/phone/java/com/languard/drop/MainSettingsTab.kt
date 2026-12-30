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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
internal fun SettingsTabContent(
    modifier: Modifier = Modifier,
    settings: AppSettingsData,
    selfShareState: SelfShareState,
    onStartSelfShare: () -> Unit,
    onStopSelfShare: () -> Unit,
    onCopySelfShareUrl: (String) -> Unit,
    onShareApkSystem: () -> Unit,
    onSaveDeviceName: (String) -> Unit,
    onPickReceiveFolder: () -> Unit,
    onResetReceiveFolder: () -> Unit,
    onReceivePolicyChange: (String) -> Unit,
    onDuplicatePolicyChange: (String) -> Unit,
    onAutoSortChange: (Boolean) -> Unit,
    onKeepScreenAwakeChange: (Boolean) -> Unit,
    peers: List<PeerDevice> = emptyList(),
    onSendTvApkToPeer: (PeerDevice) -> Unit = {}
) {
    var showTvBoxView by remember { mutableStateOf(false) }
    var nameDraft by remember(settings.deviceName) { mutableStateOf(settings.deviceName) }
    val qrBitmap = remember(selfShareState.url) {
        selfShareState.url?.let { SelfShareServer.generateQrBitmap(it, 480) }
    }

    if (showTvBoxView) {
        PhoneTvBoxSettingsView(
            modifier = modifier,
            selfShareState = selfShareState,
            peers = peers,
            onStartSelfShare = onStartSelfShare,
            onStopSelfShare = onStopSelfShare,
            onCopyUrl = onCopySelfShareUrl,
            onSendTvApkToPeer = onSendTvApkToPeer,
            onBack = { showTvBoxView = false }
        )
        return
    }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(top = 12.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    "Settings",
                    color = Color.White,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp
                )
                Text(
                    "LanGuard Drop v$APP_VERSION • Saved permanently on device",
                    color = TextSecondary,
                    fontSize = 12.sp
                )
                Spacer(Modifier.height(8.dp))
                SettingsUpdateControls()
            }
        }

        // SHARE LANGUARD APP TO FRIENDS WITHOUT IT
        item {
            SelfShareSettingsCard(
                selfShareState = selfShareState,
                qrBitmap = qrBitmap,
                onStartSelfShare = onStartSelfShare,
                onStopSelfShare = onStopSelfShare,
                onCopySelfShareUrl = onCopySelfShareUrl,
                onShareApkSystem = onShareApkSystem
            )
        }

        // TV Box App Sub-View Entry
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(CardDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                    .clickable { showTvBoxView = true }
                    .padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(Amber.copy(alpha = 0.16f)),
                    contentAlignment = Alignment.Center
                ) {
                    Icon(Icons.Default.Tv, contentDescription = null, tint = Amber, modifier = Modifier.size(20.dp))
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text("TV Box App", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                    Text("Cache TV APK, QR code & send to TV", color = TextSecondary, fontSize = 11.sp)
                }
                Icon(Icons.Default.ChevronRight, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(20.dp))
            }
        }

        // Custom Device Name
        item {
            SettingsCard(
                title = "Custom Device Name",
                subtitle = "Shown to nearby PCs and phones on LAN discovery & sender badges."
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    OutlinedTextField(
                        value = nameDraft,
                        onValueChange = { nameDraft = it },
                        singleLine = true,
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.weight(1f),
                        colors = darkTextFieldColors(focusedBorderColor = Emerald)
                    )
                    Button(
                        enabled = nameDraft.isNotBlank() && nameDraft.trim() != settings.deviceName,
                        onClick = { onSaveDeviceName(nameDraft.trim()) },
                        colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text("Save", color = BgDark, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                    }
                }
            }
        }

        // Default Receive Folder
        item {
            SettingsCard(
                title = "Default Receive Folder",
                subtitle = "Choose any folder on internal storage or SD card for received drops."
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
                        settings.receiveFolderLabel,
                        color = Emerald,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Button(
                        onClick = onPickReceiveFolder,
                        colors = ButtonDefaults.buttonColors(containerColor = CardElevated),
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.weight(1f)
                    ) {
                        Icon(Icons.Default.FolderOpen, contentDescription = null, tint = Amber, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Change Folder", color = Color.White, fontSize = 12.sp)
                    }
                    OutlinedButton(
                        onClick = onResetReceiveFolder,
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Icon(Icons.Default.RestartAlt, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Reset", color = TextLight, fontSize = 12.sp)
                    }
                }
            }
        }

        // Receive Policy
        item {
            SettingsCard(
                title = "Incoming Transfer Policy",
                subtitle = "Control whether incoming files prompt for Allow / Reject."
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(
                        Triple("always_ask", "Always Ask", "Prompt Allow / Reject for every transfer"),
                        Triple("auto_trusted", "Auto-Accept Trusted", "Auto-accept 5-min trusted senders; ask others"),
                        Triple("auto_all", "Auto-Accept All", "Accept all LAN transfers immediately")
                    ).forEach { (id, title, desc) ->
                        SettingsOptionRow(
                            title = title,
                            subtitle = desc,
                            selected = settings.receivePolicy == id,
                            onClick = { onReceivePolicyChange(id) }
                        )
                    }
                }
            }
        }

        // Duplicate Handling
        item {
            SettingsCard(
                title = "Duplicate File Handling",
                subtitle = "What to do when a file with the same name already exists."
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    SettingsOptionRow(
                        modifier = Modifier.weight(1f),
                        title = "Auto-Rename",
                        subtitle = "file (1).mp4",
                        selected = settings.duplicatePolicy == "auto_rename",
                        onClick = { onDuplicatePolicyChange("auto_rename") }
                    )
                    SettingsOptionRow(
                        modifier = Modifier.weight(1f),
                        title = "Overwrite",
                        subtitle = "Replace existing",
                        selected = settings.duplicatePolicy == "overwrite",
                        onClick = { onDuplicatePolicyChange("overwrite") }
                    )
                }
            }
        }

        // Auto-Sort Subfolders + Keep Screen Awake
        item {
            SettingsCard(
                title = "Organization & Transfer Power",
                subtitle = "Keep files organized and prevent Wi-Fi sleep on large game transfers."
            ) {
                SettingsToggleRow(
                    title = "Auto-Sort into Subfolders",
                    subtitle = "Sort single files into Images/, Videos/, APKs/, Files/. Folders stay intact.",
                    checked = settings.autoSortSubfolders,
                    onCheckedChange = onAutoSortChange
                )
                SettingsToggleRow(
                    title = "Keep Screen Awake",
                    subtitle = "Prevents Android from dimming or throttling Wi-Fi during big transfers.",
                    checked = settings.keepScreenAwake,
                    onCheckedChange = onKeepScreenAwakeChange
                )
            }
        }

        // Transfer Speed Cap, Compression & LAN TLS Security
        item {
            PhoneTransferSettingsCard(settings = settings)
        }

        // SUBTLE CREATOR WATERMARK
        item {
            CreatorWatermark()
        }
    }
}

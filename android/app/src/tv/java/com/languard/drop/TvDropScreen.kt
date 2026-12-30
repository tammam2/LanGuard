package com.languard.drop

import android.app.Activity
import android.net.Uri
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

private enum class TvPeerPickerMode { SHARED, FILES, TEXT }

@Composable
fun TvDropScreen(
    settingsStore: SettingsStore,
    discovery: LanDiscoveryEngine,
    fileDrop: FileDropEngine,
    selfShare: SelfShareServer,
    pendingSharedUrisFlow: MutableStateFlow<List<Uri>>,
    onClearShared: () -> Unit,
    splashVisible: Boolean
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val settings by settingsStore.settings.collectAsState()
    val localIp by discovery.localIp.collectAsState()
    val peers by discovery.peers.collectAsState()
    val transfers by fileDrop.transfers.collectAsState()
    val pendingIncoming by fileDrop.pendingIncoming.collectAsState()
    val pendingShared by pendingSharedUrisFlow.collectAsState()
    val selfShareState by selfShare.state.collectAsState()
    val updateState by GitHubUpdater.state.collectAsState()

    var currentTab by remember { mutableStateOf(TvNavTab.DROP) }
    var targetIp by remember { mutableStateOf("") }
    var targetName by remember { mutableStateOf("") }
    var showSendTextDialog by remember { mutableStateOf(false) }
    var peerPickerMode by remember { mutableStateOf<TvPeerPickerMode?>(null) }
    var lastBackPressMs by remember { mutableLongStateOf(0L) }
    val initialNavFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) { GitHubUpdater.checkForUpdates(silent = true) }

    LaunchedEffect(splashVisible) {
        if (!splashVisible) {
            delay(60)
            try { initialNavFocus.requestFocus() } catch (_: Exception) {}
        }
    }
    DisposableEffect(settings.keepScreenAwake) {
        val win = (context as? Activity)?.window
        if (settings.keepScreenAwake) win?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else win?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { win?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
    LaunchedEffect(peers) {
        if (targetIp.isBlank() && peers.isNotEmpty()) {
            targetIp = peers.first().ip; targetName = peers.first().username
        }
    }

    fun currentTarget(): Pair<String, String>? {
        val ip = targetIp.trim()
        if (ip.isEmpty()) return null
        val name = peers.find { it.ip == ip }?.username ?: targetName.ifBlank { ip }
        return ip to name
    }

    val filesPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            val target = currentTarget()
            if (target == null) {
                Toast.makeText(context, "Select a LAN device first", Toast.LENGTH_SHORT).show()
            } else {
                scope.launch { fileDrop.sendUris(target.first, target.second, uris) }
                currentTab = TvNavTab.TRANSFERS
            }
        }
    }

    fun launchSafeFilePicker() {
        try {
            filesPicker.launch(arrayOf("*/*"))
        } catch (_: Exception) {
            Toast.makeText(context, "No file picker on this TV box. Send from Phone or PC.", Toast.LENGTH_LONG).show()
        }
    }

    val anyDialogOpen = pendingIncoming.isNotEmpty() || showSendTextDialog || peerPickerMode != null
    BackHandler(enabled = !anyDialogOpen) {
        if (currentTab != TvNavTab.DROP) currentTab = TvNavTab.DROP
        else {
            val now = System.currentTimeMillis()
            if (now - lastBackPressMs < 2500L) LanGuardDropService.stopAndExit(context)
            else {
                lastBackPressMs = now
                Toast.makeText(context, "Press Back again to exit LanGuard TV", Toast.LENGTH_SHORT).show()
            }
        }
    }

    val activeIncoming = pendingIncoming.firstOrNull()
    if (activeIncoming != null) {
        TvIncomingDialog(activeIncoming) { id, accept, trust5m ->
            fileDrop.respondToIncoming(id, accept = accept, trustSender5Min = trust5m)
            if (accept) currentTab = TvNavTab.TRANSFERS
        }
    }

    if (showSendTextDialog) {
        val target = currentTarget()
        TvSendTextDialog(
            targetLabel = target?.let { "${it.second} (${it.first})" } ?: "No device selected",
            initialText = "",
            onDismiss = { showSendTextDialog = false },
            onPasteClipboard = { readTextFromClipboard(context) },
            onSend = { text ->
                showSendTextDialog = false
                if (target != null) {
                    scope.launch { fileDrop.sendText(target.first, target.second, text) }
                    currentTab = TvNavTab.TRANSFERS
                }
            }
        )
    }

    val picker = peerPickerMode
    if (picker != null) {
        val title = when (picker) {
            TvPeerPickerMode.SHARED -> "Send ${pendingShared.size} Shared Item(s) To..."
            TvPeerPickerMode.FILES -> "Select Target Device for Files"
            TvPeerPickerMode.TEXT -> "Select Target Device for Text"
        }
        TvPeerPickerDialog(
            title = title,
            peers = peers,
            selectedIp = targetIp,
            onDismiss = { peerPickerMode = null },
            onPickPeer = { peer ->
                peerPickerMode = null
                targetIp = peer.ip
                targetName = peer.username
                when (picker) {
                    TvPeerPickerMode.SHARED -> {
                        val toSend = pendingShared.toList()
                        onClearShared()
                        scope.launch { fileDrop.sendUris(peer.ip, peer.username, toSend) }
                        currentTab = TvNavTab.TRANSFERS
                    }
                    TvPeerPickerMode.FILES -> launchSafeFilePicker()
                    TvPeerPickerMode.TEXT -> showSendTextDialog = true
                }
            }
        )
    }

    val activeTransferCount = transfers.count {
        it.status == "transferring" || it.status == "connecting" || it.status == "waiting_approval" || it.status == "paused"
    }
    Row(modifier = Modifier.fillMaxSize().background(BgDark)) {
        TvNavigationRail(currentTab, localIp, settings.deviceName, activeTransferCount, initialNavFocus, { currentTab = it }) {
            LanGuardDropService.stopAndExit(context)
        }

        Box(modifier = Modifier.weight(1f).fillMaxHeight().padding(horizontal = 24.dp, vertical = 18.dp)) {
            when (currentTab) {
                TvNavTab.DROP -> TvDropTab(
                    settings = settings,
                    localIp = localIp,
                    peers = peers,
                    transfers = transfers,
                    selectedIp = targetIp,
                    pendingSharedCount = pendingShared.size,
                    updateAvailableVersion = updateState.available?.version,
                    onSelectPeer = { peer ->
                        targetIp = peer.ip
                        targetName = peer.username
                        Toast.makeText(context, "Selected ${peer.username}", Toast.LENGTH_SHORT).show()
                    },
                    onSendTextClick = { if (currentTarget() != null) showSendTextDialog = true else peerPickerMode = TvPeerPickerMode.TEXT },
                    onPickFileClick = { if (currentTarget() != null) launchSafeFilePicker() else peerPickerMode = TvPeerPickerMode.FILES },
                    onSendAppsClick = { currentTab = TvNavTab.APPS },
                    onRefreshClick = {
                        discovery.refreshNow()
                        Toast.makeText(context, "Scanning LAN...", Toast.LENGTH_SHORT).show()
                    },
                    onSendPendingShared = {
                        val target = currentTarget()
                        if (target != null) {
                            val toSend = pendingShared.toList()
                            onClearShared()
                            scope.launch { fileDrop.sendUris(target.first, target.second, toSend) }
                            currentTab = TvNavTab.TRANSFERS
                        } else {
                            peerPickerMode = TvPeerPickerMode.SHARED
                        }
                    },
                    onClearShared = onClearShared,
                    onViewTransfersClick = { currentTab = TvNavTab.TRANSFERS },
                    onOpenUpdateSettings = { currentTab = TvNavTab.SETTINGS }
                )

                TvNavTab.TRANSFERS -> TvTransfersTab(
                    transfers = transfers,
                    scope = scope,
                    onCancel = { fileDrop.cancelTransfer(it) },
                    onTogglePause = { fileDrop.togglePause(it) },
                    onRetry = { id -> scope.launch { fileDrop.retryTransfer(id) } },
                    onClearHistory = { fileDrop.clearHistory() }
                )

                TvNavTab.APPS -> TvAppsTab(peers = peers, selectedIp = targetIp) { peer, app ->
                    targetIp = peer.ip
                    targetName = peer.username
                    scope.launch { fileDrop.sendInstalledApp(peer.ip, peer.username, app) }
                    Toast.makeText(context, "Sending ${app.label} to ${peer.username}", Toast.LENGTH_SHORT).show()
                    currentTab = TvNavTab.TRANSFERS
                }

                TvNavTab.SETTINGS -> TvSettingsTab(
                    settings = settings,
                    selfShareState = selfShareState,
                    onStartSelfShare = { selfShare.start(localIp) },
                    onStopSelfShare = { selfShare.stop() },
                    onCopyUrl = { copyTextToClipboard(context, it) },
                    onSaveDeviceName = { newName ->
                        settingsStore.update { it.copy(deviceName = newName) }
                        discovery.refreshNow()
                        Toast.makeText(context, "Device name saved: $newName", Toast.LENGTH_SHORT).show()
                    },
                    onReceivePolicyChange = { p -> settingsStore.update { it.copy(receivePolicy = p) } },
                    onDuplicatePolicyChange = { d -> settingsStore.update { it.copy(duplicatePolicy = d) } },
                    onAutoSortChange = { enabled -> settingsStore.update { it.copy(autoSortSubfolders = enabled) } },
                    onKeepScreenAwakeChange = { enabled -> settingsStore.update { it.copy(keepScreenAwake = enabled) } },
                    onSpeedCapChange = { cap -> settingsStore.update { it.copy(maxTransferMbps = cap) } },
                    onCompressionModeChange = { mode -> settingsStore.update { it.copy(compressionMode = mode) } },
                    onLegacyPlaintextChange = { allow -> settingsStore.update { it.copy(allowLegacyPlaintext = allow) } },
                    onExitClick = { LanGuardDropService.stopAndExit(context) }
                )
            }
        }
    }
}

@Composable
private fun TvNavigationRail(
    currentTab: TvNavTab,
    localIp: String,
    deviceName: String,
    activeTransferCount: Int,
    initialNavFocus: FocusRequester,
    onSelectTab: (TvNavTab) -> Unit,
    onExitClick: () -> Unit
) {
    Column(
        modifier = Modifier
            .width(224.dp)
            .fillMaxHeight()
            .background(CardDark)
            .border(1.dp, CardBorder)
            .padding(horizontal = 14.dp, vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(BgDark)
                    .border(1.dp, Emerald.copy(alpha = 0.45f), RoundedCornerShape(10.dp))
                    .padding(4.dp),
                contentAlignment = Alignment.Center
            ) {
                Image(painter = painterResource(id = R.drawable.ic_launcher_foreground), contentDescription = "LanGuard TV", modifier = Modifier.fillMaxSize())
            }
            Spacer(Modifier.width(10.dp))
            Column {
                Text("LanGuard TV", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                Text("v$APP_VERSION", color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 11.sp)
            }
        }

        Spacer(Modifier.height(6.dp))
        TvNavRailItem("Drop", Icons.Default.SwapHoriz, currentTab == TvNavTab.DROP, focusRequester = initialNavFocus) { onSelectTab(TvNavTab.DROP) }
        TvNavRailItem("Transfers", Icons.Default.SwapVert, currentTab == TvNavTab.TRANSFERS, badgeCount = activeTransferCount, accent = Sky) { onSelectTab(TvNavTab.TRANSFERS) }
        TvNavRailItem("Apps", Icons.Default.Apps, currentTab == TvNavTab.APPS, accent = Violet) { onSelectTab(TvNavTab.APPS) }
        TvNavRailItem("Settings", Icons.Default.Settings, currentTab == TvNavTab.SETTINGS, accent = Amber) { onSelectTab(TvNavTab.SETTINGS) }

        Spacer(Modifier.weight(1f))
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .background(BgDark)
                .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val dotColor = if (localIp.contains("No Wi-Fi") || localIp.contains("Detecting")) Amber else Emerald
                Box(modifier = Modifier.size(8.dp).clip(CircleShape).background(dotColor))
                Spacer(Modifier.width(7.dp))
                Text(localIp, color = Emerald, fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Text(deviceName, color = TextSecondary, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        TvActionButton(label = "Exit", icon = Icons.Default.PowerSettingsNew, accent = Rose, filled = false, modifier = Modifier.fillMaxWidth(), onClick = onExitClick)
    }
}

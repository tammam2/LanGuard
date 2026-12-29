package com.languard.drop

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LanGuardDropScreen(
    settingsStore: SettingsStore,
    discovery: LanDiscoveryEngine,
    fileDrop: FileDropEngine,
    selfShare: SelfShareServer,
    pendingSharedUrisFlow: MutableStateFlow<List<Uri>>,
    onClearShared: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val settings by settingsStore.settings.collectAsState()
    val localIp by discovery.localIp.collectAsState()
    val peers by discovery.peers.collectAsState()
    val transfers by fileDrop.transfers.collectAsState()
    val updateState by GitHubUpdater.state.collectAsState()
    LaunchedEffect(Unit) {
        GitHubUpdater.checkForUpdates(silent = true)
    }
    val pendingIncoming by fileDrop.pendingIncoming.collectAsState()
    val pendingShared by pendingSharedUrisFlow.collectAsState()
    val selfShareState by selfShare.state.collectAsState()

    var mainTab by remember { mutableStateOf(MainTab.DROP) }
    var targetIp by remember { mutableStateOf("") }
    var targetName by remember { mutableStateOf("") }
    var showAppPicker by remember { mutableStateOf(false) }
    var selectedTab by remember { mutableStateOf(TransferTab.ALL) }
    var textToSend by remember { mutableStateOf("") }
    val expandedBatches = remember { mutableStateMapOf<String, Boolean>() }

    // Keep Screen Awake toggle
    DisposableEffect(settings.keepScreenAwake) {
        val window = (context as? Activity)?.window
        if (settings.keepScreenAwake) {
            window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        onDispose {
            window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }

    LaunchedEffect(peers) {
        if (targetIp.isBlank() && peers.isNotEmpty()) {
            targetIp = peers.first().ip
            targetName = peers.first().username
        }
    }

    fun requireTargetIp(): Pair<String, String>? {
        val ip = targetIp.trim()
        if (ip.isEmpty()) {
            Toast.makeText(context, "Select a LAN device or enter its IP first", Toast.LENGTH_SHORT).show()
            return null
        }
        val name = peers.find { it.ip == ip }?.username ?: targetName.ifBlank { ip }
        return ip to name
    }

    val galleryPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.PickMultipleVisualMedia(50)
    ) { uris ->
        if (uris.isNotEmpty()) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch { fileDrop.sendUris(target.first, target.second, uris) }
        }
    }

    val filesPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.isNotEmpty()) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch { fileDrop.sendUris(target.first, target.second, uris) }
        }
    }

    val folderPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocumentTree()
    ) { treeUri ->
        if (treeUri != null) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch { fileDrop.sendFolderTree(target.first, target.second, treeUri) }
        }
    }

    val receiveFolderPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocumentTree()
    ) { treeUri ->
        if (treeUri != null) {
            try {
                val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                context.contentResolver.takePersistableUriPermission(treeUri, flags)
            } catch (_: Exception) {
            }
            val doc = DocumentFile.fromTreeUri(context, treeUri)
            val label = doc?.name ?: treeUri.lastPathSegment ?: "Custom Folder"
            settingsStore.setReceiveFolder(treeUri.toString(), label)
            Toast.makeText(context, "Receive folder set to: $label", Toast.LENGTH_SHORT).show()
        }
    }

    val fileTransfers = remember(transfers) { transfers.filterNot { it.isText } }
    val textTransfers = remember(transfers) { transfers.filter { it.isText } }
    val receivedCount = fileTransfers.count { it.direction == "receive" }
    val sentCount = fileTransfers.count { it.direction == "send" }
    val textCount = textTransfers.size

    val visibleEntries = remember(fileTransfers, textTransfers, selectedTab) {
        when (selectedTab) {
            TransferTab.ALL -> groupTransfersForDisplay(fileTransfers)
            TransferTab.RECEIVED -> groupTransfersForDisplay(fileTransfers.filter { it.direction == "receive" })
            TransferTab.SENT -> groupTransfersForDisplay(fileTransfers.filter { it.direction == "send" })
            TransferTab.TEXTS -> textTransfers.map { DisplayTransferEntry.Single(it) }
        }
    }

    // INCOMING TRANSFER CONFIRMATION DIALOG (ALLOW / REJECT)
    val activeIncoming = pendingIncoming.firstOrNull()
    if (activeIncoming != null) {
        IncomingTransferDialog(
            activeIncoming = activeIncoming,
            onRespond = { transferId, accept, trustSender5Min ->
                fileDrop.respondToIncoming(
                    transferId,
                    accept = accept,
                    trustSender5Min = trustSender5Min
                )
            }
        )
    }

    val navItemColors = NavigationBarItemDefaults.colors(
        selectedIconColor = Emerald,
        selectedTextColor = Emerald,
        unselectedIconColor = TextSecondary,
        unselectedTextColor = TextSecondary,
        indicatorColor = Emerald.copy(alpha = 0.16f)
    )

    Scaffold(
        containerColor = BgDark,
        bottomBar = {
            NavigationBar(
                containerColor = CardDark,
                tonalElevation = 0.dp
            ) {
                NavigationBarItem(
                    selected = mainTab == MainTab.DROP,
                    onClick = { mainTab = MainTab.DROP },
                    icon = { Icon(Icons.Default.SwapVert, contentDescription = "Drop") },
                    label = { Text("Drop", fontSize = 11.sp, fontWeight = FontWeight.SemiBold) },
                    colors = navItemColors
                )
                NavigationBarItem(
                    selected = mainTab == MainTab.SETTINGS,
                    onClick = { mainTab = MainTab.SETTINGS },
                    icon = { Icon(Icons.Default.Settings, contentDescription = "Settings") },
                    label = { Text("Settings", fontSize = 11.sp, fontWeight = FontWeight.SemiBold) },
                    colors = navItemColors
                )
            }
        }
    ) { innerPadding ->
        val contentModifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .padding(innerPadding)
            .padding(horizontal = 16.dp)

        if (mainTab == MainTab.SETTINGS) {
            SettingsTabContent(
                modifier = contentModifier,
                settings = settings,
                selfShareState = selfShareState,
                onStartSelfShare = { selfShare.start(localIp) },
                onStopSelfShare = { selfShare.stop() },
                onCopySelfShareUrl = { url -> copyTextToClipboard(context, url) },
                onShareApkSystem = { SelfShareServer.shareApkViaSystemSheet(context) },
                onSaveDeviceName = { newName ->
                    settingsStore.update { it.copy(deviceName = newName) }
                    discovery.refreshNow()
                    Toast.makeText(context, "Device name saved: $newName", Toast.LENGTH_SHORT).show()
                },
                onPickReceiveFolder = { receiveFolderPicker.launch(null) },
                onResetReceiveFolder = {
                    settingsStore.resetReceiveFolder()
                    Toast.makeText(context, "Reset to Downloads/LanGuard Drops", Toast.LENGTH_SHORT).show()
                },
                onReceivePolicyChange = { policy -> settingsStore.update { it.copy(receivePolicy = policy) } },
                onDuplicatePolicyChange = { dup -> settingsStore.update { it.copy(duplicatePolicy = dup) } },
                onAutoSortChange = { enabled -> settingsStore.update { it.copy(autoSortSubfolders = enabled) } },
                onKeepScreenAwakeChange = { enabled -> settingsStore.update { it.copy(keepScreenAwake = enabled) } },
                peers = peers,
                onSendTvApkToPeer = { peer ->
                    targetIp = peer.ip
                    targetName = peer.username
                    scope.launch { sendTvApkToPeer(context, fileDrop, peer.ip, peer.username) }
                }
            )
        } else {
            DropTabContent(
                modifier = contentModifier,
                settings = settings,
                localIp = localIp,
                peers = peers,
                transfersEmpty = transfers.isEmpty(),
                fileTransfersCount = fileTransfers.size,
                receivedCount = receivedCount,
                sentCount = sentCount,
                textCount = textCount,
                visibleEntries = visibleEntries,
                updateState = updateState,
                pendingSharedCount = pendingShared.size,
                targetIp = targetIp,
                textToSend = textToSend,
                selectedTab = selectedTab,
                expandedBatches = expandedBatches,
                scope = scope,
                fileDrop = fileDrop,
                onRefreshDiscovery = {
                    discovery.refreshNow()
                    Toast.makeText(context, "Scanning LAN...", Toast.LENGTH_SHORT).show()
                },
                onSendPendingShared = {
                    val target = requireTargetIp() ?: return@DropTabContent
                    val toSend = pendingShared.toList()
                    onClearShared()
                    scope.launch {
                        fileDrop.sendUris(target.first, target.second, toSend)
                    }
                },
                onClearShared = onClearShared,
                onTargetIpChange = { targetIp = it },
                onSelectPeer = { peer ->
                    targetIp = peer.ip
                    targetName = peer.username
                },
                onTextToSendChange = { textToSend = it },
                onGalleryClick = {
                    if (requireTargetIp() != null) {
                        galleryPicker.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)
                        )
                    }
                },
                onFilesClick = {
                    if (requireTargetIp() != null) {
                        filesPicker.launch(arrayOf("*/*"))
                    }
                },
                onFolderClick = {
                    if (requireTargetIp() != null) {
                        folderPicker.launch(null)
                    }
                },
                onAppsClick = {
                    if (requireTargetIp() != null) {
                        showAppPicker = true
                    }
                },
                onPasteClick = {
                    val pasted = readTextFromClipboard(context)
                    if (pasted.isNotBlank()) textToSend = pasted
                    else Toast.makeText(context, "Clipboard is empty", Toast.LENGTH_SHORT).show()
                },
                onSendTextClick = {
                    val target = requireTargetIp() ?: return@DropTabContent
                    val payload = textToSend.trim()
                    textToSend = ""
                    scope.launch {
                        fileDrop.sendText(target.first, target.second, payload)
                    }
                },
                onSelectTab = { selectedTab = it }
            )
        }
    }

    if (showAppPicker) {
        ModalBottomSheet(
            onDismissRequest = { showAppPicker = false },
            containerColor = BgDark
        ) {
            InstalledAppsSheet(
                onSendApps = { selectedApps ->
                    showAppPicker = false
                    val target = requireTargetIp() ?: return@InstalledAppsSheet
                    scope.launch {
                        fileDrop.sendInstalledApps(target.first, target.second, selectedApps)
                    }
                }
            )
        }
    }
}

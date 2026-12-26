package com.languard.drop

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Android
import androidx.compose.material.icons.filled.Cancel
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.FolderOpen
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.InstallMobile
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.PermMedia
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.RestartAlt
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material.icons.filled.TextSnippet
import androidx.compose.material.icons.filled.VideoFile
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import kotlinx.coroutines.delay
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

private val BgDark = Color(0xFF090D16)
private val CardDark = Color(0xFF111827)
private val CardElevated = Color(0xFF161F31)
private val CardBorder = Color(0xFF1F2937)
private val Emerald = Color(0xFF10B981)
private val Sky = Color(0xFF38BDF8)
private val Amber = Color(0xFFF59E0B)
private val Violet = Color(0xFFA78BFA)
private val Rose = Color(0xFFF43F5E)

private enum class MainTab { DROP, SETTINGS }
private enum class TransferTab { ALL, RECEIVED, SENT, TEXTS }

private sealed class DisplayTransferEntry(val key: String) {
    data class Single(val item: TransferItem) : DisplayTransferEntry("single_${item.transferId}")
    data class Batch(val batchId: String, val items: List<TransferItem>) : DisplayTransferEntry("batch_$batchId")
}

private fun groupTransfersForDisplay(list: List<TransferItem>): List<DisplayTransferEntry> {
    val result = mutableListOf<DisplayTransferEntry>()
    val emittedBatches = mutableSetOf<String>()
    val byBatch = list.filter { !it.batchId.isNullOrBlank() && !it.isText }.groupBy { it.batchId!! }

    for (item in list) {
        val bid = item.batchId
        if (!item.isText && !bid.isNullOrBlank()) {
            val group = byBatch[bid].orEmpty()
            if (group.size > 1 || (item.batchTotal ?: 1L) > 1L) {
                if (emittedBatches.add(bid)) {
                    result.add(DisplayTransferEntry.Batch(bid, group))
                }
                continue
            }
        }
        result.add(DisplayTransferEntry.Single(item))
    }
    return result
}

private fun isHttpUrl(text: String?): Boolean {
    if (text.isNullOrBlank()) return false
    val t = text.trim()
    return t.startsWith("http://", ignoreCase = true) || t.startsWith("https://", ignoreCase = true)
}

class MainActivity : ComponentActivity() {
    private val app: LanGuardApp
        get() = application as LanGuardApp
    private val pendingSharedUris = MutableStateFlow<List<Uri>>(emptyList())

    private val notifPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {
        LanGuardDropService.start(this)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        app.ensureEnginesStarted()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notifPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            LanGuardDropService.start(this)
        }

        lifecycleScope.launch {
            app.exitRequested.collect {
                finishAndRemoveTask()
            }
        }

        handleShareIntent(intent)

        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Emerald,
                    background = BgDark,
                    surface = CardDark
                )
            ) {
                var showSplash by remember { mutableStateOf(true) }
                Box(modifier = Modifier.fillMaxSize()) {
                LanGuardDropScreen(
                    settingsStore = app.settingsStore,
                    discovery = app.discovery,
                    fileDrop = app.fileDrop,
                    selfShare = app.selfShare,
                    pendingSharedUrisFlow = pendingSharedUris,
                    onClearShared = { pendingSharedUris.value = emptyList() }
                )
                    if (showSplash) {
                        LanGuardSplashOverlay(onFinished = { showSplash = false })
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleShareIntent(intent)
    }

    private fun handleShareIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                if (uri != null) {
                    pendingSharedUris.value = listOf(uri)
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                if (!uris.isNullOrEmpty()) {
                    pendingSharedUris.value = uris
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        app.setForeground(true)
    }

    override fun onPause() {
        super.onPause()
        app.setForeground(false)
    }

    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing) {
            LanGuardDropService.stopAndExit(this)
        }
    }
}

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

    fun copyToClipboard(text: String) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.setPrimaryClip(ClipData.newPlainText("LanGuard Drop", text))
        Toast.makeText(context, "Copied to clipboard", Toast.LENGTH_SHORT).show()
    }

    fun readFromClipboard(): String {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val clip = cm?.primaryClip
        return if (clip != null && clip.itemCount > 0) {
            clip.getItemAt(0).coerceToText(context)?.toString().orEmpty()
        } else ""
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
        AlertDialog(
            onDismissRequest = { /* Require explicit Allow or Reject */ },
            containerColor = CardElevated,
            shape = RoundedCornerShape(18.dp),
            title = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(Emerald.copy(alpha = 0.16f)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(
                            if (activeIncoming.isFolder) Icons.Default.Folder
                            else if ((activeIncoming.batchTotal ?: 1L) > 1L) Icons.Default.Layers
                            else Icons.Default.InsertDriveFile,
                            contentDescription = null,
                            tint = if (activeIncoming.isFolder) Amber else Emerald,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    Spacer(Modifier.width(10.dp))
                    Text(
                        if ((activeIncoming.batchTotal ?: 1L) > 1L) "Incoming Batch (${activeIncoming.batchTotal} files)"
                        else "Incoming Transfer",
                        color = Color.White,
                        fontWeight = FontWeight.Bold,
                        fontSize = 17.sp
                    )
                }
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        "${activeIncoming.senderName} (${activeIncoming.senderIp}) wants to send you:",
                        color = Color(0xFFCBD5E1),
                        fontSize = 13.sp
                    )
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(BgDark)
                            .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                            .padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Text(
                            activeIncoming.filename,
                            color = Color.White,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                        val meta = buildString {
                            append(formatBytes(activeIncoming.totalBytes))
                            if (activeIncoming.isFolder) {
                                append(" • Folder (${activeIncoming.fileCount} files)")
                            } else if ((activeIncoming.batchTotal ?: 1L) > 1L) {
                                append(" • First of ${activeIncoming.batchTotal} files (Allow accepts all)")
                            }
                        }
                        Text(
                            meta,
                            color = Emerald,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp
                        )
                    }
                    OutlinedButton(
                        onClick = {
                            fileDrop.respondToIncoming(
                                activeIncoming.transferId,
                                accept = true,
                                trustSender5Min = true
                            )
                        },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp)
                    ) {
                        Text(
                            "Allow & Auto-Accept from ${activeIncoming.senderName} (5 min)",
                            color = Sky,
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        fileDrop.respondToIncoming(
                            activeIncoming.transferId,
                            accept = true,
                            trustSender5Min = false
                        )
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("Allow", color = BgDark, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                OutlinedButton(
                    onClick = {
                        fileDrop.respondToIncoming(
                            activeIncoming.transferId,
                            accept = false,
                            trustSender5Min = false
                        )
                    },
                    shape = RoundedCornerShape(10.dp)
                ) {
                    Text("Reject", color = Rose, fontWeight = FontWeight.SemiBold)
                }
            }
        )
    }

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
                    colors = NavigationBarItemDefaults.colors(
                        selectedIconColor = Emerald,
                        selectedTextColor = Emerald,
                        unselectedIconColor = Color(0xFF94A3B8),
                        unselectedTextColor = Color(0xFF94A3B8),
                        indicatorColor = Emerald.copy(alpha = 0.16f)
                    )
                )
                NavigationBarItem(
                    selected = mainTab == MainTab.SETTINGS,
                    onClick = { mainTab = MainTab.SETTINGS },
                    icon = { Icon(Icons.Default.Settings, contentDescription = "Settings") },
                    label = { Text("Settings", fontSize = 11.sp, fontWeight = FontWeight.SemiBold) },
                    colors = NavigationBarItemDefaults.colors(
                        selectedIconColor = Emerald,
                        selectedTextColor = Emerald,
                        unselectedIconColor = Color(0xFF94A3B8),
                        unselectedTextColor = Color(0xFF94A3B8),
                        indicatorColor = Emerald.copy(alpha = 0.16f)
                    )
                )
            }
        }
    ) { innerPadding ->
        if (mainTab == MainTab.SETTINGS) {
            SettingsTabContent(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .padding(innerPadding)
                    .padding(horizontal = 16.dp),
                settings = settings,
                selfShareState = selfShareState,
                onStartSelfShare = { selfShare.start(localIp) },
                onStopSelfShare = { selfShare.stop() },
                onCopySelfShareUrl = { url -> copyToClipboard(url) },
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
                onReceivePolicyChange = { policy ->
                    settingsStore.update { it.copy(receivePolicy = policy) }
                },
                onDuplicatePolicyChange = { dup ->
                    settingsStore.update { it.copy(duplicatePolicy = dup) }
                },
                onAutoSortChange = { enabled ->
                    settingsStore.update { it.copy(autoSortSubfolders = enabled) }
                },
                onKeepScreenAwakeChange = { enabled ->
                    settingsStore.update { it.copy(keepScreenAwake = enabled) }
                }
            )
        } else {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .padding(innerPadding)
                    .padding(horizontal = 16.dp),
                contentPadding = PaddingValues(top = 12.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                // GITHUB UPDATE BANNER
                val availUpdate = updateState.available
                if (availUpdate != null) {
                    item(key = "github_update_banner") {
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
                                    text = "Update v${availUpdate.version} Available",
                                    color = Color.White,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 13.sp
                                )
                                Text(
                                    text = updateState.error ?: updateState.statusMessage ?: availUpdate.assetName,
                                    color = Color(0xFF94A3B8),
                                    fontSize = 11.sp
                                )
                            }
                            Spacer(Modifier.width(8.dp))
                            Button(
                                onClick = {
                                    if (!updateState.downloading) {
                                        scope.launch { GitHubUpdater.downloadAndInstall(context) }
                                    }
                                },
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
                }

                // HEADER
                item {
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
                                "${settings.deviceName} • $localIp",
                                color = Emerald,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        IconButton(
                            onClick = {
                                discovery.refreshNow()
                                Toast.makeText(context, "Scanning LAN...", Toast.LENGTH_SHORT).show()
                            },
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

                // PENDING SHARE INTENT BANNER
                if (pendingShared.isNotEmpty()) {
                    item {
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
                                        "${pendingShared.size} shared item(s) ready",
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
                                    onClick = {
                                        val target = requireTargetIp() ?: return@Button
                                        val toSend = pendingShared.toList()
                                        onClearShared()
                                        scope.launch {
                                            fileDrop.sendUris(target.first, target.second, toSend)
                                        }
                                    },
                                    colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp)
                                ) {
                                    Icon(Icons.Default.Send, contentDescription = null, modifier = Modifier.size(16.dp))
                                    Spacer(Modifier.width(6.dp))
                                    Text("Send", fontSize = 12.sp, color = BgDark, fontWeight = FontWeight.Bold)
                                }
                                IconButton(onClick = onClearShared) {
                                    Icon(Icons.Default.Close, contentDescription = "Dismiss", tint = Color.LightGray)
                                }
                            }
                        }
                    }
                }

                // DISCOVERED LAN DEVICES
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            "Nearby LAN Devices (${peers.size})",
                            color = Color(0xFF94A3B8),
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
                                    color = Color(0xFF94A3B8),
                                    fontSize = 12.sp
                                )
                            }
                        } else {
                            LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                items(peers, key = { it.peerId }) { peer ->
                                    val selected = targetIp == peer.ip
                                    val isAndroid = peer.hostname.equals("Android", ignoreCase = true)
                                    Column(
                                        modifier = Modifier
                                            .width(164.dp)
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(if (selected) Emerald.copy(alpha = 0.16f) else CardDark)
                                            .border(
                                                if (selected) 1.5.dp else 1.dp,
                                                if (selected) Emerald else CardBorder,
                                                RoundedCornerShape(14.dp)
                                            )
                                            .clickable {
                                                targetIp = peer.ip
                                                targetName = peer.username
                                            }
                                            .padding(12.dp),
                                        verticalArrangement = Arrangement.spacedBy(3.dp)
                                    ) {
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            Icon(
                                                if (isAndroid) Icons.Default.PhoneAndroid else Icons.Default.Computer,
                                                contentDescription = null,
                                                tint = if (selected) Emerald else Sky,
                                                modifier = Modifier.size(18.dp)
                                            )
                                            Spacer(Modifier.width(6.dp))
                                            Text(
                                                peer.username,
                                                color = Color.White,
                                                fontWeight = FontWeight.Bold,
                                                fontSize = 13.sp,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis
                                            )
                                        }
                                        Text(
                                            peer.ip,
                                            color = Color(0xFFCBD5E1),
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
                            onValueChange = { targetIp = it },
                            label = { Text("Target Device IP", fontSize = 12.sp) },
                            placeholder = { Text("e.g. 192.168.137.1", fontSize = 12.sp) },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedBorderColor = Emerald,
                                unfocusedBorderColor = CardBorder,
                                focusedTextColor = Color.White,
                                unfocusedTextColor = Color.White
                            )
                        )
                    }
                }

                // SYMMETRICAL 2x2 QUICK SEND TILES
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            "Send Over LAN (0 B Internet)",
                            color = Color(0xFF94A3B8),
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            QuickSendTile(
                                modifier = Modifier.weight(1f),
                                title = "Gallery",
                                subtitle = "Photos & Videos",
                                icon = Icons.Default.PermMedia,
                                accent = Sky
                            ) {
                                if (requireTargetIp() != null) {
                                    galleryPicker.launch(
                                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)
                                    )
                                }
                            }
                            QuickSendTile(
                                modifier = Modifier.weight(1f),
                                title = "Files",
                                subtitle = "Single or Multi",
                                icon = Icons.Default.InsertDriveFile,
                                accent = Emerald
                            ) {
                                if (requireTargetIp() != null) {
                                    filesPicker.launch(arrayOf("*/*"))
                                }
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            QuickSendTile(
                                modifier = Modifier.weight(1f),
                                title = "Folder",
                                subtitle = "Whole Folder",
                                icon = Icons.Default.Folder,
                                accent = Amber
                            ) {
                                if (requireTargetIp() != null) {
                                    folderPicker.launch(null)
                                }
                            }
                            QuickSendTile(
                                modifier = Modifier.weight(1f),
                                title = "Apps (APK)",
                                subtitle = "Installed Apps",
                                icon = Icons.Default.Android,
                                accent = Violet
                            ) {
                                if (requireTargetIp() != null) {
                                    showAppPicker = true
                                }
                            }
                        }

                        // TEXT / LINK CLIPBOARD DROP BAR
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(14.dp))
                                .background(CardDark)
                                .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            IconButton(
                                onClick = {
                                    val pasted = readFromClipboard()
                                    if (pasted.isNotBlank()) textToSend = pasted
                                    else Toast.makeText(context, "Clipboard is empty", Toast.LENGTH_SHORT).show()
                                },
                                modifier = Modifier.size(36.dp)
                            ) {
                                Icon(Icons.Default.ContentPaste, contentDescription = "Paste", tint = Violet, modifier = Modifier.size(20.dp))
                            }
                            OutlinedTextField(
                                value = textToSend,
                                onValueChange = { textToSend = it },
                                placeholder = { Text("Send text or link...", fontSize = 12.sp) },
                                singleLine = true,
                                shape = RoundedCornerShape(10.dp),
                                modifier = Modifier.weight(1f),
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedBorderColor = Violet,
                                    unfocusedBorderColor = CardBorder,
                                    focusedTextColor = Color.White,
                                    unfocusedTextColor = Color.White
                                )
                            )
                            Button(
                                enabled = textToSend.isNotBlank(),
                                onClick = {
                                    val target = requireTargetIp() ?: return@Button
                                    val payload = textToSend.trim()
                                    textToSend = ""
                                    scope.launch {
                                        fileDrop.sendText(target.first, target.second, payload)
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = Violet),
                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                                shape = RoundedCornerShape(10.dp)
                            ) {
                                Icon(Icons.Default.Send, contentDescription = "Send text", tint = BgDark, modifier = Modifier.size(16.dp))
                            }
                        }
                    }
                }

                // TRANSFERS HEADER + ALL / RECEIVED / SENT / TEXTS TABS + CLEAR HISTORY
                item {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    "Transfers",
                                    color = Color.White,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Bold
                                )
                                Text(
                                    settings.receiveFolderLabel,
                                    color = Color(0xFF64748B),
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                            if (transfers.isNotEmpty()) {
                                OutlinedButton(
                                    onClick = {
                                        fileDrop.clearHistory()
                                        Toast.makeText(context, "Cleared history", Toast.LENGTH_SHORT).show()
                                    },
                                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                                    shape = RoundedCornerShape(8.dp),
                                    modifier = Modifier.height(30.dp)
                                ) {
                                    Icon(Icons.Default.DeleteSweep, contentDescription = null, tint = Color(0xFF94A3B8), modifier = Modifier.size(14.dp))
                                    Spacer(Modifier.width(4.dp))
                                    Text("Clear", color = Color(0xFFCBD5E1), fontSize = 11.sp)
                                }
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            TransferFilterChip(
                                modifier = Modifier.weight(1f),
                                label = "All (${fileTransfers.size})",
                                selected = selectedTab == TransferTab.ALL,
                                accent = Emerald,
                                onClick = { selectedTab = TransferTab.ALL }
                            )
                            TransferFilterChip(
                                modifier = Modifier.weight(1f),
                                label = "Recv ($receivedCount)",
                                selected = selectedTab == TransferTab.RECEIVED,
                                accent = Sky,
                                onClick = { selectedTab = TransferTab.RECEIVED }
                            )
                            TransferFilterChip(
                                modifier = Modifier.weight(1f),
                                label = "Sent ($sentCount)",
                                selected = selectedTab == TransferTab.SENT,
                                accent = Amber,
                                onClick = { selectedTab = TransferTab.SENT }
                            )
                            TransferFilterChip(
                                modifier = Modifier.weight(1f),
                                label = "Texts ($textCount)",
                                selected = selectedTab == TransferTab.TEXTS,
                                accent = Violet,
                                onClick = { selectedTab = TransferTab.TEXTS }
                            )
                        }
                    }
                }

                if (visibleEntries.isEmpty()) {
                    item {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(14.dp))
                                .background(CardDark)
                                .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                                .padding(22.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                when (selectedTab) {
                                    TransferTab.ALL -> "Ready to send or receive files, photos, folders, and APKs at full Wi-Fi speed."
                                    TransferTab.RECEIVED -> "No received files yet."
                                    TransferTab.SENT -> "No sent files yet."
                                    TransferTab.TEXTS -> "No shared texts or links yet."
                                },
                                color = Color(0xFF64748B),
                                fontSize = 12.sp
                            )
                        }
                    }
                } else {
                    items(visibleEntries, key = { it.key }) { entry ->
                        when (entry) {
                            is DisplayTransferEntry.Single -> {
                                TransferCard(
                                    item = entry.item,
                                    onInstall = { uri ->
                                        scope.launch {
                                            ApkInstaller.installApkOrBundle(context, uri, entry.item.filename)
                                        }
                                    },
                                    onOpen = { uri ->
                                        ApkInstaller.openFile(context, uri, entry.item.filename)
                                    },
                                    onCancel = { id ->
                                        fileDrop.cancelTransfer(id)
                                    },
                                    onTogglePause = { id ->
                                        fileDrop.togglePause(id)
                                    },
                                    onRetry = { id ->
                                        scope.launch { fileDrop.retryTransfer(id) }
                                    },
                                    onCopyText = { txt ->
                                        copyToClipboard(txt)
                                    },
                                    onOpenUrl = { url ->
                                        try {
                                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url.trim())))
                                        } catch (_: Exception) {
                                            Toast.makeText(context, "No browser found to open link", Toast.LENGTH_SHORT).show()
                                        }
                                    }
                                )
                            }
                            is DisplayTransferEntry.Batch -> {
                                val isExpanded = expandedBatches[entry.batchId] == true
                                BatchTransferCard(
                                    items = entry.items,
                                    expanded = isExpanded,
                                    onToggleExpand = {
                                        expandedBatches[entry.batchId] = !isExpanded
                                    },
                                    onInstall = { item, uri ->
                                        scope.launch {
                                            ApkInstaller.installApkOrBundle(context, uri, item.filename)
                                        }
                                    },
                                    onOpen = { item, uri ->
                                        ApkInstaller.openFile(context, uri, item.filename)
                                    },
                                    onCancel = { id ->
                                        fileDrop.cancelTransfer(id)
                                    }
                                )
                            }
                        }
                    }
                }

                // SUBTLE CREATOR WATERMARK
                item {
                    Text(
                        text = "by Tammam Jahjah",
                        color = Color(0xFF64748B).copy(alpha = 0.45f),
                        fontSize = 11.sp,
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 6.dp, bottom = 4.dp)
                    )
                }
            }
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

@Composable
private fun BatchTransferCard(
    items: List<TransferItem>,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onInstall: (TransferItem, Uri) -> Unit,
    onOpen: (TransferItem, Uri) -> Unit,
    onCancel: (String) -> Unit
) {
    val first = items.firstOrNull() ?: return
    val isRecv = first.direction == "receive"
    val totalBytes = items.sumOf { it.totalBytes }
    val transferredBytes = items.sumOf { it.bytesTransferred }
    val expectedTotal = maxOf(items.size.toLong(), first.batchTotal ?: items.size.toLong())
    val completedCount = items.count { it.status == "completed" }
    val activeItem = items.firstOrNull {
        it.status == "transferring" || it.status == "connecting" || it.status == "waiting_approval"
    }
    val hasFailed = items.any { it.status == "failed" || it.status == "rejected" }
    val allCancelled = items.all { it.status == "cancelled" }

    val pct = if (totalBytes > 0L) {
        (transferredBytes.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (completedCount == items.size) 1f else 0f

    val statusColor = when {
        activeItem != null -> Emerald
        hasFailed -> Rose
        allCancelled -> Amber
        else -> Emerald
    }
    val statusText = when {
        activeItem != null -> "${(pct * 100).toInt()}%"
        hasFailed -> "$completedCount/$expectedTotal"
        allCancelled -> "Cancelled"
        else -> "100%"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, if (expanded) Emerald.copy(alpha = 0.45f) else CardBorder, RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        // Collapsible batch header row
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onToggleExpand),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background((if (isRecv) Sky else Emerald).copy(alpha = 0.16f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    Icons.Default.Layers,
                    contentDescription = null,
                    tint = if (isRecv) Sky else Emerald,
                    modifier = Modifier.size(20.dp)
                )
            }

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = if (isRecv) "Received Batch ($expectedTotal files)" else "Sent Batch ($expectedTotal files)",
                    color = Color.White,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = if (isRecv) "From: ${first.peerName}" else "To: ${first.peerName}",
                        color = if (isRecv) Sky else Violet,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = "• $completedCount/$expectedTotal done • ${formatBytes(totalBytes)}",
                        color = Color(0xFF94A3B8),
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            Text(
                text = statusText,
                color = statusColor,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold
            )

            Icon(
                if (expanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore,
                contentDescription = if (expanded) "Collapse" else "Expand",
                tint = Color(0xFF94A3B8),
                modifier = Modifier.size(20.dp)
            )
        }

        LinearProgressIndicator(
            progress = { pct },
            modifier = Modifier
                .fillMaxWidth()
                .height(5.dp)
                .clip(CircleShape),
            color = statusColor,
            trackColor = Color(0xFF1E293B)
        )

        if (!expanded) {
            val activeSpeed = activeItem?.takeIf { it.speedBps > 0L }?.let {
                val spd = formatSpeed(it.speedBps)
                val eta = formatEta(it.etaSecs)
                if (eta.isNotEmpty()) "$spd • $eta" else spd
            }
            Text(
                text = activeSpeed ?: "Tap to view all ${items.size} files individually",
                color = if (activeSpeed != null) Emerald else Color(0xFF64748B),
                fontSize = 11.sp,
                modifier = Modifier.clickable(onClick = onToggleExpand)
            )
        } else {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(BgDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                    .padding(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                items.forEach { child ->
                    val childLower = child.filename.lowercase()
                    val isApk = childLower.endsWith(".apk") || childLower.endsWith(".apks")
                    val childActive = child.status == "transferring" || child.status == "connecting" || child.status == "waiting_approval"
                    val childPct = if (child.totalBytes > 0L) {
                        ((child.bytesTransferred * 100L) / child.totalBytes).coerceIn(0L, 100L)
                    } else if (child.status == "completed") 100L else 0L

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(CardDark)
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = child.filename,
                                color = Color.White,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            val sub = buildString {
                                append(formatBytes(child.totalBytes))
                                if (childActive && child.speedBps > 0L) {
                                    append(" • ${formatSpeed(child.speedBps)}")
                                } else {
                                    append(" • ")
                                    append(
                                        when (child.status) {
                                            "completed" -> "Done"
                                            "failed" -> child.errorMessage ?: "Failed"
                                            "rejected" -> "Rejected"
                                            "cancelled" -> "Cancelled"
                                            else -> "$childPct%"
                                        }
                                    )
                                }
                            }
                            Text(
                                text = sub,
                                color = when (child.status) {
                                    "failed", "rejected" -> Rose
                                    "cancelled" -> Amber
                                    "transferring" -> Emerald
                                    else -> Color(0xFF94A3B8)
                                },
                                fontSize = 10.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }

                        if (childActive) {
                            IconButton(
                                onClick = { onCancel(child.transferId) },
                                modifier = Modifier.size(26.dp)
                            ) {
                                Icon(Icons.Default.Cancel, contentDescription = "Cancel", tint = Rose, modifier = Modifier.size(18.dp))
                            }
                        } else if (isRecv && child.status == "completed" && child.savedUri != null) {
                            if (isApk) {
                                Button(
                                    onClick = { onInstall(child, child.savedUri) },
                                    colors = ButtonDefaults.buttonColors(containerColor = Violet),
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                                    modifier = Modifier.height(26.dp)
                                ) {
                                    Text("Install", fontSize = 10.sp, color = BgDark, fontWeight = FontWeight.Bold)
                                }
                            } else if (!child.isFolder) {
                                Button(
                                    onClick = { onOpen(child, child.savedUri) },
                                    colors = ButtonDefaults.buttonColors(containerColor = Sky),
                                    contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                                    modifier = Modifier.height(26.dp)
                                ) {
                                    Text("Open", fontSize = 10.sp, color = BgDark, fontWeight = FontWeight.Bold)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsTabContent(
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
    onKeepScreenAwakeChange: (Boolean) -> Unit
) {
    var nameDraft by remember(settings.deviceName) { mutableStateOf(settings.deviceName) }
    val qrBitmap = remember(selfShareState.url) {
        selfShareState.url?.let { SelfShareServer.generateQrBitmap(it, 480) }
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
                    color = Color(0xFF94A3B8),
                    fontSize = 12.sp
                )
                Spacer(Modifier.height(8.dp))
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
        }

        // SHARE LANGUARD APP TO FRIENDS WITHOUT IT
        item {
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
                            color = Color(0xFF94A3B8),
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
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = Emerald,
                            unfocusedBorderColor = CardBorder,
                            focusedTextColor = Color.White,
                            unfocusedTextColor = Color.White
                        )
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
                        Icon(Icons.Default.RestartAlt, contentDescription = null, tint = Color(0xFF94A3B8), modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Reset", color = Color(0xFFCBD5E1), fontSize = 12.sp)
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

        // SUBTLE CREATOR WATERMARK
        item {
            Text(
                text = "by Tammam Jahjah",
                color = Color(0xFF64748B).copy(alpha = 0.45f),
                fontSize = 11.sp,
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 6.dp, bottom = 4.dp)
            )
        }
    }
}

@Composable
private fun SettingsCard(
    title: String,
    subtitle: String,
    content: @Composable () -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
            Text(subtitle, color = Color(0xFF94A3B8), fontSize = 11.sp)
        }
        content()
    }
}

@Composable
private fun SettingsOptionRow(
    modifier: Modifier = Modifier,
    title: String,
    subtitle: String,
    selected: Boolean,
    onClick: () -> Unit
) {
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(if (selected) Emerald.copy(alpha = 0.14f) else BgDark)
            .border(1.dp, if (selected) Emerald else CardBorder, RoundedCornerShape(10.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
            Text(subtitle, color = Color(0xFF94A3B8), fontSize = 10.sp)
        }
        if (selected) {
            Icon(Icons.Default.Check, contentDescription = null, tint = Emerald, modifier = Modifier.size(16.dp))
        }
    }
}

@Composable
private fun SettingsToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(BgDark)
            .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
            Text(subtitle, color = Color(0xFF94A3B8), fontSize = 11.sp)
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = BgDark,
                checkedTrackColor = Emerald
            )
        )
    }
}

@Composable
private fun TransferFilterChip(
    modifier: Modifier = Modifier,
    label: String,
    selected: Boolean,
    accent: Color,
    onClick: () -> Unit
) {
    Box(
        modifier = modifier
            .height(34.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(if (selected) accent.copy(alpha = 0.18f) else CardDark)
            .border(
                1.dp,
                if (selected) accent.copy(alpha = 0.7f) else CardBorder,
                RoundedCornerShape(10.dp)
            )
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        Text(
            text = label,
            color = if (selected) accent else Color(0xFF94A3B8),
            fontSize = 11.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
private fun QuickSendTile(
    modifier: Modifier = Modifier,
    title: String,
    subtitle: String,
    icon: ImageVector,
    accent: Color,
    onClick: () -> Unit
) {
    Row(
        modifier = modifier
            .height(74.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(CardElevated)
            .border(1.dp, accent.copy(alpha = 0.25f), RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(accent.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, contentDescription = null, tint = accent, modifier = Modifier.size(22.dp))
        }
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                title,
                color = Color.White,
                fontWeight = FontWeight.Bold,
                fontSize = 14.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                subtitle,
                color = Color(0xFF94A3B8),
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
    }
}

@Composable
private fun TransferCard(
    item: TransferItem,
    onInstall: (Uri) -> Unit,
    onOpen: (Uri) -> Unit,
    onCancel: (String) -> Unit,
    onTogglePause: (String) -> Unit = {},
    onRetry: (String) -> Unit = {},
    onCopyText: (String) -> Unit,
    onOpenUrl: (String) -> Unit
) {
    val pct = if (item.totalBytes > 0L) {
        (item.bytesTransferred.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (item.status == "completed") 1f else 0f

    val lower = item.filename.lowercase()
    val isApk = lower.endsWith(".apk") || lower.endsWith(".apks")
    val isVideo = lower.endsWith(".mp4") || lower.endsWith(".mkv") || lower.endsWith(".mov")
    val isImage = lower.endsWith(".jpg") || lower.endsWith(".jpeg") || lower.endsWith(".png") || lower.endsWith(".webp")
    val isRecv = item.direction == "receive"
    val isActive = item.status == "transferring" || item.status == "paused" || item.status == "connecting" || item.status == "waiting_approval"

    val icon = when {
        item.isText -> if (isHttpUrl(item.textContent)) Icons.Default.Link else Icons.Default.TextSnippet
        item.isFolder -> Icons.Default.Folder
        isApk -> Icons.Default.Android
        isVideo -> Icons.Default.VideoFile
        isImage -> Icons.Default.Image
        else -> Icons.Default.InsertDriveFile
    }
    val iconColor = when {
        item.isText -> Violet
        item.isFolder -> Amber
        isApk -> Violet
        isVideo || isImage -> Sky
        else -> Emerald
    }

    val isPeerPaused = item.peerPaused && !item.paused
    val statusColor = when {
        item.status == "failed" || item.status == "rejected" -> Rose
        item.status == "cancelled" || item.status == "waiting_approval" || item.status == "paused" || isPeerPaused -> Amber
        else -> Emerald
    }
    val statusText = when {
        isPeerPaused -> "Peer Paused"
        item.status == "waiting_approval" -> "Waiting..."
        item.status == "rejected" -> "Rejected"
        item.status == "cancelled" -> "Cancelled"
        item.status == "paused" -> "Paused"
        item.status == "failed" -> "Failed"
        else -> "${(pct * 100).toInt()}%"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(iconColor.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(icon, contentDescription = null, tint = iconColor, modifier = Modifier.size(20.dp))
            }

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.filename,
                    color = Color.White,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = if (isRecv) "From: ${item.peerName}" else "To: ${item.peerName}",
                        color = if (isRecv) Sky else Violet,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    if (!item.isText) {
                        Text(
                            text = "• ${formatBytes(item.totalBytes)}",
                            color = Color(0xFF94A3B8),
                            fontSize = 11.sp,
                            maxLines = 1
                        )
                    }
                }
            }

            if (isActive) {
                IconButton(
                    onClick = { onCancel(item.transferId) },
                    modifier = Modifier.size(28.dp)
                ) {
                    Icon(Icons.Default.Cancel, contentDescription = "Cancel", tint = Rose, modifier = Modifier.size(20.dp))
                }
            }

            Text(
                text = statusText,
                color = statusColor,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold
            )
        }

        if (item.isText && !item.textContent.isNullOrBlank()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(BgDark)
                    .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text(
                    text = item.textContent,
                    color = Color(0xFFE2E8F0),
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = { onCopyText(item.textContent) },
                        colors = ButtonDefaults.buttonColors(containerColor = Emerald),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        modifier = Modifier.height(30.dp)
                    ) {
                        Icon(Icons.Default.ContentCopy, contentDescription = null, tint = BgDark, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Copy", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                    }
                    if (isHttpUrl(item.textContent)) {
                        Button(
                            onClick = { onOpenUrl(item.textContent) },
                            colors = ButtonDefaults.buttonColors(containerColor = Sky),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(Icons.Default.OpenInNew, contentDescription = null, tint = BgDark, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Open Link", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        } else {
            LinearProgressIndicator(
                progress = { pct },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(5.dp)
                    .clip(CircleShape),
                color = statusColor,
                trackColor = Color(0xFF1E293B)
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val speedText = if (item.status == "transferring" && item.speedBps > 0L) {
                    val spd = formatSpeed(item.speedBps)
                    val eta = formatEta(item.etaSecs)
                    if (eta.isNotEmpty()) "$spd • $eta" else spd
                } else ""

                val footerText = item.errorMessage ?: buildString {
                    if (speedText.isNotEmpty()) {
                        append("$speedText • ")
                    }
                    if (item.isFolder) {
                        append("${item.filesTransferred}/${item.totalFiles} files • ")
                    }
                    append("${formatBytes(item.bytesTransferred)} / ${formatBytes(item.totalBytes)}")
                }
                Text(
                    text = footerText,
                    color = when (item.status) {
                        "failed", "rejected" -> Rose
                        "cancelled" -> Amber
                        "transferring" -> if (speedText.isNotEmpty()) Emerald else Color(0xFF94A3B8)
                        else -> Color(0xFF94A3B8)
                    },
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )

                if (item.sha256Verified == true) {
                    Text(
                        text = "SHA-256 ✓",
                        color = Emerald,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(end = 6.dp)
                    )
                }
                if (item.status == "transferring" || item.status == "paused") {
                    if (isPeerPaused) {
                        Text(
                            text = "Paused by peer",
                            color = Amber,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .padding(end = 6.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .background(Amber.copy(alpha = 0.14f))
                                .border(1.dp, Amber.copy(alpha = 0.35f), RoundedCornerShape(6.dp))
                                .padding(horizontal = 8.dp, vertical = 3.dp)
                        )
                    } else {
                        OutlinedButton(
                            onClick = { onTogglePause(item.transferId) },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                            modifier = Modifier.height(28.dp).padding(end = 4.dp)
                        ) {
                            Text(
                                if (item.paused || item.status == "paused") "Resume" else "Pause",
                                color = Amber,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                }
                if (item.canRetry && !isRecv && item.sourceUri != null) {
                    Button(
                        onClick = { onRetry(item.transferId) },
                        colors = ButtonDefaults.buttonColors(containerColor = Sky),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 2.dp),
                        modifier = Modifier.height(28.dp).padding(end = 4.dp)
                    ) {
                        Text("Retry", color = BgDark, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                    }
                }
                if (isRecv && item.status == "completed" && item.savedUri != null) {
                    Spacer(Modifier.width(8.dp))
                    if (isApk) {
                        Button(
                            onClick = { onInstall(item.savedUri) },
                            colors = ButtonDefaults.buttonColors(containerColor = Violet),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(Icons.Default.InstallMobile, contentDescription = null, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Install", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                        }
                    } else if (!item.isFolder) {
                        Button(
                            onClick = { onOpen(item.savedUri) },
                            colors = ButtonDefaults.buttonColors(containerColor = Sky),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            modifier = Modifier.height(30.dp)
                        ) {
                            Icon(Icons.Default.OpenInNew, contentDescription = null, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Open", fontSize = 11.sp, color = BgDark, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun InstalledAppsSheet(
    onSendApps: (List<InstalledAppInfo>) -> Unit
) {
    val context = LocalContext.current
    var loading by remember { mutableStateOf(true) }
    var search by remember { mutableStateOf("") }
    var apps by remember { mutableStateOf<List<InstalledAppInfo>>(emptyList()) }
    val selectedPackages = remember { mutableStateListOf<String>() }

    LaunchedEffect(Unit) {
        apps = withContext(Dispatchers.IO) {
            val pm = context.packageManager
            pm.getInstalledApplications(0)
                .filter { (it.flags and ApplicationInfo.FLAG_SYSTEM) == 0 }
                .mapNotNull { info ->
                    val src = info.publicSourceDir ?: info.sourceDir ?: return@mapNotNull null
                    val splits = info.splitPublicSourceDirs?.toList().orEmpty()
                    val totalSize = (listOf(src) + splits).sumOf { p -> File(p).length() }
                    InstalledAppInfo(
                        label = pm.getApplicationLabel(info).toString(),
                        packageName = info.packageName,
                        sourceApkPath = src,
                        splitApkPaths = splits,
                        totalSizeBytes = totalSize
                    )
                }
                .sortedBy { it.label.lowercase() }
        }
        loading = false
    }

    val filtered = remember(apps, search) {
        if (search.isBlank()) apps
        else apps.filter {
            it.label.contains(search, ignoreCase = true) ||
                it.packageName.contains(search, ignoreCase = true)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(540.dp)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                "Installed Apps (${filtered.size})",
                color = Color.White,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp
            )
            Button(
                enabled = selectedPackages.isNotEmpty(),
                onClick = {
                    val chosen = apps.filter { it.packageName in selectedPackages }
                    onSendApps(chosen)
                },
                colors = ButtonDefaults.buttonColors(containerColor = Emerald)
            ) {
                Icon(Icons.Default.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text(
                    "Send (${selectedPackages.size})",
                    color = BgDark,
                    fontWeight = FontWeight.Bold
                )
            }
        }

        OutlinedTextField(
            value = search,
            onValueChange = { search = it },
            placeholder = { Text("Search installed apps...", fontSize = 13.sp) },
            leadingIcon = { Icon(Icons.Default.Search, contentDescription = null, tint = Color.Gray) },
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            modifier = Modifier.fillMaxWidth(),
            colors = OutlinedTextFieldDefaults.colors(
                focusedBorderColor = Violet,
                unfocusedBorderColor = CardBorder,
                focusedTextColor = Color.White,
                unfocusedTextColor = Color.White
            )
        )

        if (loading) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = Emerald)
            }
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                items(filtered, key = { it.packageName }) { app ->
                    val checked = app.packageName in selectedPackages
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (checked) Violet.copy(alpha = 0.16f) else CardDark)
                            .border(1.dp, if (checked) Violet else CardBorder, RoundedCornerShape(10.dp))
                            .clickable {
                                if (checked) selectedPackages.remove(app.packageName)
                                else selectedPackages.add(app.packageName)
                            }
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Checkbox(
                            checked = checked,
                            onCheckedChange = {
                                if (checked) selectedPackages.remove(app.packageName)
                                else selectedPackages.add(app.packageName)
                            },
                            colors = CheckboxDefaults.colors(checkedColor = Violet)
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    app.label,
                                    color = Color.White,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 13.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                                if (app.isSplit) {
                                    Spacer(Modifier.width(6.dp))
                                    Text(
                                        "SPLIT",
                                        color = Amber,
                                        fontSize = 9.sp,
                                        fontWeight = FontWeight.Bold,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(Amber.copy(alpha = 0.18f))
                                            .padding(horizontal = 4.dp, vertical = 1.dp)
                                    )
                                }
                            }
                            Text(
                                "${formatBytes(app.totalSizeBytes)} • ${app.packageName}",
                                color = Color(0xFF94A3B8),
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }
                }
            }
        }
    }
}


@Composable
private fun LanGuardSplashOverlay(onFinished: () -> Unit) {
    val iconScale = remember { Animatable(0.84f) }
    val iconAlpha = remember { Animatable(0f) }
    val titleAlpha = remember { Animatable(0f) }
    val titleOffsetY = remember { Animatable(18f) }
    val creditAlpha = remember { Animatable(0f) }
    val creditOffsetY = remember { Animatable(14f) }
    val overlayAlpha = remember { Animatable(1f) }

    LaunchedEffect(Unit) {
        launch {
            iconScale.animateTo(1f, animationSpec = tween(380, easing = FastOutSlowInEasing))
        }
        launch {
            iconAlpha.animateTo(1f, animationSpec = tween(340, easing = FastOutSlowInEasing))
        }
        delay(110)
        launch {
            titleAlpha.animateTo(1f, animationSpec = tween(320, easing = FastOutSlowInEasing))
        }
        launch {
            titleOffsetY.animateTo(0f, animationSpec = tween(320, easing = FastOutSlowInEasing))
        }
        delay(110)
        launch {
            creditAlpha.animateTo(0.65f, animationSpec = tween(320, easing = FastOutSlowInEasing))
        }
        launch {
            creditOffsetY.animateTo(0f, animationSpec = tween(320, easing = FastOutSlowInEasing))
        }
        delay(640)
        overlayAlpha.animateTo(0f, animationSpec = tween(260, easing = FastOutSlowInEasing))
        onFinished()
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .alpha(overlayAlpha.value)
            .background(BgDark),
        contentAlignment = Alignment.Center
    ) {
        Box(
            modifier = Modifier
                .size(260.dp)
                .background(
                    Brush.radialGradient(
                        colors = listOf(
                            Emerald.copy(alpha = 0.18f),
                            Emerald.copy(alpha = 0.04f),
                            Color.Transparent
                        )
                    )
                )
        )
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center
        ) {
            Box(
                modifier = Modifier
                    .scale(iconScale.value)
                    .alpha(iconAlpha.value)
                    .size(88.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(CardDark)
                    .border(1.dp, Emerald.copy(alpha = 0.4f), RoundedCornerShape(24.dp))
                    .padding(12.dp),
                contentAlignment = Alignment.Center
            ) {
                Image(
                    painter = painterResource(id = R.drawable.ic_launcher_foreground),
                    contentDescription = "LanGuard",
                    modifier = Modifier.fillMaxSize()
                )
            }
            Spacer(modifier = Modifier.height(16.dp))
            Text(
                text = "LanGuard",
                color = Color.White,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.5).sp,
                modifier = Modifier.graphicsLayer {
                    alpha = titleAlpha.value
                    translationY = titleOffsetY.value
                }
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = "by Tammam Jahjah",
                color = Color(0xFF94A3B8),
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.graphicsLayer {
                    alpha = creditAlpha.value
                    translationY = creditOffsetY.value
                }
            )
        }
    }
}

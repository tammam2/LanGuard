package com.languard.drop

import android.content.Intent
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Image
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.InstallMobile
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.PermMedia
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Shield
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
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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

private enum class TransferTab { ALL, RECEIVED, SENT }

class MainActivity : ComponentActivity() {
    private lateinit var discovery: LanDiscoveryEngine
    private lateinit var fileDrop: FileDropEngine
    private val pendingSharedUris = MutableStateFlow<List<Uri>>(emptyList())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        discovery = LanDiscoveryEngine(this, lifecycleScope)
        fileDrop = FileDropEngine(this, lifecycleScope) { discovery.deviceName }
        discovery.start()
        fileDrop.startServer()

        handleShareIntent(intent)

        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Emerald,
                    background = BgDark,
                    surface = CardDark
                )
            ) {
                LanGuardDropScreen(
                    discovery = discovery,
                    fileDrop = fileDrop,
                    pendingSharedUrisFlow = pendingSharedUris,
                    onClearShared = { pendingSharedUris.value = emptyList() }
                )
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

    override fun onDestroy() {
        super.onDestroy()
        discovery.stop()
        fileDrop.stopServer()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LanGuardDropScreen(
    discovery: LanDiscoveryEngine,
    fileDrop: FileDropEngine,
    pendingSharedUrisFlow: MutableStateFlow<List<Uri>>,
    onClearShared: () -> Unit
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val localIp by discovery.localIp.collectAsState()
    val peers by discovery.peers.collectAsState()
    val transfers by fileDrop.transfers.collectAsState()
    val pendingIncoming by fileDrop.pendingIncoming.collectAsState()
    val pendingShared by pendingSharedUrisFlow.collectAsState()

    var targetIp by remember { mutableStateOf("") }
    var targetName by remember { mutableStateOf("") }
    var showAppPicker by remember { mutableStateOf(false) }
    var selectedTab by remember { mutableStateOf(TransferTab.ALL) }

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

    val receivedCount = transfers.count { it.direction == "receive" }
    val sentCount = transfers.count { it.direction == "send" }
    val visibleTransfers = when (selectedTab) {
        TransferTab.ALL -> transfers
        TransferTab.RECEIVED -> transfers.filter { it.direction == "receive" }
        TransferTab.SENT -> transfers.filter { it.direction == "send" }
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
                            if (activeIncoming.isFolder) Icons.Default.Folder else Icons.Default.InsertDriveFile,
                            contentDescription = null,
                            tint = if (activeIncoming.isFolder) Amber else Emerald,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    Spacer(Modifier.width(10.dp))
                    Text(
                        "Incoming Transfer",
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
        containerColor = BgDark
    ) { innerPadding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .padding(innerPadding)
                .padding(horizontal = 16.dp),
            contentPadding = PaddingValues(top = 12.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            // POLISHED HEADER (Refresh button properly aligned inside screen)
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
                            "$localIp • LAN Only",
                            color = Emerald,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp,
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
                                "Scanning Wi-Fi / Hotspot for LanGuard PCs or Phones... You can also type an IP below.",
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
                }
            }

            // TRANSFERS HEADER + ALL / RECEIVED / SENT TABS
            item {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            "Transfers",
                            color = Color.White,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold
                        )
                        Text(
                            "Downloads/LanGuard Drops",
                            color = Color(0xFF64748B),
                            fontSize = 11.sp
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        TransferFilterChip(
                            modifier = Modifier.weight(1f),
                            label = "All (${transfers.size})",
                            selected = selectedTab == TransferTab.ALL,
                            accent = Emerald,
                            onClick = { selectedTab = TransferTab.ALL }
                        )
                        TransferFilterChip(
                            modifier = Modifier.weight(1f),
                            label = "Received ($receivedCount)",
                            selected = selectedTab == TransferTab.RECEIVED,
                            accent = Sky,
                            onClick = { selectedTab = TransferTab.RECEIVED }
                        )
                        TransferFilterChip(
                            modifier = Modifier.weight(1f),
                            label = "Sent ($sentCount)",
                            selected = selectedTab == TransferTab.SENT,
                            accent = Violet,
                            onClick = { selectedTab = TransferTab.SENT }
                        )
                    }
                }
            }

            if (visibleTransfers.isEmpty()) {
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
                            },
                            color = Color(0xFF64748B),
                            fontSize = 12.sp
                        )
                    }
                }
            } else {
                items(visibleTransfers, key = { it.transferId }) { t ->
                    TransferCard(
                        item = t,
                        onInstall = { uri ->
                            scope.launch {
                                ApkInstaller.installApkOrBundle(context, uri, t.filename)
                            }
                        },
                        onOpen = { uri ->
                            ApkInstaller.openFile(context, uri, t.filename)
                        }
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
                        for (app in selectedApps) {
                            fileDrop.sendInstalledApp(target.first, target.second, app)
                        }
                    }
                }
            )
        }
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
            .height(36.dp)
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
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1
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
            .height(76.dp)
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
    onOpen: (Uri) -> Unit
) {
    val pct = if (item.totalBytes > 0L) {
        (item.bytesTransferred.toFloat() / item.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else if (item.status == "completed") 1f else 0f

    val lower = item.filename.lowercase()
    val isApk = lower.endsWith(".apk") || lower.endsWith(".apks")
    val isVideo = lower.endsWith(".mp4") || lower.endsWith(".mkv") || lower.endsWith(".mov")
    val isImage = lower.endsWith(".jpg") || lower.endsWith(".jpeg") || lower.endsWith(".png") || lower.endsWith(".webp")
    val isRecv = item.direction == "receive"

    val icon = when {
        item.isFolder -> Icons.Default.Folder
        isApk -> Icons.Default.Android
        isVideo -> Icons.Default.VideoFile
        isImage -> Icons.Default.Image
        else -> Icons.Default.InsertDriveFile
    }
    val iconColor = when {
        item.isFolder -> Amber
        isApk -> Violet
        isVideo || isImage -> Sky
        else -> Emerald
    }

    val statusColor = when (item.status) {
        "failed", "rejected" -> Rose
        "waiting_approval" -> Amber
        else -> Emerald
    }
    val statusText = when (item.status) {
        "waiting_approval" -> "Waiting..."
        "rejected" -> "Rejected"
        "failed" -> "Failed"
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
                    Text(
                        text = "• ${formatBytes(item.totalBytes)}",
                        color = Color(0xFF94A3B8),
                        fontSize = 11.sp,
                        maxLines = 1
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

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            val footerText = item.errorMessage ?: buildString {
                if (item.isFolder) {
                    append("${item.filesTransferred}/${item.totalFiles} files • ")
                }
                append("${formatBytes(item.bytesTransferred)} / ${formatBytes(item.totalBytes)}")
            }
            Text(
                text = footerText,
                color = if (item.status == "failed" || item.status == "rejected") Rose else Color(0xFF94A3B8),
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )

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

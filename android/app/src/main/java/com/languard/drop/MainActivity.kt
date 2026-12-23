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
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.InstallMobile
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.PermMedia
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Send
import androidx.compose.material.icons.filled.Shield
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
private val CardBorder = Color(0xFF1F2937)
private val Emerald = Color(0xFF10B981)
private val Sky = Color(0xFF38BDF8)
private val Amber = Color(0xFFF59E0B)
private val Violet = Color(0xFFA78BFA)
private val Rose = Color(0xFFF43F5E)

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
    val pendingShared by pendingSharedUrisFlow.collectAsState()

    var targetIp by remember { mutableStateOf("") }
    var targetName by remember { mutableStateOf("") }
    var showAppPicker by remember { mutableStateOf(false) }

    // Auto-select first discovered peer if user hasn't picked one yet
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

    // 1. Gallery Picker (Photos & Videos — multi-select)
    val galleryPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.PickMultipleVisualMedia(50)
    ) { uris ->
        if (uris.isNotEmpty()) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch {
                fileDrop.sendUris(target.first, target.second, uris)
            }
        }
    }

    // 2. Files Picker (Single or multiple files of any type)
    val filesPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.isNotEmpty()) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch {
                fileDrop.sendUris(target.first, target.second, uris)
            }
        }
    }

    // 3. Folder Picker (Entire folder, uncompressed, recursive)
    val folderPicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocumentTree()
    ) { treeUri ->
        if (treeUri != null) {
            val target = requireTargetIp() ?: return@rememberLauncherForActivityResult
            scope.launch {
                fileDrop.sendFolderTree(target.first, target.second, treeUri)
            }
        }
    }

    Scaffold(
        containerColor = BgDark
    ) { innerPadding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .padding(horizontal = 16.dp),
            contentPadding = PaddingValues(top = 14.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            // HEADER
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(Emerald.copy(alpha = 0.16f))
                                .border(1.dp, Emerald.copy(alpha = 0.45f), RoundedCornerShape(10.dp)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(Icons.Default.Shield, contentDescription = null, tint = Emerald)
                        }
                        Spacer(Modifier.width(12.dp))
                        Column {
                            Text(
                                "LanGuard Drop",
                                color = Color.White,
                                fontWeight = FontWeight.Bold,
                                fontSize = 18.sp
                            )
                            Text(
                                "My LAN IP: $localIp • 0 B Internet",
                                color = Emerald,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp
                            )
                        }
                    }
                    IconButton(
                        onClick = {
                            discovery.refreshNow()
                            Toast.makeText(context, "Scanning LAN...", Toast.LENGTH_SHORT).show()
                        },
                        modifier = Modifier
                            .clip(RoundedCornerShape(10.dp))
                            .background(CardDark)
                            .border(1.dp, CardBorder, RoundedCornerShape(10.dp))
                    ) {
                        Icon(Icons.Default.Refresh, contentDescription = "Refresh", tint = Color.White)
                    }
                }
            }

            // PENDING SHARE INTENT BANNER (if opened via Android Share Menu)
            if (pendingShared.isNotEmpty()) {
                item {
                    Surface(
                        color = Emerald.copy(alpha = 0.15f),
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .border(1.dp, Emerald.copy(alpha = 0.5f), RoundedCornerShape(12.dp))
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
                                Text("Send Now", fontSize = 12.sp, color = BgDark, fontWeight = FontWeight.Bold)
                            }
                            IconButton(onClick = onClearShared) {
                                Icon(Icons.Default.Close, contentDescription = "Dismiss", tint = Color.LightGray)
                            }
                        }
                    }
                }
            }

            // DISCOVERED LAN DEVICES (PCs & PHONES)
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
                                        .width(156.dp)
                                        .clip(RoundedCornerShape(12.dp))
                                        .background(if (selected) Emerald.copy(alpha = 0.16f) else CardDark)
                                        .border(
                                            1.dp,
                                            if (selected) Emerald else CardBorder,
                                            RoundedCornerShape(12.dp)
                                        )
                                        .clickable {
                                            targetIp = peer.ip
                                            targetName = peer.username
                                        }
                                        .padding(12.dp)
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
                                            fontWeight = FontWeight.SemiBold,
                                            fontSize = 13.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                    }
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        peer.ip,
                                        color = Color(0xFFCBD5E1),
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 11.sp
                                    )
                                    Text(
                                        if (peer.pingMs != null) "${peer.pingMs} ms • Ready" else "Online",
                                        color = Emerald,
                                        fontSize = 11.sp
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

            // 4 SHAREIT-STYLE QUICK SEND TILES
            item {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        "Send Over LAN (No Internet)",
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
                            subtitle = "Send As-Is (No Zip)",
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

            // TRANSFERS HEADER
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        "Transfers (${transfers.size})",
                        color = Color(0xFF94A3B8),
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold
                    )
                    Text(
                        "Saves to Downloads/LanGuard Drops",
                        color = Color(0xFF64748B),
                        fontSize = 11.sp
                    )
                }
            }

            if (transfers.isEmpty()) {
                item {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(CardDark)
                            .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
                            .padding(20.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            "Ready to send or receive files, photos, folders, and APKs at full Wi-Fi speed.",
                            color = Color(0xFF64748B),
                            fontSize = 12.sp
                        )
                    }
                }
            } else {
                items(transfers, key = { it.transferId }) { t ->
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

    // INSTALLED APPS PICKER BOTTOM SHEET (SHAREit-style)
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
                },
                onClose = { showAppPicker = false }
            )
        }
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
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(14.dp),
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
        Column {
            Text(title, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
            Text(subtitle, color = Color(0xFF94A3B8), fontSize = 11.sp)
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

    val isApk = item.filename.endsWith(".apk", ignoreCase = true) ||
        item.filename.endsWith(".apks", ignoreCase = true)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(12.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = (if (item.direction == "send") "↑ " else "↓ ") + item.filename,
                color = Color.White,
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = "${(pct * 100).toInt()}%",
                color = if (item.status == "failed") Rose else Emerald,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold
            )
        }

        LinearProgressIndicator(
            progress = { pct },
            modifier = Modifier
                .fillMaxWidth()
                .height(6.dp)
                .clip(CircleShape),
            color = if (item.status == "failed") Rose else Emerald,
            trackColor = Color(0xFF1E293B)
        )

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            val detail = buildString {
                append("${formatBytes(item.bytesTransferred)} / ${formatBytes(item.totalBytes)}")
                if (item.isFolder) {
                    append(" • ${item.filesTransferred}/${item.totalFiles} files")
                }
                append(" • ${item.peerName}")
            }
            Text(
                text = item.errorMessage ?: detail,
                color = if (item.status == "failed") Rose else Color(0xFF94A3B8),
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )

            if (item.direction == "receive" && item.status == "completed" && item.savedUri != null) {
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
    onSendApps: (List<InstalledAppInfo>) -> Unit,
    onClose: () -> Unit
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

package com.languard.drop

import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

@Composable
internal fun DropTabContent(
    modifier: Modifier = Modifier,
    settings: AppSettingsData,
    localIp: String,
    peers: List<PeerDevice>,
    transfersEmpty: Boolean,
    fileTransfersCount: Int,
    receivedCount: Int,
    sentCount: Int,
    textCount: Int,
    visibleEntries: List<DisplayTransferEntry>,
    updateState: AndroidUpdateState,
    pendingSharedCount: Int,
    targetIp: String,
    textToSend: String,
    selectedTab: TransferTab,
    expandedBatches: SnapshotStateMap<String, Boolean>,
    scope: CoroutineScope,
    fileDrop: FileDropEngine,
    onRefreshDiscovery: () -> Unit,
    onSendPendingShared: () -> Unit,
    onClearShared: () -> Unit,
    onTargetIpChange: (String) -> Unit,
    onSelectPeer: (PeerDevice) -> Unit,
    onTextToSendChange: (String) -> Unit,
    onGalleryClick: () -> Unit,
    onFilesClick: () -> Unit,
    onFolderClick: () -> Unit,
    onAppsClick: () -> Unit,
    onPasteClick: () -> Unit,
    onSendTextClick: () -> Unit,
    onSelectTab: (TransferTab) -> Unit
) {
    val context = LocalContext.current

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(top = 12.dp, bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        val availUpdate = updateState.available
        if (availUpdate != null) {
            item(key = "github_update_banner") {
                GitHubUpdateBanner(
                    available = availUpdate,
                    updateState = updateState,
                    onUpdateClick = {
                        if (!updateState.downloading) {
                            scope.launch { GitHubUpdater.downloadAndInstall(context) }
                        }
                    }
                )
            }
        }

        item {
            DropHeader(
                deviceName = settings.deviceName,
                localIp = localIp,
                onRefresh = onRefreshDiscovery
            )
        }

        if (pendingSharedCount > 0) {
            item {
                PendingShareBanner(
                    count = pendingSharedCount,
                    onSend = onSendPendingShared,
                    onDismiss = onClearShared
                )
            }
        }

        item {
            NearbyPeersSection(
                peers = peers,
                targetIp = targetIp,
                onTargetIpChange = onTargetIpChange,
                onSelectPeer = onSelectPeer
            )
        }

        item {
            QuickSendSection(
                textToSend = textToSend,
                onTextToSendChange = onTextToSendChange,
                onGalleryClick = onGalleryClick,
                onFilesClick = onFilesClick,
                onFolderClick = onFolderClick,
                onAppsClick = onAppsClick,
                onPasteClick = onPasteClick,
                onSendTextClick = onSendTextClick
            )
        }

        item {
            TransfersHeaderSection(
                receiveFolderLabel = settings.receiveFolderLabel,
                hasTransfers = !transfersEmpty,
                fileCount = fileTransfersCount,
                receivedCount = receivedCount,
                sentCount = sentCount,
                textCount = textCount,
                selectedTab = selectedTab,
                onSelectTab = onSelectTab,
                onClearHistory = {
                    fileDrop.clearHistory()
                    Toast.makeText(context, "Cleared history", Toast.LENGTH_SHORT).show()
                }
            )
        }

        if (visibleEntries.isEmpty()) {
            item { EmptyTransfersCard(selectedTab = selectedTab) }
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
                            onCancel = { id -> fileDrop.cancelTransfer(id) },
                            onTogglePause = { id -> fileDrop.togglePause(id) },
                            onRetry = { id -> scope.launch { fileDrop.retryTransfer(id) } },
                            onCopyText = { txt -> copyTextToClipboard(context, txt) },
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
                            onToggleExpand = { expandedBatches[entry.batchId] = !isExpanded },
                            onInstall = { item, uri ->
                                scope.launch {
                                    ApkInstaller.installApkOrBundle(context, uri, item.filename)
                                }
                            },
                            onOpen = { item, uri ->
                                ApkInstaller.openFile(context, uri, item.filename)
                            },
                            onCancel = { id -> fileDrop.cancelTransfer(id) }
                        )
                    }
                }
            }
        }

        item { CreatorWatermark() }
    }
}

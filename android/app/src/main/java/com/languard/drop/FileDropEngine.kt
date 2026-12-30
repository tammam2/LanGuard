package com.languard.drop

import android.content.Context
import android.net.Uri
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow

class FileDropEngine(
    context: Context,
    scope: CoroutineScope,
    settingsStore: SettingsStore,
    peerLookup: (ip: String) -> PeerDevice? = { null }
) {
    companion object {
        const val FILE_DROP_PORT = 45457
    }

    private val storage = FileDropStorage(context, settingsStore)
    private val state = FileDropState(storage)
    private val server = FileDropServer(context, scope, settingsStore, storage, state)
    private val sender = FileDropSender(context, settingsStore, storage, state, peerLookup)
    private val batchSender = FileDropBatchSender(context, settingsStore, storage, state, peerLookup)

    val transfers: StateFlow<List<TransferItem>>
        get() = state.transfers

    val pendingIncoming: StateFlow<List<PendingIncomingTransfer>>
        get() = state.pendingIncoming

    var sendControlCallback: ((peerIp: String, transferId: String, action: String) -> Unit)?
        get() = state.sendControlCallback
        set(value) {
            state.sendControlCallback = value
        }

    fun onPeerControl(senderIp: String, transferId: String, action: String) =
        state.onPeerControl(senderIp, transferId, action)

    fun togglePause(transferId: String): Boolean = state.togglePause(transferId)

    suspend fun retryTransfer(transferId: String) {
        val item = state.transfers.value.firstOrNull { it.transferId == transferId } ?: return
        val uri = item.sourceUri ?: return
        sendSingleUri(
            peerIp = item.peerIp,
            peerName = item.peerName,
            uri = uri,
            batchId = item.batchId,
            batchTotal = item.batchTotal,
            existingTransferId = item.transferId,
            isRetry = true
        )
    }

    fun startServer() = server.startServer()

    fun stopServer() = server.stopServer()

    fun respondToIncoming(transferId: String, accept: Boolean, trustSender5Min: Boolean = false) =
        state.respondToIncoming(transferId, accept, trustSender5Min)

    fun cancelTransfer(transferId: String) = state.cancelTransfer(transferId)

    fun clearHistory() = state.clearHistory()

    suspend fun sendText(peerIp: String, peerName: String, text: String) =
        sender.sendText(peerIp, peerName, text)

    suspend fun sendUris(peerIp: String, peerName: String, uris: List<Uri>) =
        sender.sendUris(peerIp, peerName, uris)

    suspend fun sendSingleUri(
        peerIp: String,
        peerName: String,
        uri: Uri,
        batchId: String? = null,
        batchTotal: Long? = null,
        existingTransferId: String? = null,
        isRetry: Boolean = false
    ) = sender.sendSingleUri(peerIp, peerName, uri, batchId, batchTotal, existingTransferId, isRetry)

    suspend fun sendFolderTree(peerIp: String, peerName: String, treeUri: Uri) =
        batchSender.sendFolderTree(peerIp, peerName, treeUri)

    suspend fun sendInstalledApps(peerIp: String, peerName: String, apps: List<InstalledAppInfo>) =
        batchSender.sendInstalledApps(peerIp, peerName, apps)

    suspend fun sendInstalledApp(
        peerIp: String,
        peerName: String,
        app: InstalledAppInfo,
        batchId: String? = null,
        batchTotal: Long? = null
    ) = batchSender.sendInstalledApp(peerIp, peerName, app, batchId, batchTotal)
}

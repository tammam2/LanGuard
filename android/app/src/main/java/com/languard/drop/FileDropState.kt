package com.languard.drop

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.net.Socket
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

internal class FileDropState(
    private val storage: FileDropStorage
) {
    private val _transfers = MutableStateFlow<List<TransferItem>>(emptyList())
    val transfers: StateFlow<List<TransferItem>> = _transfers.asStateFlow()

    private val _pendingIncoming = MutableStateFlow<List<PendingIncomingTransfer>>(emptyList())
    val pendingIncoming: StateFlow<List<PendingIncomingTransfer>> = _pendingIncoming.asStateFlow()

    val approvalChannels = ConcurrentHashMap<String, CompletableDeferred<Boolean>>()
    val pendingBatchApprovals = ConcurrentHashMap<String, CompletableDeferred<Boolean>>()
    val autoAcceptUntilMs = ConcurrentHashMap<String, Long>()
    val acceptedBatches = ConcurrentHashMap<String, Long>()
    val rejectedBatches = ConcurrentHashMap<String, Long>()
    val cancelFlags = ConcurrentHashMap<String, AtomicBoolean>()
    val pauseFlags = ConcurrentHashMap<String, AtomicBoolean>()
    val activeSockets = ConcurrentHashMap<String, Socket>()

    var sendControlCallback: ((peerIp: String, transferId: String, action: String) -> Unit)? = null

    fun addPendingIncoming(req: PendingIncomingTransfer) {
        _pendingIncoming.value = _pendingIncoming.value + req
    }

    fun removePendingIncoming(transferId: String) {
        _pendingIncoming.value = _pendingIncoming.value.filterNot { it.transferId == transferId }
    }

    fun onPeerControl(senderIp: String, transferId: String, action: String) {
        val existing = _transfers.value.firstOrNull { it.transferId == transferId } ?: return
        if (existing.peerIp.isNotBlank() && senderIp.isNotBlank() && existing.peerIp.trim() != senderIp.trim()) {
            return
        }
        when (action) {
            "pause" -> {
                upsertTransfer(
                    existing.copy(
                        peerPaused = true,
                        speedBps = 0L,
                        etaSecs = null
                    )
                )
            }
            "resume" -> {
                upsertTransfer(existing.copy(peerPaused = false))
            }
            "cancel" -> {
                cancelTransferInternal(transferId, notifyPeer = false)
            }
        }
    }

    fun togglePause(transferId: String): Boolean {
        val flag = pauseFlags[transferId] ?: return false
        val nowPaused = !flag.get()
        flag.set(nowPaused)
        val existing = _transfers.value.firstOrNull { it.transferId == transferId }
        if (existing != null) {
            upsertTransfer(
                existing.copy(
                    paused = nowPaused,
                    status = if (nowPaused) "paused" else "transferring",
                    speedBps = if (nowPaused) 0L else existing.speedBps,
                    etaSecs = if (nowPaused) null else existing.etaSecs
                )
            )
            sendControlCallback?.invoke(
                existing.peerIp,
                transferId,
                if (nowPaused) "pause" else "resume"
            )
        }
        return nowPaused
    }

    fun respondToIncoming(transferId: String, accept: Boolean, trustSender5Min: Boolean = false) {
        val pending = _pendingIncoming.value.find { it.transferId == transferId }
        val now = System.currentTimeMillis()
        if (pending != null) {
            if (accept && trustSender5Min) {
                autoAcceptUntilMs[pending.senderIp] = now + FileDropProtocol.TRUST_WINDOW_MS
            }
            if (!pending.batchId.isNullOrBlank()) {
                if (accept) {
                    acceptedBatches[pending.batchId] = now + FileDropProtocol.BATCH_TRUST_WINDOW_MS
                } else {
                    rejectedBatches[pending.batchId] = now + FileDropProtocol.REJECTED_BATCH_WINDOW_MS
                }
                pendingBatchApprovals.remove(pending.batchId)?.complete(accept)
            }
        }
        approvalChannels.remove(transferId)?.complete(accept)
        removePendingIncoming(transferId)
    }

    fun cancelTransfer(transferId: String) {
        cancelTransferInternal(transferId, notifyPeer = true)
    }

    private fun cancelTransferInternal(transferId: String, notifyPeer: Boolean) {
        cancelFlags[transferId]?.set(true)
        pauseFlags[transferId]?.set(false)
        if (notifyPeer) {
            val peerIp = _transfers.value.firstOrNull { it.transferId == transferId }?.peerIp
            if (!peerIp.isNullOrBlank()) {
                sendControlCallback?.invoke(peerIp, transferId, "cancel")
            }
        }
        try {
            activeSockets[transferId]?.close()
        } catch (_: Exception) {
        }
        storage.deletePartFileSafely(transferId)
    }

    fun clearHistory() {
        _transfers.value = _transfers.value.filter {
            it.status == "transferring" || it.status == "connecting" || it.status == "waiting_approval"
        }
    }

    fun upsertTransfer(item: TransferItem) {
        val current = _transfers.value.toMutableList()
        val idx = current.indexOfFirst { it.transferId == item.transferId }
        if (idx >= 0) {
            val existing = current[idx]
            val active = item.status == "transferring" || item.status == "paused"
            val merged = if (active && !item.peerPaused && existing.peerPaused && item.speedBps == 0L) {
                item.copy(peerPaused = true)
            } else if (!active) {
                item.copy(peerPaused = false)
            } else {
                item
            }
            current[idx] = merged
        } else {
            current.add(0, item)
            if (current.size > 150) {
                current.subList(150, current.size).clear()
            }
        }
        _transfers.value = current
    }
}

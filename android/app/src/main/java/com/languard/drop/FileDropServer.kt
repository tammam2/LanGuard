package com.languard.drop

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import java.io.BufferedInputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

internal class FileDropServer(
    private val scope: CoroutineScope,
    private val settingsStore: SettingsStore,
    private val storage: FileDropStorage,
    private val state: FileDropState
) {
    private val handlers = FileDropReceiveHandlers(storage, state)

    private var serverSocket: ServerSocket? = null
    private var serverJob: Job? = null

    fun startServer() {
        stopServer()
        serverJob = scope.launch(Dispatchers.IO) {
            try {
                val srv = ServerSocket().apply {
                    reuseAddress = true
                    bind(InetSocketAddress(FileDropEngine.FILE_DROP_PORT))
                }
                serverSocket = srv
                while (isActive && !srv.isClosed) {
                    val client = srv.accept()
                    scope.launch(Dispatchers.IO) {
                        handleIncomingConnection(client)
                    }
                }
            } catch (_: Exception) {
            }
        }
    }

    fun stopServer() {
        serverJob?.cancel()
        serverJob = null
        try { serverSocket?.close() } catch (_: Exception) {}
        serverSocket = null
    }

    private suspend fun handleIncomingConnection(socket: Socket) {
        val peerIp = socket.inetAddress.hostAddress ?: "Unknown"
        var transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        var progress: TransferItem? = null
        try {
            socket.tcpNoDelay = true
            val input = BufferedInputStream(socket.getInputStream(), FileDropProtocol.CHUNK_SIZE)
            val output = socket.getOutputStream()

            val headerLine = FileDropProtocol.readLineUtf8(input) ?: return
            val header = JSONObject(headerLine)

            transferId = header.optString("transfer_id", transferId)
            val batchId = header.optString("batch_id", "").ifBlank { null }
            val batchTotal = if (header.has("batch_total") && !header.isNull("batch_total")) {
                header.optLong("batch_total", 0L).takeIf { it > 0L }
            } else null

            state.cancelFlags[transferId] = cancelFlag
            state.activeSockets[transferId] = socket

            val kind = header.optString("kind", "file")
            val filename = storage.sanitizeName(header.optString("filename", "drop"), "drop")
            val totalSize = header.optLong("size", 0L)
            val fileCount = header.optLong("file_count", 1L).coerceAtLeast(1L)
            val senderName = header.optString("sender_name", peerIp)
            val requireAck = header.optBoolean("require_ack", false)
            val isFolder = kind == "folder"
            val isText = kind == "text"

            val settings = settingsStore.current
            val accepted = resolveApproval(
                transferId = transferId,
                batchId = batchId,
                batchTotal = batchTotal,
                filename = filename,
                isFolder = isFolder,
                isText = isText,
                totalSize = totalSize,
                fileCount = fileCount,
                senderName = senderName,
                peerIp = peerIp,
                receivePolicy = settings.receivePolicy
            )

            val expectedSha256 = header.optString("sha256", "").takeIf { it.length == 64 }
            val partFile = storage.partFileFor(transferId)
            val resumeOffset = if (accepted && !isFolder && !isText && partFile.exists() && partFile.length() <= totalSize) {
                partFile.length()
            } else {
                0L
            }
            if (requireAck) {
                output.write(FileDropProtocol.buildAckJson(accepted, resumeOffset))
                output.flush()
            }

            if (!accepted) {
                state.upsertTransfer(
                    TransferItem(
                        transferId = transferId,
                        batchId = batchId,
                        batchTotal = batchTotal,
                        filename = filename,
                        isFolder = isFolder,
                        filesTransferred = 0,
                        totalFiles = fileCount,
                        peerName = senderName,
                        peerIp = peerIp,
                        direction = "receive",
                        bytesTransferred = 0,
                        totalBytes = totalSize,
                        status = "rejected"
                    )
                )
                return
            }

            if (isText) {
                handlers.receiveText(input, transferId, totalSize, senderName, peerIp)
                return
            }

            val initialItem = TransferItem(
                transferId = transferId,
                batchId = batchId,
                batchTotal = batchTotal,
                filename = filename,
                isFolder = isFolder,
                filesTransferred = 0,
                totalFiles = fileCount,
                peerName = senderName,
                peerIp = peerIp,
                direction = "receive",
                bytesTransferred = 0,
                totalBytes = totalSize,
                status = "transferring"
            )
            progress = initialItem
            state.upsertTransfer(initialItem)

            if (!isFolder) {
                handlers.receiveSingleFile(
                    input = input,
                    initialItem = initialItem,
                    partFile = partFile,
                    resumeOffset = resumeOffset,
                    totalSize = totalSize,
                    filename = filename,
                    expectedSha256 = expectedSha256,
                    autoSortSubfolders = settings.autoSortSubfolders,
                    cancelFlag = cancelFlag,
                    onProgress = { progress = it }
                )
            } else {
                handlers.receiveFolder(
                    input = input,
                    initialItem = initialItem,
                    filename = filename,
                    totalSize = totalSize,
                    fileCount = fileCount,
                    cancelFlag = cancelFlag,
                    onProgress = { progress = it }
                )
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                storage.deletePartFileSafely(transferId)
            }
            progress?.let {
                if (cancelFlag.get()) {
                    state.upsertTransfer(
                        it.copy(
                            status = "cancelled",
                            paused = false,
                            peerPaused = false,
                            speedBps = 0,
                            etaSecs = null
                        )
                    )
                } else {
                    state.upsertTransfer(
                        it.copy(
                            status = "failed",
                            speedBps = 0,
                            etaSecs = null,
                            errorMessage = FileDropProtocol.friendlyError(e, peerIp)
                        )
                    )
                }
            }
        } finally {
            state.cancelFlags.remove(transferId)
            state.activeSockets.remove(transferId)
            try { socket.close() } catch (_: Exception) {}
        }
    }

    private suspend fun resolveApproval(
        transferId: String,
        batchId: String?,
        batchTotal: Long?,
        filename: String,
        isFolder: Boolean,
        isText: Boolean,
        totalSize: Long,
        fileCount: Long,
        senderName: String,
        peerIp: String,
        receivePolicy: String
    ): Boolean {
        val now = System.currentTimeMillis()
        val isTrusted = (state.autoAcceptUntilMs[peerIp] ?: 0L) > now
        val isAcceptedBatch = batchId != null && (state.acceptedBatches[batchId] ?: 0L) > now
        val autoAccepted = when (receivePolicy) {
            "auto_all" -> true
            "auto_trusted" -> isTrusted
            else -> isTrusted
        }

        if (autoAccepted || isAcceptedBatch || isText) {
            if (batchId != null) {
                state.acceptedBatches[batchId] = now + FileDropProtocol.BATCH_TRUST_WINDOW_MS
            }
            return true
        }

        val deferred = CompletableDeferred<Boolean>()
        state.approvalChannels[transferId] = deferred
        state.addPendingIncoming(
            PendingIncomingTransfer(
                transferId = transferId,
                batchId = batchId,
                batchTotal = batchTotal,
                filename = filename,
                isFolder = isFolder,
                totalBytes = totalSize,
                fileCount = fileCount,
                senderName = senderName,
                senderIp = peerIp
            )
        )

        val decision = withTimeoutOrNull(FileDropProtocol.APPROVAL_TIMEOUT_MS) { deferred.await() } ?: false
        state.approvalChannels.remove(transferId)
        state.removePendingIncoming(transferId)
        if (decision && batchId != null) {
            state.acceptedBatches[batchId] = System.currentTimeMillis() + FileDropProtocol.BATCH_TRUST_WINDOW_MS
        }
        return decision
    }
}

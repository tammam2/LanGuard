package com.languard.drop

import android.content.Context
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
    private val context: Context,
    private val scope: CoroutineScope,
    private val settingsStore: SettingsStore,
    private val storage: FileDropStorage,
    private val state: FileDropState
) {
    private val handlers = FileDropReceiveHandlers(storage, state)

    private var plainServerSocket: ServerSocket? = null
    private var tlsServerSocket: ServerSocket? = null
    private var plainServerJob: Job? = null
    private var tlsServerJob: Job? = null

    fun startServer() {
        stopServer()
        plainServerJob = scope.launch(Dispatchers.IO) {
            try {
                val srv = ServerSocket().apply {
                    reuseAddress = true
                    bind(InetSocketAddress(FileDropEngine.FILE_DROP_PORT))
                }
                plainServerSocket = srv
                while (isActive && !srv.isClosed) {
                    val client = srv.accept()
                    if (!settingsStore.current.allowLegacyPlaintext) {
                        try { client.close() } catch (_: Exception) {}
                        continue
                    }
                    scope.launch(Dispatchers.IO) {
                        handleIncomingConnection(client)
                    }
                }
            } catch (_: Exception) {
            }
        }
        tlsServerJob = scope.launch(Dispatchers.IO) {
            try {
                val srv = LanTlsManager.createServerSocket(context) ?: return@launch
                tlsServerSocket = srv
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
        plainServerJob?.cancel()
        tlsServerJob?.cancel()
        plainServerJob = null
        tlsServerJob = null
        try { plainServerSocket?.close() } catch (_: Exception) {}
        try { tlsServerSocket?.close() } catch (_: Exception) {}
        plainServerSocket = null
        tlsServerSocket = null
    }

    private suspend fun handleIncomingConnection(socket: Socket) {
        val peerIp = socket.inetAddress.hostAddress ?: "Unknown"
        var transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        var progress: TransferItem? = null
        try {
            socket.tcpNoDelay = true
            socket.soTimeout = FileDropProtocol.HEADER_READ_TIMEOUT_MS
            val input = BufferedInputStream(socket.getInputStream(), FileDropProtocol.CHUNK_SIZE)
            val output = socket.getOutputStream()

            val headerLine = FileDropProtocol.readLineUtf8(input) ?: return
            socket.soTimeout = 0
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
            val requestedCompression = header.optString("compression", "").ifBlank { null }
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
            val agreedCompression = if (accepted && !isText && resumeOffset == 0L) {
                FileDropCompress.negotiateCompression(settings.compressionMode, requestedCompression, filename, isFolder)
            } else {
                null
            }
            val manifest = parseFolderManifest(header)
            val skipFiles = if (accepted && isFolder) {
                storage.findSkipFilesForFolder(filename, manifest)
            } else {
                emptyList()
            }
            val skipBytes = if (skipFiles.isNotEmpty()) {
                val skipSet = skipFiles.toSet()
                manifest.filter { it.first in skipSet }.sumOf { it.second }
            } else {
                0L
            }

            if (requireAck) {
                output.write(
                    FileDropProtocol.buildAckJson(
                        accepted = accepted,
                        resumeOffset = resumeOffset,
                        compression = agreedCompression,
                        skipFiles = skipFiles
                    )
                )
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
                filesTransferred = skipFiles.size.toLong(),
                totalFiles = fileCount,
                peerName = senderName,
                peerIp = peerIp,
                direction = "receive",
                bytesTransferred = skipBytes,
                totalBytes = totalSize,
                status = "transferring"
            )
            progress = initialItem
            state.upsertTransfer(initialItem)

            val useDeflate = agreedCompression == "deflate"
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
                    useDeflate = useDeflate,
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
                    initialSkippedFiles = skipFiles.size.toLong(),
                    initialSkippedBytes = skipBytes,
                    cancelFlag = cancelFlag,
                    onProgress = { progress = it }
                )
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                storage.deletePartFileSafely(transferId)
            }
            progress?.let {
                val status = if (cancelFlag.get()) "cancelled" else "failed"
                state.upsertTransfer(
                    it.copy(
                        status = status,
                        paused = false,
                        peerPaused = false,
                        speedBps = 0,
                        etaSecs = null,
                        errorMessage = if (cancelFlag.get()) null else FileDropProtocol.friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            state.cancelFlags.remove(transferId)
            state.pauseFlags.remove(transferId)
            state.activeSockets.remove(transferId)
            try { socket.close() } catch (_: Exception) {}
        }
    }

    private fun parseFolderManifest(header: JSONObject): List<Pair<String, Long>> {
        val arr = header.optJSONArray("folder_manifest") ?: return emptyList()
        val result = mutableListOf<Pair<String, Long>>()
        for (i in 0 until arr.length()) {
            val obj = arr.optJSONObject(i) ?: continue
            val rel = obj.optString("rel_path", "")
            val sz = obj.optLong("size", -1L)
            if (rel.isNotEmpty() && sz >= 0L) result.add(rel to sz)
        }
        return result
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
        val isRejectedBatch = batchId != null && (state.rejectedBatches[batchId] ?: 0L) > now
        val autoAccepted = when (receivePolicy) {
            "auto_all" -> true
            "auto_trusted" -> isTrusted
            else -> false
        }

        if (isRejectedBatch && !autoAccepted && !isText) {
            return false
        }
        if (autoAccepted || isAcceptedBatch || isText) {
            if (batchId != null) {
                state.acceptedBatches[batchId] = now + FileDropProtocol.BATCH_TRUST_WINDOW_MS
            }
            return true
        }

        val myDeferred = CompletableDeferred<Boolean>()
        if (batchId != null) {
            val existing = state.pendingBatchApprovals.putIfAbsent(batchId, myDeferred)
            if (existing != null) {
                return withTimeoutOrNull(FileDropProtocol.APPROVAL_TIMEOUT_MS) { existing.await() } ?: false
            }
        }

        state.approvalChannels[transferId] = myDeferred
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

        val decision = withTimeoutOrNull(FileDropProtocol.APPROVAL_TIMEOUT_MS) { myDeferred.await() } ?: false
        state.approvalChannels.remove(transferId)
        state.removePendingIncoming(transferId)
        if (batchId != null) {
            state.pendingBatchApprovals.remove(batchId, myDeferred)
            val stamp = System.currentTimeMillis()
            if (decision) {
                state.acceptedBatches[batchId] = stamp + FileDropProtocol.BATCH_TRUST_WINDOW_MS
            } else {
                state.rejectedBatches[batchId] = stamp + FileDropProtocol.REJECTED_BATCH_WINDOW_MS
            }
            myDeferred.complete(decision)
        }
        return decision
    }
}

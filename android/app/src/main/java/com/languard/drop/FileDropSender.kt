package com.languard.drop

import android.content.Context
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import java.io.BufferedOutputStream
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

internal class FileDropSender(
    private val context: Context,
    private val settingsStore: SettingsStore,
    private val storage: FileDropStorage,
    private val state: FileDropState,
    private val peerLookup: (ip: String) -> PeerDevice?
) {
    suspend fun sendText(peerIp: String, peerName: String, text: String) = withContext(Dispatchers.IO) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return@withContext
        val bytes = trimmed.toByteArray(Charsets.UTF_8)
        val transferId = UUID.randomUUID().toString()
        val preview = trimmed.lines().firstOrNull()?.take(48) ?: "Clipboard Text"

        val item = TransferItem(
            transferId = transferId,
            filename = preview,
            isFolder = false,
            isText = true,
            textContent = trimmed,
            filesTransferred = 0,
            totalFiles = 1,
            peerName = peerName,
            peerIp = peerIp,
            direction = "send",
            bytesTransferred = 0,
            totalBytes = bytes.size.toLong(),
            status = "connecting"
        )
        state.upsertTransfer(item)

        try {
            val peer = peerLookup(peerIp)
            FileDropProtocol.openTransferSocket(peerIp, peer, settingsStore.current).use { socket ->
                val out = BufferedOutputStream(socket.getOutputStream(), FileDropProtocol.CHUNK_SIZE)
                val header = FileDropProtocol.buildHeaderJson(
                    transferId = transferId,
                    kind = "text",
                    filename = preview,
                    size = bytes.size.toLong(),
                    fileCount = 1L,
                    senderName = settingsStore.current.deviceName
                )
                out.write(header)
                out.flush()

                if (!FileDropProtocol.waitForReceiverAck(socket)) {
                    state.upsertTransfer(item.copy(status = "rejected", errorMessage = "Rejected by $peerName"))
                    return@withContext
                }

                out.write(bytes)
                out.flush()
                state.upsertTransfer(
                    item.copy(
                        bytesTransferred = bytes.size.toLong(),
                        filesTransferred = 1,
                        status = "completed"
                    )
                )
            }
        } catch (e: Exception) {
            state.upsertTransfer(
                item.copy(status = "failed", errorMessage = FileDropProtocol.friendlyError(e, peerIp))
            )
        }
    }

    suspend fun sendUris(peerIp: String, peerName: String, uris: List<Uri>) = withContext(Dispatchers.IO) {
        val batchId = if (uris.size > 1) UUID.randomUUID().toString() else null
        val batchTotal = if (uris.size > 1) uris.size.toLong() else null
        coroutineScope {
            uris.map { uri ->
                async {
                    sendSingleUri(peerIp, peerName, uri, batchId, batchTotal)
                }
            }.awaitAll()
        }
    }

    suspend fun sendSingleUri(
        peerIp: String,
        peerName: String,
        uri: Uri,
        batchId: String? = null,
        batchTotal: Long? = null,
        existingTransferId: String? = null,
        isRetry: Boolean = false
    ) = withContext(Dispatchers.IO) {
        val (filename, totalSize) = storage.queryUriNameAndSize(uri)
        val transferId = existingTransferId ?: UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        val pauseFlag = AtomicBoolean(false)
        state.cancelFlags[transferId] = cancelFlag
        state.pauseFlags[transferId] = pauseFlag

        var item = TransferItem(
            transferId = transferId,
            batchId = batchId,
            batchTotal = batchTotal,
            filename = filename,
            isFolder = false,
            filesTransferred = 0,
            totalFiles = 1,
            peerName = peerName,
            peerIp = peerIp,
            direction = "send",
            bytesTransferred = 0,
            totalBytes = totalSize,
            status = "connecting",
            sourceUri = uri,
            canRetry = false
        )
        state.upsertTransfer(item)

        try {
            val settings = settingsStore.current
            val fileSha256 = storage.computeUriSha256(uri)
            val wantCompression = if (settings.compressionMode == "auto" && FileDropCompress.shouldCompressFilename(filename)) {
                "deflate"
            } else {
                null
            }
            val peer = peerLookup(peerIp)
            FileDropProtocol.openTransferSocket(peerIp, peer, settings).use { socket ->
                state.activeSockets[transferId] = socket
                val out = BufferedOutputStream(socket.getOutputStream(), FileDropProtocol.CHUNK_SIZE)
                val header = FileDropProtocol.buildHeaderJson(
                    transferId = transferId,
                    kind = "file",
                    filename = filename,
                    size = totalSize,
                    fileCount = 1L,
                    senderName = settings.deviceName,
                    batchId = batchId,
                    batchTotal = batchTotal,
                    sha256 = fileSha256,
                    isRetry = isRetry,
                    compression = wantCompression
                )
                out.write(header)
                out.flush()

                item = item.copy(status = "waiting_approval")
                state.upsertTransfer(item)

                val ack = FileDropProtocol.waitForReceiverAckInfo(socket)
                if (!ack.accepted) {
                    state.upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            canRetry = true,
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                val resumeOffset = ack.resumeOffset.coerceIn(0L, totalSize)
                val useDeflate = resumeOffset == 0L && ack.compression == "deflate"
                val throttle = FileDropProtocol.TokenBucketThrottle(settings.maxTransferMbps)
                item = item.copy(status = "transferring", bytesTransferred = resumeOffset, paused = false)
                state.upsertTransfer(item)

                val buf = ByteArray(FileDropProtocol.CHUNK_SIZE)
                val input = context.contentResolver.openInputStream(uri)
                    ?: throw IllegalStateException("Cannot read selected file")
                val sent = input.use { stream ->
                    FileDropProtocol.skipBytes(stream, resumeOffset, buf)
                    if (useDeflate) {
                        val dos = FileDropCompress.wrapDeflateOutput(out)
                        val count = FileDropProtocol.copyStreamWithProgress(
                            input = stream,
                            output = dos,
                            cancelFlag = cancelFlag,
                            pauseFlag = pauseFlag,
                            initialBytes = 0L,
                            totalForEta = totalSize.coerceAtLeast(1L),
                            throttle = throttle,
                            buf = buf
                        ) { bytes, spd, eta ->
                            item = item.copy(bytesTransferred = bytes, speedBps = spd, etaSecs = eta, paused = false, status = "transferring")
                            state.upsertTransfer(item)
                        }
                        dos.finish()
                        dos.flush()
                        count
                    } else {
                        FileDropProtocol.copyStreamWithProgress(
                            input = stream,
                            output = out,
                            cancelFlag = cancelFlag,
                            pauseFlag = pauseFlag,
                            initialBytes = resumeOffset,
                            totalForEta = (totalSize - resumeOffset).coerceAtLeast(1L),
                            throttle = throttle,
                            buf = buf
                        ) { bytes, spd, eta ->
                            item = item.copy(bytesTransferred = bytes, speedBps = spd, etaSecs = eta, paused = false, status = "transferring")
                            state.upsertTransfer(item)
                        }
                    }
                }
                out.flush()
                val cancelled = cancelFlag.get()
                item = item.copy(
                    bytesTransferred = sent,
                    totalBytes = maxOf(totalSize, sent),
                    filesTransferred = if (cancelled) 0 else 1,
                    speedBps = 0,
                    etaSecs = null,
                    paused = false,
                    canRetry = cancelled,
                    sha256Verified = null,
                    status = if (cancelled) "cancelled" else "completed"
                )
                state.upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                state.upsertTransfer(
                    item.copy(status = "cancelled", paused = false, canRetry = true, speedBps = 0, etaSecs = null)
                )
            } else {
                state.upsertTransfer(
                    item.copy(
                        status = "failed",
                        paused = false,
                        canRetry = true,
                        speedBps = 0,
                        etaSecs = null,
                        errorMessage = FileDropProtocol.friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            state.cancelFlags.remove(transferId)
            state.pauseFlags.remove(transferId)
            state.activeSockets.remove(transferId)
        }
    }
}

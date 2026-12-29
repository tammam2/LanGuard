package com.languard.drop

import android.content.Context
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.BufferedOutputStream
import java.io.File
import java.io.FileInputStream
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

internal class FileDropBatchSender(
    private val context: Context,
    private val settingsStore: SettingsStore,
    private val storage: FileDropStorage,
    private val state: FileDropState
) {
    suspend fun sendFolderTree(peerIp: String, peerName: String, treeUri: Uri) = withContext(Dispatchers.IO) {
        val rootDoc = DocumentFile.fromTreeUri(context, treeUri) ?: return@withContext
        val folderName = storage.sanitizeName(rootDoc.name ?: "SharedFolder", "SharedFolder")
        val entries = mutableListOf<FileDropStorage.FolderDocEntry>()
        storage.collectDocFiles(rootDoc, "", entries)
        if (entries.isEmpty()) return@withContext

        val transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        state.cancelFlags[transferId] = cancelFlag

        val totalBytes = entries.sumOf { it.size }
        val totalFiles = entries.size.toLong()

        var item = TransferItem(
            transferId = transferId,
            filename = folderName,
            isFolder = true,
            filesTransferred = 0,
            totalFiles = totalFiles,
            peerName = peerName,
            peerIp = peerIp,
            direction = "send",
            bytesTransferred = 0,
            totalBytes = totalBytes,
            status = "connecting"
        )
        state.upsertTransfer(item)

        try {
            FileDropProtocol.openSocket(peerIp).use { socket ->
                state.activeSockets[transferId] = socket
                val out = BufferedOutputStream(socket.getOutputStream(), FileDropProtocol.CHUNK_SIZE)
                val header = FileDropProtocol.buildHeaderJson(
                    transferId = transferId,
                    kind = "folder",
                    filename = folderName,
                    size = totalBytes,
                    fileCount = totalFiles,
                    senderName = settingsStore.current.deviceName
                )
                out.write(header)
                out.flush()

                item = item.copy(status = "waiting_approval")
                state.upsertTransfer(item)

                if (!FileDropProtocol.waitForReceiverAck(socket)) {
                    state.upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                item = item.copy(status = "transferring")
                state.upsertTransfer(item)

                val buf = ByteArray(FileDropProtocol.CHUNK_SIZE)
                var sentTotal = 0L
                val startedMs = System.currentTimeMillis()
                var lastUiUpdate = 0L

                entries.forEachIndexed { idx, entry ->
                    if (cancelFlag.get()) return@forEachIndexed
                    out.write(FileDropProtocol.buildFolderEntryJson(entry.relPath, entry.size))

                    context.contentResolver.openInputStream(entry.uri)?.use { stream ->
                        var rem = entry.size
                        while (rem > 0) {
                            if (cancelFlag.get()) break
                            val toRead = minOf(rem, buf.size.toLong()).toInt()
                            val n = stream.read(buf, 0, toRead)
                            if (n <= 0) break
                            out.write(buf, 0, n)
                            rem -= n
                            sentTotal += n
                            val now = System.currentTimeMillis()
                            if (now - lastUiUpdate > FileDropProtocol.UI_THROTTLE_MS) {
                                lastUiUpdate = now
                                val (spd, eta) = FileDropProtocol.calcSpeedAndEta(startedMs, sentTotal, totalBytes)
                                item = item.copy(
                                    bytesTransferred = sentTotal,
                                    speedBps = spd,
                                    etaSecs = eta
                                )
                                state.upsertTransfer(item)
                            }
                        }
                    }
                    item = item.copy(
                        bytesTransferred = sentTotal,
                        filesTransferred = (idx + 1).toLong()
                    )
                    if ((idx + 1) % 3 == 0 || idx + 1 == entries.size) {
                        state.upsertTransfer(item)
                    }
                }

                out.flush()
                item = item.copy(
                    bytesTransferred = sentTotal,
                    filesTransferred = if (cancelFlag.get()) item.filesTransferred else totalFiles,
                    speedBps = 0,
                    etaSecs = null,
                    status = if (cancelFlag.get()) "cancelled" else "completed"
                )
                state.upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                state.upsertTransfer(item.copy(status = "cancelled", speedBps = 0, etaSecs = null))
            } else {
                state.upsertTransfer(
                    item.copy(
                        status = "failed",
                        speedBps = 0,
                        etaSecs = null,
                        errorMessage = FileDropProtocol.friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            state.cancelFlags.remove(transferId)
            state.activeSockets.remove(transferId)
        }
    }

    suspend fun sendInstalledApps(peerIp: String, peerName: String, apps: List<InstalledAppInfo>) = withContext(Dispatchers.IO) {
        val batchId = if (apps.size > 1) UUID.randomUUID().toString() else null
        val batchTotal = if (apps.size > 1) apps.size.toLong() else null
        for (app in apps) {
            sendInstalledApp(peerIp, peerName, app, batchId, batchTotal)
        }
    }

    suspend fun sendInstalledApp(
        peerIp: String,
        peerName: String,
        app: InstalledAppInfo,
        batchId: String? = null,
        batchTotal: Long? = null
    ) = withContext(Dispatchers.IO) {
        val safeBase = storage.sanitizeName(app.label, app.packageName)
        var tempBundle: File? = null
        val transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        state.cancelFlags[transferId] = cancelFlag

        try {
            val fileToSend: File
            val sendName: String
            if (!app.isSplit) {
                fileToSend = File(app.sourceApkPath)
                sendName = "$safeBase.apk"
            } else {
                sendName = "$safeBase.apks"
                tempBundle = storage.buildApkBundleFile(app)
                fileToSend = tempBundle
            }

            val totalSize = fileToSend.length()
            var item = TransferItem(
                transferId = transferId,
                batchId = batchId,
                batchTotal = batchTotal,
                filename = sendName,
                isFolder = false,
                filesTransferred = 0,
                totalFiles = 1,
                peerName = peerName,
                peerIp = peerIp,
                direction = "send",
                bytesTransferred = 0,
                totalBytes = totalSize,
                status = "connecting"
            )
            state.upsertTransfer(item)

            FileDropProtocol.openSocket(peerIp).use { socket ->
                state.activeSockets[transferId] = socket
                val out = BufferedOutputStream(socket.getOutputStream(), FileDropProtocol.CHUNK_SIZE)
                val header = FileDropProtocol.buildHeaderJson(
                    transferId = transferId,
                    kind = "file",
                    filename = sendName,
                    size = totalSize,
                    fileCount = 1L,
                    senderName = settingsStore.current.deviceName,
                    batchId = batchId,
                    batchTotal = batchTotal
                )
                out.write(header)
                out.flush()

                item = item.copy(status = "waiting_approval")
                state.upsertTransfer(item)

                if (!FileDropProtocol.waitForReceiverAck(socket)) {
                    state.upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                item = item.copy(status = "transferring")
                state.upsertTransfer(item)

                val sent = FileInputStream(fileToSend).use { fis ->
                    FileDropProtocol.copyStreamWithProgress(
                        input = fis,
                        output = out,
                        cancelFlag = cancelFlag,
                        totalForEta = totalSize
                    ) { bytes, spd, eta ->
                        item = item.copy(
                            bytesTransferred = bytes,
                            speedBps = spd,
                            etaSecs = eta
                        )
                        state.upsertTransfer(item)
                    }
                }
                out.flush()
                item = item.copy(
                    bytesTransferred = sent,
                    filesTransferred = if (cancelFlag.get()) 0 else 1,
                    speedBps = 0,
                    etaSecs = null,
                    status = if (cancelFlag.get()) "cancelled" else "completed"
                )
                state.upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                val existing = state.transfers.value.find { it.transferId == transferId }
                if (existing != null) {
                    state.upsertTransfer(existing.copy(status = "cancelled", speedBps = 0, etaSecs = null))
                }
            } else {
                state.upsertTransfer(
                    TransferItem(
                        transferId = transferId,
                        batchId = batchId,
                        batchTotal = batchTotal,
                        filename = safeBase,
                        peerName = peerName,
                        peerIp = peerIp,
                        direction = "send",
                        status = "failed",
                        errorMessage = FileDropProtocol.friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            state.cancelFlags.remove(transferId)
            state.activeSockets.remove(transferId)
            tempBundle?.delete()
        }
    }
}

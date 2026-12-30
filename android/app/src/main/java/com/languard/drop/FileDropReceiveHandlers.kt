package com.languard.drop

import android.net.Uri
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.atomic.AtomicBoolean

internal class FileDropReceiveHandlers(
    private val storage: FileDropStorage,
    private val state: FileDropState
) {
    fun receiveText(
        input: InputStream,
        transferId: String,
        totalSize: Long,
        senderName: String,
        peerIp: String
    ) {
        val cappedSize = totalSize.coerceIn(0L, FileDropProtocol.MAX_TEXT_BYTES).toInt()
        val raw = ByteArray(cappedSize)
        var offset = 0
        while (offset < cappedSize) {
            val n = input.read(raw, offset, cappedSize - offset)
            if (n <= 0) break
            offset += n
        }
        val textBody = String(raw, 0, offset, Charsets.UTF_8)
        val preview = textBody.lines().firstOrNull()?.take(48) ?: "Clipboard Text"
        state.upsertTransfer(
            TransferItem(
                transferId = transferId,
                filename = preview,
                isFolder = false,
                isText = true,
                textContent = textBody,
                filesTransferred = 1,
                totalFiles = 1,
                peerName = senderName,
                peerIp = peerIp,
                direction = "receive",
                bytesTransferred = offset.toLong(),
                totalBytes = offset.toLong(),
                status = "completed"
            )
        )
    }

    fun receiveSingleFile(
        input: InputStream,
        initialItem: TransferItem,
        partFile: File,
        resumeOffset: Long,
        totalSize: Long,
        filename: String,
        expectedSha256: String?,
        autoSortSubfolders: Boolean,
        useDeflate: Boolean = false,
        cancelFlag: AtomicBoolean,
        onProgress: (TransferItem) -> Unit
    ) {
        var item = initialItem
        val transferId = item.transferId
        val pauseFlag = AtomicBoolean(false)
        state.pauseFlags[transferId] = pauseFlag
        val subFolder = if (autoSortSubfolders) storage.autoSortCategory(filename) else null
        val directPair = if (resumeOffset == 0L) storage.openDirectTempFileIfAvailable(subFolder, filename) else null
        val stagingFile = directPair?.first ?: partFile
        val sourceInput: InputStream = if (useDeflate) FileDropCompress.wrapInflateInput(input) else input

        val receivedTotal = try {
            FileOutputStream(stagingFile, directPair == null && resumeOffset > 0L).use { out ->
                val total = FileDropProtocol.copyStreamWithProgress(
                    input = sourceInput,
                    output = out,
                    cancelFlag = cancelFlag,
                    pauseFlag = pauseFlag,
                    maxBytes = (totalSize - resumeOffset).coerceAtLeast(0L),
                    initialBytes = resumeOffset,
                    totalForEta = (totalSize - resumeOffset).coerceAtLeast(1L)
                ) { bytes, spd, eta ->
                    item = item.copy(
                        bytesTransferred = bytes,
                        speedBps = spd,
                        etaSecs = eta,
                        paused = false,
                        status = "transferring"
                    )
                    onProgress(item)
                    state.upsertTransfer(item)
                }
                out.flush()
                total
            }
        } finally {
            state.pauseFlags.remove(transferId)
        }

        var shaVerified: Boolean? = null
        var finalUri: Uri? = null
        val finalStatus = when {
            cancelFlag.get() -> {
                stagingFile.delete()
                "cancelled"
            }
            receivedTotal >= totalSize -> {
                val shaOk = if (expectedSha256 != null) {
                    val actual = storage.computeFileSha256(stagingFile)
                    actual != null && actual.equals(expectedSha256, ignoreCase = true)
                } else {
                    true
                }
                if (!shaOk) {
                    stagingFile.delete()
                    shaVerified = false
                    "failed"
                } else {
                    if (expectedSha256 != null) shaVerified = true
                    if (directPair != null) {
                        val destFile = directPair.second
                        if (destFile.exists()) destFile.delete()
                        if (!stagingFile.renameTo(destFile)) {
                            stagingFile.copyTo(destFile, overwrite = true)
                            stagingFile.delete()
                        }
                        finalUri = storage.fileToUri(destFile)
                    } else {
                        val handle = storage.openReceiveOutput(subFolder, filename)
                        handle.output.use { destOut ->
                            FileInputStream(stagingFile).use { srcIn ->
                                srcIn.copyTo(destOut, FileDropProtocol.CHUNK_SIZE)
                            }
                            destOut.flush()
                        }
                        stagingFile.delete()
                        finalUri = handle.uri
                    }
                    "completed"
                }
            }
            else -> {
                if (directPair != null) stagingFile.delete()
                "failed" // Keep lgparts partFile on disk so sender Retry resumes from exact byte!
            }
        }

        item = item.copy(
            bytesTransferred = receivedTotal,
            filesTransferred = if (finalStatus == "completed") 1 else 0,
            speedBps = 0,
            etaSecs = null,
            paused = false,
            savedUri = finalUri,
            sha256Verified = shaVerified,
            errorMessage = if (shaVerified == false) "SHA-256 mismatch" else null,
            status = finalStatus
        )
        state.upsertTransfer(item)
    }

    fun receiveFolder(
        input: InputStream,
        initialItem: TransferItem,
        filename: String,
        totalSize: Long,
        fileCount: Long,
        initialSkippedFiles: Long = 0L,
        initialSkippedBytes: Long = 0L,
        cancelFlag: AtomicBoolean,
        onProgress: (TransferItem) -> Unit
    ) {
        var item = initialItem
        val transferId = item.transferId
        val pauseFlag = AtomicBoolean(false)
        state.pauseFlags[transferId] = pauseFlag

        val buf = ByteArray(FileDropProtocol.CHUNK_SIZE)
        var receivedTotal = initialSkippedBytes
        var filesDone = initialSkippedFiles
        val remainingFiles = (fileCount - initialSkippedFiles).coerceAtLeast(0L)
        val startedMs = System.currentTimeMillis()
        var totalPausedMs = 0L
        var lastUiUpdate = 0L
        var connectionDropped = false
        val sessionHandles = mutableListOf<FileDropStorage.DestFileHandle>()
        val legacyRoot = storage.folderRootFileLegacy(filename)
        val createdFreshLegacyRoot = legacyRoot != null && !legacyRoot.exists()

        try {
            for (i in 0 until remainingFiles) {
                if (cancelFlag.get() || connectionDropped) break
                val entryLine = FileDropProtocol.readLineUtf8(input)
                if (entryLine == null) {
                    connectionDropped = true
                    break
                }
                val entryObj = JSONObject(entryLine)
                val relParts = storage.sanitizeRelPath(entryObj.optString("rel_path", "file_$i"))
                val fSize = entryObj.optLong("size", 0L)
                val compressedSize = if (entryObj.has("compressed_size") && !entryObj.isNull("compressed_size")) {
                    entryObj.optLong("compressed_size", -1L).takeIf { it >= 0L }
                } else null
                val leafName = relParts.lastOrNull() ?: "file_$i"
                val subPath = if (relParts.size > 1) {
                    "$filename/" + relParts.dropLast(1).joinToString("/")
                } else {
                    filename
                }
                val handle = storage.openReceiveOutput(subPath, leafName)
                sessionHandles.add(handle)
                handle.output.use { out ->
                    if (compressedSize != null) {
                        if (compressedSize > 16L * 1024L * 1024L) {
                            throw IOException("Compressed entry exceeds maximum allowed size")
                        }
                        val compBuf = ByteArray(compressedSize.toInt())
                        var readOff = 0
                        while (readOff < compBuf.size) {
                            if (pauseFlag.get() && !cancelFlag.get()) {
                                val pStart = System.currentTimeMillis()
                                while (pauseFlag.get() && !cancelFlag.get()) Thread.sleep(FileDropProtocol.PAUSE_POLL_MS)
                                totalPausedMs += (System.currentTimeMillis() - pStart).coerceAtLeast(0L)
                            }
                            if (cancelFlag.get()) break
                            val n = input.read(compBuf, readOff, compBuf.size - readOff)
                            if (n <= 0) {
                                connectionDropped = true
                                break
                            }
                            readOff += n
                        }
                        if (!cancelFlag.get() && !connectionDropped) {
                            FileDropCompress.wrapInflateInput(ByteArrayInputStream(compBuf)).use { inf ->
                                while (true) {
                                    val n = inf.read(buf)
                                    if (n <= 0) break
                                    out.write(buf, 0, n)
                                    receivedTotal += n
                                }
                            }
                        }
                    } else {
                        var rem = fSize
                        while (rem > 0) {
                            if (pauseFlag.get() && !cancelFlag.get()) {
                                val pStart = System.currentTimeMillis()
                                while (pauseFlag.get() && !cancelFlag.get()) Thread.sleep(FileDropProtocol.PAUSE_POLL_MS)
                                totalPausedMs += (System.currentTimeMillis() - pStart).coerceAtLeast(0L)
                            }
                            if (cancelFlag.get()) break
                            val toRead = minOf(rem, buf.size.toLong()).toInt()
                            val n = input.read(buf, 0, toRead)
                            if (n <= 0) {
                                connectionDropped = true
                                break
                            }
                            out.write(buf, 0, n)
                            rem -= n
                            receivedTotal += n
                            val ts = System.currentTimeMillis()
                            if (ts - lastUiUpdate > FileDropProtocol.UI_THROTTLE_MS) {
                                lastUiUpdate = ts
                                val (spd, eta) = FileDropProtocol.calcSpeedAndEta(
                                    startedMs, receivedTotal - initialSkippedBytes,
                                    (totalSize - initialSkippedBytes).coerceAtLeast(1L), totalPausedMs
                                )
                                item = item.copy(bytesTransferred = receivedTotal, speedBps = spd, etaSecs = eta, paused = false, status = "transferring")
                                onProgress(item)
                                state.upsertTransfer(item)
                            }
                        }
                    }
                    out.flush()
                }
                if (cancelFlag.get() || connectionDropped) break
                filesDone += 1L
                item = item.copy(bytesTransferred = receivedTotal, filesTransferred = filesDone)
                onProgress(item)
                if (filesDone % 3L == 0L || filesDone == fileCount) {
                    state.upsertTransfer(item)
                }
            }
        } finally {
            state.pauseFlags.remove(transferId)
        }

        if (cancelFlag.get()) {
            for (h in sessionHandles) {
                storage.deleteHandleSafely(h)
            }
            if (legacyRoot != null) {
                pruneEmptySubdirs(legacyRoot, deleteRootIfEmpty = createdFreshLegacyRoot)
            }
        }

        val finalStatus = when {
            cancelFlag.get() -> "cancelled"
            !connectionDropped && receivedTotal >= totalSize -> "completed"
            else -> "failed"
        }
        item = item.copy(bytesTransferred = receivedTotal, filesTransferred = filesDone, speedBps = 0, etaSecs = null, paused = false, status = finalStatus)
        state.upsertTransfer(item)
    }

    private fun pruneEmptySubdirs(dir: File, deleteRootIfEmpty: Boolean) {
        if (!dir.isDirectory) return
        val children = dir.listFiles() ?: return
        for (child in children) {
            if (child.isDirectory) {
                pruneEmptySubdirs(child, deleteRootIfEmpty = true)
            }
        }
        if (deleteRootIfEmpty && (dir.listFiles()?.isEmpty() == true)) {
            dir.delete()
        }
    }
}

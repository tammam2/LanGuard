package com.languard.drop

import android.net.Uri
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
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
        cancelFlag: AtomicBoolean,
        onProgress: (TransferItem) -> Unit
    ) {
        var item = initialItem
        val transferId = item.transferId
        val pauseFlag = AtomicBoolean(false)
        state.pauseFlags[transferId] = pauseFlag
        val receivedTotal = try {
            FileOutputStream(partFile, resumeOffset > 0L).use { out ->
                val total = FileDropProtocol.copyStreamWithProgress(
                    input = input,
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
                partFile.delete()
                "cancelled"
            }
            receivedTotal >= totalSize -> {
                val shaOk = if (expectedSha256 != null) {
                    val actual = storage.computeFileSha256(partFile)
                    actual != null && actual.equals(expectedSha256, ignoreCase = true)
                } else {
                    true
                }
                if (!shaOk) {
                    partFile.delete()
                    shaVerified = false
                    "failed"
                } else {
                    if (expectedSha256 != null) shaVerified = true
                    val subFolder = if (autoSortSubfolders) storage.autoSortCategory(filename) else null
                    val handle = storage.openReceiveOutput(subFolder, filename)
                    handle.output.use { destOut ->
                        FileInputStream(partFile).use { srcIn ->
                            srcIn.copyTo(destOut, FileDropProtocol.CHUNK_SIZE)
                        }
                        destOut.flush()
                    }
                    partFile.delete()
                    finalUri = handle.uri
                    "completed"
                }
            }
            else -> "failed" // Keep partFile on disk so sender Retry resumes from exact byte!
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
        cancelFlag: AtomicBoolean,
        onProgress: (TransferItem) -> Unit
    ) {
        var item = initialItem
        val buf = ByteArray(FileDropProtocol.CHUNK_SIZE)
        var receivedTotal = 0L
        val startedMs = System.currentTimeMillis()
        var lastUiUpdate = 0L

        for (i in 0 until fileCount) {
            if (cancelFlag.get()) break
            val entryLine = FileDropProtocol.readLineUtf8(input) ?: break
            val entryObj = JSONObject(entryLine)
            val relParts = storage.sanitizeRelPath(entryObj.optString("rel_path", "file_$i"))
            val fSize = entryObj.optLong("size", 0L)
            val leafName = relParts.lastOrNull() ?: "file_$i"
            val subPath = if (relParts.size > 1) {
                "$filename/" + relParts.dropLast(1).joinToString("/")
            } else {
                filename
            }
            val handle = storage.openReceiveOutput(subPath, leafName)
            handle.output.use { out ->
                var rem = fSize
                while (rem > 0) {
                    if (cancelFlag.get()) break
                    val toRead = minOf(rem, buf.size.toLong()).toInt()
                    val n = input.read(buf, 0, toRead)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    rem -= n
                    receivedTotal += n
                    val ts = System.currentTimeMillis()
                    if (ts - lastUiUpdate > FileDropProtocol.UI_THROTTLE_MS) {
                        lastUiUpdate = ts
                        val (spd, eta) = FileDropProtocol.calcSpeedAndEta(startedMs, receivedTotal, totalSize)
                        item = item.copy(
                            bytesTransferred = receivedTotal,
                            speedBps = spd,
                            etaSecs = eta
                        )
                        onProgress(item)
                        state.upsertTransfer(item)
                    }
                }
                out.flush()
            }
            item = item.copy(
                bytesTransferred = receivedTotal,
                filesTransferred = i + 1
            )
            onProgress(item)
            if ((i + 1) % 3 == 0L || i + 1 == fileCount) {
                state.upsertTransfer(item)
            }
        }

        val finalStatus = when {
            cancelFlag.get() -> "cancelled"
            receivedTotal >= totalSize -> "completed"
            else -> "failed"
        }
        item = item.copy(
            speedBps = 0,
            etaSecs = null,
            status = finalStatus
        )
        state.upsertTransfer(item)
    }
}

package com.languard.drop

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.security.MessageDigest
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class FileDropEngine(
    private val context: Context,
    private val scope: CoroutineScope,
    private val settingsStore: SettingsStore
) {
    companion object {
        const val FILE_DROP_PORT = 45457
        private const val CHUNK_SIZE = 256 * 1024
    }

    private val _transfers = MutableStateFlow<List<TransferItem>>(emptyList())
    val transfers: StateFlow<List<TransferItem>> = _transfers.asStateFlow()

    private val _pendingIncoming = MutableStateFlow<List<PendingIncomingTransfer>>(emptyList())
    val pendingIncoming: StateFlow<List<PendingIncomingTransfer>> = _pendingIncoming.asStateFlow()

    private val approvalChannels = ConcurrentHashMap<String, CompletableDeferred<Boolean>>()
    private val autoAcceptUntilMs = ConcurrentHashMap<String, Long>()
    private val acceptedBatches = ConcurrentHashMap<String, Long>()
    private val cancelFlags = ConcurrentHashMap<String, AtomicBoolean>()
    private val pauseFlags = ConcurrentHashMap<String, AtomicBoolean>()

    var sendControlCallback: ((peerIp: String, transferId: String, action: String) -> Unit)? = null

    fun onPeerControl(transferId: String, action: String) {
        when (action) {
            "pause" -> {
                val existing = _transfers.value.firstOrNull { it.transferId == transferId } ?: return
                upsertTransfer(
                    existing.copy(
                        peerPaused = true,
                        speedBps = 0L,
                        etaSecs = null
                    )
                )
            }
            "resume" -> {
                val existing = _transfers.value.firstOrNull { it.transferId == transferId } ?: return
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

    suspend fun retryTransfer(transferId: String) {
        val item = _transfers.value.firstOrNull { it.transferId == transferId } ?: return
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

    private fun partFileFor(transferId: String): File {
        val dir = File(context.cacheDir, "lgparts").apply { mkdirs() }
        val clean = transferId.filter { it.isLetterOrDigit() }.take(16)
        return File(dir, "part_$clean.lgpart")
    }

    private fun computeFileSha256(file: File): String? = try {
        val md = MessageDigest.getInstance("SHA-256")
        FileInputStream(file).use { fis ->
            val buf = ByteArray(128 * 1024)
            while (true) {
                val n = fis.read(buf)
                if (n <= 0) break
                md.update(buf, 0, n)
            }
        }
        md.digest().joinToString("") { "%02x".format(it) }
    } catch (_: Exception) {
        null
    }

    private fun computeUriSha256(uri: Uri): String? {
        return try {
            val md = MessageDigest.getInstance("SHA-256")
            val stream = context.contentResolver.openInputStream(uri) ?: return null
            stream.use { fis ->
                val buf = ByteArray(128 * 1024)
                while (true) {
                    val n = fis.read(buf)
                    if (n <= 0) break
                    md.update(buf, 0, n)
                }
            }
            md.digest().joinToString("") { "%02x".format(it) }
        } catch (_: Exception) {
            null
        }
    }
    private val activeSockets = ConcurrentHashMap<String, Socket>()

    private var serverSocket: ServerSocket? = null
    private var serverJob: Job? = null

    fun startServer() {
        stopServer()
        serverJob = scope.launch(Dispatchers.IO) {
            try {
                val srv = ServerSocket().apply {
                    reuseAddress = true
                    bind(InetSocketAddress(FILE_DROP_PORT))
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

    fun respondToIncoming(transferId: String, accept: Boolean, trustSender5Min: Boolean = false) {
        val pending = _pendingIncoming.value.find { it.transferId == transferId }
        if (accept && pending != null) {
            if (trustSender5Min) {
                autoAcceptUntilMs[pending.senderIp] = System.currentTimeMillis() + 5 * 60 * 1000L
            }
            if (!pending.batchId.isNullOrBlank()) {
                acceptedBatches[pending.batchId] = System.currentTimeMillis() + 15 * 60 * 1000L
            }
        }
        approvalChannels.remove(transferId)?.complete(accept)
        _pendingIncoming.value = _pendingIncoming.value.filterNot { it.transferId == transferId }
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
        try {
            val pf = partFileFor(transferId)
            if (pf.exists()) pf.delete()
        } catch (_: Exception) {
        }
    }

    fun clearHistory() {
        _transfers.value = _transfers.value.filter {
            it.status == "transferring" || it.status == "connecting" || it.status == "waiting_approval"
        }
    }

    private fun upsertTransfer(item: TransferItem) {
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

    private fun readLineUtf8(input: InputStream): String? {
        val baos = ByteArrayOutputStream()
        while (true) {
            val b = input.read()
            if (b == -1) {
                return if (baos.size() == 0) null else baos.toString("UTF-8")
            }
            if (b == '\n'.code) {
                return baos.toString("UTF-8").trimEnd('\r')
            }
            baos.write(b)
        }
    }

    /**
     * Preserves Arabic and all Unicode characters!
     * Only removes filesystem-illegal characters (slashes, quotes, wildcards, control chars).
     */
    private fun sanitizeName(raw: String, fallback: String = "received_file"): String {
        val leaf = raw.replace('\\', '/').substringAfterLast('/').trim()
        val clean = leaf
            .replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001F]"), "_")
            .trim()
            .trimEnd('.')
        return if (clean.isBlank() || clean == "." || clean == "..") fallback else clean
    }

    private fun sanitizeRelPath(raw: String): List<String> {
        return raw.replace('\\', '/')
            .split('/')
            .map { sanitizeName(it, "") }
            .filter { it.isNotEmpty() && it != "." && it != ".." }
    }

    private fun autoSortCategory(filename: String): String {
        val ext = filename.substringAfterLast('.', "").lowercase()
        return when (ext) {
            "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "svg" -> "Images"
            "mp4", "mkv", "mov", "avi", "webm", "3gp", "flv", "wmv" -> "Videos"
            "apk", "apks", "xapk", "apkm" -> "APKs"
            else -> "Files"
        }
    }

    private fun guessMimeType(filename: String): String {
        val ext = filename.substringAfterLast('.', "").lowercase()
        if (ext == "apk") return "application/vnd.android.package-archive"
        if (ext == "apks") return "application/octet-stream"
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }

    private fun splitStemExt(filename: String): Pair<String, String> {
        val dot = filename.lastIndexOf('.')
        return if (dot > 0 && dot < filename.length - 1) {
            filename.substring(0, dot) to filename.substring(dot)
        } else {
            filename to ""
        }
    }

    private fun calcSpeedAndEta(startedMs: Long, transferred: Long, total: Long): Pair<Long, Long?> {
        val elapsedMs = (System.currentTimeMillis() - startedMs).coerceAtLeast(1L)
        val speedBps = (transferred * 1000L) / elapsedMs
        val eta = if (speedBps > 0L && total > transferred) {
            ((total - transferred) / speedBps).coerceAtLeast(1L)
        } else null
        return speedBps to eta
    }

    private data class DestFileHandle(val output: OutputStream, val uri: Uri?)

    private fun openReceiveOutput(subFolder: String?, filename: String): DestFileHandle {
        val settings = settingsStore.current
        val cleanName = sanitizeName(filename)
        val customUriStr = settings.receiveFolderUri

        // 1. Custom folder chosen via SAF (OpenDocumentTree)
        if (!customUriStr.isNullOrBlank()) {
            try {
                val root = DocumentFile.fromTreeUri(context, Uri.parse(customUriStr))
                if (root != null && root.canWrite()) {
                    var targetDir: DocumentFile = root
                    if (!subFolder.isNullOrBlank()) {
                        for (part in subFolder.split('/').filter { it.isNotBlank() }) {
                            val existing = targetDir.findFile(part)
                            targetDir = if (existing != null && existing.isDirectory) {
                                existing
                            } else {
                                targetDir.createDirectory(part) ?: targetDir
                            }
                        }
                    }

                    var finalName = cleanName
                    val existingFile = targetDir.findFile(finalName)
                    if (existingFile != null) {
                        if (settings.duplicatePolicy == "overwrite") {
                            existingFile.delete()
                        } else {
                            val (stem, ext) = splitStemExt(cleanName)
                            var idx = 1
                            while (targetDir.findFile("$stem ($idx)$ext") != null && idx < 500) {
                                idx++
                            }
                            finalName = "$stem ($idx)$ext"
                        }
                    }

                    val mime = guessMimeType(finalName)
                    val created = targetDir.createFile(mime, finalName)
                        ?: throw IllegalStateException("Cannot create file $finalName in custom folder")
                    val out = context.contentResolver.openOutputStream(created.uri)
                        ?: throw IllegalStateException("Cannot open output stream for $finalName")
                    return DestFileHandle(BufferedOutputStream(out, CHUNK_SIZE), created.uri)
                }
            } catch (_: Exception) {
                // Fall back to default Downloads/LanGuard Drops if SAF permission was revoked
            }
        }

        // 2. Default Downloads/LanGuard Drops via MediaStore (Android 10+) or direct File (Android 8-9)
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val relPath = buildString {
                append(Environment.DIRECTORY_DOWNLOADS)
                append("/LanGuard Drops")
                if (!subFolder.isNullOrBlank()) {
                    append("/")
                    append(subFolder)
                }
            }
            val resolver = context.contentResolver
            if (settings.duplicatePolicy == "overwrite") {
                try {
                    val relWithSlash = if (relPath.endsWith("/")) relPath else "$relPath/"
                    resolver.delete(
                        MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                        "${MediaStore.Downloads.DISPLAY_NAME} = ? AND ${MediaStore.Downloads.RELATIVE_PATH} = ?",
                        arrayOf(cleanName, relWithSlash)
                    )
                } catch (_: Exception) {
                }
            }
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, cleanName)
                put(MediaStore.Downloads.RELATIVE_PATH, relPath)
                put(MediaStore.Downloads.IS_PENDING, 0)
            }
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("Cannot create download entry for $cleanName")
            val out = resolver.openOutputStream(uri)
                ?: throw IllegalStateException("Cannot open output stream for $cleanName")
            DestFileHandle(BufferedOutputStream(out, CHUNK_SIZE), uri)
        } else {
            @Suppress("DEPRECATION")
            val base = File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
                "LanGuard Drops"
            )
            val dir = if (!subFolder.isNullOrBlank()) File(base, subFolder) else base
            dir.mkdirs()
            var file = File(dir, cleanName)
            if (file.exists() && settings.duplicatePolicy != "overwrite") {
                val (stem, ext) = splitStemExt(cleanName)
                var idx = 1
                while (File(dir, "$stem ($idx)$ext").exists() && idx < 500) {
                    idx++
                }
                file = File(dir, "$stem ($idx)$ext")
            }
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
            DestFileHandle(BufferedOutputStream(FileOutputStream(file), CHUNK_SIZE), uri)
        }
    }

    private suspend fun handleIncomingConnection(socket: Socket) {
        val peerIp = socket.inetAddress.hostAddress ?: "Unknown"
        var transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        var progress: TransferItem? = null
        try {
            socket.tcpNoDelay = true
            val input = BufferedInputStream(socket.getInputStream(), CHUNK_SIZE)
            val output = socket.getOutputStream()

            val headerLine = readLineUtf8(input) ?: return
            val header = JSONObject(headerLine)

            transferId = header.optString("transfer_id", transferId)
            val batchId = header.optString("batch_id", "").ifBlank { null }
            val batchTotal = if (header.has("batch_total") && !header.isNull("batch_total")) {
                header.optLong("batch_total", 0L).takeIf { it > 0L }
            } else null

            cancelFlags[transferId] = cancelFlag
            activeSockets[transferId] = socket

            val kind = header.optString("kind", "file")
            val filename = sanitizeName(header.optString("filename", "drop"), "drop")
            val totalSize = header.optLong("size", 0L)
            val fileCount = header.optLong("file_count", 1L).coerceAtLeast(1L)
            val senderName = header.optString("sender_name", peerIp)
            val requireAck = header.optBoolean("require_ack", false)
            val isFolder = kind == "folder"
            val isText = kind == "text"

            val settings = settingsStore.current
            val now = System.currentTimeMillis()
            val isTrusted = (autoAcceptUntilMs[peerIp] ?: 0L) > now
            val isAcceptedBatch = batchId != null && (acceptedBatches[batchId] ?: 0L) > now
            val autoAccepted = when (settings.receivePolicy) {
                "auto_all" -> true
                "auto_trusted" -> isTrusted
                else -> isTrusted
            }

            val accepted = if (autoAccepted || isAcceptedBatch || isText) {
                if (batchId != null) {
                    acceptedBatches[batchId] = now + 15 * 60 * 1000L
                }
                true
            } else {
                val deferred = CompletableDeferred<Boolean>()
                approvalChannels[transferId] = deferred
                val req = PendingIncomingTransfer(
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
                _pendingIncoming.value = _pendingIncoming.value + req

                val decision = withTimeoutOrNull(60_000L) { deferred.await() } ?: false
                approvalChannels.remove(transferId)
                _pendingIncoming.value = _pendingIncoming.value.filterNot { it.transferId == transferId }
                if (decision && batchId != null) {
                    acceptedBatches[batchId] = System.currentTimeMillis() + 15 * 60 * 1000L
                }
                decision
            }

            val expectedSha256 = header.optString("sha256", "").takeIf { it.length == 64 }
            val partFile = partFileFor(transferId)
            val resumeOffset = if (accepted && !isFolder && !isText && partFile.exists() && partFile.length() <= totalSize) {
                partFile.length()
            } else {
                0L
            }
            if (requireAck) {
                val ackJson = JSONObject().apply {
                    put("accepted", accepted)
                    put("resume_offset", resumeOffset)
                }.toString() + "\n"
                output.write(ackJson.toByteArray(Charsets.UTF_8))
                output.flush()
            }

            if (!accepted) {
                upsertTransfer(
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

            // Handle Text / Link Clipboard Drop
            if (isText) {
                val cappedSize = totalSize.coerceIn(0L, 1_048_576L).toInt()
                val raw = ByteArray(cappedSize)
                var offset = 0
                while (offset < cappedSize) {
                    val n = input.read(raw, offset, cappedSize - offset)
                    if (n <= 0) break
                    offset += n
                }
                val textBody = String(raw, 0, offset, Charsets.UTF_8)
                val preview = textBody.lines().firstOrNull()?.take(48) ?: "Clipboard Text"
                upsertTransfer(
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
                return
            }

            var item = TransferItem(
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
            progress = item
            upsertTransfer(item)

            val buf = ByteArray(CHUNK_SIZE)
            var receivedTotal = 0L
            val startedMs = System.currentTimeMillis()
            var lastUiUpdate = 0L

            val pauseFlag = AtomicBoolean(false)
            pauseFlags[transferId] = pauseFlag
            if (!isFolder) {
                receivedTotal = resumeOffset
                var sessionRecv = 0L
                FileOutputStream(partFile, resumeOffset > 0L).use { out ->
                    var rem = (totalSize - resumeOffset).coerceAtLeast(0L)
                    while (rem > 0) {
                        while (pauseFlag.get() && !cancelFlag.get()) {
                            Thread.sleep(60)
                        }
                        if (cancelFlag.get()) break
                        val toRead = minOf(rem, buf.size.toLong()).toInt()
                        val n = input.read(buf, 0, toRead)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        rem -= n
                        receivedTotal += n
                        sessionRecv += n
                        val ts = System.currentTimeMillis()
                        if (ts - lastUiUpdate > 150) {
                            lastUiUpdate = ts
                            val (spd, eta) = calcSpeedAndEta(startedMs, sessionRecv, (totalSize - resumeOffset).coerceAtLeast(1L))
                            item = item.copy(
                                bytesTransferred = receivedTotal,
                                speedBps = spd,
                                etaSecs = eta,
                                paused = false,
                                status = "transferring"
                            )
                            progress = item
                            upsertTransfer(item)
                        }
                    }
                    out.flush()
                }
                pauseFlags.remove(transferId)
                var shaVerified: Boolean? = null
                var finalUri: Uri? = null
                val finalStatus = when {
                    cancelFlag.get() -> {
                        partFile.delete()
                        "cancelled"
                    }
                    receivedTotal >= totalSize -> {
                        val shaOk = if (expectedSha256 != null) {
                            val actual = computeFileSha256(partFile)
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
                            val subFolder = if (settings.autoSortSubfolders) autoSortCategory(filename) else null
                            val handle = openReceiveOutput(subFolder, filename)
                            handle.output.use { destOut ->
                                FileInputStream(partFile).use { srcIn ->
                                    srcIn.copyTo(destOut, CHUNK_SIZE)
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
                upsertTransfer(item)
            } else {
                for (i in 0 until fileCount) {
                    if (cancelFlag.get()) break
                    val entryLine = readLineUtf8(input) ?: break
                    val entryObj = JSONObject(entryLine)
                    val relParts = sanitizeRelPath(entryObj.optString("rel_path", "file_$i"))
                    val fSize = entryObj.optLong("size", 0L)
                    val leafName = relParts.lastOrNull() ?: "file_$i"
                    val subPath = if (relParts.size > 1) {
                        "$filename/" + relParts.dropLast(1).joinToString("/")
                    } else {
                        filename
                    }
                    val handle = openReceiveOutput(subPath, leafName)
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
                            if (ts - lastUiUpdate > 150) {
                                lastUiUpdate = ts
                                val (spd, eta) = calcSpeedAndEta(startedMs, receivedTotal, totalSize)
                                item = item.copy(
                                    bytesTransferred = receivedTotal,
                                    speedBps = spd,
                                    etaSecs = eta
                                )
                                progress = item
                                upsertTransfer(item)
                            }
                        }
                        out.flush()
                    }
                    item = item.copy(
                        bytesTransferred = receivedTotal,
                        filesTransferred = i + 1
                    )
                    progress = item
                    if ((i + 1) % 3 == 0L || i + 1 == fileCount) {
                        upsertTransfer(item)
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
                upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                try { partFileFor(transferId).delete() } catch (_: Exception) {}
            }
            progress?.let {
                if (cancelFlag.get()) {
                    upsertTransfer(it.copy(status = "cancelled", paused = false, peerPaused = false, speedBps = 0, etaSecs = null))
                } else {
                    upsertTransfer(
                        it.copy(
                            status = "failed",
                            speedBps = 0,
                            etaSecs = null,
                            errorMessage = friendlyError(e, peerIp)
                        )
                    )
                }
            }
        } finally {
            cancelFlags.remove(transferId)
            activeSockets.remove(transferId)
            try { socket.close() } catch (_: Exception) {}
        }
    }

    private fun friendlyError(e: Exception, peerIp: String): String {
        val msg = e.message.orEmpty()
        return when {
            msg.contains("ECONNREFUSED", true) || msg.contains("failed to connect", true) ->
                "Could not connect to $peerIp — open LanGuard on that device"
            msg.contains("timed out", true) ->
                "Timed out waiting for $peerIp"
            else -> msg.ifBlank { "Transfer failed" }
        }
    }

    private fun waitForReceiverAckWithOffset(socket: Socket): Pair<Boolean, Long> {
        socket.soTimeout = 65_000
        val line = readLineUtf8(socket.getInputStream()) ?: return false to 0L
        socket.soTimeout = 0
        return try {
            val j = JSONObject(line)
            j.optBoolean("accepted", false) to j.optLong("resume_offset", 0L).coerceAtLeast(0L)
        } catch (_: Exception) {
            false to 0L
        }
    }

    private fun waitForReceiverAck(socket: Socket): Boolean = waitForReceiverAckWithOffset(socket).first

    private fun queryUriNameAndSize(uri: Uri): Pair<String, Long> {
        var name = "file_${System.currentTimeMillis()}"
        var size = -1L
        try {
            context.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE),
                null,
                null,
                null
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (nameIdx >= 0 && !cursor.isNull(nameIdx)) {
                        name = cursor.getString(nameIdx)
                    }
                    if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) {
                        size = cursor.getLong(sizeIdx)
                    }
                }
            }
        } catch (_: Exception) {
        }
        if (size < 0L) {
            try {
                context.contentResolver.openAssetFileDescriptor(uri, "r")?.use { afd ->
                    if (afd.length >= 0L) size = afd.length
                }
            } catch (_: Exception) {
            }
        }
        return name to size.coerceAtLeast(0L)
    }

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
        upsertTransfer(item)

        try {
            Socket().use { socket ->
                socket.tcpNoDelay = true
                socket.connect(InetSocketAddress(peerIp.trim(), FILE_DROP_PORT), 8000)
                val out = BufferedOutputStream(socket.getOutputStream(), CHUNK_SIZE)

                val header = JSONObject().apply {
                    put("transfer_id", transferId)
                    put("kind", "text")
                    put("filename", preview)
                    put("size", bytes.size)
                    put("file_count", 1)
                    put("sender_name", settingsStore.current.deviceName)
                    put("require_ack", true)
                }.toString() + "\n"
                out.write(header.toByteArray(Charsets.UTF_8))
                out.flush()

                if (!waitForReceiverAck(socket)) {
                    upsertTransfer(item.copy(status = "rejected", errorMessage = "Rejected by $peerName"))
                    return@withContext
                }

                out.write(bytes)
                out.flush()
                upsertTransfer(
                    item.copy(
                        bytesTransferred = bytes.size.toLong(),
                        filesTransferred = 1,
                        status = "completed"
                    )
                )
            }
        } catch (e: Exception) {
            upsertTransfer(item.copy(status = "failed", errorMessage = friendlyError(e, peerIp)))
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
        val (filename, totalSize) = queryUriNameAndSize(uri)
        val transferId = existingTransferId ?: UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        val pauseFlag = AtomicBoolean(false)
        cancelFlags[transferId] = cancelFlag
        pauseFlags[transferId] = pauseFlag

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
        upsertTransfer(item)

        try {
            val fileSha256 = computeUriSha256(uri)
            Socket().use { socket ->
                activeSockets[transferId] = socket
                socket.tcpNoDelay = true
                socket.connect(InetSocketAddress(peerIp.trim(), FILE_DROP_PORT), 8000)
                val out = BufferedOutputStream(socket.getOutputStream(), CHUNK_SIZE)

                val header = JSONObject().apply {
                    put("transfer_id", transferId)
                    if (batchId != null) put("batch_id", batchId)
                    if (batchTotal != null) put("batch_total", batchTotal)
                    put("kind", "file")
                    put("filename", filename)
                    put("size", totalSize)
                    put("file_count", 1)
                    put("sender_name", settingsStore.current.deviceName)
                    put("require_ack", true)
                    if (fileSha256 != null) put("sha256", fileSha256)
                    put("is_retry", isRetry)
                }.toString() + "\n"
                out.write(header.toByteArray(Charsets.UTF_8))
                out.flush()

                item = item.copy(status = "waiting_approval")
                upsertTransfer(item)

                val (accepted, resumeOffsetRaw) = waitForReceiverAckWithOffset(socket)
                if (!accepted) {
                    upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            canRetry = true,
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                val resumeOffset = resumeOffsetRaw.coerceIn(0L, totalSize)
                item = item.copy(status = "transferring", bytesTransferred = resumeOffset, paused = false)
                upsertTransfer(item)

                val buf = ByteArray(CHUNK_SIZE)
                var sent = resumeOffset
                var sessionSent = 0L
                val startedMs = System.currentTimeMillis()
                var lastUiUpdate = 0L
                val input = context.contentResolver.openInputStream(uri)
                    ?: throw IllegalStateException("Cannot read selected file")
                input.use { stream ->
                    var toSkip = resumeOffset
                    while (toSkip > 0L) {
                        val skipped = stream.skip(toSkip)
                        if (skipped <= 0L) {
                            val r = stream.read(buf, 0, minOf(toSkip, buf.size.toLong()).toInt())
                            if (r <= 0) break
                            toSkip -= r
                        } else {
                            toSkip -= skipped
                        }
                    }
                    while (true) {
                        while (pauseFlag.get() && !cancelFlag.get()) {
                            Thread.sleep(60)
                        }
                        if (cancelFlag.get()) break
                        val n = stream.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        sent += n
                        sessionSent += n
                        val now = System.currentTimeMillis()
                        if (now - lastUiUpdate > 150) {
                            lastUiUpdate = now
                            val (spd, eta) = calcSpeedAndEta(startedMs, sessionSent, (totalSize - resumeOffset).coerceAtLeast(1L))
                            item = item.copy(
                                bytesTransferred = sent,
                                speedBps = spd,
                                etaSecs = eta,
                                paused = false,
                                status = "transferring"
                            )
                            upsertTransfer(item)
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
                    sha256Verified = if (!cancelled && fileSha256 != null) true else null,
                    status = if (cancelled) "cancelled" else "completed"
                )
                upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                upsertTransfer(item.copy(status = "cancelled", paused = false, canRetry = true, speedBps = 0, etaSecs = null))
            } else {
                upsertTransfer(
                    item.copy(
                        status = "failed",
                        paused = false,
                        canRetry = true,
                        speedBps = 0,
                        etaSecs = null,
                        errorMessage = friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            cancelFlags.remove(transferId)
            pauseFlags.remove(transferId)
            activeSockets.remove(transferId)
        }
    }

    private data class FolderDocEntry(val uri: Uri, val relPath: String, val size: Long)

    private fun collectDocFiles(dir: DocumentFile, prefix: String, out: MutableList<FolderDocEntry>) {
        for (child in dir.listFiles()) {
            val name = child.name ?: continue
            val rel = if (prefix.isEmpty()) name else "$prefix/$name"
            if (child.isDirectory) {
                collectDocFiles(child, rel, out)
            } else if (child.isFile) {
                out.add(FolderDocEntry(child.uri, rel, child.length().coerceAtLeast(0L)))
            }
        }
    }

    suspend fun sendFolderTree(peerIp: String, peerName: String, treeUri: Uri) = withContext(Dispatchers.IO) {
        val rootDoc = DocumentFile.fromTreeUri(context, treeUri) ?: return@withContext
        val folderName = sanitizeName(rootDoc.name ?: "SharedFolder", "SharedFolder")
        val transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        cancelFlags[transferId] = cancelFlag

        val entries = mutableListOf<FolderDocEntry>()
        collectDocFiles(rootDoc, "", entries)
        if (entries.isEmpty()) return@withContext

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
        upsertTransfer(item)

        try {
            Socket().use { socket ->
                activeSockets[transferId] = socket
                socket.tcpNoDelay = true
                socket.connect(InetSocketAddress(peerIp.trim(), FILE_DROP_PORT), 8000)
                val out = BufferedOutputStream(socket.getOutputStream(), CHUNK_SIZE)

                val header = JSONObject().apply {
                    put("transfer_id", transferId)
                    put("kind", "folder")
                    put("filename", folderName)
                    put("size", totalBytes)
                    put("file_count", totalFiles)
                    put("sender_name", settingsStore.current.deviceName)
                    put("require_ack", true)
                }.toString() + "\n"
                out.write(header.toByteArray(Charsets.UTF_8))
                out.flush()

                item = item.copy(status = "waiting_approval")
                upsertTransfer(item)

                if (!waitForReceiverAck(socket)) {
                    upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                item = item.copy(status = "transferring")
                upsertTransfer(item)

                val buf = ByteArray(CHUNK_SIZE)
                var sentTotal = 0L
                val startedMs = System.currentTimeMillis()
                var lastUiUpdate = 0L

                entries.forEachIndexed { idx, entry ->
                    if (cancelFlag.get()) return@forEachIndexed
                    val entryJson = JSONObject().apply {
                        put("rel_path", entry.relPath)
                        put("size", entry.size)
                    }.toString() + "\n"
                    out.write(entryJson.toByteArray(Charsets.UTF_8))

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
                            if (now - lastUiUpdate > 150) {
                                lastUiUpdate = now
                                val (spd, eta) = calcSpeedAndEta(startedMs, sentTotal, totalBytes)
                                item = item.copy(
                                    bytesTransferred = sentTotal,
                                    speedBps = spd,
                                    etaSecs = eta
                                )
                                upsertTransfer(item)
                            }
                        }
                    }
                    item = item.copy(
                        bytesTransferred = sentTotal,
                        filesTransferred = (idx + 1).toLong()
                    )
                    if ((idx + 1) % 3 == 0 || idx + 1 == entries.size) {
                        upsertTransfer(item)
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
                upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                upsertTransfer(item.copy(status = "cancelled", speedBps = 0, etaSecs = null))
            } else {
                upsertTransfer(
                    item.copy(
                        status = "failed",
                        speedBps = 0,
                        etaSecs = null,
                        errorMessage = friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            cancelFlags.remove(transferId)
            activeSockets.remove(transferId)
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
        val safeBase = sanitizeName(app.label, app.packageName)
        var tempBundle: File? = null
        val transferId = UUID.randomUUID().toString()
        val cancelFlag = AtomicBoolean(false)
        cancelFlags[transferId] = cancelFlag

        try {
            val fileToSend: File
            val sendName: String
            if (!app.isSplit) {
                fileToSend = File(app.sourceApkPath)
                sendName = "$safeBase.apk"
            } else {
                sendName = "$safeBase.apks"
                tempBundle = File(context.cacheDir, "${UUID.randomUUID()}.apks")
                ZipOutputStream(BufferedOutputStream(FileOutputStream(tempBundle), CHUNK_SIZE)).use { zos ->
                    zos.setLevel(Deflater.NO_COMPRESSION)
                    val allParts = listOf(app.sourceApkPath) + app.splitApkPaths
                    val buf = ByteArray(CHUNK_SIZE)
                    allParts.forEachIndexed { idx, partPath ->
                        val f = File(partPath)
                        if (f.exists()) {
                            val entryName = if (idx == 0) "base.apk" else f.name
                            zos.putNextEntry(ZipEntry(entryName))
                            FileInputStream(f).use { fis ->
                                while (true) {
                                    val n = fis.read(buf)
                                    if (n <= 0) break
                                    zos.write(buf, 0, n)
                                }
                            }
                            zos.closeEntry()
                        }
                    }
                }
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
            upsertTransfer(item)

            Socket().use { socket ->
                activeSockets[transferId] = socket
                socket.tcpNoDelay = true
                socket.connect(InetSocketAddress(peerIp.trim(), FILE_DROP_PORT), 8000)
                val out = BufferedOutputStream(socket.getOutputStream(), CHUNK_SIZE)

                val header = JSONObject().apply {
                    put("transfer_id", transferId)
                    if (batchId != null) put("batch_id", batchId)
                    if (batchTotal != null) put("batch_total", batchTotal)
                    put("kind", "file")
                    put("filename", sendName)
                    put("size", totalSize)
                    put("file_count", 1)
                    put("sender_name", settingsStore.current.deviceName)
                    put("require_ack", true)
                }.toString() + "\n"
                out.write(header.toByteArray(Charsets.UTF_8))
                out.flush()

                item = item.copy(status = "waiting_approval")
                upsertTransfer(item)

                if (!waitForReceiverAck(socket)) {
                    upsertTransfer(
                        item.copy(
                            status = if (cancelFlag.get()) "cancelled" else "rejected",
                            errorMessage = if (cancelFlag.get()) null else "Rejected by $peerName"
                        )
                    )
                    return@withContext
                }

                item = item.copy(status = "transferring")
                upsertTransfer(item)

                val buf = ByteArray(CHUNK_SIZE)
                var sent = 0L
                val startedMs = System.currentTimeMillis()
                var lastUiUpdate = 0L
                FileInputStream(fileToSend).use { fis ->
                    while (true) {
                        if (cancelFlag.get()) break
                        val n = fis.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        sent += n
                        val now = System.currentTimeMillis()
                        if (now - lastUiUpdate > 150) {
                            lastUiUpdate = now
                            val (spd, eta) = calcSpeedAndEta(startedMs, sent, totalSize)
                            item = item.copy(
                                bytesTransferred = sent,
                                speedBps = spd,
                                etaSecs = eta
                            )
                            upsertTransfer(item)
                        }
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
                upsertTransfer(item)
            }
        } catch (e: Exception) {
            if (cancelFlag.get()) {
                val existing = _transfers.value.find { it.transferId == transferId }
                if (existing != null) {
                    upsertTransfer(existing.copy(status = "cancelled", speedBps = 0, etaSecs = null))
                }
            } else {
                upsertTransfer(
                    TransferItem(
                        transferId = transferId,
                        batchId = batchId,
                        batchTotal = batchTotal,
                        filename = safeBase,
                        peerName = peerName,
                        peerIp = peerIp,
                        direction = "send",
                        status = "failed",
                        errorMessage = friendlyError(e, peerIp)
                    )
                )
            }
        } finally {
            cancelFlags.remove(transferId)
            activeSockets.remove(transferId)
            tempBundle?.delete()
        }
    }
}

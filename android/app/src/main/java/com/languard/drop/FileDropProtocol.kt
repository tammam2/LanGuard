package com.languard.drop

import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

internal object FileDropProtocol {
    const val CHUNK_SIZE = 256 * 1024
    const val CONNECT_TIMEOUT_MS = 8_000
    const val ACK_TIMEOUT_MS = 65_000
    const val APPROVAL_TIMEOUT_MS = 60_000L
    const val TRUST_WINDOW_MS = 5 * 60 * 1000L
    const val BATCH_TRUST_WINDOW_MS = 15 * 60 * 1000L
    const val UI_THROTTLE_MS = 150L
    const val MAX_TEXT_BYTES = 1_048_576L
    const val PAUSE_POLL_MS = 60L

    fun openSocket(peerIp: String): Socket {
        return Socket().apply {
            tcpNoDelay = true
            connect(InetSocketAddress(peerIp.trim(), FileDropEngine.FILE_DROP_PORT), CONNECT_TIMEOUT_MS)
        }
    }

    fun readLineUtf8(input: InputStream): String? {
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

    fun buildHeaderJson(
        transferId: String,
        kind: String,
        filename: String,
        size: Long,
        fileCount: Long,
        senderName: String,
        requireAck: Boolean = true,
        batchId: String? = null,
        batchTotal: Long? = null,
        sha256: String? = null,
        isRetry: Boolean? = null
    ): ByteArray {
        val json = JSONObject().apply {
            put("transfer_id", transferId)
            if (batchId != null) put("batch_id", batchId)
            if (batchTotal != null) put("batch_total", batchTotal)
            put("kind", kind)
            put("filename", filename)
            put("size", size)
            put("file_count", fileCount)
            put("sender_name", senderName)
            put("require_ack", requireAck)
            if (sha256 != null) put("sha256", sha256)
            if (isRetry != null) put("is_retry", isRetry)
        }.toString() + "\n"
        return json.toByteArray(Charsets.UTF_8)
    }

    fun buildAckJson(accepted: Boolean, resumeOffset: Long): ByteArray {
        val json = JSONObject().apply {
            put("accepted", accepted)
            put("resume_offset", resumeOffset)
        }.toString() + "\n"
        return json.toByteArray(Charsets.UTF_8)
    }

    fun buildFolderEntryJson(relPath: String, size: Long): ByteArray {
        val json = JSONObject().apply {
            put("rel_path", relPath)
            put("size", size)
        }.toString() + "\n"
        return json.toByteArray(Charsets.UTF_8)
    }

    fun waitForReceiverAckWithOffset(socket: Socket): Pair<Boolean, Long> {
        socket.soTimeout = ACK_TIMEOUT_MS
        val line = readLineUtf8(socket.getInputStream()) ?: return false to 0L
        socket.soTimeout = 0
        return try {
            val j = JSONObject(line)
            j.optBoolean("accepted", false) to j.optLong("resume_offset", 0L).coerceAtLeast(0L)
        } catch (_: Exception) {
            false to 0L
        }
    }

    fun waitForReceiverAck(socket: Socket): Boolean = waitForReceiverAckWithOffset(socket).first

    fun calcSpeedAndEta(startedMs: Long, transferred: Long, total: Long): Pair<Long, Long?> {
        val elapsedMs = (System.currentTimeMillis() - startedMs).coerceAtLeast(1L)
        val speedBps = (transferred * 1000L) / elapsedMs
        val eta = if (speedBps > 0L && total > transferred) {
            ((total - transferred) / speedBps).coerceAtLeast(1L)
        } else {
            null
        }
        return speedBps to eta
    }

    fun friendlyError(e: Exception, peerIp: String): String {
        val msg = e.message.orEmpty()
        return when {
            msg.contains("ECONNREFUSED", true) || msg.contains("failed to connect", true) ->
                "Could not connect to $peerIp — open LanGuard on that device"
            msg.contains("timed out", true) ->
                "Timed out waiting for $peerIp"
            else -> msg.ifBlank { "Transfer failed" }
        }
    }

    fun computeStreamSha256(stream: InputStream): String? = try {
        val md = MessageDigest.getInstance("SHA-256")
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

    fun skipBytes(stream: InputStream, bytesToSkip: Long, buf: ByteArray) {
        var toSkip = bytesToSkip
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
    }

    fun copyStreamWithProgress(
        input: InputStream,
        output: OutputStream,
        cancelFlag: AtomicBoolean,
        pauseFlag: AtomicBoolean? = null,
        maxBytes: Long? = null,
        initialBytes: Long = 0L,
        totalForEta: Long,
        buf: ByteArray = ByteArray(CHUNK_SIZE),
        onProgress: (totalBytes: Long, speedBps: Long, etaSecs: Long?) -> Unit
    ): Long {
        var transferred = initialBytes
        var sessionBytes = 0L
        var rem = maxBytes
        val startedMs = System.currentTimeMillis()
        var lastUiUpdate = 0L
        while (rem == null || rem > 0L) {
            while (pauseFlag != null && pauseFlag.get() && !cancelFlag.get()) {
                Thread.sleep(PAUSE_POLL_MS)
            }
            if (cancelFlag.get()) break
            val toRead = if (rem != null) minOf(rem, buf.size.toLong()).toInt() else buf.size
            val n = input.read(buf, 0, toRead)
            if (n <= 0) break
            output.write(buf, 0, n)
            if (rem != null) rem -= n
            transferred += n
            sessionBytes += n
            val ts = System.currentTimeMillis()
            if (ts - lastUiUpdate > UI_THROTTLE_MS) {
                lastUiUpdate = ts
                val (spd, eta) = calcSpeedAndEta(startedMs, sessionBytes, totalForEta)
                onProgress(transferred, spd, eta)
            }
        }
        return transferred
    }
}

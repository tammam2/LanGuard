package com.languard.drop

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

internal object FileDropProtocol {
    const val CHUNK_SIZE = 256 * 1024
    const val CONNECT_TIMEOUT_MS = 8_000
    const val HEADER_READ_TIMEOUT_MS = 10_000
    const val MAX_HEADER_BYTES = 16_384
    const val ACK_TIMEOUT_MS = 95_000
    const val APPROVAL_TIMEOUT_MS = 90_000L
    const val TRUST_WINDOW_MS = 5 * 60 * 1000L
    const val BATCH_TRUST_WINDOW_MS = 15 * 60 * 1000L
    const val REJECTED_BATCH_WINDOW_MS = 5 * 60 * 1000L
    const val UI_THROTTLE_MS = 150L
    const val MAX_TEXT_BYTES = 1_048_576L
    const val PAUSE_POLL_MS = 60L

    private val WINDOWS_RESERVED_STEMS = setOf(
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
    )

    private val ILLEGAL_NAME_CHARS = Regex("[\\\\/:*?\"<>|\\u0000-\\u001F]")

    data class ReceiverAck(
        val accepted: Boolean,
        val resumeOffset: Long,
        val compression: String? = null,
        val skipFiles: Set<String> = emptySet()
    )

    class TokenBucketThrottle(maxMbps: Int?) {
        private val bytesPerSec: Long = if (maxMbps != null && maxMbps > 0) {
            maxMbps.toLong() * 1024L * 1024L
        } else {
            0L
        }
        private var windowStartNs = System.nanoTime()
        private var bytesInWindow = 0L

        fun consume(count: Int) {
            if (bytesPerSec <= 0L || count <= 0) return
            bytesInWindow += count
            val targetNs = (bytesInWindow.toDouble() / bytesPerSec.toDouble() * 1_000_000_000.0).toLong()
            val elapsedNs = System.nanoTime() - windowStartNs
            if (targetNs > elapsedNs) {
                val sleepMs = (targetNs - elapsedNs) / 1_000_000L
                if (sleepMs > 0L) {
                    Thread.sleep(sleepMs)
                }
            }
            if (System.nanoTime() - windowStartNs > 1_000_000_000L) {
                windowStartNs = System.nanoTime()
                bytesInWindow = 0L
            }
        }
    }

    fun openSocket(peerIp: String): Socket {
        return Socket().apply {
            tcpNoDelay = true
            connect(InetSocketAddress(peerIp.trim(), FileDropEngine.FILE_DROP_PORT), CONNECT_TIMEOUT_MS)
        }
    }

    fun openTransferSocket(peerIp: String, peer: PeerDevice?, settings: AppSettingsData): Socket {
        val tlsPort = peer?.tlsPort
        if (tlsPort != null && tlsPort in 1..65535) {
            val trustedFp = settings.trustedPeerCerts[peer.peerId]
            val expectedFp = trustedFp ?: peer.certFingerprint
            return try {
                LanTlsManager.connectTls(peerIp, tlsPort, expectedFp, CONNECT_TIMEOUT_MS)
            } catch (e: Exception) {
                if (trustedFp != null) {
                    throw IOException("Trusted peer certificate mismatch — re-pair device", e)
                }
                if (!settings.allowLegacyPlaintext) {
                    throw IOException("TLS failed and legacy plaintext peers are disabled", e)
                }
                openSocket(peerIp)
            }
        }
        if (!settings.allowLegacyPlaintext) {
            throw IOException("Peer does not advertise TLS — enable legacy plaintext peers in Settings")
        }
        return openSocket(peerIp)
    }

    /**
     * Preserves Arabic and all Unicode characters.
     * Removes slashes/illegal/control chars, trailing spaces/dots, and prefixes Windows reserved stems with '_'.
     */
    fun sanitizeFileName(raw: String, fallback: String = "received_file"): String {
        val leaf = raw.replace('\\', '/').substringAfterLast('/').trim()
        var clean = leaf
            .replace(ILLEGAL_NAME_CHARS, "_")
            .trim()
            .trimEnd(' ', '.')
        if (clean.isBlank() || clean == "." || clean == "..") return fallback
        val stem = clean.substringBefore('.').uppercase()
        if (stem in WINDOWS_RESERVED_STEMS) {
            clean = "_$clean"
        }
        return clean
    }

    fun readLineUtf8(input: InputStream, maxBytes: Int = MAX_HEADER_BYTES): String? {
        val baos = ByteArrayOutputStream()
        while (true) {
            val b = input.read()
            if (b == -1) {
                return if (baos.size() == 0) null else baos.toString("UTF-8")
            }
            if (b == '\n'.code) {
                return baos.toString("UTF-8").trimEnd('\r')
            }
            if (baos.size() >= maxBytes) {
                throw IOException("Header line exceeds $maxBytes bytes")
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
        isRetry: Boolean? = null,
        compression: String? = null,
        folderManifest: List<Pair<String, Long>>? = null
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
            if (compression != null) put("compression", compression)
        }
        val baseBytes = (json.toString() + "\n").toByteArray(Charsets.UTF_8)
        if (folderManifest.isNullOrEmpty()) return baseBytes

        val maxAllowed = MAX_HEADER_BYTES - 512
        val arr = JSONArray()
        for ((rel, sz) in folderManifest) {
            arr.put(JSONObject().apply {
                put("rel_path", rel)
                put("size", sz)
            })
        }
        json.put("folder_manifest", arr)
        val withManifestBytes = (json.toString() + "\n").toByteArray(Charsets.UTF_8)
        return if (withManifestBytes.size <= maxAllowed) withManifestBytes else baseBytes
    }

    fun buildAckJson(
        accepted: Boolean,
        resumeOffset: Long,
        compression: String? = null,
        skipFiles: List<String>? = null
    ): ByteArray {
        val json = JSONObject().apply {
            put("accepted", accepted)
            put("resume_offset", resumeOffset)
            if (compression != null) put("compression", compression)
            if (!skipFiles.isNullOrEmpty()) {
                val arr = JSONArray()
                skipFiles.forEach { arr.put(it) }
                put("skip_files", arr)
            }
        }.toString() + "\n"
        return json.toByteArray(Charsets.UTF_8)
    }

    fun buildFolderEntryJson(relPath: String, size: Long, compressedSize: Long? = null): ByteArray {
        val json = JSONObject().apply {
            put("rel_path", relPath)
            put("size", size)
            if (compressedSize != null) put("compressed_size", compressedSize)
        }.toString() + "\n"
        return json.toByteArray(Charsets.UTF_8)
    }

    fun waitForReceiverAckInfo(socket: Socket): ReceiverAck {
        socket.soTimeout = ACK_TIMEOUT_MS
        val line = readLineUtf8(socket.getInputStream()) ?: return ReceiverAck(false, 0L)
        socket.soTimeout = 0
        return try {
            val j = JSONObject(line)
            val skipArr = j.optJSONArray("skip_files")
            val skips = mutableSetOf<String>()
            if (skipArr != null) {
                for (i in 0 until skipArr.length()) {
                    val s = skipArr.optString(i, "")
                    if (s.isNotEmpty()) skips.add(s)
                }
            }
            ReceiverAck(
                accepted = j.optBoolean("accepted", false),
                resumeOffset = j.optLong("resume_offset", 0L).coerceAtLeast(0L),
                compression = j.optString("compression", "").ifBlank { null },
                skipFiles = skips
            )
        } catch (_: Exception) {
            ReceiverAck(false, 0L)
        }
    }

    fun waitForReceiverAck(socket: Socket): Boolean = waitForReceiverAckInfo(socket).accepted

    fun calcSpeedAndEta(startedMs: Long, transferred: Long, total: Long, pausedMs: Long = 0L): Pair<Long, Long?> {
        val elapsedMs = (System.currentTimeMillis() - startedMs - pausedMs).coerceAtLeast(1L)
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
        throttle: TokenBucketThrottle? = null,
        buf: ByteArray = ByteArray(CHUNK_SIZE),
        onProgress: (totalBytes: Long, speedBps: Long, etaSecs: Long?) -> Unit
    ): Long {
        var transferred = initialBytes
        var sessionBytes = 0L
        var rem = maxBytes
        val startedMs = System.currentTimeMillis()
        var totalPausedMs = 0L
        var lastUiUpdate = 0L
        while (rem == null || rem > 0L) {
            if (pauseFlag != null && pauseFlag.get() && !cancelFlag.get()) {
                val pauseStart = System.currentTimeMillis()
                while (pauseFlag.get() && !cancelFlag.get()) {
                    Thread.sleep(PAUSE_POLL_MS)
                }
                totalPausedMs += (System.currentTimeMillis() - pauseStart).coerceAtLeast(0L)
            }
            if (cancelFlag.get()) break
            val toRead = if (rem != null) minOf(rem, buf.size.toLong()).toInt() else buf.size
            val n = input.read(buf, 0, toRead)
            if (n <= 0) break
            output.write(buf, 0, n)
            throttle?.consume(n)
            if (rem != null) rem -= n
            transferred += n
            sessionBytes += n
            val ts = System.currentTimeMillis()
            if (ts - lastUiUpdate > UI_THROTTLE_MS) {
                lastUiUpdate = ts
                val (spd, eta) = calcSpeedAndEta(startedMs, sessionBytes, totalForEta, totalPausedMs)
                onProgress(transferred, spd, eta)
            }
        }
        return transferred
    }
}

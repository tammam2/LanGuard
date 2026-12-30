package com.languard.drop

import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.util.zip.Deflater
import java.util.zip.DeflaterOutputStream
import java.util.zip.Inflater
import java.util.zip.InflaterInputStream

internal object FileDropCompress {
    private val SKIP_EXTENSIONS = setOf(
        "mp4", "mkv", "avi", "mov", "webm",
        "zip", "7z", "rar", "apk", "apks", "xapk",
        "jpg", "jpeg", "png", "webp", "gif",
        "mp3", "ogg", "flac", "aac",
        "gz", "bz2", "xz", "zst", "pak"
    )

    private const val MAX_IN_MEMORY_ENTRY_BYTES = 4 * 1024 * 1024L

    fun shouldCompressFilename(name: String): Boolean {
        val ext = name.substringAfterLast('.', "").lowercase()
        if (ext.isEmpty() || ext == name.lowercase()) return true
        return ext !in SKIP_EXTENSIONS
    }

    fun negotiateCompression(receiverMode: String, requested: String?, filename: String, isFolder: Boolean): String {
        if (receiverMode != "auto" || requested != "deflate") return "none"
        if (!isFolder && !shouldCompressFilename(filename)) return "none"
        return "deflate"
    }

    fun wrapDeflateOutput(out: OutputStream): DeflaterOutputStream =
        DeflaterOutputStream(out, Deflater(Deflater.DEFAULT_COMPRESSION, false), FileDropProtocol.CHUNK_SIZE, false)

    fun wrapInflateInput(input: InputStream): InflaterInputStream =
        InflaterInputStream(input, Inflater(false), FileDropProtocol.CHUNK_SIZE)

    /**
     * Reads up to [size] bytes from [input] and returns zlib-compressed bytes if strictly smaller,
     * otherwise returns null so the caller sends the raw uncompressed bytes instead.
     */
    fun compressSmallEntryIfSmaller(input: InputStream, size: Long): ByteArray? {
        if (size <= 0L || size > MAX_IN_MEMORY_ENTRY_BYTES) return null
        val raw = ByteArray(size.toInt())
        var offset = 0
        while (offset < raw.size) {
            val n = input.read(raw, offset, raw.size - offset)
            if (n <= 0) break
            offset += n
        }
        val baos = ByteArrayOutputStream(offset)
        DeflaterOutputStream(baos, Deflater(Deflater.DEFAULT_COMPRESSION, false)).use { dos ->
            dos.write(raw, 0, offset)
        }
        val compressed = baos.toByteArray()
        return if (compressed.size < offset) compressed else null
    }
}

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
import java.io.BufferedOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.OutputStream
import java.util.UUID
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

internal class FileDropStorage(
    private val context: Context,
    private val settingsStore: SettingsStore
) {
    data class DestFileHandle(val output: OutputStream, val uri: Uri?)
    data class FolderDocEntry(val uri: Uri, val relPath: String, val size: Long)

    fun partFileFor(transferId: String): File {
        val dir = File(context.cacheDir, "lgparts").apply { mkdirs() }
        val clean = transferId.filter { it.isLetterOrDigit() }.take(16)
        return File(dir, "part_$clean.lgpart")
    }

    fun deletePartFileSafely(transferId: String) {
        try {
            val pf = partFileFor(transferId)
            if (pf.exists()) pf.delete()
        } catch (_: Exception) {
        }
    }

    fun computeFileSha256(file: File): String? = try {
        FileDropProtocol.computeStreamSha256(FileInputStream(file))
    } catch (_: Exception) {
        null
    }

    fun computeUriSha256(uri: Uri): String? = try {
        val stream = context.contentResolver.openInputStream(uri) ?: return null
        FileDropProtocol.computeStreamSha256(stream)
    } catch (_: Exception) {
        null
    }

    /**
     * Preserves Arabic and all Unicode characters!
     * Only removes filesystem-illegal characters (slashes, quotes, wildcards, control chars).
     */
    fun sanitizeName(raw: String, fallback: String = "received_file"): String {
        val leaf = raw.replace('\\', '/').substringAfterLast('/').trim()
        val clean = leaf
            .replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001F]"), "_")
            .trim()
            .trimEnd('.')
        return if (clean.isBlank() || clean == "." || clean == "..") fallback else clean
    }

    fun sanitizeRelPath(raw: String): List<String> {
        return raw.replace('\\', '/')
            .split('/')
            .map { sanitizeName(it, "") }
            .filter { it.isNotEmpty() && it != "." && it != ".." }
    }

    fun autoSortCategory(filename: String): String {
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

    fun queryUriNameAndSize(uri: Uri): Pair<String, Long> {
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

    fun collectDocFiles(dir: DocumentFile, prefix: String, out: MutableList<FolderDocEntry>) {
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

    fun buildApkBundleFile(app: InstalledAppInfo): File {
        val tempBundle = File(context.cacheDir, "${UUID.randomUUID()}.apks")
        try {
            ZipOutputStream(BufferedOutputStream(FileOutputStream(tempBundle), FileDropProtocol.CHUNK_SIZE)).use { zos ->
                zos.setLevel(Deflater.NO_COMPRESSION)
                val allParts = listOf(app.sourceApkPath) + app.splitApkPaths
                val buf = ByteArray(FileDropProtocol.CHUNK_SIZE)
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
            return tempBundle
        } catch (e: Exception) {
            tempBundle.delete()
            throw e
        }
    }

    fun openReceiveOutput(subFolder: String?, filename: String): DestFileHandle {
        val settings = settingsStore.current
        val cleanName = sanitizeName(filename)
        val customUriStr = settings.receiveFolderUri

        // 1. Custom folder chosen via SAF (OpenDocumentTree)
        if (!customUriStr.isNullOrBlank()) {
            try {
                openSafOutput(customUriStr, subFolder, cleanName, settings.duplicatePolicy)?.let {
                    return it
                }
            } catch (_: Exception) {
                // Fall back to default Downloads/LanGuard Drops if SAF permission was revoked
            }
        }

        // 2. Default Downloads (direct on TV, Downloads/LanGuard Drops on Phone)
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val relPath = buildString {
                append(Environment.DIRECTORY_DOWNLOADS)
                if (!BuildConfig.IS_TV) {
                    append("/LanGuard Drops")
                }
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
            DestFileHandle(BufferedOutputStream(out, FileDropProtocol.CHUNK_SIZE), uri)
        } else {
            openLegacyFileOutput(subFolder, cleanName, settings.duplicatePolicy)
        }
    }

    private fun openSafOutput(
        customUriStr: String,
        subFolder: String?,
        cleanName: String,
        duplicatePolicy: String
    ): DestFileHandle? {
        val root = DocumentFile.fromTreeUri(context, Uri.parse(customUriStr)) ?: return null
        if (!root.canWrite()) return null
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
            if (duplicatePolicy == "overwrite") {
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
        return DestFileHandle(BufferedOutputStream(out, FileDropProtocol.CHUNK_SIZE), created.uri)
    }

    private fun openLegacyFileOutput(
        subFolder: String?,
        cleanName: String,
        duplicatePolicy: String
    ): DestFileHandle {
        @Suppress("DEPRECATION")
        val downloadsDir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val base = if (BuildConfig.IS_TV) downloadsDir else File(downloadsDir, "LanGuard Drops")
        val dir = if (!subFolder.isNullOrBlank()) File(base, subFolder) else base
        dir.mkdirs()
        var file = File(dir, cleanName)
        if (file.exists() && duplicatePolicy != "overwrite") {
            val (stem, ext) = splitStemExt(cleanName)
            var idx = 1
            while (File(dir, "$stem ($idx)$ext").exists() && idx < 500) {
                idx++
            }
            file = File(dir, "$stem ($idx)$ext")
        }
        val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        } else {
            Uri.fromFile(file)
        }
        return DestFileHandle(BufferedOutputStream(FileOutputStream(file), FileDropProtocol.CHUNK_SIZE), uri)
    }
}

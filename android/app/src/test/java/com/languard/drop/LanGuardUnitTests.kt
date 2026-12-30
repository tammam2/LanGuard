package com.languard.drop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.IOException

class LanGuardUnitTests {

    @Test
    fun readLineUtf8_readsNormalAndCrlfLines() {
        val input = ByteArrayInputStream("hello\r\nمرحبا\n".toByteArray(Charsets.UTF_8))
        assertEquals("hello", FileDropProtocol.readLineUtf8(input))
        assertEquals("مرحبا", FileDropProtocol.readLineUtf8(input))
        assertNull(FileDropProtocol.readLineUtf8(input))
    }

    @Test
    fun readLineUtf8_readsFinalLineWithoutNewline() {
        val input = ByteArrayInputStream("tail-only".toByteArray(Charsets.UTF_8))
        assertEquals("tail-only", FileDropProtocol.readLineUtf8(input))
        assertNull(FileDropProtocol.readLineUtf8(input))
    }

    @Test(expected = IOException::class)
    fun readLineUtf8_rejectsOversizedHeaderLine() {
        val oversized = ByteArray(FileDropProtocol.MAX_HEADER_BYTES + 16) { 'A'.code.toByte() }
        FileDropProtocol.readLineUtf8(ByteArrayInputStream(oversized))
    }

    @Test
    fun sanitizeFileName_preservesUnicodeAndGuardsWindowsReservedNames() {
        assertEquals("تقرير_نهائي.pdf", FileDropProtocol.sanitizeFileName("تقرير:نهائي.pdf"))
        assertEquals("secret.txt", FileDropProtocol.sanitizeFileName("../../dir/secret.txt"))
        assertEquals("_CON", FileDropProtocol.sanitizeFileName("CON"))
        assertEquals("_NUL.txt", FileDropProtocol.sanitizeFileName("NUL.txt"))
        assertEquals("_com1", FileDropProtocol.sanitizeFileName("com1"))
        assertEquals("_LPT9.log", FileDropProtocol.sanitizeFileName("LPT9.log"))
        assertEquals("notes.txt", FileDropProtocol.sanitizeFileName("notes.txt...   "))
        assertEquals("fallback", FileDropProtocol.sanitizeFileName("...", "fallback"))
        assertEquals("fallback", FileDropProtocol.sanitizeFileName("   ", "fallback"))
    }

    @Test
    fun githubUpdater_parsesAndComparesSemver() {
        assertEquals(Triple(2L, 1L, 0L), GitHubUpdater.parseSemver("v2.1.0"))
        assertEquals(Triple(2L, 0L, 10L), GitHubUpdater.parseSemver("2.0.10-beta"))
        assertEquals("2.1.0", GitHubUpdater.extractVersionFromApkName("LanGuard-Android-v2.1.0.apk"))
        assertEquals("2.1.0", GitHubUpdater.extractVersionFromApkName("LanGuard-TV-v2.1.0.apk"))
        assertNull(GitHubUpdater.extractVersionFromApkName("LanGuard-Windows-v2.1.0.exe"))
        assertTrue(GitHubUpdater.isNewer("2.1.0", "2.0.3"))
        assertFalse(GitHubUpdater.isNewer("2.0.3", "2.1.0"))
        assertFalse(GitHubUpdater.isNewer("2.1.0", "2.1.0"))
    }

    @Test
    fun githubUpdater_parsesSha256Sums() {
        val hashA = "a".repeat(64)
        val hashB = "b".repeat(64)
        val sums = "$hashA  LanGuard-Android-v2.1.0.apk\n$hashB *LanGuard-TV-v2.1.0.apk\n"
        assertEquals(hashA, GitHubUpdater.parseExpectedSha256(sums, "LanGuard-Android-v2.1.0.apk"))
        assertEquals(hashB, GitHubUpdater.parseExpectedSha256(sums, "LanGuard-TV-v2.1.0.apk"))
        assertNull(GitHubUpdater.parseExpectedSha256(sums, "LanGuard-Other.apk"))
    }

    @Test
    fun compress_skipsBinaryMediaAndNegotiatesAutoOnly() {
        assertFalse(FileDropCompress.shouldCompressFilename("movie.mp4"))
        assertFalse(FileDropCompress.shouldCompressFilename("archive.ZIP"))
        assertFalse(FileDropCompress.shouldCompressFilename("app.apk"))
        assertFalse(FileDropCompress.shouldCompressFilename("photo.jpg"))
        assertTrue(FileDropCompress.shouldCompressFilename("notes.txt"))
        assertTrue(FileDropCompress.shouldCompressFilename("README"))
        assertEquals("deflate", FileDropCompress.negotiateCompression("auto", "deflate", "notes.txt", isFolder = false))
        assertEquals("none", FileDropCompress.negotiateCompression("off", "deflate", "notes.txt", isFolder = false))
        assertEquals("none", FileDropCompress.negotiateCompression("auto", "deflate", "video.mkv", isFolder = false))
        assertEquals("deflate", FileDropCompress.negotiateCompression("auto", "deflate", "Docs", isFolder = true))
    }

    @Test
    fun calcSpeedAndEta_subtractsPausedTime() {
        val started = System.currentTimeMillis() - 5_000L
        val (speedNoPause, _) = FileDropProtocol.calcSpeedAndEta(started, 10_000L, 20_000L, pausedMs = 0L)
        val (speedPaused, _) = FileDropProtocol.calcSpeedAndEta(started, 10_000L, 20_000L, pausedMs = 4_000L)
        assertTrue(speedPaused > speedNoPause * 3)
    }

    @Test
    fun buildHeaderJson_omitsOversizedFolderManifest() {
        val hugeManifest = (1..400).map { "deep/nested/folder/path/item_$it.txt" to 1024L }
        val bytes = FileDropProtocol.buildHeaderJson(
            transferId = "t-1",
            kind = "folder",
            filename = "BigFolder",
            size = 409600L,
            fileCount = 400L,
            senderName = "Phone",
            folderManifest = hugeManifest
        )
        assertTrue(bytes.size <= FileDropProtocol.MAX_HEADER_BYTES)
        val text = String(bytes, Charsets.UTF_8)
        assertFalse(text.contains("folder_manifest"))

        val smallManifest = listOf("a.txt" to 10L, "sub/b.txt" to 20L)
        val smallBytes = FileDropProtocol.buildHeaderJson(
            transferId = "t-2",
            kind = "folder",
            filename = "SmallFolder",
            size = 30L,
            fileCount = 2L,
            senderName = "Phone",
            folderManifest = smallManifest
        )
        assertTrue(String(smallBytes, Charsets.UTF_8).contains("folder_manifest"))
    }
}

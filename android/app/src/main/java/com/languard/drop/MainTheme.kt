package com.languard.drop

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.widget.Toast
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

internal val BgDark = Color(0xFF090D16)
internal val CardDark = Color(0xFF111827)
internal val CardElevated = Color(0xFF161F31)
internal val CardBorder = Color(0xFF1F2937)
internal val Emerald = Color(0xFF10B981)
internal val Sky = Color(0xFF38BDF8)
internal val Amber = Color(0xFFF59E0B)
internal val Violet = Color(0xFFA78BFA)
internal val Rose = Color(0xFFF43F5E)
internal val TextSecondary = Color(0xFF94A3B8)
internal val TextMuted = Color(0xFF64748B)
internal val TextLight = Color(0xFFCBD5E1)

internal enum class MainTab { DROP, SETTINGS }
internal enum class TransferTab { ALL, RECEIVED, SENT, TEXTS }

internal sealed class DisplayTransferEntry(val key: String) {
    data class Single(val item: TransferItem) : DisplayTransferEntry("single_${item.transferId}")
    data class Batch(val batchId: String, val items: List<TransferItem>) : DisplayTransferEntry("batch_$batchId")
}

@Composable
internal fun LanGuardTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Emerald,
            background = BgDark,
            surface = CardDark
        ),
        content = content
    )
}

internal fun groupTransfersForDisplay(list: List<TransferItem>): List<DisplayTransferEntry> {
    val result = mutableListOf<DisplayTransferEntry>()
    val emittedBatches = mutableSetOf<String>()
    val byBatch = list.filter { !it.batchId.isNullOrBlank() && !it.isText }.groupBy { it.batchId!! }

    for (item in list) {
        val bid = item.batchId
        if (!item.isText && !bid.isNullOrBlank()) {
            val group = byBatch[bid].orEmpty()
            if (group.size > 1 || (item.batchTotal ?: 1L) > 1L) {
                if (emittedBatches.add(bid)) {
                    result.add(DisplayTransferEntry.Batch(bid, group))
                }
                continue
            }
        }
        result.add(DisplayTransferEntry.Single(item))
    }
    return result
}

internal fun isHttpUrl(text: String?): Boolean {
    if (text.isNullOrBlank()) return false
    val t = text.trim()
    return t.startsWith("http://", ignoreCase = true) || t.startsWith("https://", ignoreCase = true)
}

internal fun isApkFilename(filename: String): Boolean {
    val lower = filename.lowercase()
    return lower.endsWith(".apk") || lower.endsWith(".apks")
}

internal fun formatSpeedWithEta(speedBps: Long, etaSecs: Long?): String {
    if (speedBps <= 0L) return ""
    val spd = formatSpeed(speedBps)
    val eta = formatEta(etaSecs)
    return if (eta.isNotEmpty()) "$spd • $eta" else spd
}

internal fun copyTextToClipboard(context: Context, text: String) {
    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    cm?.setPrimaryClip(ClipData.newPlainText("LanGuard Drop", text))
    Toast.makeText(context, "Copied to clipboard", Toast.LENGTH_SHORT).show()
}

internal fun readTextFromClipboard(context: Context): String {
    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    val clip = cm?.primaryClip
    return if (clip != null && clip.itemCount > 0) {
        clip.getItemAt(0).coerceToText(context)?.toString().orEmpty()
    } else ""
}

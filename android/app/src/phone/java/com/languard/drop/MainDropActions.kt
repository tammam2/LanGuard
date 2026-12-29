package com.languard.drop

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Android
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.DeleteSweep
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.InsertDriveFile
import androidx.compose.material.icons.filled.PermMedia
import androidx.compose.material.icons.filled.Send
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun QuickSendSection(
    textToSend: String,
    onTextToSendChange: (String) -> Unit,
    onGalleryClick: () -> Unit,
    onFilesClick: () -> Unit,
    onFolderClick: () -> Unit,
    onAppsClick: () -> Unit,
    onPasteClick: () -> Unit,
    onSendTextClick: () -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            "Send Over LAN (0 B Internet)",
            color = TextSecondary,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            QuickSendTile(
                modifier = Modifier.weight(1f),
                title = "Gallery",
                subtitle = "Photos & Videos",
                icon = Icons.Default.PermMedia,
                accent = Sky,
                onClick = onGalleryClick
            )
            QuickSendTile(
                modifier = Modifier.weight(1f),
                title = "Files",
                subtitle = "Single or Multi",
                icon = Icons.Default.InsertDriveFile,
                accent = Emerald,
                onClick = onFilesClick
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            QuickSendTile(
                modifier = Modifier.weight(1f),
                title = "Folder",
                subtitle = "Whole Folder",
                icon = Icons.Default.Folder,
                accent = Amber,
                onClick = onFolderClick
            )
            QuickSendTile(
                modifier = Modifier.weight(1f),
                title = "Apps (APK)",
                subtitle = "Installed Apps",
                icon = Icons.Default.Android,
                accent = Violet,
                onClick = onAppsClick
            )
        }

        // TEXT / LINK CLIPBOARD DROP BAR
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(CardDark)
                .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            IconButton(
                onClick = onPasteClick,
                modifier = Modifier.size(36.dp)
            ) {
                Icon(Icons.Default.ContentPaste, contentDescription = "Paste", tint = Violet, modifier = Modifier.size(20.dp))
            }
            OutlinedTextField(
                value = textToSend,
                onValueChange = onTextToSendChange,
                placeholder = { Text("Send text or link...", fontSize = 12.sp) },
                singleLine = true,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.weight(1f),
                colors = darkTextFieldColors(focusedBorderColor = Violet)
            )
            Button(
                enabled = textToSend.isNotBlank(),
                onClick = onSendTextClick,
                colors = ButtonDefaults.buttonColors(containerColor = Violet),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                shape = RoundedCornerShape(10.dp)
            ) {
                Icon(Icons.Default.Send, contentDescription = "Send text", tint = BgDark, modifier = Modifier.size(16.dp))
            }
        }
    }
}

@Composable
internal fun TransfersHeaderSection(
    receiveFolderLabel: String,
    hasTransfers: Boolean,
    fileCount: Int,
    receivedCount: Int,
    sentCount: Int,
    textCount: Int,
    selectedTab: TransferTab,
    onSelectTab: (TransferTab) -> Unit,
    onClearHistory: () -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    "Transfers",
                    color = Color.White,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold
                )
                Text(
                    receiveFolderLabel,
                    color = TextMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            if (hasTransfers) {
                OutlinedButton(
                    onClick = onClearHistory,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                    shape = RoundedCornerShape(8.dp),
                    modifier = Modifier.height(30.dp)
                ) {
                    Icon(Icons.Default.DeleteSweep, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(14.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Clear", color = TextLight, fontSize = 11.sp)
                }
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            TransferFilterChip(
                modifier = Modifier.weight(1f),
                label = "All ($fileCount)",
                selected = selectedTab == TransferTab.ALL,
                accent = Emerald,
                onClick = { onSelectTab(TransferTab.ALL) }
            )
            TransferFilterChip(
                modifier = Modifier.weight(1f),
                label = "Recv ($receivedCount)",
                selected = selectedTab == TransferTab.RECEIVED,
                accent = Sky,
                onClick = { onSelectTab(TransferTab.RECEIVED) }
            )
            TransferFilterChip(
                modifier = Modifier.weight(1f),
                label = "Sent ($sentCount)",
                selected = selectedTab == TransferTab.SENT,
                accent = Amber,
                onClick = { onSelectTab(TransferTab.SENT) }
            )
            TransferFilterChip(
                modifier = Modifier.weight(1f),
                label = "Texts ($textCount)",
                selected = selectedTab == TransferTab.TEXTS,
                accent = Violet,
                onClick = { onSelectTab(TransferTab.TEXTS) }
            )
        }
    }
}

@Composable
internal fun EmptyTransfersCard(selectedTab: TransferTab) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(14.dp))
            .padding(22.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            when (selectedTab) {
                TransferTab.ALL -> "Ready to send or receive files, photos, folders, and APKs at full Wi-Fi speed."
                TransferTab.RECEIVED -> "No received files yet."
                TransferTab.SENT -> "No sent files yet."
                TransferTab.TEXTS -> "No shared texts or links yet."
            },
            color = TextMuted,
            fontSize = 12.sp
        )
    }
}

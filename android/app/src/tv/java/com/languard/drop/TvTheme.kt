package com.languard.drop

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal enum class TvNavTab { DROP, TRANSFERS, APPS, SETTINGS }
internal enum class TvTransferFilter { ALL, ACTIVE, RECEIVED, SENT }

@Composable
internal fun tvTextFieldColors(focusedBorderColor: Color = Emerald): TextFieldColors =
    OutlinedTextFieldDefaults.colors(
        focusedBorderColor = focusedBorderColor,
        unfocusedBorderColor = CardBorder,
        focusedTextColor = Color.White,
        unfocusedTextColor = Color.White,
        cursorColor = focusedBorderColor
    )

@Composable
internal fun TvFocusableCard(
    modifier: Modifier = Modifier,
    accent: Color = Emerald,
    baseColor: Color = CardDark,
    focusedColor: Color = CardElevated,
    selected: Boolean = false,
    enabled: Boolean = true,
    cornerRadius: Dp = 14.dp,
    focusScale: Float = 1.03f,
    focusRequester: FocusRequester? = null,
    onClick: () -> Unit,
    content: @Composable BoxScope.(isFocused: Boolean) -> Unit
) {
    var isFocused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(
        targetValue = if (isFocused && enabled) focusScale else 1f,
        animationSpec = tween(durationMillis = 120),
        label = "tvCardScale"
    )
    val shape = RoundedCornerShape(cornerRadius)
    val bg = when {
        !enabled -> baseColor.copy(alpha = 0.55f)
        isFocused -> focusedColor
        selected -> accent.copy(alpha = 0.14f)
        else -> baseColor
    }
    val borderColor = when {
        !enabled -> CardBorder.copy(alpha = 0.5f)
        isFocused -> accent
        selected -> accent.copy(alpha = 0.65f)
        else -> CardBorder
    }
    val borderWidth = if (isFocused && enabled) 3.dp else 1.dp

    var interactiveMod = modifier
        .graphicsLayer {
            scaleX = scale
            scaleY = scale
        }
        .clip(shape)
        .background(bg)
        .border(borderWidth, borderColor, shape)

    if (focusRequester != null) {
        interactiveMod = interactiveMod.focusRequester(focusRequester)
    }

    Box(
        modifier = interactiveMod
            .onFocusChanged { isFocused = it.isFocused }
            .clickable(enabled = enabled, onClick = onClick)
    ) {
        content(isFocused)
    }
}

@Composable
internal fun TvActionButton(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    accent: Color = Emerald,
    filled: Boolean = true,
    enabled: Boolean = true,
    focusRequester: FocusRequester? = null,
    onClick: () -> Unit
) {
    var isFocused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(
        targetValue = if (isFocused && enabled) 1.04f else 1f,
        animationSpec = tween(durationMillis = 110),
        label = "tvBtnScale"
    )
    val shape = RoundedCornerShape(12.dp)
    val bg = when {
        !enabled -> CardDark.copy(alpha = 0.5f)
        filled -> if (isFocused) accent else accent.copy(alpha = 0.88f)
        isFocused -> accent.copy(alpha = 0.22f)
        else -> CardElevated
    }
    val borderColor = when {
        !enabled -> CardBorder.copy(alpha = 0.4f)
        isFocused -> Color.White
        filled -> accent
        else -> accent.copy(alpha = 0.45f)
    }
    val contentColor = when {
        !enabled -> TextMuted
        filled -> BgDark
        isFocused -> Color.White
        else -> TextLight
    }

    var mod = modifier
        .graphicsLayer {
            scaleX = scale
            scaleY = scale
        }
        .clip(shape)
        .background(bg)
        .border(if (isFocused && enabled) 3.dp else 1.5.dp, borderColor, shape)

    if (focusRequester != null) {
        mod = mod.focusRequester(focusRequester)
    }

    Row(
        modifier = mod
            .onFocusChanged { isFocused = it.isFocused }
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = contentColor,
                modifier = Modifier.size(18.dp)
            )
            Spacer(Modifier.width(7.dp))
        }
        Text(
            text = label,
            color = contentColor,
            fontSize = 14.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
internal fun TvNavRailItem(
    label: String,
    icon: ImageVector,
    selected: Boolean,
    badgeCount: Int = 0,
    accent: Color = Emerald,
    focusRequester: FocusRequester? = null,
    onClick: () -> Unit
) {
    TvFocusableCard(
        modifier = Modifier.fillMaxWidth(),
        accent = accent,
        baseColor = if (selected) accent.copy(alpha = 0.14f) else Color.Transparent,
        focusedColor = accent.copy(alpha = 0.22f),
        selected = selected,
        cornerRadius = 12.dp,
        focusScale = 1.03f,
        focusRequester = focusRequester,
        onClick = onClick
    ) { isFocused ->
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(
                imageVector = icon,
                contentDescription = label,
                tint = if (isFocused || selected) accent else TextSecondary,
                modifier = Modifier.size(22.dp)
            )
            Spacer(Modifier.width(12.dp))
            Text(
                text = label,
                color = if (isFocused || selected) Color.White else TextLight,
                fontSize = 15.sp,
                fontWeight = if (selected || isFocused) FontWeight.Bold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            if (badgeCount > 0) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(accent.copy(alpha = 0.25f))
                        .padding(horizontal = 8.dp, vertical = 2.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = if (badgeCount > 99) "99+" else "$badgeCount",
                        color = accent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold
                    )
                }
            }
        }
    }
}

@Composable
internal fun TvDeviceBadge(
    badgeLabel: String,
    isTv: Boolean
) {
    val badgeColor = when {
        isTv -> Amber
        badgeLabel.equals("PC", ignoreCase = true) -> Sky
        else -> Violet
    }
    Text(
        text = badgeLabel.uppercase(),
        color = badgeColor,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(badgeColor.copy(alpha = 0.16f))
            .border(1.dp, badgeColor.copy(alpha = 0.45f), RoundedCornerShape(6.dp))
            .padding(horizontal = 7.dp, vertical = 2.dp)
    )
}

@Composable
internal fun TvSectionCard(
    title: String,
    subtitle: String? = null,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(CardDark)
            .border(1.dp, CardBorder, RoundedCornerShape(16.dp))
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                text = title,
                color = Color.White,
                fontWeight = FontWeight.Bold,
                fontSize = 17.sp
            )
            if (!subtitle.isNullOrBlank()) {
                Text(
                    text = subtitle,
                    color = TextSecondary,
                    fontSize = 13.sp
                )
            }
        }
        content()
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Active [AlpacaPalette] provided by [AlpacaMobileTheme]. */
val LocalAlpacaPalette = staticCompositionLocalOf { AlpacaTokens.Dark }

/** Skin tint for the host's DSP controls. The skin never writes a parameter directly. */
@Composable
fun InlineRackTheme(
    accentRgb: Int = -1,
    skin: RackSkin? = null,
    content: @Composable () -> Unit,
) {
    val base = AlpacaTokens.Inline
    val accent = if (accentRgb < 0) base.accent else Color(accentRgb or 0xff000000.toInt())
    val palette =
        skin?.palette ?: base.copy(
            accent = accent,
            onAccent = if (accent.luminance() > 0.18f) Color.Black else Color.White,
            accentSoft = lerp(base.window, accent, 0.25f),
            playingTint = lerp(base.window, accent, 0.12f),
        )
    CompositionLocalProvider(LocalContentColor provides palette.text, LocalRackSkin provides skin) {
        AlpacaMobileTheme(darkTheme = palette.window.luminance() < 0.5f, palette = palette, content = content)
    }
}

/**
 * Shared dark/light theme derived strictly from [AlpacaTokens] (`design/tokens.json`),
 * giving Android and iOS the exact same colors, cards, hairlines, and accent tones across
 * Media Library, Preferences, and Music Sources.
 */
@Composable
fun AlpacaMobileTheme(
    darkTheme: Boolean,
    palette: AlpacaPalette = AlpacaTokens.palette(darkTheme),
    content: @Composable () -> Unit,
) {
    val colorScheme =
        if (darkTheme) {
            darkColorScheme(
                primary = palette.accent,
                onPrimary = palette.onAccent,
                primaryContainer = palette.accentSoft,
                onPrimaryContainer = palette.text,
                secondary = palette.accent,
                onSecondary = palette.onAccent,
                secondaryContainer = palette.accentSoft,
                onSecondaryContainer = palette.text,
                background = palette.window,
                onBackground = palette.text,
                surface = palette.window,
                onSurface = palette.text,
                surfaceVariant = palette.control,
                onSurfaceVariant = palette.dim,
                surfaceContainer = palette.card,
                surfaceContainerHigh = palette.control,
                surfaceContainerHighest = palette.controlLit,
                outline = palette.edge,
                outlineVariant = palette.edge,
            )
        } else {
            lightColorScheme(
                primary = palette.accent,
                onPrimary = palette.onAccent,
                primaryContainer = palette.accentSoft,
                onPrimaryContainer = palette.text,
                secondary = palette.accent,
                onSecondary = palette.onAccent,
                secondaryContainer = palette.accentSoft,
                onSecondaryContainer = palette.text,
                background = palette.window,
                onBackground = palette.text,
                surface = palette.window,
                onSurface = palette.text,
                surfaceVariant = palette.control,
                onSurfaceVariant = palette.dim,
                surfaceContainer = palette.card,
                surfaceContainerHigh = palette.control,
                surfaceContainerHighest = palette.controlLit,
                outline = palette.edge,
                outlineVariant = palette.edge,
            )
        }
    CompositionLocalProvider(LocalAlpacaPalette provides palette) {
        MaterialTheme(colorScheme = colorScheme, content = content)
    }
}

/**
 * Shared 54dp top navigation bar matching [AlpacaLibraryScreen], extending cleanly behind
 * the status bar with rounded pill controls.
 */
@Composable
fun AlpacaPrefsTopBar(
    title: String,
    deeper: Boolean,
    backDescription: String,
    topPadding: Dp,
    onBack: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    backTag: String = "prefs.back",
) {
    val palette = LocalAlpacaPalette.current
    Column(
        modifier =
            modifier
                .fillMaxWidth()
                .background(palette.window)
                .padding(top = topPadding),
    ) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .height(AlpacaTokens.Spacing.navBarHeight)
                    .padding(horizontal = AlpacaTokens.Spacing.screenHorizontal),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (deeper) {
                Box(
                    modifier =
                        Modifier
                            .size(38.dp)
                            .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                            .background(palette.control)
                            .clickable(onClick = onBack)
                            .semantics { contentDescription = backDescription }
                            .testTag(backTag),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "‹",
                        color = palette.text,
                        fontSize = AlpacaTokens.Type.rootTitle,
                        fontWeight = FontWeight.Medium,
                    )
                }
                Spacer(Modifier.width(12.dp))
                Text(
                    text = title,
                    color = palette.text,
                    fontSize = AlpacaTokens.Type.subTitle,
                    lineHeight = 22.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            } else {
                Text(
                    text = title,
                    color = palette.text,
                    fontSize = AlpacaTokens.Type.rootTitle,
                    lineHeight = 26.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(8.dp))
                Box(
                    modifier =
                        Modifier
                            .size(36.dp)
                            .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                            .background(palette.control)
                            .clickable(onClick = onClose)
                            .semantics { contentDescription = backDescription }
                            .testTag("prefs.close"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "✕",
                        color = palette.text,
                        fontSize = AlpacaTokens.Type.subTitle,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
        }
        HorizontalDivider(color = palette.edge.copy(alpha = 0.55f))
    }
}

/** Shared Preferences section header. */
@Composable
fun AlpacaPrefsSection(
    title: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    Text(
        text = title,
        color = palette.accent,
        fontSize = AlpacaTokens.Type.rowSubtitle,
        lineHeight = 18.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 8.dp),
    )
}

/** Shared Preferences helper note aligned with group cards. */
@Composable
fun AlpacaPrefsNote(
    text: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    Text(
        text = text,
        color = palette.dim,
        fontSize = AlpacaTokens.Type.rowSubtitle,
        lineHeight = 19.sp,
        modifier = modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

/**
 * Shared Preferences card group (`14dp` rounded `palette.card` with `1dp` `palette.edge` border).
 */
@Composable
fun AlpacaPrefsGroup(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
    Column(
        modifier =
            modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.card)
                .border(1.dp, palette.edge.copy(alpha = 0.7f), shape),
        content = content,
    )
}

/** Shared navigation row with optional leading slot, title, summary, and disclosure chevron. */
@Composable
fun AlpacaPrefsNavRow(
    title: String,
    summary: String,
    tag: String,
    selected: Boolean,
    onClick: () -> Unit,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    val bg = if (selected) palette.accentSoft else palette.card
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .background(bg)
                .clickable(onClick = onClick)
                .semantics { this.selected = selected }
                .testTag(tag)
                .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            Box(
                modifier =
                    Modifier
                        .size(34.dp)
                        .clip(RoundedCornerShape(AlpacaTokens.Radius.row))
                        .background(palette.control),
                contentAlignment = Alignment.Center,
            ) {
                leading()
            }
            Spacer(Modifier.width(12.dp))
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = palette.text,
                fontSize = AlpacaTokens.Type.rowTitle,
                lineHeight = 20.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (summary.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = summary,
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    lineHeight = 18.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        if (trailing != null) {
            trailing()
        } else {
            Text(
                text = "›",
                color = palette.dim,
                fontSize = AlpacaTokens.Type.rootTitle,
                fontWeight = FontWeight.Normal,
            )
        }
    }
    HorizontalDivider(
        color = palette.edge.copy(alpha = 0.45f),
        modifier = Modifier.padding(start = if (leading != null) 62.dp else 16.dp),
    )
}

/** Shared toggle switch row. */
@Composable
fun AlpacaPrefsSwitchRow(
    title: String,
    summary: String,
    checked: Boolean,
    tag: String,
    onChange: (Boolean) -> Unit,
    leading: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .background(palette.card)
                .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
                .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            Box(
                modifier =
                    Modifier
                        .size(34.dp)
                        .clip(RoundedCornerShape(AlpacaTokens.Radius.row))
                        .background(palette.control),
                contentAlignment = Alignment.Center,
            ) {
                leading()
            }
            Spacer(Modifier.width(12.dp))
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = palette.text,
                fontSize = AlpacaTokens.Type.rowTitle,
                lineHeight = 20.sp,
                fontWeight = FontWeight.Medium,
            )
            if (summary.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = summary,
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    lineHeight = 18.sp,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        AlpacaSwitch(
            checked = checked,
            onCheckedChange = onChange,
            modifier = Modifier.testTag(tag),
        )
    }
    HorizontalDivider(
        color = palette.edge.copy(alpha = 0.45f),
        modifier = Modifier.padding(start = if (leading != null) 62.dp else 16.dp),
    )
}

/**
 * Shared 120 Hz spring-animated pill toggle switch with crisp contrast in both ON and OFF states,
 * rendered identically on Android and iOS.
 */
@Composable
fun AlpacaSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val palette = LocalAlpacaPalette.current
    val dark = palette.window.red < 0.5f
    val trackColor by animateColorAsState(
        targetValue =
            when {
                checked && enabled -> palette.accent
                checked -> palette.accent.copy(alpha = 0.45f)
                dark -> Color(0xFF343844)
                else -> Color(0xFFD5DAE3)
            },
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "switchTrack",
    )
    val borderColor by animateColorAsState(
        targetValue =
            when {
                checked -> Color.Transparent
                dark -> Color(0xFF4B5162)
                else -> Color(0xFFBFC6D4)
            },
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "switchBorder",
    )
    val thumbColor by animateColorAsState(
        targetValue =
            when {
                !enabled -> palette.dim.copy(alpha = 0.6f)
                checked -> Color.White
                dark -> Color(0xFFE6EAF2)
                else -> Color.White
            },
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "switchThumb",
    )
    val thumbOffset by animateDpAsState(
        targetValue = if (checked) 23.dp else 3.dp,
        animationSpec = AlpacaTokens.Motion.chipSpring(),
        label = "switchOffset",
    )

    Box(
        modifier =
            modifier
                .size(width = 48.dp, height = 28.dp)
                .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                .background(trackColor)
                .border(1.dp, borderColor, RoundedCornerShape(AlpacaTokens.Radius.pill))
                .toggleable(
                    value = checked,
                    enabled = enabled,
                    role = Role.Switch,
                    onValueChange = onCheckedChange,
                ),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier =
                Modifier
                    .offset(x = thumbOffset)
                    .size(22.dp)
                    .clip(CircleShape)
                    .background(thumbColor)
                    .border(0.5.dp, Color.Black.copy(alpha = 0.22f), CircleShape),
        )
    }
}

/** Shared exclusive radio choice row. */
@Composable
fun AlpacaPrefsRadioRow(
    title: String,
    summary: String,
    selected: Boolean,
    tag: String,
    onSelect: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .background(palette.card)
                .selectable(selected = selected, enabled = enabled, role = Role.RadioButton, onClick = onSelect)
                .testTag(tag)
                .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(
            selected = selected,
            onClick = null,
            enabled = enabled,
            colors =
                RadioButtonDefaults.colors(
                    selectedColor = palette.accent,
                    unselectedColor = palette.dim,
                ),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = if (enabled) palette.text else palette.dim,
                fontSize = AlpacaTokens.Type.rowTitle,
                lineHeight = 20.sp,
                fontWeight = FontWeight.Medium,
            )
            if (summary.isNotEmpty()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = summary,
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.rowSubtitle,
                    lineHeight = 18.sp,
                )
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(8.dp))
            trailing()
        }
    }
    HorizontalDivider(
        color = palette.edge.copy(alpha = 0.45f),
        modifier = Modifier.padding(start = 52.dp),
    )
}

/** Shared read-only key/value stat row. */
@Composable
fun AlpacaPrefsStatRow(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalAlpacaPalette.current
    Row(
        modifier =
            modifier
                .fillMaxWidth()
                .background(palette.card)
                .padding(horizontal = 16.dp, vertical = 13.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            color = palette.text,
            fontSize = AlpacaTokens.Type.rowTitle,
            lineHeight = 20.sp,
        )
        Spacer(Modifier.width(12.dp))
        Text(
            text = value,
            color = palette.dim,
            fontSize = AlpacaTokens.Type.rowTitle,
            lineHeight = 20.sp,
        )
    }
    HorizontalDivider(
        color = palette.edge.copy(alpha = 0.45f),
        modifier = Modifier.padding(start = 16.dp),
    )
}

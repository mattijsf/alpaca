// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toIntSize

/** Optional art for live controls. The skin supplies pixels, the host owns actions and labels. */
class FileInfoSkin(
    val face: ImageBitmap,
    val brand: ImageBitmap?,
    val key: ImageBitmap?,
    val active: ImageBitmap?,
    val down: ImageBitmap?,
    val close: ImageBitmap?,
    val pressed: ImageBitmap?,
    val glass: Color?,
    val readout: Color?,
    val mono: Boolean,
)

val LocalFileInfoSkin = staticCompositionLocalOf<FileInfoSkin?> { null }

internal fun Modifier.infoFace(image: ImageBitmap): Modifier = drawBehind {
    drawImage(image, dstSize = size.toIntSize())
}

@Composable
internal fun CloseInfoKey(skin: FileInfoSkin, onClose: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val key = if (pressed) skin.pressed ?: skin.close else skin.close
    Box(
        Modifier.size(48.dp)
            .clickable(interaction, indication = null, role = Role.Button, onClick = onClose)
            .semantics { contentDescription = "Close file info" }.testTag("info.close"),
        contentAlignment = Alignment.Center,
    ) {
        if (key != null) {
            Image(key, contentDescription = null, modifier = Modifier.size(36.dp, 34.dp))
        } else {
            Text("×", fontSize = 24.sp, color = LocalAlpacaPalette.current.text)
        }
    }
}

@Composable
internal fun FileInfoKey(
    skin: FileInfoSkin,
    label: String,
    lit: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    tab: Boolean = false,
) {
    val p = LocalAlpacaPalette.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val highlighted = enabled && lit && !pressed
    val key = when {
        pressed -> skin.down ?: skin.key
        highlighted -> skin.active
        else -> skin.key
    }
    Box(
        modifier.heightIn(min = 46.dp)
            .clickable(interaction, indication = null, enabled = enabled, role = if (tab) Role.Tab else Role.Button, onClick = onClick)
            .semantics { if (tab) selected = lit }
            .padding(vertical = 3.dp, horizontal = 1.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (key != null) {
            Image(key, contentDescription = null, modifier = Modifier.matchParentSize(), contentScale = ContentScale.FillBounds)
        } else {
            Box(Modifier.matchParentSize().background(if (highlighted) p.accent else p.control))
        }
        Text(
            text = label,
            color = when {
                !enabled -> p.dim
                highlighted -> p.onAccent
                else -> p.text
            },
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = if (tab) 0.6.sp else 0.sp,
            fontFamily = if (skin.mono) FontFamily.Monospace else null,
            modifier = Modifier.padding(start = 9.dp, end = 9.dp, bottom = if (pressed) 0.dp else 2.dp),
        )
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.mobile.AlpacaTokens
import nl.mattix.alpaca.mobile.RackSkin
import nl.mattix.walkit.SkinRuntime

/** Per engine. Only read resources after a rack is requested. Never called by the audio thread. */
internal class WalRackSkin(
    private val host: WalHost?,
) {
    private var last: RackSkin? = null
    private var triple = false
    private var theme: String? = null

    fun resolve(
        rt: SkinRuntime,
        current: String?,
    ): RackSkin {
        val dense = host?.useTriple == true
        last?.let { if (theme == current && dense == triple) return it }
        triple = dense
        theme = current
        return RackSkin(
            palette = rt.panelPalette(lists = false),
            face = host?.panelImage("rack.face"),
            power = host?.panelImage("rack.on"),
            bypass = host?.panelImage("rack.off"),
            thumb = host?.panelImage("rack.thumb"),
            cap = host?.panelImage("rack.cap"),
            channel = host?.panelImage("rack.channel"),
            mono = rt.objectInfo("alpaca.rack.mono") != null,
            rowHeight = host?.imageSize("img/rack.face.png")?.second?.coerceIn(40, 64) ?: 44,
        ).also { last = it }
    }
}

/** A skin can override the list palette separately from its hardware controls. */
internal class WalListSkin {
    private var last: AlpacaPalette? = null
    private var theme: String? = null

    fun resolve(
        rt: SkinRuntime,
        current: String?,
    ): AlpacaPalette {
        last?.let { if (theme == current) return it }
        theme = current
        return rt.panelPalette(lists = true).also { last = it }
    }
}

private fun SkinRuntime.panelPalette(lists: Boolean): AlpacaPalette {
    fun color(
        name: String,
        fallback: Color,
        wasabi: String? = null,
    ): Color {
        val override = if (lists) skinColor("alpaca.list.$name") else null
        val legacy = override ?: skinColor("alpaca.rack.$name") ?: if (lists && wasabi != null) skinColor(wasabi) else null
        return legacy?.let { Color(it.value or 0xff000000.toInt()) } ?: fallback
    }
    val window = color("background", AlpacaTokens.Dark.window, "wasabi.list.background")
    val base = AlpacaTokens.palette(window.luminance() < 0.5f)
    val accent = color("accent", base.accent, "wasabi.list.text.current")
    return base.copy(
        window = window,
        card = color("panel", base.card, "wasabi.list.column.background"),
        control = color("control", base.control, "wasabi.scrollbar.background"),
        controlLit = color("lit", base.controlLit, "wasabi.list.text.selected.background"),
        edge = color("edge", base.edge, "wasabi.border.sunken"),
        text = color("text", base.text, "wasabi.list.text"),
        dim = color("dim", base.dim),
        accent = accent,
        onAccent = color("onaccent", if (accent.luminance() > 0.18f) Color.Black else Color.White),
        accentSoft = lerp(window, accent, 0.25f),
        playingTint = lerp(window, accent, 0.12f),
    )
}

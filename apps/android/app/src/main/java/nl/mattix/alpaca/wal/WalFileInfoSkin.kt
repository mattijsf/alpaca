// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import androidx.compose.ui.graphics.Color
import nl.mattix.alpaca.mobile.FileInfoSkin
import nl.mattix.walkit.SkinRuntime

/** Load an optional set of File Info resources once per worn skin and color theme. */
internal class WalFileInfoSkin(
    private val host: WalHost?,
) {
    private var last: FileInfoSkin? = null
    private var theme: String? = null
    private var resolved = false
    private var triple = false

    fun resolve(
        rt: SkinRuntime,
        current: String?,
    ): FileInfoSkin? {
        val dense = host?.useTriple == true
        if (resolved && current == theme && dense == triple) return last
        triple = dense

        fun color(key: String) = rt.skinColor("alpaca.fileinfo.$key")?.let { Color(it.value or 0xff000000.toInt()) }

        fun image(key: String) = host?.panelImage("fileinfo.$key")
        theme = current
        resolved = true
        last =
            image("face")?.let {
                FileInfoSkin(
                    face = it,
                    brand = image("brand"),
                    key = image("key"),
                    active = image("active"),
                    down = image("down"),
                    close = image("close"),
                    pressed = image("pressed"),
                    glass = color("glass"),
                    readout = color("readout"),
                    mono = rt.objectInfo("alpaca.rack.mono") != null,
                )
            }
        return last
    }
}

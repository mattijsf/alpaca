// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.state.WindowStore
import nl.mattix.walkit.SkinRuntime

/** Reserved MAKI commands let a skin handle nested pages without host knowledge of their controls. */
internal fun SkinRuntime.displayCommand(command: String) {
    keyDown(command)
    keyUp(command)
    ensureLayout()
}

/** Called on the engine thread. Confirm a real, visible holder before claiming the plug-in. */
internal fun SkinRuntime.routeVisualizer(open: Boolean): Boolean {
    if ((visRect != null) != open) {
        displayCommand(if (open) "alpaca.vis.show" else "alpaca.vis.hide")
    }
    return visRect != null
}

/** User-initiated plug-in changes prefer a skin holder. A skin's explicit Detach still opens a window. */
internal fun WinampViewModel.setPluginOpen(open: Boolean) {
    val look = skinOps.wal

    fun window(show: Boolean) = state.setWindowOpen(WindowStore.MILKDROP, show, presetOps::setWindowOpen)
    if (look == null || look.classic) {
        window(open)
        return
    }
    if (!open) {
        state.milkdropFullscreen = false
        window(false)
    }
    look.routeVisualizer(open) { embedded ->
        if (skinOps.wal === look && open) window(!embedded)
    }
}

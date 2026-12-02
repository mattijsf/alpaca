// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

/**
 * The native methods of the covers a library screen wants read (`core/android/src/covers.rs`),
 * which [LibraryScreen] wraps. Each takes a screen's handle ([ScreenNative.screenOpen]) first.
 */
internal object CoverNative {
    init {
        HostLibrary.load()
    }

    @JvmStatic external fun screenCovers(screen: Long): ByteArray

    @Suppress("LongParameterList") // one cover, in one call
    @JvmStatic
    external fun screenCover(
        screen: Long,
        which: Int,
        album: Long,
        generation: Long,
        side: Int,
        found: Int,
        width: Int,
        height: Int,
        pixels: IntArray?,
    )
}

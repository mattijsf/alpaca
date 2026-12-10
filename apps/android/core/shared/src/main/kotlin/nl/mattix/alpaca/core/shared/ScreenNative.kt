// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

/**
 * The native methods of the library's window in `libalpaca_android.so` (`core/android/src/screen.rs`),
 * which [LibraryScreen] wraps. A screen is a handle made by [screenOpen] and dropped by
 * [screenClose]; every other method takes it first. What goes wrong is thrown as a
 * `RuntimeException` with the reason.
 */
@Suppress("TooManyFunctions") // JNI mirror of core/android/src/screen.rs
internal object ScreenNative {
    init {
        HostLibrary.load()
    }

    @JvmStatic external fun screenOpen(
        file: String,
        dark: Boolean,
    ): Long

    @JvmStatic external fun screenClose(screen: Long)

    @JvmStatic external fun screenSize(
        screen: Long,
        width: Int,
        height: Int,
        density: Float,
        bottomInset: Int,
    )

    @JvmStatic external fun screenTouch(
        screen: Long,
        kind: Int,
        x: Float,
        y: Float,
    )

    @JvmStatic external fun screenKey(
        screen: Long,
        key: String,
    )

    @JvmStatic external fun screenText(
        screen: Long,
        text: String,
    )

    @JvmStatic external fun screenKeyboard(
        screen: Long,
        open: Boolean,
    )

    @JvmStatic external fun screenSources(
        screen: Long,
        handles: LongArray,
        signedOut: ByteArray,
    )

    @JvmStatic external fun screenPlaying(
        screen: Long,
        location: String?,
        active: Boolean,
    )

    @JvmStatic external fun screenStep(screen: Long): Int

    @JvmStatic external fun screenFrame(screen: Long): IntArray

    @JvmStatic external fun screenPixels(
        screen: Long,
        into: IntArray,
        whole: Boolean,
    )

    @JvmStatic external fun screenTaken(screen: Long): ByteArray
}

// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

/**
 * The native methods of `libalpaca_android.so` (`core/android/src/sources.rs`) for opening,
 * querying, configuring, and streaming from the music sources built into the shared Rust
 * core.
 */
internal object SourcesNative {
    init {
        HostLibrary.load()
    }

    @JvmStatic external fun available(): ByteArray

    @JvmStatic external fun open(
        id: String,
        dataDir: String,
    ): Long

    @JvmStatic external fun close(source: Long)

    @JvmStatic external fun settings(source: Long): ByteArray

    @JvmStatic external fun set(
        source: Long,
        id: String,
        value: String,
    )

    @JvmStatic external fun ask(
        source: Long,
        question: ByteArray,
        page: Int,
    ): ByteArray

    @JvmStatic external fun sound(
        source: Long,
        track: String,
        fromMs: Int,
    ): ByteArray

    @JvmStatic external fun picture(
        source: Long,
        id: String,
    ): ByteArray
}

/**
 * The native methods of `libalpaca_android.so` (`core/android/src/sources.rs`) for account
 * status, form/step sign-in, cancellation, and sign-out.
 */
internal object SourceAuthNative {
    init {
        HostLibrary.load()
    }

    @JvmStatic external fun account(source: Long): ByteArray

    @JvmStatic external fun signInFields(source: Long): ByteArray

    @JvmStatic external fun signInWith(
        source: Long,
        values: ByteArray,
    )

    @JvmStatic external fun signInStopNew(): Long

    @JvmStatic external fun signInStopSet(stop: Long)

    @JvmStatic external fun signInStopClose(stop: Long)

    @JvmStatic external fun signIn(
        source: Long,
        stop: Long,
        steps: SignInSteps,
    )

    @JvmStatic external fun signOut(source: Long)
}

/**
 * Callback invoked by native [SourceAuthNative.signIn] on the sign-in thread for each
 * interactive step (`0` = open web URL, `1` = show text message).
 */
internal fun interface SignInSteps {
    fun onStep(
        kind: Int,
        text: String,
    )
}

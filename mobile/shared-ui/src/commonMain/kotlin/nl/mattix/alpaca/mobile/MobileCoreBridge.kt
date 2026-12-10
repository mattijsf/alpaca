// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.ui.graphics.ImageBitmap
import kotlinx.serialization.json.Json

/** Shared JSON codec matching `core/mobile`'s serde configuration. */
val MobileJson: Json =
    Json {
        ignoreUnknownKeys = true
        classDiscriminator = "type"
        encodeDefaults = true
    }

/**
 * Platform-neutral bridge to `core/mobile` (`AlpacaMobileSession` via UniFFI on Android/iOS).
 *
 * Every method is fast (< 0.2 ms for SQLite paging) and safe to call from a background dispatcher.
 */
interface MobileCoreBridge {
    fun dispatch(action: MobileAction): DispatchSnapshot

    fun setPlaying(
        location: String?,
        active: Boolean,
    )

    fun libraryVm(): LibraryVm

    fun sourcesVm(): SourcesVm

    fun settingsVm(): SettingsVm

    fun albumsPage(
        offset: Int,
        limit: Int,
    ): List<AlbumRowVm>

    fun artistsPage(
        offset: Int,
        limit: Int,
    ): List<ArtistRowVm>

    fun groupsPage(
        offset: Int,
        limit: Int,
    ): List<GroupRowVm>

    fun tracksPage(
        offset: Int,
        limit: Int,
    ): List<TrackRowVm>

    fun coverBytes(location: String): ByteArray?

    /** Starts an asynchronous browser/PIN sign-in flow for source [id]. */
    fun startSourceSignIn(id: String) {}

    /** Polls the current browser/PIN sign-in flow state. */
    fun pollSourceSignIn(): SourceAuthFlowVm = SourceAuthFlowVm()

    /** Cancels any active browser/PIN sign-in flow. */
    fun cancelSourceSignIn() {}

    /** Opens an external `https://` or `http://` sign-in URL in the OS browser. */
    fun openExternalUrl(url: String) {}
}

/**
 * Platform cover loader (local `MediaStore` / `MPMediaLibrary` + remote source cover fallback).
 */
fun interface CoverLoader {
    suspend fun load(
        location: String,
        sizePx: Int,
    ): ImageBitmap?
}

/** Decodes encoded PNG/JPEG/WebP bytes into a GPU-ready [ImageBitmap]. */
expect fun decodeImageBitmap(bytes: ByteArray): ImageBitmap?

/** Wraps premultiplied BGRA8888 pixels from `alpaca-skin` into a GPU-ready [ImageBitmap]. */
expect fun bgraToImageBitmap(
    bgra: ByteArray,
    width: Int,
    height: Int,
): ImageBitmap?

/** Wraps opaque ARGB8888 pixels (`0xAARRGGBB`) into a GPU-ready [ImageBitmap]. */
expect fun argbToImageBitmap(
    argb: IntArray,
    width: Int,
    height: Int,
): ImageBitmap?

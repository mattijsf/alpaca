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

    /** Inspects rich metadata, artwork slots, lyrics, technical specs, and edit capabilities. */
    fun inspectFileInfo(location: String): FileInfoVm? = null

    /** Fetches raw artwork image bytes for slot [artId] of [location]. */
    fun fileInfoArtworkBytes(
        location: String,
        artId: String,
    ): ByteArray? = null

    /** Applies a JSON-encoded `TagEdit` to [location] and returns the refreshed [FileInfoVm]. */
    fun saveFileInfoEdit(
        location: String,
        editJson: String,
    ): Result<FileInfoVm> = Result.failure(UnsupportedOperationException("Editing unavailable"))

    /** Guesses tags from a local file's filename/folders. */
    fun guessFilenameTags(location: String): Map<String, String> = emptyMap()

    /** Starts LAN Alpaca Connect discovery and HTTP handoff/remote server. */
    fun startConnect(deviceName: String) {}

    /** Returns currently discovered LAN Alpaca peers. */
    fun connectPeers(): List<ConnectPeerVm> = emptyList()

    /** Updates the local playback snapshot advertised to LAN peers (`LocalState` JSON). */
    fun updateConnectStateJson(stateJson: String) {}

    /** Drains inbound handoff and remote command events as JSON (`Vec<ConnectEventVm>`). */
    fun pollConnectEventsJson(): String = "[]"

    /** Sends a JSON-encoded `HandoffPayload` to [peerId]; returns `""` on success or an error. */
    fun handoffToPeerJson(
        peerId: String,
        payloadJson: String,
    ): String = "Connect unavailable"

    /** Sends a remote transport/volume command to [peerId]; returns `""` on success or an error. */
    fun sendRemoteCommand(
        peerId: String,
        command: String,
        value: Int = 0,
    ): String = "Connect unavailable"
}

/** Wraps a [MobileCoreBridge] as a [FileInfoActions] controller for [AlpacaFileInfoDialog]. */
fun MobileCoreBridge.asFileInfoActions(): FileInfoActions =
    object : FileInfoActions {
        override fun inspect(location: String): FileInfoVm? = inspectFileInfo(location)

        override fun artworkBytes(
            location: String,
            artId: String,
        ): ByteArray? = fileInfoArtworkBytes(location, artId)

        override fun saveEdit(
            location: String,
            editJson: String,
        ): Result<FileInfoVm> = saveFileInfoEdit(location, editJson)

        override fun guessFilenameTags(location: String): Map<String, String> =
            this@asFileInfoActions.guessFilenameTags(location)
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

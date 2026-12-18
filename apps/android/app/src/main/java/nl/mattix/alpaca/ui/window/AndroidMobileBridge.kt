// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import android.content.Context
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.util.LruCache
import android.util.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.serialization.encodeToString
import nl.mattix.alpaca.mobile.AlbumRowVm
import nl.mattix.alpaca.mobile.ArtistRowVm
import nl.mattix.alpaca.mobile.ConnectPeerVm
import nl.mattix.alpaca.mobile.CoverLoader
import nl.mattix.alpaca.mobile.DispatchSnapshot
import nl.mattix.alpaca.mobile.FileInfoJson
import nl.mattix.alpaca.mobile.FileInfoVm
import nl.mattix.alpaca.mobile.GroupRowVm
import nl.mattix.alpaca.mobile.LibraryVm
import nl.mattix.alpaca.mobile.MobileAction
import nl.mattix.alpaca.mobile.MobileCoreBridge
import nl.mattix.alpaca.mobile.MobileEffect
import nl.mattix.alpaca.mobile.MobileJson
import nl.mattix.alpaca.mobile.SettingsVm
import nl.mattix.alpaca.mobile.SourceAuthFlowVm
import nl.mattix.alpaca.mobile.SourcesVm
import nl.mattix.alpaca.mobile.TrackRowVm
import nl.mattix.alpaca.mobile.decodeConnectPeers
import nl.mattix.alpaca.state.BuiltinSourceRegistry
import nl.mattix.alpaca.state.PackArtCache
import nl.mattix.alpaca.state.PackSources
import uniffi.alpaca_mobile_ffi.AlpacaMobileSession
import uniffi.alpaca_mobile_ffi.ExternalMusicSourceCallback
import java.io.Closeable
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * Thin Android adapter bridging UniFFI [AlpacaMobileSession] to the shared KMP [MobileCoreBridge].
 */
class AndroidMobileBridge(
    private val session: AlpacaMobileSession,
) : MobileCoreBridge,
    Closeable {
    override fun dispatch(action: MobileAction): DispatchSnapshot {
        val actionJson = MobileJson.encodeToString(MobileAction.serializer(), action)
        val result = session.dispatch(actionJson)
        val library = MobileJson.decodeFromString<LibraryVm>(result.libraryJson)
        val effects = MobileJson.decodeFromString<List<MobileEffect>>(result.effectsJson)
        return DispatchSnapshot(library = library, effects = effects)
    }

    override fun setPlaying(
        location: String?,
        active: Boolean,
    ) {
        session.setPlaying(location, active)
    }

    override fun libraryVm(): LibraryVm = MobileJson.decodeFromString(session.libraryVmJson())

    override fun sourcesVm(): SourcesVm = MobileJson.decodeFromString(session.sourcesVmJson())

    override fun settingsVm(): SettingsVm = MobileJson.decodeFromString(session.settingsVmJson())

    override fun albumsPage(
        offset: Int,
        limit: Int,
    ): List<AlbumRowVm> = MobileJson.decodeFromString(session.albumsPageJson(offset.toUInt(), limit.toUInt()))

    override fun artistsPage(
        offset: Int,
        limit: Int,
    ): List<ArtistRowVm> = MobileJson.decodeFromString(session.artistsPageJson(offset.toUInt(), limit.toUInt()))

    override fun groupsPage(
        offset: Int,
        limit: Int,
    ): List<GroupRowVm> = MobileJson.decodeFromString(session.groupsPageJson(offset.toUInt(), limit.toUInt()))

    override fun tracksPage(
        offset: Int,
        limit: Int,
    ): List<TrackRowVm> = MobileJson.decodeFromString(session.tracksPageJson(offset.toUInt(), limit.toUInt()))

    override fun coverBytes(location: String): ByteArray? = session.coverBytes(location)

    override fun startSourceSignIn(id: String) {
        session.startSourceSignIn(id)
    }

    override fun pollSourceSignIn(): SourceAuthFlowVm = MobileJson.decodeFromString(session.pollSourceSignInJson())

    override fun cancelSourceSignIn() {
        session.cancelSourceSignIn()
    }

    override fun inspectFileInfo(location: String): FileInfoVm? =
        runCatching {
            FileInfoJson.decodeFromString(FileInfoVm.serializer(), session.inspectFileInfoJson(location))
        }.getOrNull()

    override fun fileInfoArtworkBytes(
        location: String,
        artId: String,
    ): ByteArray? = runCatching { session.fileInfoArtworkBytes(location, artId) }.getOrNull()

    override fun saveFileInfoEdit(
        location: String,
        editJson: String,
    ): Result<FileInfoVm> =
        runCatching {
            FileInfoJson.decodeFromString(
                FileInfoVm.serializer(),
                session.saveFileInfoEditJson(location, editJson),
            )
        }

    override fun guessFilenameTags(location: String): Map<String, String> =
        runCatching {
            FileInfoJson.decodeFromString<Map<String, String>>(session.guessTagsFromFilenameJson(location))
        }.getOrDefault(emptyMap())

    override fun startConnect(deviceName: String) {
        runCatching { session.startConnect(deviceName) }
    }

    override fun connectPeers(): List<ConnectPeerVm> =
        runCatching { decodeConnectPeers(session.connectPeersJson()) }.getOrDefault(emptyList())

    override fun updateConnectStateJson(stateJson: String) {
        runCatching { session.updateConnectStateJson(stateJson) }
    }

    override fun pollConnectEventsJson(): String = runCatching { session.pollConnectEventsJson() }.getOrDefault("[]")

    override fun handoffToPeerJson(
        peerId: String,
        payloadJson: String,
    ): String = runCatching { session.handoffToPeerJson(peerId, payloadJson) }.getOrElse { it.message ?: "Handoff failed" }

    override fun sendRemoteCommand(
        peerId: String,
        command: String,
        value: Int,
    ): String = runCatching { session.sendRemoteCommand(peerId, command, value) }.getOrElse { it.message ?: "Command failed" }

    override fun close() {
        session.close()
    }

    fun registerExternalSource(callback: ExternalMusicSourceCallback): Boolean =
        runCatching { session.registerExternalSource(callback) }.getOrDefault(false)

    fun unregisterExternalSource(id: String): Boolean = runCatching { session.unregisterExternalSource(id) }.getOrDefault(false)

    fun syncSources(): Boolean = runCatching { session.syncSources() }.getOrDefault(false)

    companion object {
        fun open(
            dataDir: File,
            musicDb: File,
        ): AndroidMobileBridge {
            dataDir.mkdirs()
            val session = AlpacaMobileSession.open(dataDir.absolutePath, musicDb.absolutePath)
            return AndroidMobileBridge(session)
        }
    }
}

/**
 * Loads album/track cover art for Android: remote built-in source covers or local MediaStore thumbnails.
 */
fun androidCoverLoader(
    context: Context,
    bridge: MobileCoreBridge? = null,
    artworkUri: String? = null,
    recoverPlayerArt: Boolean = false,
): CoverLoader {
    val app = context.applicationContext
    val resolver = app.contentResolver
    return CoverLoader { location, sizePx ->
        val norm =
            nl.mattix.alpaca.state
                .normalizeSourceLocation(location)
        val extra = BuiltinSourceRegistry.added.firstOrNull { norm.startsWith("${it.scheme}:") }
        if (extra != null) {
            val id = norm.removePrefix("${extra.scheme}:")
            val bytes = extra.cover(id) ?: bridge?.coverBytes(norm)
            return@CoverLoader bytes?.let { decodeSampledBitmap(it, sizePx) }
        }
        val pack = PackSources.found.firstOrNull { norm.startsWith("${it.source.id}:", ignoreCase = true) }
        if (pack != null) {
            val known = PackArtCache.lookup(app, norm) ?: PackArtCache.lookup(app, location)
            val image =
                loadPackArtwork(
                    artworkUri,
                    known,
                    refresh = {
                        // Only the playing row can ask for metadata. A grid of missing
                        // thumbnails must never trigger a request per song.
                        if (recoverPlayerArt) pack.trackDetails(norm, refresh = true)?.track?.artworkUri else null
                    },
                ) { url ->
                    loadCoverUrl(url, sizePx)?.also { PackArtCache.remember(norm, url) }
                }
            if (image != null || known != null || artworkUri != null) return@CoverLoader image
            val bytes =
                bridge?.coverBytes(location)
                    ?: bridge?.coverBytes(norm)
            return@CoverLoader bytes?.let { decodeSampledBitmap(it, sizePx) }
        }
        val uri = Uri.parse(location)
        val bitmap =
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    resolver.loadThumbnail(uri, Size(sizePx, sizePx), null)
                } else {
                    val retriever = MediaMetadataRetriever()
                    try {
                        retriever.setDataSource(app, uri)
                        retriever.embeddedPicture?.let { decodeSampledRaw(it, sizePx) }
                    } finally {
                        retriever.release()
                    }
                }
            }.getOrNull()
        bitmap?.asImageBitmap()
    }
}

// Reuse the player's current and upcoming bitmaps for File Info. Grid thumbnails never displace them.
internal const val PLAYER_COVER_SIZE = 960

private val playerImages by lazy { LruCache<String, ImageBitmap>(2) }

/** A restored queue can have a stale URL or no URL at all. Try each HTTPS address once. */
internal suspend fun <T : Any> loadPackArtwork(
    queued: String?,
    cached: String?,
    refresh: suspend () -> String?,
    load: (String) -> T?,
): T? {
    val tried = mutableSetOf<String>()

    fun attempt(url: String?): T? = if (url != null && url.startsWith("https://") && tried.add(url)) load(url) else null
    return attempt(queued) ?: attempt(cached) ?: attempt(refresh())
}

private fun loadCoverUrl(
    url: String,
    sizePx: Int,
): ImageBitmap? {
    val cache = if (sizePx == PLAYER_COVER_SIZE) playerImages else null
    cache?.get(url)?.let { return it }
    val image = fetchCoverUrlBytes(url)?.let { decodeSampledBitmap(it, sizePx) } ?: return null
    cache?.put(url, image)
    return image
}

private fun fetchCoverUrlBytes(url: String): ByteArray? =
    runCatching {
        val conn =
            (URL(url).openConnection() as HttpURLConnection).apply {
                connectTimeout = 8_000
                readTimeout = 10_000
                instanceFollowRedirects = true
            }
        try {
            if (conn.responseCode !in 200..299) return@runCatching null
            conn.inputStream.use { it.readBytes() }.takeIf { it.isNotEmpty() }
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

private fun decodeSampledBitmap(
    bytes: ByteArray,
    side: Int,
): ImageBitmap? = decodeSampledRaw(bytes, side)?.asImageBitmap()

private fun decodeSampledRaw(
    bytes: ByteArray,
    side: Int,
) = runCatching {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (bounds.outWidth / (sample * 2) >= side && bounds.outHeight / (sample * 2) >= side) {
        sample *= 2
    }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
}.getOrNull()

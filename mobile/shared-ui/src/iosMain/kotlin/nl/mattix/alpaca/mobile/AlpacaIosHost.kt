// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.ComposeUIViewController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import platform.UIKit.UIViewController

/**
 * Raw JSON + bytes bridge implemented by the thin Swift shell (`IosCoreBridge.swift`),
 * forwarding directly to the UniFFI-generated `AlpacaMobileSession` and `AlpacaSkinSession` in Rust.
 */
interface IosMobileCoreCallbacks {
    fun dispatchJson(actionJson: String): IosDispatchPayload

    fun setPlaying(
        location: String?,
        active: Boolean,
    )

    fun libraryVmJson(): String

    fun sourcesVmJson(): String

    fun settingsVmJson(): String

    fun albumsPageJson(
        offset: Int,
        limit: Int,
    ): String

    fun artistsPageJson(
        offset: Int,
        limit: Int,
    ): String

    fun groupsPageJson(
        offset: Int,
        limit: Int,
    ): String

    fun tracksPageJson(
        offset: Int,
        limit: Int,
    ): String

    fun coverBytes(location: String): ByteArray?

    fun skinSetViewport(
        width: Int,
        height: Int,
    )

    fun skinSelect(name: String)

    fun skinPointerDown(
        x: Int,
        y: Int,
    )

    fun skinPointerMove(
        x: Int,
        y: Int,
    )

    fun skinPointerUp(
        x: Int,
        y: Int,
    )

    fun skinStep(
        knownIds: List<Int>,
        knownGenerations: List<Long>,
    ): IosSkinStepPayload

    fun skinActiveId(): String

    fun skinInstalledJson(): String

    fun skinMuseumPageJson(
        query: String?,
        offset: Int,
        count: Int,
    ): String

    fun skinMuseumThumbnail(
        md5: String,
        url: String,
    ): ByteArray?

    fun skinInstallMuseum(
        md5: String,
        filename: String,
        downloadUrl: String,
    ): String

    fun rackVmJson(): String

    fun setEffectOn(
        index: Int,
        on: Boolean,
    )

    fun setEffectParam(
        effectIndex: Int,
        paramIndex: Int,
        value: Float,
    )

    fun resetEffect(effectIndex: Int)

    fun eqPresetsJson(): String

    fun applyEqPreset(index: Int)

    fun playUrl(
        url: String,
        title: String?,
    )

    fun playlistAction(op: String)

    fun currentTrackInfoJson(): String?

    fun crossfade(): Boolean

    fun setCrossfade(on: Boolean)

    fun stopAfterCurrent(): Boolean

    fun bookmarksJson(): String

    fun addBookmark(
        title: String,
        location: String,
    ): String

    fun removeBookmark(location: String): String

    fun deleteInstalledSkin(md5: String)

    fun importLocalMusic()

    fun importSkinFile()

    fun importLuaPlugin()
}

/** Raw JSON bundle returned by [IosMobileCoreCallbacks.dispatchJson]. */
class IosDispatchPayload(
    val libraryJson: String,
    val sourcesJson: String,
    val settingsJson: String,
    val effectsJson: String,
)

/** One rendered skin window passed from Swift (`AlpacaSkinSession`) into Compose. */
class IosSkinWindowPayload(
    val id: Int,
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
    val generation: Long,
    val bgra: ByteArray?,
)

/** Action emitted by a skin button or menu. */
class IosSkinActionPayload(
    val name: String,
    val param: String?,
)

/** Frame snapshot returned by [IosMobileCoreCallbacks.skinStep]. */
class IosSkinStepPayload(
    val windows: List<IosSkinWindowPayload>,
    val nextDueMs: Long,
    val actions: List<IosSkinActionPayload>,
)

/** Observable playback state updated by the thin Swift `AVPlayer` / `MPNowPlayingInfoCenter` host. */
class IosPlaybackController(
    private val onTogglePlayPause: () -> Unit,
    private val onStop: () -> Unit,
    private val onNext: () -> Unit,
    private val onPrevious: () -> Unit,
    private val onSeek: (Int) -> Unit,
    private val onVolume: (Int) -> Unit,
    private val onPlayTrack: (Int) -> Unit,
    private val onShuffle: (Boolean) -> Unit,
    private val onRepeat: (Boolean) -> Unit,
) {
    var location by mutableStateOf<String?>(null)
    var title by mutableStateOf<String?>(null)
    var artist by mutableStateOf<String?>(null)
    var active by mutableStateOf(false)
    var revision by mutableIntStateOf(0)

    fun updateNowPlaying(
        location: String?,
        title: String?,
        artist: String?,
        active: Boolean,
    ) {
        this.location = location
        this.title = title
        this.artist = artist
        this.active = active
    }

    fun bumpRevision() {
        revision += 1
    }

    internal fun togglePlayPause() = onTogglePlayPause()

    internal fun stop() = onStop()

    internal fun nextTrack() = onNext()

    internal fun previousTrack() = onPrevious()

    internal fun seekTo(ms: Int) = onSeek(ms)

    internal fun setVolume(raw: Int) = onVolume(raw)

    internal fun playTrackAt(index: Int) = onPlayTrack(index)

    internal fun setShuffle(on: Boolean) = onShuffle(on)

    internal fun setRepeat(on: Boolean) = onRepeat(on)
}

private class IosMobileBridge(
    private val callbacks: IosMobileCoreCallbacks,
) : MobileCoreBridge, SkinBridge, SkinMuseumBridge, DspRackBridge, PlayerToolsBridge {
    override fun dispatch(action: MobileAction): DispatchSnapshot {
        val actionJson = MobileJson.encodeToString(MobileAction.serializer(), action)
        val raw = callbacks.dispatchJson(actionJson)
        return DispatchSnapshot(
            library = MobileJson.decodeFromString(LibraryVm.serializer(), raw.libraryJson),
            effects = MobileJson.decodeFromString(ListSerializer(MobileEffect.serializer()), raw.effectsJson),
        )
    }

    override fun setPlaying(
        location: String?,
        active: Boolean,
    ) = callbacks.setPlaying(location, active)

    override fun libraryVm(): LibraryVm =
        MobileJson.decodeFromString(LibraryVm.serializer(), callbacks.libraryVmJson())

    override fun sourcesVm(): SourcesVm =
        MobileJson.decodeFromString(SourcesVm.serializer(), callbacks.sourcesVmJson())

    override fun settingsVm(): SettingsVm =
        MobileJson.decodeFromString(SettingsVm.serializer(), callbacks.settingsVmJson())

    override fun albumsPage(
        offset: Int,
        limit: Int,
    ): List<AlbumRowVm> =
        MobileJson.decodeFromString(ListSerializer(AlbumRowVm.serializer()), callbacks.albumsPageJson(offset, limit))

    override fun artistsPage(
        offset: Int,
        limit: Int,
    ): List<ArtistRowVm> =
        MobileJson.decodeFromString(ListSerializer(ArtistRowVm.serializer()), callbacks.artistsPageJson(offset, limit))

    override fun groupsPage(
        offset: Int,
        limit: Int,
    ): List<GroupRowVm> =
        MobileJson.decodeFromString(ListSerializer(GroupRowVm.serializer()), callbacks.groupsPageJson(offset, limit))

    override fun tracksPage(
        offset: Int,
        limit: Int,
    ): List<TrackRowVm> =
        MobileJson.decodeFromString(ListSerializer(TrackRowVm.serializer()), callbacks.tracksPageJson(offset, limit))

    override fun coverBytes(location: String): ByteArray? = callbacks.coverBytes(location)

    override fun setViewport(
        width: Int,
        height: Int,
    ) = callbacks.skinSetViewport(width, height)

    override fun selectSkin(name: String) = callbacks.skinSelect(name)

    override fun pointerDown(
        x: Int,
        y: Int,
    ) = callbacks.skinPointerDown(x, y)

    override fun pointerMove(
        x: Int,
        y: Int,
    ) = callbacks.skinPointerMove(x, y)

    override fun pointerUp(
        x: Int,
        y: Int,
    ) = callbacks.skinPointerUp(x, y)

    override fun step(
        knownIds: List<Int>,
        knownGenerations: List<Long>,
    ): SkinStepVm {
        val raw = callbacks.skinStep(knownIds, knownGenerations)
        return SkinStepVm(
            windows =
                raw.windows.map { w ->
                    SkinWindowVm(
                        id = w.id,
                        x = w.x,
                        y = w.y,
                        width = w.width,
                        height = w.height,
                        generation = w.generation,
                        bgra = w.bgra,
                    )
                },
            nextDueMs = raw.nextDueMs,
            actions = raw.actions.map { a -> SkinActionVm(a.name, a.param) },
        )
    }

    override fun activeSkinId(): String = callbacks.skinActiveId()

    override fun installedSkins(): List<InstalledSkinVm> =
        MobileJson.decodeFromString(ListSerializer(InstalledSkinVm.serializer()), callbacks.skinInstalledJson())

    override fun museumPage(
        query: String?,
        offset: Int,
        count: Int,
    ): MuseumPageVm =
        MobileJson.decodeFromString(MuseumPageVm.serializer(), callbacks.skinMuseumPageJson(query, offset, count))

    override fun museumThumbnail(
        md5: String,
        url: String,
    ): ByteArray? = callbacks.skinMuseumThumbnail(md5, url)

    override fun installMuseumSkin(
        md5: String,
        filename: String,
        downloadUrl: String,
    ): InstalledSkinVm =
        MobileJson.decodeFromString(
            InstalledSkinVm.serializer(),
            callbacks.skinInstallMuseum(md5, filename, downloadUrl),
        )

    override fun rackEffects(): List<RackEffectVm> =
        MobileJson.decodeFromString(ListSerializer(RackEffectVm.serializer()), callbacks.rackVmJson())

    override fun setEffectOn(
        index: Int,
        on: Boolean,
    ) = callbacks.setEffectOn(index, on)

    override fun setEffectParam(
        effectIndex: Int,
        paramIndex: Int,
        value: Float,
    ) = callbacks.setEffectParam(effectIndex, paramIndex, value)

    override fun resetEffect(effectIndex: Int) = callbacks.resetEffect(effectIndex)

    override fun eqPresets(): List<EqPresetVm> =
        MobileJson.decodeFromString(ListSerializer(EqPresetVm.serializer()), callbacks.eqPresetsJson())

    override fun applyEqPreset(index: Int?) = callbacks.applyEqPreset(index ?: -1)

    override fun playUrl(
        url: String,
        title: String?,
    ) = callbacks.playUrl(url, title)

    override fun playlistAction(op: String) = callbacks.playlistAction(op)

    override fun currentTrackInfo(): TrackInfoVm? =
        callbacks.currentTrackInfoJson()?.let {
            MobileJson.decodeFromString(TrackInfoVm.serializer(), it)
        }

    override fun crossfade(): Boolean = callbacks.crossfade()

    override fun setCrossfade(on: Boolean) = callbacks.setCrossfade(on)

    override fun stopAfterCurrent(): Boolean = callbacks.stopAfterCurrent()

    override fun bookmarks(): List<BookmarkVm> =
        MobileJson.decodeFromString(ListSerializer(BookmarkVm.serializer()), callbacks.bookmarksJson())

    override fun addBookmark(
        title: String,
        location: String,
    ): List<BookmarkVm> =
        MobileJson.decodeFromString(ListSerializer(BookmarkVm.serializer()), callbacks.addBookmark(title, location))

    override fun removeBookmark(location: String): List<BookmarkVm> =
        MobileJson.decodeFromString(ListSerializer(BookmarkVm.serializer()), callbacks.removeBookmark(location))

    override fun deleteInstalledSkin(md5: String) = callbacks.deleteInstalledSkin(md5)
}

/**
 * Entry point called by `apps/ios` (`AlpacaApp.swift`) to mount Alpaca's shared 120 Hz Metal
 * Compose Multiplatform UI inside a SwiftUI `UIViewControllerRepresentable`.
 */
fun makeAlpacaRootViewController(
    callbacks: IosMobileCoreCallbacks,
    playback: IosPlaybackController,
    onEffectJson: (String) -> Unit,
): UIViewController =
    ComposeUIViewController {
        val bridge = remember(callbacks) { IosMobileBridge(callbacks) }
        val coverLoader =
            remember(bridge) {
                CoverLoader { location, _ ->
                    withContext(Dispatchers.Default) {
                        bridge.coverBytes(location)?.let { decodeImageBitmap(it) }
                    }
                }
            }
        AlpacaIosRootScreen(
            bridge = bridge,
            skinBridge = bridge,
            museumBridge = bridge,
            rackBridge = bridge,
            toolsBridge = bridge,
            coverLoader = coverLoader,
            playback = playback,
            onImportLocalMusic = callbacks::importLocalMusic,
            onImportSkinFile = callbacks::importSkinFile,
            onImportLuaPlugin = callbacks::importLuaPlugin,
            onEffect = { effect ->
                val json = MobileJson.encodeToString(MobileEffect.serializer(), effect)
                onEffectJson(json)
            },
        )
    }

@Composable
private fun AlpacaIosRootScreen(
    bridge: MobileCoreBridge,
    skinBridge: SkinBridge,
    museumBridge: SkinMuseumBridge,
    rackBridge: DspRackBridge,
    toolsBridge: PlayerToolsBridge,
    coverLoader: CoverLoader,
    playback: IosPlaybackController,
    onImportLocalMusic: () -> Unit,
    onImportSkinFile: () -> Unit,
    onImportLuaPlugin: () -> Unit,
    onEffect: (MobileEffect) -> Unit,
) {
    val dark = isSystemInDarkTheme()
    val topPad = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottomPad = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    var libraryOpen by remember { mutableStateOf(false) }
    var prefsOpen by remember { mutableStateOf(false) }
    var prefsStartEffects by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    var openUrlDialog by remember { mutableStateOf(false) }
    var bookmarksDialog by remember { mutableStateOf(false) }
    var playlistToolsDialog by remember { mutableStateOf(false) }
    var trackInfoDialog by remember { mutableStateOf(false) }
    var aboutDialog by remember { mutableStateOf(false) }
    var currentSkin by remember(museumBridge, playback.revision) { mutableStateOf(museumBridge.activeSkinId()) }

    AlpacaMobileTheme(darkTheme = dark) {
        val palette = LocalAlpacaPalette.current
        Box(modifier = Modifier.fillMaxSize().background(palette.window)) {
            AlpacaSkinPlayerScreen(
                skinBridge = skinBridge,
                topPadding = topPad,
                bottomPadding = bottomPad,
                onAction = { action ->
                    when (action.name.lowercase()) {
                        "open_library", "ml", "library" -> libraryOpen = true
                        "preferences", "prefs" -> prefsOpen = true
                        "mainmenu", "menu" -> menuOpen = true
                        "play", "pause" -> playback.togglePlayPause()
                        "stop" -> playback.stop()
                        "next" -> playback.nextTrack()
                        "prev", "previous" -> playback.previousTrack()
                        "seek" -> action.param?.toIntOrNull()?.let(playback::seekTo)
                        "volume" -> action.param?.toIntOrNull()?.let(playback::setVolume)
                        "play_track" -> action.param?.toIntOrNull()?.let(playback::playTrackAt)
                        "shuffle" -> action.param?.toBooleanStrictOrNull()?.let(playback::setShuffle)
                        "repeat" -> action.param?.toBooleanStrictOrNull()?.let(playback::setRepeat)
                    }
                },
            )

            Box(
                modifier =
                    Modifier
                        .align(Alignment.TopStart)
                        .padding(top = topPad + 8.dp, start = 12.dp),
            ) {
                AlpacaMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false },
                ) {
                    AlpacaMenuItem(
                        text = "Media Library",
                        onClick = {
                            menuOpen = false
                            libraryOpen = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Open URL / Radio...",
                        onClick = {
                            menuOpen = false
                            openUrlDialog = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Bookmarks",
                        onClick = {
                            menuOpen = false
                            bookmarksDialog = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Playlist Tools",
                        onClick = {
                            menuOpen = false
                            playlistToolsDialog = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Track Info",
                        onClick = {
                            menuOpen = false
                            trackInfoDialog = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Effects & EQ",
                        onClick = {
                            menuOpen = false
                            prefsStartEffects = true
                            prefsOpen = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "Preferences",
                        onClick = {
                            menuOpen = false
                            prefsStartEffects = false
                            prefsOpen = true
                        },
                    )
                    AlpacaMenuItem(
                        text = "About Alpaca",
                        onClick = {
                            menuOpen = false
                            aboutDialog = true
                        },
                    )
                }
            }

            AnimatedVisibility(
                visible = libraryOpen,
                enter = slideInVertically { it / 3 } + fadeIn(),
                exit = slideOutVertically { it / 3 } + fadeOut(),
            ) {
                AlpacaLibraryScreen(
                    bridge = bridge,
                    coverLoader = coverLoader,
                    darkTheme = dark,
                    revision = playback.revision,
                    playingLocation = playback.location,
                    playingActive = playback.active,
                    topPadding = topPad,
                    bottomPadding = bottomPad,
                    onEffect = { effect ->
                        if (effect is MobileEffect.CloseLibrary) {
                            libraryOpen = false
                        } else {
                            onEffect(effect)
                        }
                    },
                )
            }

            AnimatedVisibility(
                visible = prefsOpen,
                enter = slideInVertically { it / 3 } + fadeIn(),
                exit = slideOutVertically { it / 3 } + fadeOut(),
            ) {
                AlpacaPreferencesScreen(
                    bridge = bridge,
                    museumBridge = museumBridge,
                    currentSkin = currentSkin,
                    topPadding = topPad,
                    bottomPadding = bottomPad,
                    onSelectSkin = { name ->
                        currentSkin = name
                        skinBridge.selectSkin(name)
                    },
                    onClose = {
                        prefsOpen = false
                        prefsStartEffects = false
                    },
                    onEffect = onEffect,
                    onImportLocalMusic = onImportLocalMusic,
                    onImportSkinFile = onImportSkinFile,
                    onImportLuaPlugin = onImportLuaPlugin,
                    rackBridge = rackBridge,
                    toolsBridge = toolsBridge,
                    initialEffects = prefsStartEffects,
                )
            }

            if (openUrlDialog) {
                AlpacaOpenUrlDialog(
                    onPlay = { url, title -> toolsBridge.playUrl(url, title) },
                    onDismiss = { openUrlDialog = false },
                )
            }
            if (bookmarksDialog) {
                AlpacaBookmarksDialog(
                    toolsBridge = toolsBridge,
                    currentTitle = playback.title,
                    currentLocation = playback.location,
                    onDismiss = { bookmarksDialog = false },
                )
            }
            if (playlistToolsDialog) {
                AlpacaPlaylistToolsDialog(
                    toolsBridge = toolsBridge,
                    onDismiss = { playlistToolsDialog = false },
                )
            }
            if (trackInfoDialog) {
                AlpacaTrackInfoDialog(
                    info = remember(playback.location) { toolsBridge.currentTrackInfo() },
                    onDismiss = { trackInfoDialog = false },
                )
            }
            if (aboutDialog) {
                AlpacaAboutDialog(onDismiss = { aboutDialog = false })
            }
        }
    }
}

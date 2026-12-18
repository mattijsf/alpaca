// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.ComposeUIViewController
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import platform.Foundation.NSData
import platform.UIKit.UIViewController
import platform.posix.memcpy

@OptIn(ExperimentalForeignApi::class)
private fun NSData.toByteArrayFast(): ByteArray {
    val len = length.toInt()
    if (len <= 0) return ByteArray(0)
    val out = ByteArray(len)
    val src = bytes ?: return out
    out.usePinned { pinned ->
        memcpy(pinned.addressOf(0), src, length)
    }
    return out
}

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

    fun coverBytes(location: String): NSData?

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

    fun skinPollNowPlaying()

    fun skinActiveId(): String

    fun skinInstalledJson(): String

    fun skinMuseumPageJson(
        query: String?,
        offset: Int,
        count: Int,
        shuffleSeed: Int,
    ): String

    fun skinMuseumThumbnail(
        md5: String,
        url: String,
    ): NSData?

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

    fun applyEffectPreset(
        effectIndex: Int,
        presetIndex: Int,
    )

    fun moveEffect(
        fromIndex: Int,
        toIndex: Int,
    )

    fun rememberEffect(effectIndex: Int)

    fun restoreEffect(effectIndex: Int)

    fun applyEffectValuesJson(
        effectIndex: Int,
        valuesJson: String,
    )

    fun setLimiterOn(on: Boolean)

    fun peakReadingJson(): String

    fun eqPresetsJson(): String

    fun applyEqPreset(index: Int)

    fun eqPresetMenuStateJson(): String

    fun eqPresetAction(
        action: String,
        payload: String,
    )

    fun playUrl(
        url: String,
        title: String?,
    )

    fun playlistAction(op: String)

    fun currentTrackInfoJson(): String?

    fun inspectFileInfoJson(location: String): String?

    fun fileInfoArtworkBytes(
        location: String,
        artId: String,
    ): NSData?

    fun saveFileInfoEditJson(
        location: String,
        editJson: String,
    ): String?

    fun guessTagsFromFilenameJson(location: String): String?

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

    fun userPluginsJson(): String

    fun removeUserPlugin(id: String): Boolean

    fun playerPrefsJson(): String

    fun setPlayerPrefs(
        skinListFont: Boolean,
        rowHeight: String,
        tapAssist: Boolean,
    )

    fun menuStateJson(): String

    fun toggleWindow(container: String)

    fun selectColorTheme(name: String)

    fun setTimeRemaining(on: Boolean)

    fun setVisMode(mode: String)

    fun setRepeat(on: Boolean)

    fun setShuffle(on: Boolean)

    fun play()

    fun pause()

    fun seekBySeconds(deltaS: Int)

    fun playIndex(index: Int)

    fun connectPeersJson(): String = "[]"

    fun handoffToPeer(peerId: String): String = ""

    fun sendRemoteCommand(
        peerId: String,
        command: String,
        value: Int,
    ): String = ""

    fun importLocalMusic()

    fun importSkinFile()

    fun importLuaPlugin()

    fun milkdropStateJson(): String

    fun milkdropSelectPreset(path: String): String

    fun milkdropNextPreset(): String

    fun milkdropPreviousPreset(): String

    fun milkdropSelectPack(packName: String?): String

    fun milkdropSelectFavorites(): String

    fun milkdropToggleFavorite(path: String): String

    fun milkdropSetShuffle(on: Boolean): String

    fun milkdropSetLocked(locked: Boolean): String

    fun milkdropSetAutoCycleSeconds(seconds: Int): String

    fun milkdropDeletePack(name: String): String

    fun importMilkdropPack()

    fun visEngine(): String

    fun setVisEngine(engine: String): String

    fun startSourceSignIn(id: String)

    fun pollSourceSignInJson(): String

    fun cancelSourceSignIn()

    fun openExternalUrl(url: String)

    fun importPlaylistFile()

    fun exportPlaylistFile()

    fun playlistEntriesJson(): String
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
    val bgra: NSData?,
)

/** Action emitted by a skin button or menu. */
class IosSkinActionPayload(
    val name: String,
    val param: String?,
)

/** Embedded visualizer slot rectangle passed from Swift into Compose. */
class IosSkinVisAreaPayload(
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
)

/** Frame snapshot returned by [IosMobileCoreCallbacks.skinStep]. */
class IosSkinStepPayload(
    val windows: List<IosSkinWindowPayload>,
    val nextDueMs: Long,
    val actions: List<IosSkinActionPayload>,
    val visArea: IosSkinVisAreaPayload? = null,
    val libraryArea: IosSkinVisAreaPayload? = null,
    val rackArea: IosSkinVisAreaPayload? = null,
    val rackAccent: Int = -1,
)

/** Observable playback state updated by the thin Swift host from Rust `alpaca-player`. */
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
    var milkdropRevision by mutableIntStateOf(0)
    var milkdropPresetsRequest by mutableIntStateOf(0)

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

    fun bumpMilkdropRevision() {
        milkdropRevision += 1
    }

    fun requestOpenMilkdropPresets() {
        milkdropPresetsRequest += 1
    }

    internal fun togglePlayPause() = onTogglePlayPause()

    internal fun stop() = onStop()

    internal fun nextTrack() = onNext()

    internal fun previousTrack() = onPrevious()

    internal fun seek(ms: Int) = onSeek(ms)
}

private class IosMobileBridge(
    private val callbacks: IosMobileCoreCallbacks,
    private val onMilkdropJsonChanged: (String) -> Unit,
) : MobileCoreBridge, SkinBridge, SkinMuseumBridge, DspRackBridge, PlayerToolsBridge, MilkdropBridge {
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

    override fun coverBytes(location: String): ByteArray? = callbacks.coverBytes(location)?.toByteArrayFast()

    override fun startSourceSignIn(id: String) = callbacks.startSourceSignIn(id)

    override fun pollSourceSignIn(): SourceAuthFlowVm =
        MobileJson.decodeFromString(SourceAuthFlowVm.serializer(), callbacks.pollSourceSignInJson())

    override fun cancelSourceSignIn() = callbacks.cancelSourceSignIn()

    override fun openExternalUrl(url: String) = callbacks.openExternalUrl(url)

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
                        bgra = w.bgra?.toByteArrayFast(),
                    )
                },
            nextDueMs = raw.nextDueMs,
            actions = raw.actions.map { a -> SkinActionVm(a.name, a.param) },
            visArea = raw.visArea?.let { v -> SkinVisAreaVm(v.x, v.y, v.width, v.height) },
            libraryArea = raw.libraryArea?.let { v -> SkinVisAreaVm(v.x, v.y, v.width, v.height) },
            rackArea = raw.rackArea?.let { v -> SkinVisAreaVm(v.x, v.y, v.width, v.height) },
            rackAccent = raw.rackAccent,
        )
    }

    override fun pollNowPlaying() = callbacks.skinPollNowPlaying()

    override fun activeSkinId(): String = callbacks.skinActiveId()

    override fun installedSkins(): List<InstalledSkinVm> =
        MobileJson.decodeFromString(ListSerializer(InstalledSkinVm.serializer()), callbacks.skinInstalledJson())

    override fun museumPage(
        query: String?,
        offset: Int,
        count: Int,
        shuffleSeed: Int?,
    ): MuseumPageVm =
        MobileJson.decodeFromString(
            MuseumPageVm.serializer(),
            callbacks.skinMuseumPageJson(query, offset, count, shuffleSeed ?: -1),
        )

    override fun museumThumbnail(
        md5: String,
        url: String,
    ): ByteArray? = callbacks.skinMuseumThumbnail(md5, url)?.toByteArrayFast()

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

    override fun applyEffectPreset(
        effectIndex: Int,
        presetIndex: Int,
    ) = callbacks.applyEffectPreset(effectIndex, presetIndex)

    override fun moveEffect(
        fromIndex: Int,
        toIndex: Int,
    ) = callbacks.moveEffect(fromIndex, toIndex)

    override fun rememberEffect(effectIndex: Int) = callbacks.rememberEffect(effectIndex)

    override fun restoreEffect(effectIndex: Int) = callbacks.restoreEffect(effectIndex)

    override fun applyEffectValues(
        effectIndex: Int,
        values: List<Pair<Int, Float>>,
    ) {
        val json = values.joinToString(prefix = "[", postfix = "]") { (idx, v) -> "[$idx,$v]" }
        callbacks.applyEffectValuesJson(effectIndex, json)
    }

    override fun setLimiterOn(on: Boolean) = callbacks.setLimiterOn(on)

    override fun peakReading(): PeakReadingVm =
        MobileJson.decodeFromString(PeakReadingVm.serializer(), callbacks.peakReadingJson())

    override fun eqPresets(): List<EqPresetVm> =
        MobileJson.decodeFromString(ListSerializer(EqPresetVm.serializer()), callbacks.eqPresetsJson())

    override fun applyEqPreset(index: Int?) = callbacks.applyEqPreset(index ?: -1)

    override fun eqPresetMenuState(): EqPresetMenuStateVm =
        runCatching {
            MobileJson.decodeFromString(EqPresetMenuStateVm.serializer(), callbacks.eqPresetMenuStateJson())
        }.getOrElse { EqPresetMenuStateVm(factory = eqPresets()) }

    override fun eqPresetAction(
        action: String,
        payload: String,
    ) = callbacks.eqPresetAction(action, payload)

    override fun playUrl(
        url: String,
        title: String?,
    ) = callbacks.playUrl(url, title)

    override fun playlistAction(op: String) = callbacks.playlistAction(op)

    override fun currentTrackInfo(): TrackInfoVm? =
        callbacks.currentTrackInfoJson()?.let {
            MobileJson.decodeFromString(TrackInfoVm.serializer(), it)
        }

    override fun inspectFileInfo(location: String): FileInfoVm? =
        callbacks.inspectFileInfoJson(location)?.let {
            runCatching { FileInfoJson.decodeFromString(FileInfoVm.serializer(), it) }.getOrNull()
        }

    override fun fileInfoArtworkBytes(
        location: String,
        artId: String,
    ): ByteArray? = callbacks.fileInfoArtworkBytes(location, artId)?.toByteArrayFast()

    override fun saveFileInfoEdit(
        location: String,
        editJson: String,
    ): Result<FileInfoVm> =
        runCatching {
            val raw =
                callbacks.saveFileInfoEditJson(location, editJson)
                    ?: error("Could not save changes")
            FileInfoJson.decodeFromString(FileInfoVm.serializer(), raw)
        }

    override fun guessFilenameTags(location: String): Map<String, String> =
        callbacks.guessTagsFromFilenameJson(location)?.let { raw ->
            runCatching {
                FileInfoJson.decodeFromString(
                    kotlinx.serialization.builtins.MapSerializer(
                        kotlinx.serialization.serializer<String>(),
                        kotlinx.serialization.serializer<String>(),
                    ),
                    raw,
                )
            }.getOrNull()
        } ?: emptyMap()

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

    override fun userPlugins(): List<UserPluginVm> =
        MobileJson.decodeFromString(ListSerializer(UserPluginVm.serializer()), callbacks.userPluginsJson())

    override fun removeUserPlugin(id: String): Boolean = callbacks.removeUserPlugin(id)

    override fun playerPrefs(): PlayerPrefsVm =
        MobileJson.decodeFromString(PlayerPrefsVm.serializer(), callbacks.playerPrefsJson())

    override fun setPlayerPrefs(prefs: PlayerPrefsVm) =
        callbacks.setPlayerPrefs(prefs.skinListFont, prefs.rowHeight, prefs.tapAssist)

    fun menuState(): SkinMenuStateVm =
        MobileJson.decodeFromString(SkinMenuStateVm.serializer(), callbacks.menuStateJson())

    private fun decodeMilkdrop(json: String): MilkdropStateVm {
        onMilkdropJsonChanged(json)
        return MobileJson.decodeFromString(MilkdropStateVm.serializer(), json)
    }

    override fun state(): MilkdropStateVm =
        MobileJson.decodeFromString(MilkdropStateVm.serializer(), callbacks.milkdropStateJson())

    override fun selectPreset(path: String): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropSelectPreset(path))

    override fun nextPreset(): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropNextPreset())

    override fun previousPreset(): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropPreviousPreset())

    override fun selectPack(packName: String?): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropSelectPack(packName))

    override fun selectFavorites(): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropSelectFavorites())

    override fun toggleFavorite(path: String): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropToggleFavorite(path))

    override fun setShuffle(on: Boolean): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropSetShuffle(on))

    override fun setLocked(locked: Boolean): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropSetLocked(locked))

    override fun setAutoCycleSeconds(seconds: Int): MilkdropStateVm =
        decodeMilkdrop(callbacks.milkdropSetAutoCycleSeconds(seconds))

    override fun deletePack(name: String): MilkdropStateVm = decodeMilkdrop(callbacks.milkdropDeletePack(name))

    override fun importPack() = callbacks.importMilkdropPack()

    override fun supportsAvs(): Boolean = true

    override fun activeEngine(): String = callbacks.visEngine()

    override fun setEngine(engine: String): MilkdropStateVm = decodeMilkdrop(callbacks.setVisEngine(engine))
}

/**
 * Entry point called by `apps/ios` (`AlpacaApp.swift`) to mount Alpaca's shared 120 Hz Metal
 * Compose Multiplatform UI inside a SwiftUI `UIViewControllerRepresentable`.
 */
@OptIn(ExperimentalComposeUiApi::class)
fun makeAlpacaRootViewController(
    callbacks: IosMobileCoreCallbacks,
    playback: IosPlaybackController,
    onEffectJson: (String) -> Unit,
    onOpenMilkdrop: () -> Unit,
    onVisSurfaceChanged: (Float, Float, Float, Float, Boolean) -> Unit,
    onMilkdropStateJson: (String) -> Unit,
): UIViewController =
    ComposeUIViewController(
        configure = {
            // Offload Skia Metal command encoding & drawable submission to the dedicated render
            // thread so touch tracking, scrolling, and animations stay responsive on Main Thread.
            parallelRendering = true
            opaque = true
        },
    ) {
        val bridge = remember(callbacks) { IosMobileBridge(callbacks, onMilkdropStateJson) }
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
            callbacks = callbacks,
            coverLoader = coverLoader,
            playback = playback,
            onEffect = { effect ->
                val json = MobileJson.encodeToString(MobileEffect.serializer(), effect)
                onEffectJson(json)
            },
            onOpenMilkdrop = onOpenMilkdrop,
            onVisSurfaceChanged = onVisSurfaceChanged,
        )
    }

@Composable
private fun AlpacaIosRootScreen(
    bridge: IosMobileBridge,
    callbacks: IosMobileCoreCallbacks,
    coverLoader: CoverLoader,
    playback: IosPlaybackController,
    onEffect: (MobileEffect) -> Unit,
    onOpenMilkdrop: () -> Unit,
    onVisSurfaceChanged: (Float, Float, Float, Float, Boolean) -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    val layoutDir = LocalLayoutDirection.current
    val safePads = WindowInsets.safeDrawing.asPaddingValues()
    val topPad = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottomPad = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val leftPad = safePads.calculateStartPadding(layoutDir)
    val rightPad = safePads.calculateEndPadding(layoutDir)
    var libraryOpen by remember { mutableStateOf(false) }
    var prefsOpen by remember { mutableStateOf(false) }
    var prefsStartPage by remember { mutableStateOf(PrefsStartPage.ROOT) }
    var activeMenu by remember { mutableStateOf<AlpacaPopupMenu?>(null) }
    var openUrlDialog by remember { mutableStateOf(false) }
    var bookmarksDialog by remember { mutableStateOf(false) }
    var trackInfoDialog by remember { mutableStateOf(false) }
    var aboutDialog by remember { mutableStateOf(false) }
    var jumpToFileDialog by remember { mutableStateOf(false) }
    var connectDialog by remember { mutableStateOf(false) }
    var jumpToTimeDialog by remember { mutableStateOf(false) }
    var eqPresetPicker by remember { mutableStateOf<AlpacaPresetPickerSpec?>(null) }
    var eqNamePrompt by remember { mutableStateOf<AlpacaNamePromptSpec?>(null) }
    var currentSkin by remember(bridge, playback.revision) { mutableStateOf(bridge.activeSkinId()) }
    var localePref by remember(bridge) { mutableStateOf(bridge.settingsVm().locale) }
    val activeStrings =
        remember(localePref) {
            alpacaStringsFor(AlpacaLocale.resolve(localePref, systemLocaleTag()))
        }
    var skinVisBounds by remember { mutableStateOf<VisBoundsDp?>(null) }
    var prefsVisBounds by remember { mutableStateOf<VisBoundsDp?>(null) }

    LaunchedEffect(playback.milkdropPresetsRequest) {
        if (playback.milkdropPresetsRequest > 0) {
            prefsStartPage = PrefsStartPage.MILKDROP
            prefsOpen = true
        }
    }

    val skinVisVisible =
        !libraryOpen && !prefsOpen && activeMenu == null && !openUrlDialog && !bookmarksDialog &&
            !trackInfoDialog && !aboutDialog && eqPresetPicker == null && eqNamePrompt == null
    LaunchedEffect(prefsOpen, prefsVisBounds, skinVisVisible, skinVisBounds) {
        when {
            prefsOpen && prefsVisBounds != null -> {
                val b = prefsVisBounds!!
                onVisSurfaceChanged(b.x, b.y, b.width, b.height, false)
            }

            skinVisVisible && skinVisBounds != null -> {
                val b = skinVisBounds!!
                onVisSurfaceChanged(b.x, b.y, b.width, b.height, true)
            }

            else -> {
                onVisSurfaceChanged(0f, 0f, 0f, 0f, false)
            }
        }
    }

    val menuActions =
        remember(bridge, callbacks, playback) {
            object : MainMenuActions {
                override fun openFiles() = callbacks.importLocalMusic()

                override fun openUrl() {
                    openUrlDialog = true
                }

                override fun openTrackInfo() {
                    trackInfoDialog = true
                }

                override fun openBookmarks() {
                    bookmarksDialog = true
                }

                override fun addCurrentBookmark() {
                    val loc = playback.location ?: return
                    bridge.addBookmark(playback.title ?: loc, loc)
                }

                override fun playBookmark(
                    url: String,
                    title: String,
                ) = bridge.playUrl(url, title)

                override fun toggleWindow(container: String) = callbacks.toggleWindow(container)

                override fun toggleLibrary() {
                    libraryOpen = !libraryOpen
                }

                override fun openPreferences() {
                    prefsStartPage = PrefsStartPage.ROOT
                    prefsOpen = true
                }

                override fun openEffects() {
                    prefsStartPage = PrefsStartPage.EFFECTS
                    prefsOpen = true
                }

                override fun openMuseum() {
                    prefsStartPage = PrefsStartPage.ONLINE_SKINS
                    prefsOpen = true
                }

                override fun importSkinFile() = callbacks.importSkinFile()

                override fun selectSkin(id: String) {
                    currentSkin = id
                    bridge.selectSkin(id)
                }

                override fun selectColorTheme(name: String) = callbacks.selectColorTheme(name)

                override fun setTimeRemaining(on: Boolean) = callbacks.setTimeRemaining(on)

                override fun setVisMode(mode: String) = callbacks.setVisMode(mode)

                override fun toggleMilkdropWindow() = callbacks.toggleWindow("avs")

                override fun openMilkdrop() = onOpenMilkdrop()

                override fun openMilkdropPresets() {
                    prefsStartPage = PrefsStartPage.MILKDROP
                    prefsOpen = true
                }

                override fun setRepeat(on: Boolean) = callbacks.setRepeat(on)

                override fun setShuffle(on: Boolean) = callbacks.setShuffle(on)

                override fun previous() = playback.previousTrack()

                override fun play() = callbacks.play()

                override fun pause() = callbacks.pause()

                override fun stop() = playback.stop()

                override fun next() = playback.nextTrack()

                override fun toggleStopAfterCurrent() = bridge.playlistAction("stop_after_current")

                override fun seekBySeconds(deltaS: Int) = callbacks.seekBySeconds(deltaS)

                override fun playIndex(index: Int) = callbacks.playIndex(index)

                override fun openJumpToFile() {
                    jumpToFileDialog = true
                }

                override fun openJumpToTime() {
                    jumpToTimeDialog = true
                }

                override fun openHandoff() {
                    connectDialog = true
                }

                override fun openAbout() {
                    aboutDialog = true
                }
            }
        }

    fun openMainMenu(
        section: String?,
        anchorPx: IntOffset,
    ) {
        activeMenu =
            buildAlpacaMainMenu(
                state = bridge.menuState(),
                currentSkin = currentSkin,
                installedSkins = bridge.installedSkins(),
                bookmarks = bridge.bookmarks(),
                libraryOpen = libraryOpen,
                section = section,
                anchorPx = anchorPx,
                actions = menuActions,
                strings = activeStrings,
            )
    }

    fun handlePlaylistPick(
        pick: String,
        anchorPx: IntOffset,
    ) {
        when (pick.lowercase()) {
            "add_file", "add_dir" -> callbacks.importLocalMusic()
            "add_url" -> openUrlDialog = true
            "list_load" -> callbacks.importPlaylistFile()
            "list_save" -> callbacks.exportPlaylistFile()
            "remove_all", "list_new" -> bridge.playlistAction("clear")
            "remove_misc" -> bridge.playlistAction("remove_duplicates")
            "sort" -> {
                activeMenu =
                    buildPlaylistSortMenu(anchorPx, onOp = { op ->
                        bridge.playlistAction(op)
                    }, strings = activeStrings)
            }

            "file_info" -> trackInfoDialog = true
            else -> Unit
        }
    }

    val overlayOpen = libraryOpen || prefsOpen
    var skinCovered by remember { mutableStateOf(overlayOpen) }
    LaunchedEffect(overlayOpen) {
        if (overlayOpen) {
            // Wait for the overlay spring enter transition to settle before skipping skin Canvas draws.
            delay(280L)
            skinCovered = true
        } else {
            skinCovered = false
        }
    }

    // Use dark chrome over the Winamp player canvas (matching Android's Winamp menus),
    // and respect system dark/light theme inside Preferences & Media Library.
    CompositionLocalProvider(LocalAlpacaStrings provides activeStrings) {
    Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
        AlpacaMobileTheme(darkTheme = true) {
            AlpacaSkinPlayerScreen(
                skinBridge = bridge,
                topPadding = topPad,
                bottomPadding = bottomPad,
                leftPadding = leftPad,
                rightPadding = rightPad,
                paused = overlayOpen,
                hidden = skinCovered,
                onVisBoundsDp = { bounds -> skinVisBounds = bounds },
                rack = { bounds ->
                    AlpacaRackScreen(
                        rackBridge = bridge,
                        bottomPadding = 0.dp,
                        modifier = bounds,
                        monitorPeaks = playback.active,
                    )
                },
                library = { bounds ->
                    AlpacaLibraryScreen(
                        bridge = bridge,
                        coverLoader = coverLoader,
                        darkTheme = true,
                        revision = playback.revision,
                        playingLocation = playback.location,
                        playingActive = playback.active,
                        topPadding = 0.dp,
                        bottomPadding = 0.dp,
                        onEffect = onEffect,
                        modifier = bounds,
                        embedded = true,
                    )
                },
                onAction = { action, anchorPx ->
                    val name = action.name.uppercase()
                    when (name) {
                        "MENU", "MAINMENU", "SYSMENU", "CONTROLMENU" -> openMainMenu(action.param, anchorPx)
                        "EQ_PRESETS" -> {
                            val eqState = bridge.eqPresetMenuState()
                            val factoryEntries =
                                eqState.factory.map { p ->
                                    AlpacaPresetEntry(key = "factory:${p.index}", label = p.name, badge = "Factory")
                                }
                            val userEntries =
                                eqState.user.map { p ->
                                    AlpacaPresetEntry(key = "user:${p.name}", label = p.name, badge = "Saved")
                                }
                            activeMenu =
                                buildEqPresetsMenu(
                                    state = eqState,
                                    anchorPx = anchorPx,
                                    actions =
                                        object : EqPresetsMenuActions {
                                            override fun openLoadPreset() {
                                                eqPresetPicker =
                                                    AlpacaPresetPickerSpec(
                                                        title = "Load EQ Preset",
                                                        entries = factoryEntries + userEntries,
                                                        confirmLabel = "Load",
                                                    ) { keys ->
                                                        val key = keys.firstOrNull() ?: return@AlpacaPresetPickerSpec
                                                        when {
                                                            key.startsWith("factory:") ->
                                                                bridge.applyEqPreset(key.removePrefix("factory:").toIntOrNull())
                                                            key.startsWith("user:") ->
                                                                bridge.eqPresetAction("load_user", key.removePrefix("user:"))
                                                        }
                                                    }
                                            }

                                            override fun loadAutoPreset() = bridge.eqPresetAction("load_auto")

                                            override fun loadDefaultPreset() = bridge.eqPresetAction("load_default")

                                            override fun openSavePreset() {
                                                eqNamePrompt =
                                                    AlpacaNamePromptSpec(
                                                        title = "Save EQ Preset",
                                                        placeholder = "Preset name",
                                                        confirmLabel = "Save",
                                                    ) { name ->
                                                        bridge.eqPresetAction("save_user", name)
                                                    }
                                            }

                                            override fun openSaveAutoPreset() {
                                                eqNamePrompt =
                                                    AlpacaNamePromptSpec(
                                                        title = "Save Auto-load Preset",
                                                        initial = eqState.currentTrackName.orEmpty(),
                                                        placeholder = "Track name",
                                                        confirmLabel = "Save",
                                                    ) { name ->
                                                        bridge.eqPresetAction("save_auto", name)
                                                    }
                                            }

                                            override fun saveDefaultPreset() = bridge.eqPresetAction("save_default")

                                            override fun openDeletePresets() {
                                                val fresh = bridge.eqPresetMenuState()
                                                eqPresetPicker =
                                                    AlpacaPresetPickerSpec(
                                                        title = "Delete EQ Presets",
                                                        entries = fresh.user.map { AlpacaPresetEntry(it.name, it.name) },
                                                        confirmLabel = "Delete",
                                                        multiSelect = true,
                                                        destructive = true,
                                                        emptyMessage = "No saved presets yet.",
                                                    ) { names ->
                                                        val json =
                                                            MobileJson.encodeToString(
                                                                ListSerializer(String.serializer()),
                                                                names,
                                                            )
                                                        bridge.eqPresetAction("delete_users", json)
                                                    }
                                            }

                                            override fun openDeleteAutoPresets() {
                                                val fresh = bridge.eqPresetMenuState()
                                                eqPresetPicker =
                                                    AlpacaPresetPickerSpec(
                                                        title = "Delete Auto-load Presets",
                                                        entries = fresh.autoPresets.map { AlpacaPresetEntry(it.key, it.name) },
                                                        confirmLabel = activeStrings.commonDelete,
                                                        multiSelect = true,
                                                        destructive = true,
                                                        emptyMessage = "No auto-load presets saved yet.",
                                                    ) { keys ->
                                                        val json =
                                                            MobileJson.encodeToString(
                                                                ListSerializer(String.serializer()),
                                                                keys,
                                                            )
                                                        bridge.eqPresetAction("delete_autos", json)
                                                    }
                                            }

                                            override fun openMoreEffects() {
                                                prefsStartPage = PrefsStartPage.EFFECTS
                                                prefsOpen = true
                                            }
                                        },
                                    strings = activeStrings,
                                )
                        }

                        "VIS_MENU" -> {
                            activeMenu =
                                AlpacaPopupMenu(
                                    title = activeStrings.menuVisualization,
                                    items = buildVisSubmenuItems(bridge.menuState(), menuActions, activeStrings),
                                    anchorPx = anchorPx,
                                )
                        }

                        "PLAYLIST" -> action.param?.let { handlePlaylistPick(it, anchorPx) }
                        "TRACKINFO" -> trackInfoDialog = true
                        "ABOUT" -> aboutDialog = true
                        "OPEN_LIBRARY", "ML", "LIBRARY" -> libraryOpen = true
                        "TOGGLE" -> {
                            if (action.param.equals("ml", ignoreCase = true)) {
                                libraryOpen = !libraryOpen
                            }
                        }

                        "PREFERENCES", "PREFS" -> {
                            prefsStartPage = PrefsStartPage.ROOT
                            prefsOpen = true
                        }
                    }
                },
            )

            activeMenu?.let { menu ->
                AlpacaContextMenuPopup(
                    menu = menu,
                    onDismiss = { activeMenu = null },
                )
            }
        }

        AlpacaMobileTheme(darkTheme = systemDark) {
            val sheetEnter =
                slideInVertically(
                    animationSpec =
                        spring(
                            dampingRatio = Spring.DampingRatioNoBouncy,
                            stiffness = Spring.StiffnessMediumLow,
                        ),
                ) { it / 4 } + fadeIn(tween(180))
            val sheetExit =
                slideOutVertically(
                    animationSpec = tween(200),
                ) { it / 4 } + fadeOut(tween(150))

            AnimatedVisibility(
                visible = libraryOpen,
                enter = sheetEnter,
                exit = sheetExit,
            ) {
                AlpacaLibraryScreen(
                    bridge = bridge,
                    coverLoader = coverLoader,
                    darkTheme = systemDark,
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
                enter = sheetEnter,
                exit = sheetExit,
            ) {
                AlpacaPreferencesScreen(
                    bridge = bridge,
                    museumBridge = bridge,
                    currentSkin = currentSkin,
                    topPadding = topPad,
                    bottomPadding = bottomPad,
                    onSelectSkin = { name ->
                        currentSkin = name
                        bridge.selectSkin(name)
                    },
                    onClose = {
                        prefsOpen = false
                        prefsStartPage = PrefsStartPage.ROOT
                    },
                    onEffect = onEffect,
                    onImportLocalMusic = callbacks::importLocalMusic,
                    onImportSkinFile = callbacks::importSkinFile,
                    onImportLuaPlugin = callbacks::importLuaPlugin,
                    rackBridge = bridge,
                    toolsBridge = bridge,
                    milkdropBridge = bridge,
                    milkdropRevision = playback.milkdropRevision,
                    onOpenMilkdropFullscreen = onOpenMilkdrop,
                    onMilkdropPreviewBoundsDp = { bounds -> prefsVisBounds = bounds },
                    startPage = prefsStartPage,
                    onLocaleChanged = { next -> localePref = next },
                )
            }

            if (openUrlDialog) {
                AlpacaOpenUrlDialog(
                    onPlay = { url, title -> bridge.playUrl(url, title) },
                    onDismiss = { openUrlDialog = false },
                )
            }
            if (bookmarksDialog) {
                AlpacaBookmarksDialog(
                    toolsBridge = bridge,
                    currentTitle = playback.title,
                    currentLocation = playback.location,
                    onDismiss = { bookmarksDialog = false },
                )
            }
            if (trackInfoDialog) {
                val quickInfo = remember(playback.location) { bridge.currentTrackInfo() }
                val loc =
                    quickInfo?.location?.takeIf { it.isNotEmpty() }
                        ?: playback.location.orEmpty()
                AlpacaFileInfoDialog(
                    location = loc,
                    fallback = quickInfo?.let { FileInfoVm.fromTrackInfo(it) },
                    actions = remember(bridge) { bridge.asFileInfoActions() },
                    onDismiss = { trackInfoDialog = false },
                )
            }
            eqPresetPicker?.let { picker ->
                AlpacaPresetPickerDialog(
                    spec = picker,
                    onDismiss = { eqPresetPicker = null },
                )
            }
            eqNamePrompt?.let { prompt ->
                AlpacaNamePromptDialog(
                    spec = prompt,
                    onDismiss = { eqNamePrompt = null },
                )
            }
            if (jumpToFileDialog) {
                val entries =
                    remember(jumpToFileDialog) {
                        MobileJson.decodeFromString(
                            ListSerializer(PlaylistEntryVm.serializer()),
                            callbacks.playlistEntriesJson(),
                        )
                    }
                val menuState = remember(jumpToFileDialog) { bridge.menuState() }
                AlpacaJumpToFileDialog(
                    entries = entries,
                    currentIndex = menuState.currentIndex,
                    onJump = { idx -> callbacks.playIndex(idx) },
                    onDismiss = { jumpToFileDialog = false },
                )
            }
            if (jumpToTimeDialog) {
                val info = remember(playback.location) { bridge.currentTrackInfo() }
                AlpacaJumpToTimeDialog(
                    durationMs = info?.lengthMs ?: 0,
                    onJumpMs = { ms -> playback.seek(ms) },
                    onDismiss = { jumpToTimeDialog = false },
                )
            }
            if (connectDialog) {
                val connectActions =
                    remember(callbacks) {
                        object : ConnectActions {
                            override fun peers(): List<ConnectPeerVm> =
                                decodeConnectPeers(callbacks.connectPeersJson())

                            override fun handoffTo(peerId: String): String =
                                callbacks.handoffToPeer(peerId)

                            override fun sendCommand(
                                peerId: String,
                                command: String,
                                value: Int,
                            ): String = callbacks.sendRemoteCommand(peerId, command, value)
                        }
                    }
                AlpacaConnectDialog(
                    actions = connectActions,
                    onDismiss = { connectDialog = false },
                )
            }
            AlpacaAboutOverlay(
                visible = aboutDialog,
                onDismiss = { aboutDialog = false },
            )
        }
    }
    }
}

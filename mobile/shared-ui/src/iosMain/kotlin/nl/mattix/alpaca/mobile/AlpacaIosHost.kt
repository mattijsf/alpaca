// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.ComposeUIViewController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import platform.UIKit.UIViewController

/**
 * Raw JSON + bytes bridge implemented by the thin Swift shell (`IosCoreBridge.swift`),
 * forwarding directly to the UniFFI-generated `AlpacaMobileSession` in Rust.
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
}

/** Raw JSON bundle returned by [IosMobileCoreCallbacks.dispatchJson]. */
class IosDispatchPayload(
    val libraryJson: String,
    val sourcesJson: String,
    val settingsJson: String,
    val effectsJson: String,
)

/** Observable playback state updated by the thin Swift `AVPlayer` / `MPNowPlayingInfoCenter` host. */
class IosPlaybackController(
    private val onTogglePlayPause: () -> Unit,
    private val onNext: () -> Unit,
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

    internal fun nextTrack() = onNext()
}

private class IosMobileBridge(
    private val callbacks: IosMobileCoreCallbacks,
) : MobileCoreBridge {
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
            coverLoader = coverLoader,
            playback = playback,
            onEffect = { effect ->
                val json = MobileJson.encodeToString(MobileEffect.serializer(), effect)
                onEffectJson(json)
            },
        )
    }

@Composable
private fun AlpacaIosRootScreen(
    bridge: MobileCoreBridge,
    coverLoader: CoverLoader,
    playback: IosPlaybackController,
    onEffect: (MobileEffect) -> Unit,
) {
    val dark = isSystemInDarkTheme()
    val topPad = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottomPad = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

    AlpacaMobileTheme(darkTheme = dark) {
        val palette = LocalAlpacaPalette.current
        Box(modifier = Modifier.fillMaxSize().background(palette.window)) {
            val hasNowPlaying = playback.title != null
            AlpacaLibraryScreen(
                bridge = bridge,
                coverLoader = coverLoader,
                darkTheme = dark,
                revision = playback.revision,
                playingLocation = playback.location,
                playingActive = playback.active,
                topPadding = topPad,
                bottomPadding = bottomPad + if (hasNowPlaying) 76.dp else 0.dp,
                onEffect = onEffect,
            )
            playback.title?.let { title ->
                Box(
                    modifier =
                        Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp)
                            .padding(bottom = bottomPad + 10.dp),
                ) {
                    IosNowPlayingBar(
                        title = title,
                        artist = playback.artist.orEmpty(),
                        active = playback.active,
                        onTogglePlayPause = playback::togglePlayPause,
                        onNext = playback::nextTrack,
                    )
                }
            }
        }
    }
}

@Composable
private fun IosNowPlayingBar(
    title: String,
    artist: String,
    active: Boolean,
    onTogglePlayPause: () -> Unit,
    onNext: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(AlpacaTokens.Radius.card)
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.card)
                .border(1.dp, palette.edge, shape)
                .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        EqualizerBars(active = active, color = palette.accent)
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = palette.text,
                fontSize = AlpacaTokens.Type.rowTitle,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (artist.isNotBlank()) {
                Text(
                    text = artist,
                    color = palette.dim,
                    fontSize = AlpacaTokens.Type.caption,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        Box(
            modifier =
                Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                    .background(palette.accent)
                    .clickable(onClick = onTogglePlayPause),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = if (active) "❚❚" else "▶",
                color = palette.onAccent,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold,
            )
        }
        Spacer(Modifier.width(6.dp))
        Box(
            modifier =
                Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(AlpacaTokens.Radius.pill))
                    .background(palette.control)
                    .clickable(onClick = onNext),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "⏭",
                color = palette.text,
                fontSize = 13.sp,
            )
        }
    }
}

@Composable
private fun IosSourcesScreen(
    bridge: MobileCoreBridge,
    topPad: androidx.compose.ui.unit.Dp,
    bottomPad: androidx.compose.ui.unit.Dp,
    onBack: () -> Unit,
    onEffect: (MobileEffect) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val scope = rememberCoroutineScope()
    var sources by remember(bridge) { mutableStateOf(bridge.sourcesVm()) }
    var selectedId by remember { mutableStateOf<String?>(null) }

    fun send(action: MobileAction) {
        scope.launch {
            val (nextSources, effects) =
                withContext(Dispatchers.Default) {
                    val result = bridge.dispatch(action)
                    bridge.sourcesVm() to result.effects
                }
            sources = nextSources
            effects.forEach(onEffect)
        }
    }

    val selected = sources.added.firstOrNull { it.id == selectedId }
    Column(modifier = Modifier.fillMaxSize().background(palette.window)) {
        AlpacaPrefsTopBar(
            title = selected?.name ?: "Music Sources",
            deeper = true,
            backDescription = "Back",
            topPadding = topPad,
            onBack = { if (selected != null) selectedId = null else onBack() },
            onClose = onBack,
        )
        Column(
            modifier =
                Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp)
                    .padding(bottom = bottomPad + 24.dp),
        ) {
            if (selected != null) {
                BuiltinSourceSettingsContent(
                    signedIn = selected.signedIn,
                    accountName = selected.accountName,
                    fields = selected.signInFields,
                    settings = selected.settings,
                    busy = false,
                    statusNote = null,
                    error = null,
                    onFormSignIn = { pairs ->
                        send(
                            MobileAction.SignInForm(
                                id = selected.id,
                                fields = pairs.map { (k, v) -> listOf(k, v) },
                            ),
                        )
                    },
                    onFlowSignInStart = {},
                    onFlowSignInCancel = {},
                    onSignOut = { send(MobileAction.SignOut(selected.id)) },
                    onSetSetting = { key, value -> send(MobileAction.SetSourceSetting(selected.id, key, value)) },
                    onRemove = {
                        send(MobileAction.RemoveSource(selected.id))
                        selectedId = null
                    },
                )
            } else {
                AlpacaPrefsSection("Configured")
                if (sources.added.isEmpty()) {
                    Text(
                        text = "No music sources configured yet.",
                        color = palette.dim,
                        fontSize = AlpacaTokens.Type.rowSubtitle,
                        modifier = Modifier.padding(vertical = 8.dp),
                    )
                } else {
                    AlpacaPrefsGroup {
                        sources.added.forEach { src ->
                            AlpacaPrefsNavRow(
                                title = src.name,
                                summary = src.accountName ?: if (src.signedIn) "Signed in" else "Not signed in",
                                tag = "ios.source.${src.id}",
                                selected = false,
                                onClick = { selectedId = src.id },
                            )
                        }
                    }
                }
                if (sources.addable.isNotEmpty()) {
                    Spacer(Modifier.height(12.dp))
                    AlpacaPrefsSection("Add a Source")
                    AlpacaPrefsGroup {
                        sources.addable.forEach { item ->
                            AlpacaPrefsNavRow(
                                title = item.name,
                                summary = "",
                                tag = "ios.add.${item.id}",
                                selected = false,
                                onClick = { send(MobileAction.AddSource(item.id)) },
                            )
                        }
                    }
                }
            }
        }
    }
}

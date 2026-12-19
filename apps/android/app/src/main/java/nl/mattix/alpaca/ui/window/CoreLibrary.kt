// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import android.content.Context
import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.shared.ScreenTrack
import nl.mattix.alpaca.mobile.AlpacaLibraryScreen
import nl.mattix.alpaca.mobile.AlpacaLocale
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.mobile.CoverCache
import nl.mattix.alpaca.mobile.CoverLoader
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.mobile.LocalAlpacaStrings
import nl.mattix.alpaca.mobile.MobileAction
import nl.mattix.alpaca.mobile.MobileEffect
import nl.mattix.alpaca.mobile.alpacaStringsFor
import nl.mattix.alpaca.mobile.systemLocaleTag
import nl.mattix.alpaca.state.BuiltinSourceRegistry
import nl.mattix.alpaca.state.IndexedPhoneLibrary
import nl.mattix.alpaca.state.Libraries
import nl.mattix.alpaca.state.LibraryAccess
import nl.mattix.alpaca.state.PackSources
import nl.mattix.alpaca.state.TrackRelease
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.state.embeddedRelease
import nl.mattix.alpaca.state.knownReleases
import nl.mattix.alpaca.state.normalizeSourceLocation
import nl.mattix.alpaca.state.releasesFor
import nl.mattix.alpaca.ui.LibraryAccessHandle
import nl.mattix.alpaca.wal.WalSurface
import nl.mattix.walkit.AlbumArt

/** Publish immutable pixels to Walkit. Hardware thumbnails must be copied before reading. */
private suspend fun loadPlayerCover(
    loader: nl.mattix.alpaca.mobile.CoverLoader,
    location: String,
): AlbumArt? {
    try {
        val bitmap = loader.load(location, PLAYER_COVER_SIZE)?.asAndroidBitmap() ?: return null
        val readable = if (bitmap.config == Bitmap.Config.HARDWARE) bitmap.copy(Bitmap.Config.ARGB_8888, false) else bitmap
        val w = readable.width
        val h = readable.height
        val pixels = IntArray(w * h)
        readable.getPixels(pixels, 0, w, 0, 0, w, h)
        return AlbumArt(w, h, pixels)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        // The skin provides its own sleeve for tracks without a readable cover.
        return null
    }
}

/** Track selection can outrun the network. Only a settled current track asks its provider. */
@Composable
private fun PlayerRelease(
    app: Context,
    vm: WinampViewModel,
    owner: WalSurface,
) {
    val location = vm.state.currentTrack?.uri ?: return
    val uri = normalizeSourceLocation(location)
    val pack = PackSources.found.firstOrNull { uri.startsWith("${it.source.id}:", ignoreCase = true) }
    LaunchedEffect(owner, location, pack) {
        fun publish(release: TrackRelease?) {
            if (vm.state.currentTrack?.uri != location) return
            val tagged = release?.let { location to it }
            if (vm.state.playingRelease == tagged) return
            vm.state.playingRelease = tagged
            owner.metadataChanged()
        }

        val local =
            withContext(Dispatchers.IO) {
                val indexed = runCatching { Libraries.phone(app).indexedTrack(uri) }.getOrNull()
                releasesFor(indexed, knownReleases(app, uri, pack)).firstOrNull() ?: embeddedRelease(app, uri)
            }
        publish(local)
        if (pack != null && local == null) {
            delay(250)
            val parsed = withContext(Dispatchers.IO) { pack.trackDetails(uri) }
            if (parsed != null) publish(releasesFor(null, emptyList(), parsed.tags).firstOrNull())
        }
    }
}

/** Keep the album or search the listener was browsing across tab changes.
 * Open the session on demand for the embedded browser or a cover request.
 */
@Composable
internal fun rememberBrowserTabs(
    vm: WinampViewModel,
    access: LibraryAccessHandle,
    owner: WalSurface,
    actions: PlaylistMenuActions,
): @Composable (Modifier, Boolean) -> Unit {
    val app = LocalContext.current.applicationContext
    val session = remember(owner) { lazy { AndroidMobileBridge.open(app.filesDir, Libraries.musicFile(app)) } }
    DisposableEffect(session) {
        onDispose { if (session.isInitialized()) session.value.close() }
    }
    if (!owner.classic) PlayerRelease(app, vm, owner)
    if (owner.layout?.portrait == true) {
        key(owner, access.status, PackSources.found) {
            val scope = rememberCoroutineScope()
            val art =
                remember {
                    PlayerCovers(scope, { request, current ->
                        val loader = androidCoverLoader(app, session.value, request.artworkUri, recoverPlayerArt = current)
                        withContext(Dispatchers.IO) { loadPlayerCover(loader, request.location) }
                    }, owner::setCover)
                }
            val state = vm.state
            LaunchedEffect(state.playlist, state.currentIndex, state.shuffle, state.transport) {
                art.update(state.currentTrack, vm.facade.peekNext())
            }
        }
    }
    val thumbPx = with(LocalDensity.current) { 40.dp.roundToPx() }
    val covers =
        remember(session, thumbPx) {
            lazy {
                val loader = androidCoverLoader(app, session.value)
                val io = Dispatchers.IO.limitedParallelism(3)
                val thumbnails = CoverLoader { uri, side -> withContext(io) { loader.load(uri, side) } }
                CoverCache(thumbnails, maxEntries = 48, decodeSizePx = thumbPx)
            }
        }
    val position = remember(owner) { QueuePosition() }
    return { bounds, queue ->
        // Opening a tab programmatically must never trigger a permission prompt.
        // Until access is granted the skin offers the standard Media Library button.
        if (queue) {
            InlineQueue(vm, actions, covers.value, position, bounds)
        } else if (vm.listStyleStore.coreLibrary && !vm.state.libraryOpen && access.status == LibraryAccess.GRANTED) {
            CoreLibrary(vm, access, bounds, tab = session.value, skinPalette = LocalAlpacaPalette.current)
        }
    }
}

/**
 * Thin Android shell mounting the shared 120 Hz Compose Multiplatform [AlpacaLibraryScreen]
 * backed by `core/mobile` (`AlpacaMobileSession` via UniFFI).
 */
@Composable
fun CoreLibrary(
    vm: WinampViewModel,
    access: LibraryAccessHandle,
    modifier: Modifier = Modifier,
    tab: AndroidMobileBridge? = null,
    skinPalette: AlpacaPalette? = null,
) {
    val embedded = tab != null
    val app = LocalContext.current.applicationContext
    val phone = remember { Libraries.phone(app) }

    var syncing by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) { if (!embedded && access.status != LibraryAccess.GRANTED) access.ask {} }
    LaunchedEffect(access.status) {
        if (access.status == LibraryAccess.GRANTED) {
            syncing = true
            try {
                phone.refresh()
            } catch (_: SecurityException) {
                // taken away while it was read: the library shows what the index had
            } finally {
                syncing = false
            }
        }
    }

    val bridge =
        tab ?: remember { AndroidMobileBridge.open(app.filesDir, Libraries.musicFile(app)) }
    if (!embedded) {
        DisposableEffect(bridge) { onDispose { bridge.close() } }
    }
    val coverLoader = remember(bridge) { androidCoverLoader(app, bridge) }

    var revision by remember { mutableIntStateOf(0) }
    LaunchedEffect(phone) {
        phone.revision.collect { revision++ }
    }

    SyncLibrarySourcesEffect(
        app = app,
        bridge = bridge,
        phone = phone,
        onSyncingChange = { syncing = it },
        onBumpRevision = { revision++ },
    )

    var backTrigger by remember { mutableIntStateOf(0) }
    BackHandler(enabled = !vm.state.skinManagerOpen) { backTrigger++ }

    val density = LocalDensity.current
    val topPadding = with(density) { WindowInsets.safeDrawing.getTop(density).toDp() }
    val imeBottom = WindowInsets.ime.getBottom(density)
    val navBottom = WindowInsets.navigationBars.getBottom(density)
    val bottomPadding = with(density) { (if (imeBottom > 0) imeBottom else navBottom).toDp() }

    val strings = remember(systemLocaleTag()) { alpacaStringsFor(AlpacaLocale.fromTag(systemLocaleTag())) }
    CompositionLocalProvider(LocalAlpacaStrings provides strings) {
        AlpacaLibraryScreen(
            bridge = bridge,
            coverLoader = coverLoader,
            darkTheme = isSystemInDarkTheme(),
            revision = revision,
            playingLocation = vm.state.currentTrack?.uri,
            playingActive = vm.state.transport == Transport.Playing,
            embedded = embedded,
            skinPalette = skinPalette,
            topPadding = if (embedded) 0.dp else topPadding,
            bottomPadding = if (embedded) 0.dp else bottomPadding,
            backTrigger = backTrigger,
            syncing = syncing,
            onEffect = { effect ->
                when (effect) {
                    is MobileEffect.PlayTracks -> {
                        val tracks =
                            effect.tracks.map {
                                ScreenTrack(
                                    location = it.location,
                                    title = it.title,
                                    artist = it.artist,
                                    lengthMs = it.lengthMs,
                                )
                            }
                        vm.coreLibraryPlay.play(tracks, effect.from)
                    }

                    is MobileEffect.EnqueueTracks -> {
                        val tracks =
                            effect.tracks.map {
                                ScreenTrack(
                                    location = it.location,
                                    title = it.title,
                                    artist = it.artist,
                                    lengthMs = it.lengthMs,
                                )
                            }
                        vm.coreLibraryPlay.enqueue(tracks)
                    }

                    MobileEffect.SyncPhoneMedia -> {
                        phone.markDirty()
                    }

                    MobileEffect.CloseLibrary -> {
                        vm.state.libraryOpen = false
                    }
                }
            },
            modifier = modifier,
        )
    }
}

@Composable
private fun SyncLibrarySourcesEffect(
    app: Context,
    bridge: AndroidMobileBridge,
    phone: IndexedPhoneLibrary,
    onSyncingChange: (Boolean) -> Unit,
    onBumpRevision: () -> Unit,
) {
    val addedSources = BuiltinSourceRegistry.added
    val packs = PackSources.found
    val packKey = packs.map { Triple(it.packageName, it.source.id, it.looksSignedIn(app)) }
    val sourceKey = addedSources.map { Triple(it.descriptor.id, it.account, it.looksSignedIn(app)) }
    val registeredPacks = remember(bridge) { mutableSetOf<String>() }
    LaunchedEffect(sourceKey, packKey) {
        val wantedIds = addedSources.map { it.descriptor.id }.toSet()
        val activePacks = packs.filter { it.looksSignedIn(app) }
        val activePackIds = activePacks.map { it.source.id.lowercase() }.toSet()
        runCatching {
            val currentIds =
                bridge
                    .sourcesVm()
                    .added
                    .map { it.id }
                    .toSet()
            for (id in wantedIds - currentIds) {
                bridge.dispatch(MobileAction.AddSource(id))
            }
            for (id in currentIds - wantedIds - activePackIds - registeredPacks) {
                bridge.dispatch(MobileAction.RemoveSource(id))
            }
            for (gone in registeredPacks - activePackIds) {
                bridge.unregisterExternalSource(gone)
                registeredPacks.remove(gone)
            }
            for (pack in activePacks) {
                bridge.registerExternalSource(PackExternalSource(app, pack))
                registeredPacks.add(pack.source.id.lowercase())
            }
            bridge.dispatch(MobileAction.PollShelves)
        }
        val allActiveKeys = wantedIds + activePackIds
        if (allActiveKeys.isNotEmpty() && Libraries.shouldResyncSources(allActiveKeys)) {
            onSyncingChange(true)
            try {
                phone.markDirty()
                runCatching { phone.refresh() }
                onBumpRevision()
            } finally {
                onSyncingChange(false)
            }
        } else if (allActiveKeys.isNotEmpty()) {
            onBumpRevision()
        }
    }
}

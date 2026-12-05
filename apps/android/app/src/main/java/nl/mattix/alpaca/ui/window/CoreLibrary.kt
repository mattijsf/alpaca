// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.viewinterop.AndroidView
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.shared.LibraryScreen
import nl.mattix.alpaca.core.shared.ScreenRequest
import nl.mattix.alpaca.state.BuiltinSourceRegistry
import nl.mattix.alpaca.state.Libraries
import nl.mattix.alpaca.state.LibraryAccess
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.ui.LibraryAccessHandle

/**
 * The Media Library as the shared core draws it, over the whole screen: the phone's music, read
 * from the index the phone's library keeps ([Libraries.musicFile]). Shown in place of
 * [LibraryWindow] when the listener turned it on in Preferences.
 */
@Composable
fun CoreLibrary(
    vm: WinampViewModel,
    access: LibraryAccessHandle,
    modifier: Modifier = Modifier,
) {
    val app = LocalContext.current.applicationContext
    val phone = remember { Libraries.phone(app) }
    // asked once as the library opens; the phone's music is read once it may be
    LaunchedEffect(Unit) { if (access.status != LibraryAccess.GRANTED) access.ask {} }
    LaunchedEffect(access.status) {
        if (access.status == LibraryAccess.GRANTED) {
            try {
                phone.refresh()
            } catch (_: SecurityException) {
                // taken away while it was read: the library shows what the index had
            }
        }
    }
    val dark = isSystemInDarkTheme()
    // the colors are the screen's from the start: another theme is another screen
    key(dark) {
        val screen = remember { LibraryScreen.open(Libraries.musicFile(app), dark) }
        DisposableEffect(screen) { onDispose { screen.close() } }
        var view by remember { mutableStateOf<CoreLibraryView?>(null) }
        val addedSources = BuiltinSourceRegistry.added
        val sourceKey = addedSources.map { Triple(it.descriptor.id, it.accountName, it.looksSignedIn(app)) }
        LaunchedEffect(screen, sourceKey) {
            val signedOut = addedSources.filterNot { it.looksSignedIn(app) }.map { it.scheme }
            screen.sources(addedSources.map { it.builtinSource }, signedOut)
            view?.invalidate()
            if (addedSources.isNotEmpty()) {
                phone.markDirty()
                runCatching { phone.refresh() }
            }
        }
        // the screen follows the index when it is drawn: a new read of the phone draws it
        LaunchedEffect(view) { phone.revision.collect { view?.invalidate() } }
        BackHandler(enabled = !vm.state.skinManagerOpen) { view?.back() }
        val insets = WindowInsets.safeDrawing
        val density = LocalDensity.current
        val direction = LocalLayoutDirection.current
        val left = insets.getLeft(density, direction)
        val top = insets.getTop(density)
        val right = insets.getRight(density, direction)
        val imeBottom = WindowInsets.ime.getBottom(density)
        val navBottom = WindowInsets.navigationBars.getBottom(density)
        val imeOpen = imeBottom > 0
        // When the keyboard is closed, let the list extend behind the bottom gesture bar
        // and pass navBottom as scroll padding so the last item clears the gesture pill.
        val bottom = if (imeOpen) imeBottom else 0
        val bottomPad = if (imeOpen) 0 else navBottom
        val playingUri = vm.state.currentTrack?.uri
        val playingActive = vm.state.transport == Transport.Playing
        AndroidView(
            factory = { context ->
                CoreLibraryView(context, screen) { request ->
                    when (request) {
                        ScreenRequest.Close -> vm.state.libraryOpen = false

                        is ScreenRequest.Play -> vm.coreLibraryPlay.play(request.tracks, request.from)

                        is ScreenRequest.Enqueue -> vm.coreLibraryPlay.enqueue(request.tracks)

                        // the view shows the keyboard itself
                        ScreenRequest.Keyboard -> Unit
                    }
                }.also { view = it }
            },
            update = {
                it.inset(left, top, right, bottom, bottomPad)
                it.keyboardOpen(imeOpen)
                it.playing(playingUri, playingActive)
            },
            onRelease = { it.release() },
            modifier = modifier,
        )
    }
}

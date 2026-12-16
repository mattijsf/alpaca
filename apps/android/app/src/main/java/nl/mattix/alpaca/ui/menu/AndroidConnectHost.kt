// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import android.content.Context
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.mobile.AlpacaConnectDialog
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.ConnectActions
import nl.mattix.alpaca.mobile.ConnectHandoffPayloadJson
import nl.mattix.alpaca.mobile.ConnectHandoffTrackJson
import nl.mattix.alpaca.mobile.ConnectLocalStateJson
import nl.mattix.alpaca.mobile.ConnectNowPlayingJson
import nl.mattix.alpaca.mobile.ConnectPeerVm
import nl.mattix.alpaca.mobile.ConnectRemoteCommandJson
import nl.mattix.alpaca.mobile.SourceAccountVm
import nl.mattix.alpaca.mobile.decodeConnectEvents
import nl.mattix.alpaca.mobile.encodeConnectHandoff
import nl.mattix.alpaca.mobile.encodeConnectLocalState
import nl.mattix.alpaca.state.Libraries
import nl.mattix.alpaca.state.PackSource
import nl.mattix.alpaca.state.PackSources
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.state.normalizeSourceLocation
import nl.mattix.alpaca.ui.window.AndroidMobileBridge
import java.io.File

/**
 * Runs Alpaca Connect (LAN discovery, inbound handoff/remote polling, and state sync) via the
 * shared UniFFI [AndroidMobileBridge] (`AlpacaMobileSession`), and renders [AlpacaConnectDialog]
 * when opened from Playback > Handoff to Device.
 */
@Composable
fun AndroidConnectHost(vm: WinampViewModel) {
    val context = LocalContext.current
    val bridge =
        remember(context) {
            runCatching {
                val musicDb = Libraries.musicFile(context)
                musicDb.parentFile?.mkdirs()
                AndroidMobileBridge.open(
                    dataDir = context.filesDir,
                    musicDb = musicDb,
                )
            }.onFailure { err ->
                Log.w("AlpacaConnect", "Primary mobile bridge open failed; trying fallback", err)
            }.recoverCatching {
                val fallbackDb = File(context.filesDir, "connect-music.db")
                AndroidMobileBridge.open(
                    dataDir = context.filesDir,
                    musicDb = fallbackDb,
                )
            }.onFailure { err ->
                Log.e("AlpacaConnect", "Fallback mobile bridge open failed", err)
            }.getOrNull()
        }

    DisposableEffect(bridge, context) {
        val multicastLock =
            runCatching {
                val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
                wifi?.createMulticastLock("alpaca-connect")?.apply {
                    setReferenceCounted(false)
                    acquire()
                }
            }.getOrNull()
        onDispose {
            runCatching {
                if (multicastLock?.isHeld == true) multicastLock.release()
            }
            bridge?.close()
        }
    }

    LaunchedEffect(bridge) {
        val b = bridge ?: return@LaunchedEffect
        val deviceName = Build.MODEL?.takeIf { it.isNotBlank() } ?: "Alpaca Android"
        withContext(Dispatchers.IO) { b.startConnect(deviceName) }
        while (true) {
            val stateJson = buildLocalStateJson(vm)
            val eventsJson =
                withContext(Dispatchers.IO) {
                    b.updateConnectStateJson(stateJson)
                    b.pollConnectEventsJson()
                }
            for (ev in decodeConnectEvents(eventsJson)) {
                when (ev.type) {
                    "incoming_handoff" -> ev.payload?.let { applyIncomingHandoff(context, vm, b, it) }
                    "remote_command" -> ev.command?.let { applyRemoteCommand(vm, it) }
                }
            }
            delay(CONNECT_POLL_MS)
        }
    }

    if (vm.state.connectOpen && bridge != null) {
        val actions =
            remember(bridge, vm) {
                object : ConnectActions {
                    override fun peers(): List<ConnectPeerVm> = bridge.connectPeers()

                    override fun handoffTo(peerId: String): String {
                        val payloadJson = buildHandoffPayloadJson(context, vm, bridge)
                        val err = bridge.handoffToPeerJson(peerId, payloadJson)
                        if (err.isEmpty() && vm.state.transport == Transport.Playing) {
                            vm.pause()
                        }
                        return err
                    }

                    override fun sendCommand(
                        peerId: String,
                        command: String,
                        value: Int,
                    ): String = bridge.sendRemoteCommand(peerId, command, value)
                }
            }
        AlpacaMobileTheme(darkTheme = isSystemInDarkTheme()) {
            AlpacaConnectDialog(
                actions = actions,
                onDismiss = { vm.state.connectOpen = false },
            )
        }
    }
}

private fun buildLocalStateJson(vm: WinampViewModel): String {
    val s = vm.state
    val current = s.playlist.getOrNull(s.currentIndex)
    val status =
        when (s.transport) {
            Transport.Playing -> "playing"
            Transport.Paused -> "paused"
            Transport.Stopped -> "stopped"
        }
    val snapshot =
        ConnectLocalStateJson(
            nowPlaying =
                ConnectNowPlayingJson(
                    title = current?.title.orEmpty(),
                    artist = current?.artist.orEmpty(),
                    status = status,
                    positionMs = s.currentTimeSec * MILLIS_PER_SEC,
                    lengthMs = (current?.durationMs ?: 0L).coerceIn(0L, Int.MAX_VALUE.toLong()).toInt(),
                ),
            volume = (s.volume * WINAMP_MAX / PERCENT_MAX).coerceIn(0, WINAMP_MAX),
            repeat = s.repeat,
            shuffle = s.shuffle,
            trackIndex = s.currentIndex.coerceAtLeast(0),
            trackCount = s.playlist.size,
        )
    return encodeConnectLocalState(snapshot)
}

private fun buildHandoffPayloadJson(
    context: Context,
    vm: WinampViewModel,
    bridge: AndroidMobileBridge,
): String {
    val s = vm.state
    val accountsByScheme =
        runCatching { bridge.sourcesVm().added }
            .getOrDefault(emptyList())
            .associate { src ->
                val who = (src.account as? SourceAccountVm.SignedIn)?.name?.takeIf { it.isNotBlank() }
                src.id.lowercase() to who
            }
    val packs = PackSources.found
    val tracks =
        s.playlist.map { t ->
            val rawLoc = t.uri.orEmpty()
            val resolved = resolveAndroidContentUri(context, rawLoc)
            val scheme = resolved.substringBefore(':', missingDelimiterValue = "").lowercase()
            val pack = packs.firstOrNull { it.source.id.equals(scheme, ignoreCase = true) }
            val loc =
                if (pack != null) {
                    val afterScheme = resolved.substring(scheme.length + 1)
                    val itemId =
                        if (afterScheme.startsWith("track:", ignoreCase = true)) {
                            afterScheme.substring("track:".length)
                        } else {
                            afterScheme
                        }
                    "source:${pack.source.label.lowercase()}/$itemId"
                } else {
                    resolved
                }
            ConnectHandoffTrackJson(
                location = loc,
                title = t.title,
                artist = t.artist,
                lengthMs = t.durationMs.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt(),
                sourceAccount = accountsByScheme[scheme],
            )
        }
    val payload =
        ConnectHandoffPayloadJson(
            tracks = tracks,
            currentIndex = s.currentIndex.coerceAtLeast(0),
            positionMs = s.currentTimeSec * MILLIS_PER_SEC,
            playing = true,
            repeat = s.repeat,
            shuffle = s.shuffle,
        )
    return encodeConnectHandoff(payload)
}

private fun applyIncomingHandoff(
    context: Context,
    vm: WinampViewModel,
    bridge: AndroidMobileBridge,
    payload: ConnectHandoffPayloadJson,
) {
    if (payload.tracks.isEmpty()) return
    val addedSources = runCatching { bridge.sourcesVm().added }.getOrDefault(emptyList())
    val signedInPacks = PackSources.found.filter { it.looksSignedIn(context) }
    val tracks =
        payload.tracks.map { t ->
            val nativePackLoc = resolvePackTrackLocation(t.location, signedInPacks)
            val loc =
                nativePackLoc
                    ?: normalizeSourceLocation(
                        t.resolveLocation { scheme, expectedAccount ->
                            if (
                                signedInPacks.any {
                                    it.source.id.equals(scheme, ignoreCase = true) ||
                                        it.source.label.equals(scheme, ignoreCase = true)
                                }
                            ) {
                                return@resolveLocation true
                            }
                            val src = addedSources.firstOrNull { it.id.equals(scheme, ignoreCase = true) }
                            when (val acc = src?.account) {
                                null, SourceAccountVm.SignedOut -> {
                                    false
                                }

                                SourceAccountVm.NoAccount -> {
                                    expectedAccount == null
                                }

                                is SourceAccountVm.SignedIn -> {
                                    expectedAccount == null || acc.name.equals(expectedAccount, ignoreCase = true)
                                }
                            }
                        },
                    )
            Track(
                id = loc,
                artist = t.artist,
                title = t.title.ifBlank { loc.substringAfterLast('/') },
                durationMs = t.lengthMs.toLong(),
                uri = loc,
            )
        }
    if (vm.state.repeat != payload.repeat) vm.toggleRepeat()
    if (vm.state.shuffle != payload.shuffle) vm.toggleShuffle()
    val targetIndex = payload.currentIndex.coerceIn(0, tracks.lastIndex)
    vm.facade.playQueue(tracks, targetIndex)
    vm.state.playlistScroll = (targetIndex - 2).coerceIn(0, tracks.lastIndex)
    if (!payload.playing) vm.facade.pause()
    if (payload.positionMs > 0) vm.facade.seekToMs(payload.positionMs.toLong())
}

private fun applyRemoteCommand(
    vm: WinampViewModel,
    cmd: ConnectRemoteCommandJson,
) {
    when (cmd.cmd) {
        "play" -> {
            vm.play()
        }

        "pause" -> {
            vm.pause()
        }

        "toggle_play_pause" -> {
            if (vm.state.transport == Transport.Playing) vm.pause() else vm.play()
        }

        "stop" -> {
            vm.stop()
        }

        "next" -> {
            vm.next()
        }

        "previous" -> {
            vm.previous()
        }

        "seek_to" -> {
            vm.facade.seekToMs(cmd.positionMs.toLong().coerceAtLeast(0L))
            vm.state.seekPreview = null
        }

        "set_volume" -> {
            vm.setVolume(cmd.volume.coerceIn(0, WINAMP_MAX).toFloat() / WINAMP_MAX)
        }

        "play_index" -> {
            vm.playTrack(cmd.index.coerceAtLeast(0))
        }

        "set_repeat" -> {
            if (vm.state.repeat != cmd.enabled) vm.toggleRepeat()
        }

        "set_shuffle" -> {
            if (vm.state.shuffle != cmd.enabled) vm.toggleShuffle()
        }
    }
}

private const val CONNECT_POLL_MS = 1000L
private const val MILLIS_PER_SEC = 1000
private const val WINAMP_MAX = 255
private const val PERCENT_MAX = 100

private fun resolvePackTrackLocation(
    location: String,
    signedInPacks: List<PackSource>,
): String? {
    val rest = location.takeIf { it.startsWith("source:", ignoreCase = true) }?.substring("source:".length)
    val slash = rest?.indexOf('/') ?: -1
    if (rest == null || slash <= 0 || slash >= rest.lastIndex) return null
    val plugin = rest.substring(0, slash)
    val rawId = rest.substring(slash + 1).takeIf { it.isNotBlank() }
    val pack =
        rawId?.let {
            signedInPacks.firstOrNull { p ->
                p.source.id.equals(plugin, ignoreCase = true) ||
                    p.source.label.equals(plugin, ignoreCase = true)
            }
        }
    return pack?.let { p ->
        val scheme = p.source.id.lowercase()
        if (rawId.startsWith("track:", ignoreCase = true)) "$scheme:$rawId" else "$scheme:track:$rawId"
    }
}

/**
 * Resolves an Android `content://` URI to a readable local file path so `core/connect` can
 * stream it over LAN with HTTP Range support. Prefers zero-copy `MediaStore.Audio.Media.DATA`
 * when directly readable, and falls back to staging into `cacheDir/connect-handoff` for SAF URIs.
 */
@Suppress("DEPRECATION")
private fun resolveAndroidContentUri(
    context: Context,
    uriString: String,
): String {
    if (!uriString.startsWith("content://", ignoreCase = true)) return uriString
    val uri = runCatching { Uri.parse(uriString) }.getOrNull() ?: return uriString
    var displayName: String? = null
    runCatching {
        context.contentResolver
            .query(uri, arrayOf(MediaStore.Audio.Media.DATA, OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val dataIdx = cursor.getColumnIndex(MediaStore.Audio.Media.DATA)
                    if (dataIdx >= 0) {
                        val path = cursor.getString(dataIdx)
                        if (!path.isNullOrBlank() && File(path).let { it.isFile && it.canRead() }) {
                            return path
                        }
                    }
                    val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIdx >= 0) {
                        displayName = cursor.getString(nameIdx)
                    }
                }
            }
    }
    return stageContentUriToCache(context, uri, uriString, displayName) ?: uriString
}

private fun stageContentUriToCache(
    context: Context,
    uri: Uri,
    uriString: String,
    displayName: String?,
): String? =
    runCatching {
        val ext =
            displayName?.substringAfterLast('.', missingDelimiterValue = "")?.takeIf { it.isNotBlank() }
                ?: context.contentResolver
                    .getType(uri)
                    ?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) }
                ?: "audio"
        val dir = File(context.cacheDir, "connect-handoff").apply { mkdirs() }
        val key = uriString.hashCode().toUInt().toString(16)
        val out = File(dir, "$key.$ext")
        if (!out.isFile || out.length() == 0L) {
            context.contentResolver.openInputStream(uri)?.use { input ->
                out.outputStream().use { output -> input.copyTo(output) }
            } ?: return null
        }
        out.absolutePath.takeIf { out.isFile && out.length() > 0L }
    }.getOrNull()

// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.delay
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/** One discovered Alpaca device on the local network (`core/mobile::connect::ConnectPeerVm`). */
@Serializable
data class ConnectPeerVm(
    val id: String,
    val name: String,
    val platform: String = "",
    val addr: String = "",
    val title: String = "",
    val artist: String = "",
    val status: String = "stopped",
    @SerialName("position_ms") val positionMs: Int = 0,
    @SerialName("length_ms") val lengthMs: Int = 0,
)

/** Bridge callbacks driving [AlpacaConnectDialog]. */
interface ConnectActions {
    fun peers(): List<ConnectPeerVm>

    /** Returns an empty string on success or an error message on failure. */
    fun handoffTo(peerId: String): String

    /** Sends a remote command (`"play"`, `"pause"`, `"toggle_play_pause"`, `"next"`, `"previous"`, etc.). */
    fun sendCommand(
        peerId: String,
        command: String,
        value: Int = 0,
    ): String
}

/** Decodes a JSON array of [ConnectPeerVm] from `AlpacaSkinSession.connectPeersJson()`. */
fun decodeConnectPeers(json: String): List<ConnectPeerVm> =
    runCatching {
        MobileJson.decodeFromString(ListSerializer(ConnectPeerVm.serializer()), json)
    }.getOrDefault(emptyList())

@Serializable
data class ConnectNowPlayingJson(
    val title: String = "",
    val artist: String = "",
    val status: String = "stopped",
    @SerialName("position_ms") val positionMs: Int = 0,
    @SerialName("length_ms") val lengthMs: Int = 0,
)

@Serializable
data class ConnectLocalStateJson(
    @SerialName("now_playing") val nowPlaying: ConnectNowPlayingJson = ConnectNowPlayingJson(),
    val volume: Int = 200,
    val repeat: Boolean = false,
    val shuffle: Boolean = false,
    @SerialName("track_index") val trackIndex: Int = 0,
    @SerialName("track_count") val trackCount: Int = 0,
)

@Serializable
data class ConnectHandoffTrackJson(
    val location: String,
    @SerialName("stream_url") val streamUrl: String? = null,
    val title: String = "",
    val artist: String = "",
    @SerialName("length_ms") val lengthMs: Int = 0,
    @SerialName("source_account") val sourceAccount: String? = null,
) {
    fun playableLocation(): String = streamUrl ?: location

    /**
     * Prefers native [location] when it is a music-source URI (`<scheme>:<id>`) that the
     * receiving device has signed into with the matching server/user ([sourceAccount]);
     * otherwise falls back to [streamUrl] (LAN proxy or local-file stream).
     */
    fun resolveLocation(hasMatchingSource: (scheme: String, expectedAccount: String?) -> Boolean): String {
        val scheme = sourceSchemeOf(location)
        if (scheme != null && hasMatchingSource(scheme, sourceAccount)) return location
        return streamUrl ?: location
    }
}

private fun sourceSchemeOf(location: String): String? {
    val lower = location.lowercase()
    if (lower.startsWith("http://") || lower.startsWith("https://")) return null
    val colon = location.indexOf(':')
    if (colon <= 1 || colon == location.lastIndex) return null
    val prefix = location.substring(0, colon)
    return if (prefix.all { it.isLetterOrDigit() || it == '-' || it == '_' }) prefix else null
}

@Serializable
data class ConnectHandoffEqJson(
    val enabled: Boolean = false,
    val preamp: Int = 128,
    val bands: List<Int> = emptyList(),
)

@Serializable
data class ConnectHandoffPayloadJson(
    @SerialName("from_device_id") val fromDeviceId: String = "",
    @SerialName("from_device_name") val fromDeviceName: String = "",
    val tracks: List<ConnectHandoffTrackJson> = emptyList(),
    @SerialName("current_index") val currentIndex: Int = 0,
    @SerialName("position_ms") val positionMs: Int = 0,
    val playing: Boolean = false,
    val volume: Int? = null,
    val repeat: Boolean = false,
    val shuffle: Boolean = false,
    val eq: ConnectHandoffEqJson? = null,
)

@Serializable
data class ConnectRemoteCommandJson(
    val cmd: String = "",
    @SerialName("position_ms") val positionMs: Int = 0,
    val volume: Int = 0,
    val index: Int = 0,
    val enabled: Boolean = false,
)

@Serializable
data class ConnectEventJson(
    val type: String = "",
    val payload: ConnectHandoffPayloadJson? = null,
    val command: ConnectRemoteCommandJson? = null,
)

fun encodeConnectLocalState(state: ConnectLocalStateJson): String =
    MobileJson.encodeToString(ConnectLocalStateJson.serializer(), state)

fun encodeConnectHandoff(payload: ConnectHandoffPayloadJson): String =
    MobileJson.encodeToString(ConnectHandoffPayloadJson.serializer(), payload)

fun decodeConnectEvents(json: String): List<ConnectEventJson> =
    runCatching {
        MobileJson.decodeFromString(ListSerializer(ConnectEventJson.serializer()), json)
    }.getOrDefault(emptyList())

/**
 * Modal dialog listing Alpaca devices discovered on the local network, allowing one-tap
 * playback handoff (queue, position, EQ, and local-file LAN streaming) plus quick remote control.
 */
@Composable
fun AlpacaConnectDialog(
    actions: ConnectActions,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    var peers by remember { mutableStateOf(actions.peers()) }
    var feedback by remember { mutableStateOf<String?>(null) }
    var isError by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        while (true) {
            peers = actions.peers()
            delay(2000L)
        }
    }

    Dialog(onDismissRequest = onDismiss) {
        AlpacaDialogCard(
            title = "Handoff & Remote",
            actions = {
                AlpacaSecondaryButton(
                    text = "Refresh",
                    onClick = { peers = actions.peers() },
                )
                AlpacaSecondaryButton(
                    text = "Close",
                    onClick = onDismiss,
                )
            },
        ) {
            Text(
                text = "Hand off your queue, position, and EQ to another Alpaca device on Wi-Fi.",
                color = palette.dim,
                fontSize = 12.sp,
                lineHeight = 16.sp,
            )
            if (feedback != null) {
                Spacer(Modifier.height(6.dp))
                Text(
                    text = feedback.orEmpty(),
                    color = if (isError) Color(0xFFEF4444) else palette.accent,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
            Spacer(Modifier.height(10.dp))
            if (peers.isEmpty()) {
                Box(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(palette.card)
                            .border(1.dp, palette.edge, RoundedCornerShape(8.dp))
                            .padding(horizontal = 14.dp, vertical = 18.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "Looking for Alpaca devices on your Wi-Fi…",
                        color = palette.dim,
                        fontSize = 13.sp,
                    )
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 320.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(peers, key = { it.id }) { peer ->
                        ConnectPeerRow(
                            peer = peer,
                            onHandoff = {
                                val err = actions.handoffTo(peer.id)
                                if (err.isEmpty()) {
                                    isError = false
                                    feedback = "Handed off to ${peer.name}"
                                } else {
                                    isError = true
                                    feedback = err
                                }
                            },
                            onRemote = { cmd ->
                                val err = actions.sendCommand(peer.id, cmd)
                                if (err.isNotEmpty()) {
                                    isError = true
                                    feedback = err
                                } else {
                                    peers = actions.peers()
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ConnectPeerRow(
    peer: ConnectPeerVm,
    onHandoff: () -> Unit,
    onRemote: (String) -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(8.dp)
    val badge =
        when (peer.platform.lowercase()) {
            "macos" -> "Mac"
            "windows" -> "Windows"
            "linux" -> "Linux"
            "android" -> "Android"
            "ios" -> "iOS"
            else -> peer.platform
        }
    val subtitle =
        when {
            peer.title.isNotBlank() && peer.status == "playing" -> "Playing · ${peer.title}"
            peer.title.isNotBlank() && peer.status == "paused" -> "Paused · ${peer.title}"
            else -> "Idle"
        }

    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.card)
                .border(1.dp, palette.edge, shape)
                .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                Text(
                    text = if (badge.isNotEmpty()) "${peer.name} ($badge)" else peer.name,
                    color = palette.text,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    color = palette.dim,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            AlpacaPrimaryButton(
                text = "Handoff",
                onClick = onHandoff,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            RemoteChip(label = "Prev", onClick = { onRemote("previous") })
            RemoteChip(
                label = if (peer.status == "playing") "Pause" else "Play",
                onClick = { onRemote("toggle_play_pause") },
            )
            RemoteChip(label = "Next", onClick = { onRemote("next") })
        }
    }
}

@Composable
private fun RemoteChip(
    label: String,
    onClick: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val shape = RoundedCornerShape(6.dp)
    Box(
        modifier =
            Modifier
                .clip(shape)
                .background(palette.control)
                .border(1.dp, palette.edge, shape)
                .clickable(onClick = onClick)
                .padding(horizontal = 10.dp, vertical = 5.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = palette.text,
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

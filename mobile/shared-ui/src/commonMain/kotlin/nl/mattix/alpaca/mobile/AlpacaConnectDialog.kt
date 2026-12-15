// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/** One discovered Alpaca device on the local network (emitted by `core/mobile`). */
@Serializable
data class ConnectPeerVm(
    val id: String,
    val name: String,
    val platform: String = "",
    val addr: String = "",
    val status: String = "stopped",
    val title: String = "",
    val artist: String = "",
)

/** Host callbacks for the shared Alpaca Connect handoff & remote-control dialog. */
interface ConnectActions {
    fun peers(): List<ConnectPeerVm>

    /** Returns empty string on success or an error description on failure. */
    fun handoffTo(peerId: String): String

    /** Sends a remote command (`"toggle_play_pause"`, `"next"`, `"previous"`, `"stop"`, `"set_volume"`). */
    fun sendCommand(
        peerId: String,
        command: String,
        value: Int = 0,
    ): String
}

fun decodeConnectPeers(json: String): List<ConnectPeerVm> =
    runCatching {
        MobileJson.decodeFromString(ListSerializer(ConnectPeerVm.serializer()), json)
    }.getOrDefault(emptyList())

// -- Shared JSON wire DTOs for `AlpacaMobileSession` Connect methods (used by Android & iOS) --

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
    val volume: Int = 255,
    val repeat: Boolean = false,
    val shuffle: Boolean = false,
    @SerialName("track_index") val trackIndex: Int = 0,
    @SerialName("track_count") val trackCount: Int = 0,
)

@Serializable
data class ConnectHandoffTrackJson(
    val location: String = "",
    @SerialName("stream_url") val streamUrl: String? = null,
    val title: String = "",
    val artist: String = "",
    @SerialName("length_ms") val lengthMs: Int = 0,
    @SerialName("source_account") val sourceAccount: String? = null,
) {
    /**
     * Resolves the best playable location on this device: uses native `location` if this device
     * has the track's music source signed into the same server and user, otherwise falls back to
     * the sender's LAN `stream_url`.
     */
    fun resolveLocation(hasMatchingSource: (scheme: String, expectedAccount: String?) -> Boolean): String {
        val scheme = extractSourceScheme(location)
        if (scheme != null && !hasMatchingSource(scheme, sourceAccount) && !streamUrl.isNullOrBlank()) {
            return streamUrl
        }
        return if (!streamUrl.isNullOrBlank() && scheme == null) streamUrl else location
    }
}

private fun extractSourceScheme(location: String): String? {
    if (location.startsWith("source:")) {
        val rest = location.removePrefix("source:")
        return rest.substringBefore('/').takeIf { it.isNotEmpty() }
    }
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

private val LIVE_GREEN = Color(0xFF22C55E)
private val ERROR_RED = Color(0xFFEF4444)

/**
 * Clean device-picker sheet/dialog for Alpaca Connect: lists discovered LAN Alpaca devices with
 * platform icons, live playback status, one-tap queue handoff, and compact remote transport icons.
 */
@Composable
fun AlpacaConnectDialog(
    actions: ConnectActions,
    onDismiss: () -> Unit,
) {
    val palette = LocalAlpacaPalette.current
    val scope = rememberCoroutineScope()
    var peers by remember { mutableStateOf(actions.peers()) }
    var feedback by remember { mutableStateOf<String?>(null) }
    var isError by remember { mutableStateOf(false) }
    var handedOffPeerId by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        while (true) {
            peers = withContext(Dispatchers.IO) { actions.peers() }
            delay(1000L)
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        val sheetShape = RoundedCornerShape(20.dp)
        Column(
            modifier =
                Modifier
                    .fillMaxWidth(0.92f)
                    .clip(sheetShape)
                    .background(palette.window)
                    .border(1.dp, palette.edge.copy(alpha = 0.8f), sheetShape)
                    .padding(horizontal = 20.dp, vertical = 18.dp),
        ) {
            // Header row: title + close button
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Connect to a Device",
                        color = palette.text,
                        fontSize = 19.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "Transfer playback or control Alpaca on Wi-Fi",
                        color = palette.dim,
                        fontSize = 12.sp,
                    )
                }
                Box(
                    modifier =
                        Modifier
                            .size(32.dp)
                            .clip(CircleShape)
                            .background(palette.control)
                            .clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    CloseIcon(color = palette.dim, modifier = Modifier.size(14.dp))
                }
            }

            if (feedback != null) {
                Spacer(Modifier.height(12.dp))
                val bannerColor = if (isError) ERROR_RED else LIVE_GREEN
                Row(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(bannerColor.copy(alpha = 0.14f))
                            .border(1.dp, bannerColor.copy(alpha = 0.35f), RoundedCornerShape(10.dp))
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        modifier =
                            Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(bannerColor),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = feedback.orEmpty(),
                        color = bannerColor,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Spacer(Modifier.height(16.dp))

            // Section label + scanning dot
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "AVAILABLE ON WI-FI",
                    color = palette.dim,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.8.sp,
                )
                ScanningDot(
                    active = peers.isEmpty(),
                    color = if (peers.isEmpty()) palette.accent else LIVE_GREEN,
                )
            }

            Spacer(Modifier.height(10.dp))

            if (peers.isEmpty()) {
                ScanningEmptyCard(palette)
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 360.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    items(peers, key = { it.id }) { peer ->
                        ConnectPeerCard(
                            peer = peer,
                            palette = palette,
                            justHandedOff = handedOffPeerId == peer.id,
                            onHandoff = {
                                scope.launch {
                                    val err = withContext(Dispatchers.IO) { actions.handoffTo(peer.id) }
                                    isError = err.isNotEmpty()
                                    feedback = if (err.isEmpty()) "Playing on ${peer.name}" else err
                                    if (err.isEmpty()) {
                                        handedOffPeerId = peer.id
                                        peers =
                                            peers.map {
                                                if (it.id == peer.id) it.copy(status = "playing") else it
                                            }
                                    }
                                }
                            },
                            onCommand = { cmd ->
                                // Optimistically flip play/pause immediately so the UI responds with 0 ms lag.
                                if (cmd == "toggle_play_pause") {
                                    val nextStatus = if (peer.status == "playing") "paused" else "playing"
                                    peers =
                                        peers.map {
                                            if (it.id == peer.id) it.copy(status = nextStatus) else it
                                        }
                                }
                                scope.launch {
                                    val err = withContext(Dispatchers.IO) { actions.sendCommand(peer.id, cmd, 0) }
                                    if (err.isNotEmpty()) {
                                        isError = true
                                        feedback = err
                                        peers = withContext(Dispatchers.IO) { actions.peers() }
                                    }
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
private fun ScanningDot(
    active: Boolean,
    color: Color,
) {
    val pulse =
        if (active) {
            val transition = rememberInfiniteTransition(label = "connect-scan")
            transition
                .animateFloat(
                    initialValue = 0.25f,
                    targetValue = 1f,
                    animationSpec = infiniteRepeatable(tween(900), RepeatMode.Reverse),
                    label = "dot-alpha",
                ).value
        } else {
            1f
        }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            modifier =
                Modifier
                    .size(7.dp)
                    .alpha(pulse)
                    .clip(CircleShape)
                    .background(color),
        )
        Spacer(Modifier.width(5.dp))
        Text(
            text = if (active) "Searching…" else "Live",
            color = color.copy(alpha = 0.9f),
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun ScanningEmptyCard(palette: AlpacaPalette) {
    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(palette.card)
                .border(1.dp, palette.edge.copy(alpha = 0.6f), RoundedCornerShape(14.dp))
                .padding(horizontal = 18.dp, vertical = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        DeviceGlyph(
            isDesktop = true,
            color = palette.dim.copy(alpha = 0.7f),
            modifier = Modifier.size(30.dp),
        )
        Spacer(Modifier.height(10.dp))
        Text(
            text = "Looking for Alpaca devices…",
            color = palette.text,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            text = "Open Alpaca on your Mac, PC, or phone on the same Wi-Fi network.",
            color = palette.dim,
            fontSize = 12.sp,
            lineHeight = 16.sp,
        )
    }
}

@Composable
private fun ConnectPeerCard(
    peer: ConnectPeerVm,
    palette: AlpacaPalette,
    justHandedOff: Boolean,
    onHandoff: () -> Unit,
    onCommand: (String) -> Unit,
) {
    val isDesktop = peer.platform in setOf("macos", "windows", "linux")
    val isPlaying = peer.status == "playing"
    val isActive = isPlaying || peer.status == "paused" || peer.title.isNotBlank()
    val borderColor =
        when {
            justHandedOff || isPlaying -> palette.accent.copy(alpha = 0.55f)
            else -> palette.edge.copy(alpha = 0.7f)
        }
    val cardShape = RoundedCornerShape(14.dp)

    Column(
        modifier =
            Modifier
                .fillMaxWidth()
                .clip(cardShape)
                .background(palette.card)
                .border(1.dp, borderColor, cardShape)
                .padding(14.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Device icon avatar with live green indicator when playing
            Box(contentAlignment = Alignment.BottomEnd) {
                Box(
                    modifier =
                        Modifier
                            .size(42.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(
                                if (isPlaying) palette.accent.copy(alpha = 0.16f) else palette.control,
                            ),
                    contentAlignment = Alignment.Center,
                ) {
                    DeviceGlyph(
                        isDesktop = isDesktop,
                        color = if (isPlaying) palette.accent else palette.text,
                        modifier = Modifier.size(22.dp),
                    )
                }
                if (isPlaying) {
                    Box(
                        modifier =
                            Modifier
                                .size(11.dp)
                                .clip(CircleShape)
                                .background(palette.card)
                                .padding(2.dp)
                                .clip(CircleShape)
                                .background(LIVE_GREEN),
                    )
                }
            }

            Spacer(Modifier.width(12.dp))

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = peer.name,
                    color = palette.text,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = peerSubtitle(peer),
                    color = if (isPlaying) LIVE_GREEN else palette.dim,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            Spacer(Modifier.width(10.dp))

            // Primary Handoff action pill
            Box(
                modifier =
                    Modifier
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.accent)
                        .clickable(onClick = onHandoff)
                        .padding(horizontal = 14.dp, vertical = 9.dp),
            ) {
                Text(
                    text = if (justHandedOff) "Resend" else "Play here",
                    color = palette.onAccent,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        // Compact remote transport controls when the remote device has an active track
        if (isActive) {
            Spacer(Modifier.height(12.dp))
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.control.copy(alpha = 0.65f))
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = if (isPlaying) "Remote" else "Paused",
                    color = palette.dim,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TransportIconButton(
                        palette = palette,
                        onClick = { onCommand("previous") },
                    ) {
                        SkipIcon(forward = false, color = palette.text, modifier = Modifier.size(14.dp))
                    }
                    TransportIconButton(
                        palette = palette,
                        emphasized = true,
                        onClick = { onCommand("toggle_play_pause") },
                    ) {
                        if (isPlaying) {
                            PauseIcon(color = palette.onAccent, modifier = Modifier.size(14.dp))
                        } else {
                            PlayIcon(color = palette.onAccent, modifier = Modifier.size(14.dp))
                        }
                    }
                    TransportIconButton(
                        palette = palette,
                        onClick = { onCommand("next") },
                    ) {
                        SkipIcon(forward = true, color = palette.text, modifier = Modifier.size(14.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun TransportIconButton(
    palette: AlpacaPalette,
    emphasized: Boolean = false,
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    Box(
        modifier =
            Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(if (emphasized) palette.accent else palette.card)
                .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        content()
    }
}

private fun peerSubtitle(peer: ConnectPeerVm): String {
    val track =
        when {
            peer.artist.isNotBlank() && peer.title.isNotBlank() -> "${peer.artist} — ${peer.title}"
            peer.title.isNotBlank() -> peer.title
            else -> ""
        }
    return when {
        peer.status == "playing" && track.isNotEmpty() -> track
        peer.status == "paused" && track.isNotEmpty() -> "Paused · $track"
        track.isNotEmpty() -> track
        else -> "${platformLabel(peer.platform)} · Ready"
    }
}

private fun platformLabel(platform: String): String =
    when (platform.lowercase()) {
        "macos" -> "macOS"
        "windows" -> "Windows"
        "linux" -> "Linux"
        "android" -> "Android"
        "ios" -> "iOS"
        else -> "Alpaca"
    }

// -- Pure-Compose vector glyphs (zero external icon dependencies, works on Android & iOS) --

@Composable
private fun DeviceGlyph(
    isDesktop: Boolean,
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val stroke = Stroke(width = size.minDimension * 0.09f, cap = StrokeCap.Round)
        if (isDesktop) {
            val w = size.width
            val h = size.height
            drawRoundRect(
                color = color,
                topLeft = Offset(w * 0.14f, h * 0.18f),
                size = Size(w * 0.72f, h * 0.50f),
                cornerRadius = CornerRadius(w * 0.08f, w * 0.08f),
                style = stroke,
            )
            drawLine(
                color = color,
                start = Offset(w * 0.06f, h * 0.80f),
                end = Offset(w * 0.94f, h * 0.80f),
                strokeWidth = stroke.width,
                cap = StrokeCap.Round,
            )
        } else {
            val w = size.width
            val h = size.height
            drawRoundRect(
                color = color,
                topLeft = Offset(w * 0.25f, h * 0.10f),
                size = Size(w * 0.50f, h * 0.80f),
                cornerRadius = CornerRadius(w * 0.12f, w * 0.12f),
                style = stroke,
            )
            drawLine(
                color = color,
                start = Offset(w * 0.42f, h * 0.78f),
                end = Offset(w * 0.58f, h * 0.78f),
                strokeWidth = stroke.width,
                cap = StrokeCap.Round,
            )
        }
    }
}

@Composable
private fun PlayIcon(
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val path =
            Path().apply {
                moveTo(size.width * 0.24f, size.height * 0.14f)
                lineTo(size.width * 0.86f, size.height * 0.50f)
                lineTo(size.width * 0.24f, size.height * 0.86f)
                close()
            }
        drawPath(path, color = color)
    }
}

@Composable
private fun PauseIcon(
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val barW = size.width * 0.24f
        val top = size.height * 0.16f
        val barH = size.height * 0.68f
        val r = CornerRadius(barW * 0.35f, barW * 0.35f)
        drawRoundRect(color, Offset(size.width * 0.20f, top), Size(barW, barH), r)
        drawRoundRect(color, Offset(size.width * 0.56f, top), Size(barW, barH), r)
    }
}

@Composable
private fun SkipIcon(
    forward: Boolean,
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val barW = size.width * 0.14f
        val top = size.height * 0.18f
        val h = size.height * 0.64f
        if (forward) {
            val tri =
                Path().apply {
                    moveTo(size.width * 0.14f, top)
                    lineTo(size.width * 0.68f, size.height * 0.50f)
                    lineTo(size.width * 0.14f, top + h)
                    close()
                }
            drawPath(tri, color = color)
            drawRoundRect(
                color,
                Offset(size.width * 0.72f, top),
                Size(barW, h),
                CornerRadius(barW * 0.4f, barW * 0.4f),
            )
        } else {
            drawRoundRect(
                color,
                Offset(size.width * 0.14f, top),
                Size(barW, h),
                CornerRadius(barW * 0.4f, barW * 0.4f),
            )
            val tri =
                Path().apply {
                    moveTo(size.width * 0.86f, top)
                    lineTo(size.width * 0.32f, size.height * 0.50f)
                    lineTo(size.width * 0.86f, top + h)
                    close()
                }
            drawPath(tri, color = color)
        }
    }
}

@Composable
private fun CloseIcon(
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val stroke = size.minDimension * 0.16f
        val pad = size.minDimension * 0.18f
        drawLine(color, Offset(pad, pad), Offset(size.width - pad, size.height - pad), stroke, StrokeCap.Round)
        drawLine(color, Offset(size.width - pad, pad), Offset(pad, size.height - pad), stroke, StrokeCap.Round)
    }
}

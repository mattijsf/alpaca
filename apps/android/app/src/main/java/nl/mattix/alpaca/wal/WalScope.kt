// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.playback.AudioTap
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.state.MeterHistory
import nl.mattix.alpaca.state.ScopeAnalysis
import nl.mattix.alpaca.state.ScopeFrame

/** Only drawing observes new frames. All views inspect the same instant, including while held. */
@Composable
internal fun WalScope(
    tap: AudioTap?,
    transport: Transport,
    track: String?,
    palette: AlpacaPalette,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val view = LocalView.current
    val prefs = remember(context) { context.getSharedPreferences(WalSettings.PREFS, Context.MODE_PRIVATE) }
    var mode by remember(prefs) {
        val name = prefs.getString(METER_VIEW, null)
        mutableStateOf(MeterView.entries.firstOrNull { it.name == name } ?: MeterView.Stereo)
    }
    val stopped = transport == Transport.Stopped
    var held by remember(tap, track, stopped) { mutableStateOf(false) }
    var cursor by remember(mode, track) { mutableStateOf<Offset?>(null) }
    var front by remember(tap, track, stopped) { mutableStateOf(ScopeFrame()) }
    val history = remember(tap, track, stopped) { MeterHistory() }
    LaunchedEffect(tap, track, transport, held) {
        if (tap == null || stopped) return@LaunchedEffect
        if (held || transport != Transport.Playing) {
            val captured = front
            if (captured.pendingMs > 0) {
                front = withContext(Dispatchers.Default) { ScopeAnalysis(tap).completeHeld(captured) }
            }
            return@LaunchedEffect
        }
        val analysis = withContext(Dispatchers.Default) { ScopeAnalysis(tap) }
        var back = ScopeFrame()
        val clock = MeterClock()
        var missed = 0L
        while (true) {
            val now = withFrameNanos { it }
            val fast = mode != MeterView.Spectrogram
            val elapsed = clock.step(now, fast)
            if (elapsed == 0L) continue
            // The worker publishes after this vsync. Aim for the next display interval.
            val hz = view.display?.refreshRate ?: 60f
            val presentAt = now + (1_000_000_000L / hz.coerceAtLeast(30f)).toLong()
            val previous = front
            if (withContext(Dispatchers.Default) { analysis.read(back, elapsed, previous, presentAt) }) {
                missed = 0
                if (back.pendingMs == 0L) history.append(back)
                front = back
                back = previous
            } else {
                missed += elapsed
                if (missed >= STALE_MS && front.sampleRate != 0) front = ScopeFrame()
            }
        }
    }
    val frozen = held || transport != Transport.Playing
    Column(modifier.background(palette.window)) {
        Box(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .clipToBounds()
                .clickable(
                    enabled = transport == Transport.Playing && tap != null,
                    onClickLabel = if (held) "Resume meters" else "Freeze meters",
                ) { if (front.sampleRate != 0) held = !held }
                .pointerInput(mode) {
                    detectDragGestures(
                        onDragEnd = { cursor = null },
                        onDragCancel = { cursor = null },
                    ) { change, _ -> cursor = change.position }
                }.drawWithCache {
                    val plot = MeterPlot(palette, size.width, size.height, density)
                    onDrawBehind {
                        plot.draw(drawContext.canvas.nativeCanvas, mode, front, history, frozen, cursor)
                    }
                },
        )
        MeterSelector(mode, palette) {
            mode = it
            prefs.edit().putString(METER_VIEW, it.name).apply()
        }
    }
}

@Composable
internal fun MeterSelector(
    mode: MeterView,
    palette: AlpacaPalette,
    select: (MeterView) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .selectableGroup()
            .drawBehind { drawLine(palette.edge, Offset.Zero, Offset(size.width, 0f), 1.dp.toPx()) },
    ) {
        for (view in MeterView.entries) {
            val active = view == mode
            Box(
                Modifier
                    .weight(if (view == MeterView.Spectrogram) 1.5f else 1f)
                    .height(44.dp)
                    .selectable(active, role = Role.Tab) { select(view) }
                    .drawBehind {
                        if (active) {
                            drawRect(palette.accent.copy(alpha = 0.075f))
                            drawLine(palette.accent, Offset.Zero, Offset(size.width, 0f), 3.dp.toPx())
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                BasicText(
                    view.name,
                    maxLines = 1,
                    style =
                        TextStyle(
                            color = if (active) palette.accent else palette.dim,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                        ),
                )
            }
        }
    }
}

private const val STALE_MS = 250L
private const val METER_VIEW = "meter_view"

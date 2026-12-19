// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.playback.PeakReading
import nl.mattix.alpaca.mobile.AlpacaLimiterTone
import nl.mattix.alpaca.mobile.AlpacaPeakLimiterCard
import nl.mattix.alpaca.mobile.LocalRackSkin
import nl.mattix.alpaca.state.Words
import nl.mattix.alpaca.ui.rememberWords
import java.util.Locale

/**
 * The peak limiter after the rack, delegating card layout to shared [AlpacaPeakLimiterCard]
 * in `mobile/shared-ui`.
 */
@Composable
internal fun LimiterCard(
    on: Boolean,
    onChange: (Boolean) -> Unit,
    peaks: () -> PeakReading,
    monitor: Boolean = true,
) {
    val words = rememberWords()
    var status by remember(on, words) { mutableStateOf(limiterStatus(on, PeakReading.NONE, 0, words)) }
    LaunchedEffect(peaks, on, words, monitor) {
        while (monitor) {
            // A timestamp alone should never invalidate the limiter while quiet.
            status = limiterStatus(on, peaks(), System.nanoTime(), words)
            delay(READ_EVERY_MS)
        }
        status = limiterStatus(on, PeakReading.NONE, 0, words)
    }
    LocalRackSkin.current?.let { skin ->
        val title = stringResource(R.string.prefs_limiter_title)
        Row(Modifier.fillMaxWidth().padding(vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
            RackPower(title, on, onChange)
            Text(title, fontSize = 14.sp, color = skin.palette.text)
            Text(status.line, Modifier.padding(start = 12.dp), fontSize = 11.sp, color = skin.palette.dim)
        }
        return
    }
    AlpacaPeakLimiterCard(
        title = stringResource(R.string.prefs_limiter_title),
        statusText = status.line,
        tone = status.tone,
        on = on,
        onToggle = onChange,
    )
}

internal typealias LimiterTone = AlpacaLimiterTone

internal data class LimiterStatus(
    val line: String,
    val tone: LimiterTone,
)

/**
 * The card's one line, from the switch and the last reading. A clip counts as "just now" for
 * [RECENT_NS].
 */
internal fun limiterStatus(
    on: Boolean,
    reading: PeakReading,
    nowNanos: Long,
    words: Words,
): LimiterStatus {
    val clippedRecently = reading.clippedAtNanos != 0L && nowNanos - reading.clippedAtNanos < RECENT_NS
    return when {
        clippedRecently -> {
            LimiterStatus(
                words.get(if (on) R.string.prefs_limiter_clipped else R.string.prefs_limiter_clipped_off),
                LimiterTone.CLIPPING,
            )
        }

        on && reading.holdingDb < -HOLDING_SHOWN_DB -> {
            val db = String.format(Locale.ROOT, "%.1f", reading.holdingDb).replace('-', '−')
            LimiterStatus(words.get(R.string.prefs_limiter_holding, db), LimiterTone.HOLDING)
        }

        on -> {
            LimiterStatus(words.get(R.string.prefs_limiter_quiet), LimiterTone.QUIET)
        }

        else -> {
            LimiterStatus(words.get(R.string.prefs_limiter_off), LimiterTone.QUIET)
        }
    }
}

private const val READ_EVERY_MS = 150L
private const val RECENT_NS = 2_000_000_000L

/** Gain reduction below this many dB is not shown. */
private const val HOLDING_SHOWN_DB = 0.1f

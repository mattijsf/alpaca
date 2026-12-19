// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.state.MeterHistory
import nl.mattix.alpaca.state.MeterReading
import nl.mattix.alpaca.state.ScopeFrame
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

internal enum class MeterView { Stereo, Levels, Scope, Spectrogram }

/** Layout uses a uniform logical scale. Glyphs, graticules and traces are drawn on the device canvas. */
internal class MeterPlot(
    palette: AlpacaPalette,
    width: Float,
    height: Float,
    density: Float,
) {
    private val unit = minOf(density, width / 400f, height / 158f).coerceAtLeast(0.01f)
    private val w = width / unit
    private val h = height / unit
    private val ink = palette.text.toArgb()
    private val accent = palette.accent.toArgb()
    private val dim = palette.dim.toArgb()
    private val ground = palette.window.toArgb()
    private val grid = palette.dim.copy(alpha = 0.19f).toArgb()
    private val tick = palette.dim.copy(alpha = 0.48f).toArgb()
    private val mint = if (palette.window.luminance() < 0.5f) 0xff81ebce.toInt() else 0xff006857.toInt()
    private val warning = 0xfffa695b.toInt()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Typeface.MONOSPACE }

    // A non-antialiased hairline takes the batched point path in HWUI. Wider strokes
    // expand each of the 8192 samples to separate geometry.
    private val dots = Paint(0).apply { color = mint }
    private val path = Path()
    private val scope by lazy { ScopePlot(palette, width, height, density) }
    private val heat by lazy { Spectrogram(palette) }
    private val ticks =
        FloatArray(72 * 4).apply {
            for (i in 0 until 72) {
                val a = i * PI / 36
                val radius = if (i % 9 == 0) 0.94f else 0.975f
                this[4 * i] = cos(a).toFloat() * radius
                this[4 * i + 1] = sin(a).toFloat() * radius
                this[4 * i + 2] = cos(a).toFloat()
                this[4 * i + 3] = sin(a).toFloat()
            }
        }

    fun draw(
        canvas: Canvas,
        mode: MeterView,
        frame: ScopeFrame,
        history: MeterHistory,
        held: Boolean,
        cursor: Offset?,
    ) {
        if (mode == MeterView.Scope) {
            scope.draw(canvas, frame, held, cursor?.x)
            return
        }
        val save = canvas.save()
        canvas.scale(unit, unit)
        fill(canvas, 0f, 0f, w, h, ground)
        val state =
            when {
                frame.sampleRate == 0 -> "NO SIGNAL"
                held -> "HOLD"
                else -> "LIVE"
            }
        val color = if (held) accent else mint
        val title =
            when (mode) {
                MeterView.Stereo -> {
                    "STEREO FIELD"
                }

                MeterView.Levels -> {
                    when {
                        frame.sampleRate == 0 -> "OUTPUT"
                        frame.meter.stereo -> "OUTPUT  L / R"
                        else -> "OUTPUT  MONO"
                    }
                }

                else -> {
                    "SPECTROGRAM  ·  MONO"
                }
            }
        label(canvas, title, 12f, 20f, ink, 13f)
        if (frame.sampleRate > 0) {
            val span = (frame.levelSamples * 1000f / frame.sampleRate).roundToInt()
            val info = if (mode == MeterView.Spectrogram) "${frame.sampleRate} Hz" else "$span ms"
            label(canvas, info, w - 76f, 20f, dim, 12f, Paint.Align.RIGHT)
        }
        label(canvas, state, w - 12f, 20f, color, 12f, Paint.Align.RIGHT)
        when (mode) {
            MeterView.Stereo -> stereo(canvas, frame)
            MeterView.Levels -> levels(canvas, frame.meter, history, cursor?.x?.div(unit))
            MeterView.Spectrogram -> heat.draw(canvas, w, h, frame, history, cursor?.div(unit))
            MeterView.Scope -> Unit
        }
        canvas.restoreToCount(save)
    }

    private fun stereo(
        c: Canvas,
        frame: ScopeFrame,
    ) {
        val m = frame.meter
        val available = m.stereo
        val compact = h < 225f
        val bottom = h - if (compact) 40f else 64f
        val top = 29f
        val cx = (w - 136f) / 2f
        val cy = (bottom + top) / 2
        val r = minOf(cx - 24f, (bottom - top) / 2 - 12f)
        val x = cx * 2 + 5f
        phaseGrid(c, cx, cy, r)
        if (available) field(c, m, cx, cy, r)
        line(c, x - 11f, top + 5f, x - 11f, bottom - 4f, grid)
        val row = (bottom - top) / if (compact) 2f else 3f
        val big = minOf(25f, row * 0.42f)
        val left = if (available) db(m.leftRms) else "—"
        val right = if (available) db(m.rightRms) else "—"
        val y = top + row * 0.37f
        label(c, "L  RMS  dBFS", x, y, dim)
        label(c, left, x - 1f, y + big + 2f, mint, big)
        label(c, "R  RMS  dBFS", x, y + row, dim)
        label(c, right, x - 1f, y + row + big + 2f, mint, big)
        if (!compact) {
            val delta = m.rightRms - m.leftRms
            val balance =
                when {
                    !available || m.peak <= ScopeFrame.FLOOR -> "—"
                    m.rightRms <= ScopeFrame.FLOOR -> "L only"
                    m.leftRms <= ScopeFrame.FLOOR -> "R only"
                    abs(delta) < 0.1f -> "Center"
                    delta > 0f -> "R ${db(delta)}"
                    else -> "L ${db(-delta)}"
                }
            label(c, "BALANCE  dB", x, y + row * 2, dim)
            label(c, balance, x, y + row * 2 + big, ink, minOf(big, 20f))
        }
        correlation(c, frame, bottom, compact)
    }

    private fun correlation(
        c: Canvas,
        frame: ScopeFrame,
        bottom: Float,
        compact: Boolean,
    ) {
        val value = frame.meter.correlation
        val danger = value < -0.1f
        val color = if (danger) warning else mint
        val caption =
            when {
                !frame.meter.stereo && frame.sampleRate > 0 -> "Stereo unavailable"
                danger -> "Mono loss risk"
                else -> "Correlation"
            }
        val text = if (value.isNaN()) "—" else signed(value)
        label(c, caption, 12f, bottom + 19f, if (danger) warning else ink, 13f)
        label(c, text, w - 12f, bottom + 20f, color, 17f, Paint.Align.RIGHT)
        val bar = bottom + 30f
        val mid = w / 2
        val pos = mid + (mid - 16) * value
        fill(c, 16f, bar - 2f, w - 16f, bar + 2f, grid)
        for (i in -10..10) {
            val tickX = mid + (mid - 16f) * i / 10
            val tickH = if (i % 5 == 0) 5f else 2f
            line(c, tickX, bar - tickH, tickX, bar + tickH, tick)
        }
        if (value.isFinite()) {
            fill(c, minOf(mid, pos), bar - 2, maxOf(mid, pos), bar + 2, color)
            fill(c, pos - 1.5f, bar - 7, pos + 1.5f, bar + 7, ink)
        }
        if (!compact) {
            label(c, "−1  Opposite", 12f, bar + 21, dim)
            label(c, "0", mid, bar + 21, dim, align = Paint.Align.CENTER)
            label(c, "Aligned  +1", w - 12f, bar + 21, dim, align = Paint.Align.RIGHT)
        }
    }

    private fun phaseGrid(
        c: Canvas,
        x: Float,
        y: Float,
        r: Float,
    ) {
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 0.8f
        paint.color = grid
        for (i in 1..4) c.drawCircle(x, y, r * i / 4f, paint)
        val diag = r * 0.707107f
        line(c, x - diag, y - diag, x + diag, y + diag, tick)
        line(c, x + diag, y - diag, x - diag, y + diag, tick)
        line(c, x - r, y, x + r, y, grid)
        line(c, x, y - r, x, y + r, grid)
        val save = c.save()
        c.translate(x, y)
        c.scale(r, r)
        paint.strokeWidth = 1f / r
        paint.color = tick
        c.drawLines(ticks, paint)
        c.restoreToCount(save)
        label(c, "L", x - diag - 10, y - diag - 4, ink, 13f, Paint.Align.CENTER)
        label(c, "R", x + diag + 10, y - diag - 4, ink, 13f, Paint.Align.CENTER)
        label(c, "M", x, y - r - 5, dim, 11f, Paint.Align.CENTER)
        label(c, "S", x + r + 8, y + 4, dim, 11f, Paint.Align.CENTER)
    }

    private fun field(
        c: Canvas,
        m: MeterReading,
        x: Float,
        y: Float,
        r: Float,
    ) {
        if (m.fieldPeak <= ScopeFrame.FLOOR) return
        val save = c.save()
        c.translate(x, y)
        // Scale both axes equally. The frame peak bounds sqrt(mid² + side²).
        val scale = r * 0.96f / 10f.pow(m.fieldPeak / 20f)
        c.scale(scale, scale)
        // A 2×2 physical-pixel spot keeps the trace visible on dense screens.
        if (unit >= 1.75f) {
            val pixel = 1f / (scale * unit)
            c.translate(-pixel / 2, -pixel / 2)
            drawDots(c, m.field)
            c.translate(pixel, 0f)
            drawDots(c, m.field)
            c.translate(0f, pixel)
            drawDots(c, m.field)
            c.translate(-pixel, 0f)
        }
        drawDots(c, m.field)
        c.restoreToCount(save)
    }

    private fun drawDots(
        c: Canvas,
        points: FloatArray,
    ) {
        val count = points.size / 8
        for (i in 0..7) {
            dots.alpha = FIELD_ALPHA[i]
            c.drawPoints(points, i * count, count, dots)
        }
    }

    private fun levels(
        c: Canvas,
        m: MeterReading,
        history: MeterHistory,
        cursor: Float?,
    ) {
        val compact = h < 242f
        val y = if (compact) 50f else 62f
        val gap = if (compact) 20f else 28f
        val start = 32f
        val end = w - 112f
        for (d in DB_TICKS) {
            val x = end - d * (end - start) / RANGE
            label(c, if (d == 0) "0" else "−$d", x, y - 14, dim, 10.5f, Paint.Align.CENTER)
        }
        label(c, "RMS", w - 86f, y - 14f, mint, 11f, Paint.Align.CENTER)
        label(c, "PEAK", w - 36f, y - 14f, accent, 11f, Paint.Align.CENTER)
        channel(c, if (m.stereo) "L" else "M", y, m.leftRms, m.leftPeak)
        if (m.stereo) channel(c, "R", y + gap, m.rightRms, m.rightPeak)
        val row = y + gap + if (compact) 25f else 34f
        label(c, "Crest  ${db(m.crest)} dB", 12f, row, ink, 12.5f)
        label(c, "Limiter  ${db(m.gainDb)} dB", w / 2f + 2f, row, ink, 12.5f, Paint.Align.CENTER)
        label(c, "CLIP", w - 12f, row, if (m.clipped) warning else tick, 13f, Paint.Align.RIGHT)
        if (compact) {
            label(c, "Sample levels  ·  dBFS", 12f, row + 26f, dim)
            return
        }
        val top = row + 45f
        val bottom = h - 26f
        val right = w - 16f
        val span = right - start
        for (i in 0..4) {
            val pos = top + i * (bottom - top) / 4f
            line(c, start, pos, right, pos, grid)
            label(c, if (i == 0) "0" else "−${i * 12}", start - 5, pos + 4, dim, 11f, Paint.Align.RIGHT)
        }
        for (i in 0..5) {
            val pos = start + i * span / 5
            line(c, pos, top, pos, bottom, grid)
            val text = if (i == 5) "now" else "−${10 - 2 * i}s"
            label(c, text, pos, bottom + 17f, dim, 11f, Paint.Align.CENTER)
        }
        val step = span / (MeterHistory.ROWS - 1)
        historyTrace(c, history, history.peak, top, bottom, right, step, accent)
        historyTrace(c, history, history.rms, top, bottom, right, step, mint)
        val age = cursor?.let { ((right - it) / step).roundToInt().coerceIn(0, MeterHistory.ROWS - 1) }
        if (age != null && age < history.size) {
            val x = right - step * age
            line(c, x, top, x, bottom, ink)
            val index = history.row(age)
            label(c, "−${age * MeterHistory.STEP_MS} ms", start, top - 13, ink)
            label(
                c,
                "RMS ${db(history.rms[index])}    PK ${db(history.peak[index])} dBFS",
                right,
                top - 13,
                ink,
                12f,
                Paint.Align.RIGHT,
            )
        } else {
            label(c, "OUTPUT HISTORY", start, top - 13, dim)
            label(c, "dBFS", right, top - 13, dim, align = Paint.Align.RIGHT)
        }
    }

    private fun channel(
        c: Canvas,
        name: String,
        y: Float,
        rms: Float,
        peak: Float,
    ) {
        val span = w - 144f
        val x = w - 112f
        label(c, name, 12f, y + 5, ink, 14f)
        fill(c, 32f, y - 6, x, y + 6, grid)
        val p = x + peak.coerceIn(-RANGE, 0f) * span / RANGE
        val r = x + rms.coerceIn(-RANGE, 0f) * span / RANGE
        fill(c, 32f, y - 6, p, y + 6, tick)
        fill(c, 32f, y - 6, r, y + 6, mint)
        for (i in 1 until 60) line(c, x - span * i / 60, y - 6, x - span * i / 60, y + 6, ground)
        if (peak >= -RANGE) fill(c, p - 2, y - 8, p + 1, y + 8, accent)
        label(c, db(rms), w - 65f, y + 5, mint, 14f, Paint.Align.RIGHT)
        label(c, db(peak), w - 12f, y + 5, accent, 14f, Paint.Align.RIGHT)
    }

    private fun historyTrace(
        c: Canvas,
        history: MeterHistory,
        values: FloatArray,
        top: Float,
        bottom: Float,
        right: Float,
        step: Float,
        color: Int,
    ) {
        path.rewind()
        for (age in 0 until history.size) {
            val v = values[history.row(age)].coerceIn(-48f, 0f)
            val y = top - v / 48f * (bottom - top)
            if (age == 0) path.moveTo(right, y) else path.lineTo(right - age * step, y)
        }
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 1.45f
        paint.color = color
        c.drawPath(path, paint)
    }

    private fun line(
        c: Canvas,
        x: Float,
        y: Float,
        end: Float,
        bottom: Float,
        color: Int,
    ) {
        paint.color = color
        paint.strokeWidth = 0.85f
        c.drawLine(x, y, end, bottom, paint)
    }

    private fun fill(
        c: Canvas,
        x: Float,
        y: Float,
        end: Float,
        bottom: Float,
        color: Int,
    ) {
        paint.color = color
        paint.style = Paint.Style.FILL
        c.drawRect(x, y, end, bottom, paint)
    }

    private fun label(
        c: Canvas,
        text: String,
        x: Float,
        baseline: Float,
        color: Int,
        size: Float = 12f,
        align: Paint.Align = Paint.Align.LEFT,
    ) {
        paint.color = color
        paint.style = Paint.Style.FILL
        paint.textAlign = align
        paint.textSize = size
        c.drawText(text, x, baseline, paint)
    }

    private fun db(value: Float): String =
        when {
            !value.isFinite() -> "—"
            value <= ScopeFrame.FLOOR -> "−∞"
            else -> ((value * 10).roundToInt() / 10f).toString()
        }

    private fun signed(value: Float): String {
        val hundredths = (abs(value) * 100f).roundToInt()
        val sign = if (value < 0f) "−" else "+"
        return "$sign${hundredths / 100}.${hundredths / 10 % 10}${hundredths % 10}"
    }

    private companion object {
        // Keep all 8192 pairs, with the brightest trace on the newest block.
        val FIELD_ALPHA = intArrayOf(2, 4, 7, 13, 24, 49, 100, 225)
        const val RANGE = 60f
        val DB_TICKS = intArrayOf(60, 48, 36, 24, 12, 6, 0)
    }
}

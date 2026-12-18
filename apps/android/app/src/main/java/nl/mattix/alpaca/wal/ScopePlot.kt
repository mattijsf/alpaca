// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.graphics.Typeface
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.state.ScopeAnalysis
import nl.mattix.alpaca.state.ScopeFrame
import kotlin.math.log10
import kotlin.math.roundToInt

/** Sized in display pixels. Reuse the paths, text paint and fill gradient between frames. */
internal class ScopePlot(
    private val palette: AlpacaPalette,
    private val width: Float,
    private val height: Float,
    density: Float,
) {
    private val unit = minOf(density, width / 395f, height / 145f)
    private val left = 32 * unit
    private val right = width - 18 * unit
    private val span = right - left
    private val bottom = height - 23 * unit
    private val split = if (height < 262 * unit) 0f else height * 0.435f
    private val top = split + 36 * unit
    private val accent = palette.accent.toArgb()
    private val ink = palette.text.toArgb()
    private val dim = palette.dim.toArgb()
    private val wave = if (palette.window.luminance() < 0.5f) 0xff88e4cc.toInt() else ink
    private val paint =
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.NORMAL)
            strokeJoin = Paint.Join.ROUND
        }
    private val path = Path()
    private val shade =
        LinearGradient(
            0f,
            top,
            0f,
            bottom,
            palette.accent.copy(alpha = 0.46f).toArgb(),
            palette.accent.copy(alpha = 0.03f).toArgb(),
            Shader.TileMode.CLAMP,
        )

    fun draw(
        canvas: Canvas,
        frame: ScopeFrame,
        held: Boolean,
        cursor: Float?,
    ) {
        paint.style = Paint.Style.FILL
        paint.color = palette.window.toArgb()
        canvas.drawRect(0f, 0f, width, height, paint)
        if (split > 0) waveform(canvas, frame)
        text(canvas, "SPECTRUM", 10 * unit, split + 19 * unit, ink)
        val column = cursor?.let { (((it - left) / span).coerceIn(0f, 1f) * frame.db.lastIndex).roundToInt() }
        val value =
            when {
                column != null -> "${frame.frequency(column).roundToInt()} Hz   ${db(frame.db[column])} dBFS"
                frame.sampleRate == 0 -> "NO SIGNAL"
                else -> "FFT ${ScopeAnalysis.N}   ${frame.sampleRate} Hz   ${if (held) "HOLD" else "LIVE"}"
            }
        text(canvas, value, right, split + 19 * unit, accent, Paint.Align.RIGHT)
        spectrumGrid(canvas)
        trace(canvas, frame.hold, top, bottom, palette.dim.copy(alpha = 0.64f).toArgb(), 0.9f)
        trace(canvas, frame.db, top, bottom, accent, 1.6f)
        path.lineTo(right, bottom)
        path.lineTo(left, bottom)
        path.close()
        paint.style = Paint.Style.FILL
        paint.shader = shade
        canvas.drawPath(path, paint)
        paint.shader = null
        if (column != null) {
            val x = left + span * column / frame.db.lastIndex
            paint.color = ink
            paint.strokeWidth = unit
            canvas.drawLine(x, top, x, bottom, paint)
            canvas.drawCircle(x, y(frame.db[column], top, bottom), 3 * unit, paint)
        }
    }

    private fun waveform(
        canvas: Canvas,
        frame: ScopeFrame,
    ) {
        val high = 34 * unit
        val low = split - 24 * unit
        text(canvas, "MONO  ·  ${frame.spanMs} ms", 10 * unit, 18 * unit, ink)
        val levels = "PK ${db(frame.peak)}   RMS ${db(frame.rms)} dBFS"
        text(canvas, levels, right, 18 * unit, wave, Paint.Align.RIGHT)
        for (i in 0..4) {
            val pos = high + (low - high) * i / 4f
            line(canvas, left, pos, right, pos, i == 2)
            if (i % 2 == 0) text(canvas, WAVE_SCALE[i / 2], left - 6 * unit, pos + 4 * unit, dim, Paint.Align.RIGHT)
        }
        for (i in 0..10) {
            val pos = left + span * i / 10f
            line(canvas, pos, high, pos, low)
            if (i % 5 == 0) text(canvas, (i * frame.spanMs / 10).toString(), pos, low + 15 * unit, dim, Paint.Align.CENTER)
        }
        trace(canvas, frame.wave, high, low, wave, 1.35f)
    }

    private fun spectrumGrid(canvas: Canvas) {
        for (i in 0..6) {
            val pos = top + (bottom - top) * i / 6f
            line(canvas, left, pos, right, pos)
            text(canvas, DB_SCALE[i], left - 6 * unit, pos + 4 * unit, dim, Paint.Align.RIGHT)
        }
        for (i in FrequencyAxis.HZ.indices) {
            val pos = left + span * FrequencyAxis.HZ[i]
            line(canvas, pos, top, pos, bottom)
            text(canvas, FrequencyAxis.HZ_LABELS[i], pos, bottom + 16 * unit, dim, Paint.Align.CENTER)
        }
    }

    private fun trace(
        canvas: Canvas,
        values: FloatArray,
        high: Float,
        low: Float,
        color: Int,
        weight: Float,
    ) {
        path.rewind()
        val pcm = values.size == ScopeFrame.WAVE_POINTS
        for (i in values.indices) {
            val level = if (pcm) (values[i] - 1f) * (-ScopeFrame.FLOOR / 2f) else values[i]
            val x = left + span * i / values.lastIndex
            val point = y(level, high, low)
            if (i == 0) path.moveTo(x, point) else path.lineTo(x, point)
        }
        paint.color = color
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = unit * weight
        canvas.drawPath(path, paint)
    }

    private fun y(
        level: Float,
        high: Float,
        low: Float,
    ) = high + (low - high) * (level / ScopeFrame.FLOOR).coerceIn(0f, 1f)

    private fun line(
        canvas: Canvas,
        x: Float,
        y: Float,
        endX: Float,
        endY: Float,
        major: Boolean = false,
    ) {
        paint.color = palette.dim.copy(alpha = if (major) 0.55f else 0.19f).toArgb()
        paint.strokeWidth = 0.75f * unit
        canvas.drawLine(x, y, endX, endY, paint)
    }

    private fun text(
        canvas: Canvas,
        value: String,
        x: Float,
        y: Float,
        color: Int,
        align: Paint.Align = Paint.Align.LEFT,
    ) {
        paint.style = Paint.Style.FILL
        paint.color = color
        paint.textSize = (if (color == dim) 10.5f else 12f) * unit
        paint.textAlign = align
        canvas.drawText(value, x, y, paint)
    }

    private fun db(value: Float): String = if (value <= ScopeFrame.FLOOR) "−∞" else ((value * 10).roundToInt() / 10f).toString()

    private companion object {
        val WAVE_SCALE = listOf("+1", "0", "−1")
        val DB_SCALE = listOf("0", "−15", "−30", "−45", "−60", "−75", "−90")
    }
}

internal object FrequencyAxis {
    val HZ =
        floatArrayOf(20f, 50f, 100f, 200f, 500f, 1000f, 2000f, 5000f, 10000f, 20000f).apply {
            for (i in indices) this[i] = log10(this[i] / ScopeFrame.LOW_HZ) / log10(ScopeFrame.RATIO)
        }
    val HZ_LABELS = listOf("20", "50", "100", "200", "500", "1k", "2k", "5k", "10k", "20k")
}

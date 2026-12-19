// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import nl.mattix.alpaca.mobile.AlpacaPalette
import nl.mattix.alpaca.state.MeterHistory
import nl.mattix.alpaca.state.ScopeFrame
import kotlin.math.roundToInt

/** Newest time slice at the bottom. Update just the incoming scanline and draw across the wrap. */
internal class Spectrogram(
    palette: AlpacaPalette,
) {
    private val colors =
        listOf(
            palette.window,
            Color(0xff142638),
            Color(0xff21516b),
            Color(0xff3bb399),
            Color(0xffa4edc8),
            palette.accent,
            Color(0xfffff1cb),
        )
    private val ramp =
        IntArray(181) {
            val x = it * (colors.size - 1) / 180f
            val low = minOf(x.toInt(), colors.size - 2)
            lerp(colors[low], colors[low + 1], x - low).toArgb()
        }
    private val paint =
        Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
            typeface = Typeface.MONOSPACE
            textSize = 11f
        }
    private val dim = palette.dim.toArgb()
    private val ink = palette.text.toArgb()
    private val grid = palette.text.copy(alpha = 0.13f).toArgb()
    private val bitmap = Bitmap.createBitmap(ScopeFrame.COLUMNS, MeterHistory.ROWS, Bitmap.Config.ARGB_8888)
    private val scan = IntArray(ScopeFrame.COLUMNS)
    private val src = Rect()
    private val dst = RectF()
    private var last: MeterHistory? = null
    private var sequence = 0L

    private fun update(history: MeterHistory) {
        if (last !== history) {
            last = history
            sequence = 0L
        }
        val count = minOf(history.size.toLong(), history.sequence - sequence).toInt()
        for (i in 0 until count) {
            val row = history.row(i)
            val levels = history.bins[row]
            for (b in scan.indices) scan[b] = ramp[levels[b].toInt() and 0xff]
            bitmap.setPixels(scan, 0, scan.size, 0, row, scan.size, 1)
        }
        sequence = history.sequence
    }

    fun draw(
        canvas: Canvas,
        width: Float,
        height: Float,
        frame: ScopeFrame,
        history: MeterHistory,
        cursor: Offset?,
    ) {
        val left = 38f
        val right = width - 18f
        val top = 52f
        val bottom = height - 23f
        val span = right - left
        val step = (bottom - top) / MeterHistory.ROWS
        update(history)
        val stop = history.row(0) + 1
        val recent = minOf(stop, history.size)
        val older = history.size - recent
        paint.color = ink
        if (recent > 0) {
            src.set(0, stop - recent, bitmap.width, stop)
            dst.set(left, bottom - recent * step, right, bottom)
            canvas.drawBitmap(bitmap, src, dst, paint)
        }
        if (older > 0) {
            src.set(0, bitmap.height - older, bitmap.width, bitmap.height)
            dst.set(left, bottom - history.size * step, right, bottom - recent * step)
            canvas.drawBitmap(bitmap, src, dst, paint)
        }
        paint.strokeWidth = 0.7f
        paint.textAlign = Paint.Align.RIGHT
        for (i in 0..5) {
            val y = bottom - (bottom - top) * i / 5
            paint.color = grid
            canvas.drawLine(left, y, right, y, paint)
            paint.color = dim
            canvas.drawText(if (i == 0) "now" else "−${i * 2}s", left - 6, y + 4f, paint)
        }
        paint.textAlign = Paint.Align.CENTER
        for (i in FrequencyAxis.HZ.indices) {
            val x = left + span * FrequencyAxis.HZ[i]
            paint.color = grid
            canvas.drawLine(x, top, x, bottom, paint)
            paint.color = dim
            canvas.drawText(FrequencyAxis.HZ_LABELS[i], x, bottom + 16f, paint)
        }
        if (cursor != null && history.size > 0) {
            val column = (((cursor.x - left) / span).coerceIn(0f, 1f) * (bitmap.width - 1)).roundToInt()
            val age = ((bottom - cursor.y) / step).toInt().coerceIn(0, history.size - 1)
            val x = left + span * column / (bitmap.width - 1)
            val y = bottom - step * (age + 0.5f)
            paint.color = ink
            canvas.drawLine(x, top, x, bottom, paint)
            canvas.drawLine(left, y, right, y, paint)
            val time = if (age == 0) "now" else "−${age * MeterHistory.STEP_MS} ms"
            val level = history.level(age, column)
            val value = if (level <= ScopeFrame.FLOOR) "≤−90" else level.toString()
            val text = "$time     ${frame.frequency(column).roundToInt()} Hz     $value dBFS"
            canvas.drawText(text, width / 2, 41f, paint)
        } else {
            paint.textAlign = Paint.Align.LEFT
            canvas.drawText("−90", left, 41f, paint)
            val dx = (span - 84) / ramp.size
            for (i in ramp.indices) {
                val x = left + 28 + dx * i
                paint.color = ramp[i]
                canvas.drawRect(x, 34f, x + dx + 0.5f, 40f, paint)
            }
            paint.textAlign = Paint.Align.RIGHT
            paint.color = dim
            canvas.drawText("0 dBFS", right, 41f, paint)
        }
    }
}

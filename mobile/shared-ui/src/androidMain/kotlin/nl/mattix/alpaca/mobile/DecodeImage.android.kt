// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap

actual fun decodeImageBitmap(bytes: ByteArray): ImageBitmap? =
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()

actual fun bgraToImageBitmap(
    bgra: ByteArray,
    width: Int,
    height: Int,
): ImageBitmap? {
    if (width <= 0 || height <= 0 || bgra.size < width * height * 4) return null
    val pixels = IntArray(width * height)
    var i = 0
    var p = 0
    while (p < pixels.size) {
        val b = bgra[i].toInt() and 0xFF
        val g = bgra[i + 1].toInt() and 0xFF
        val r = bgra[i + 2].toInt() and 0xFF
        val a = bgra[i + 3].toInt() and 0xFF
        pixels[p++] = (a shl 24) or (r shl 16) or (g shl 8) or b
        i += 4
    }
    return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

actual fun argbToImageBitmap(
    argb: IntArray,
    width: Int,
    height: Int,
): ImageBitmap? {
    if (width <= 0 || height <= 0 || argb.size < width * height) return null
    return Bitmap.createBitmap(argb, width, height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

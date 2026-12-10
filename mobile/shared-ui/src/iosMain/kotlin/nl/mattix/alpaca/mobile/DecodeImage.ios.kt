// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import org.jetbrains.skia.ColorAlphaType
import org.jetbrains.skia.ColorType
import org.jetbrains.skia.Image
import org.jetbrains.skia.ImageInfo

actual fun decodeImageBitmap(bytes: ByteArray): ImageBitmap? =
    runCatching { Image.makeFromEncoded(bytes).toComposeImageBitmap() }.getOrNull()

actual fun bgraToImageBitmap(
    bgra: ByteArray,
    width: Int,
    height: Int,
): ImageBitmap? {
    if (width <= 0 || height <= 0 || bgra.size < width * height * 4) return null
    return runCatching {
        val info = ImageInfo(width, height, ColorType.BGRA_8888, ColorAlphaType.PREMUL)
        Image.makeRaster(info, bgra, width * 4).toComposeImageBitmap()
    }.getOrNull()
}

actual fun argbToImageBitmap(
    argb: IntArray,
    width: Int,
    height: Int,
): ImageBitmap? {
    val count = width * height
    if (width <= 0 || height <= 0 || argb.size < count) return null
    val bytes = ByteArray(count * 4)
    var j = 0
    for (i in 0 until count) {
        val c = argb[i]
        bytes[j] = (c and 0xFF).toByte()
        bytes[j + 1] = ((c ushr 8) and 0xFF).toByte()
        bytes[j + 2] = ((c ushr 16) and 0xFF).toByte()
        bytes[j + 3] = ((c ushr 24) and 0xFF).toByte()
        j += 4
    }
    return runCatching {
        val info = ImageInfo(width, height, ColorType.BGRA_8888, ColorAlphaType.OPAQUE)
        Image.makeRaster(info, bytes, width * 4).toComposeImageBitmap()
    }.getOrNull()
}

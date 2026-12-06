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

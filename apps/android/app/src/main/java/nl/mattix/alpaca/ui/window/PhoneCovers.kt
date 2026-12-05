// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.util.Log
import android.util.Size
import nl.mattix.alpaca.core.shared.CoverWanted
import nl.mattix.alpaca.state.BuiltinSourceRegistry
import java.io.Closeable
import java.io.IOException
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Reads the covers the library screen wants from the phone's media index, on a thread of
 * its own: the picture a track carries, as small as the screen shows it. What was read goes
 * to [done] on that thread, null for a track with none; [letGo] gets what was let go unread,
 * the oldest when more wait than a screen shows.
 */
class PhoneCovers(
    context: Context,
    private val done: (CoverWanted, Bitmap?) -> Unit,
    private val letGo: (CoverWanted) -> Unit,
) : Closeable {
    private val context = context.applicationContext
    private val resolver: ContentResolver = this.context.contentResolver
    private val thread: ExecutorService = Executors.newSingleThreadExecutor { Thread(it, "library covers") }
    private val waiting = ArrayDeque<CoverWanted>()

    /** Reads [wanted] as well: the one wanted last first, as it is the likeliest in sight. */
    fun want(wanted: List<CoverWanted>) {
        if (wanted.isEmpty()) return
        val dropped =
            synchronized(waiting) {
                waiting.addAll(wanted)
                List((waiting.size - WAITING).coerceAtLeast(0)) { waiting.removeFirst() }
            }
        dropped.forEach(letGo)
        repeat(wanted.size) { thread.execute(::readOne) }
    }

    private fun readOne() {
        val next = synchronized(waiting) { waiting.removeLastOrNull() } ?: return
        val extra = BuiltinSourceRegistry.added.firstOrNull { next.location.startsWith("${it.scheme}:") }
        val bitmap =
            if (extra != null) {
                val id = next.location.removePrefix("${extra.scheme}:")
                extra.cover(id)?.let { decodeSampled(it, next.side) }
            } else {
                read(Uri.parse(next.location), next.side)
            }
        done(next, bitmap)
    }

    /** The picture of the track at [track], at least [side] pixels a side where it is that large; null for none. */
    private fun read(
        track: Uri,
        side: Int,
    ): Bitmap? =
        try {
            val read =
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    resolver.loadThumbnail(track, Size(side, side), null)
                } else {
                    carried(track, side)
                }
            // the pixels are read back on the CPU
            read?.takeIf { it.config == Bitmap.Config.ARGB_8888 } ?: read?.copy(Bitmap.Config.ARGB_8888, false)
        } catch (none: IOException) {
            Log.d(TAG, "no cover for $track", none)
            null
        } catch (refused: SecurityException) {
            Log.i(TAG, "music access went away", refused)
            null
        }

    /** Before Android 10: the picture the file carries, decoded no larger than needed. */
    private fun carried(
        track: Uri,
        side: Int,
    ): Bitmap? {
        val retriever = MediaMetadataRetriever()
        val bytes =
            try {
                retriever.setDataSource(context, track)
                retriever.embeddedPicture
            } catch (unreadable: IllegalArgumentException) {
                Log.d(TAG, "cannot read $track", unreadable)
                null
            } finally {
                retriever.release()
            }
        if (bytes == null) return null
        return decodeSampled(bytes, side)
    }

    private fun decodeSampled(
        bytes: ByteArray,
        side: Int,
    ): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= side && bounds.outHeight / (sample * 2) >= side) sample *= 2
        val decoded = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
        return decoded?.takeIf { it.config == Bitmap.Config.ARGB_8888 } ?: decoded?.copy(Bitmap.Config.ARGB_8888, false)
    }

    override fun close() {
        thread.shutdownNow()
    }

    private companion object {
        const val TAG = "PhoneCovers"

        /** How many covers wait to be read at most: a list scrolled fast asks for more than it goes on to show. */
        const val WAITING = 32
    }
}

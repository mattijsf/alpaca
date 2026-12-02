// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import android.graphics.Bitmap
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.Locale

/**
 * The library's window as the phone runs it: the packaged library draws it with the phone's
 * own fonts, at a phone's size. What it draws is the JVM tests' and the core's to say; this
 * says it draws here, and leaves the pictures in the test app's files for a look.
 */
@RunWith(AndroidJUnit4::class)
class LibraryScreenOnDeviceTest {
    private val place = "content://media/external/audio/media/"

    private val songs =
        listOf(
            ListedTrack("10", "Seed", "Apple", "Core", "", "Rock", 1991, 1, 0, 200_000, 1_001L),
            ListedTrack("11", "Pip", "Apple", "Core", "", "Rock", 1991, 2, 0, 184_000, 1_002L),
            ListedTrack("20", "Mist", "Björk", "Clouds", "", "Pop", 1997, 1, 0, 245_000, 1_003L),
        )

    @Test
    fun the_packaged_library_draws_the_window_with_the_phones_fonts() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val file = File(context.noBackupFilesDir, "music-screen-test.db")
        listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        try {
            MusicIndex.open(file).use { index ->
                index.scan(listOf(IndexCatalog("phone", "This phone", place, "1"))) { _, _ -> ListedPage(songs, more = false) }
            }
            LibraryScreen.open(file, dark = true).use { screen ->
                screen.size(WIDTH, HEIGHT, DENSITY)
                val drew = screen.step()
                assertEquals(LibraryScreen.DREW, drew and LibraryScreen.DREW)
                val places = shown(screen)
                assertTrue("the window is opaque", places.all { it ushr 24 == 0xff })
                assertTrue("text is written: more than a few colors", places.toSet().size > COLORS)
                save(context.filesDir, "screen-places.png", screen.frame(), places)
                screen.text("ap")
                screen.step()
                save(context.filesDir, "screen-found.png", screen.frame(), shown(screen))
            }
        } finally {
            listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        }
    }

    @Test
    fun a_finger_scrolls_the_tracks_a_frame_at_a_time() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val file = File(context.noBackupFilesDir, "music-scroll-test.db")
        listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        val many =
            List(3_000) { at ->
                ListedTrack(
                    "$at",
                    "Song $at",
                    "Artist ${at / 40}",
                    "Album ${at / 12}",
                    "",
                    "Rock",
                    2000,
                    at % 12 + 1,
                    0,
                    200_000,
                    1_000L + at,
                )
            }
        try {
            MusicIndex.open(file).use { index ->
                index.scan(listOf(IndexCatalog("phone", "This phone", place, "1"))) { _, page ->
                    val pages = many.chunked(500)
                    ListedPage(pages.getOrElse(page) { emptyList() }, more = page + 1 < pages.size)
                }
            }
            LibraryScreen.open(file, dark = true).use { screen ->
                screen.size(WIDTH, HEIGHT, DENSITY)
                screen.step()
                // a search shows the tracks
                screen.text("song")
                screen.step()
                val pixels = IntArray(shown(screen).size)
                screen.down(500f, 1500f)
                val took =
                    List(FRAMES) { at ->
                        screen.move(500f, 1500f - 30f * (at + 1))
                        val start = System.nanoTime()
                        val flags = screen.step()
                        if (flags and LibraryScreen.DREW != 0) screen.pixels(pixels, whole = false)
                        (System.nanoTime() - start) / 1_000_000.0
                    }
                screen.up(500f, 1500f - 30f * FRAMES)
                save(context.filesDir, "screen-scrolled.png", screen.frame(), shown(screen))
                val sorted = took.sorted()
                val said =
                    "a frame took %.1f ms in the middle, %.1f at most".format(
                        Locale.ROOT,
                        sorted[FRAMES / 2],
                        sorted.last(),
                    )
                android.util.Log.i("LibraryScreen", said)
                File(context.filesDir, "screen-frames.txt").writeText(said)
                assertTrue(said, sorted[FRAMES / 2] < FRAME_BUDGET_MS)
            }
        } finally {
            listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        }
    }

    private fun shown(screen: LibraryScreen): IntArray {
        val frame = screen.frame()
        val pixels = IntArray(frame[0] * frame[1])
        screen.pixels(pixels, whole = true)
        return pixels
    }

    private fun save(
        folder: File,
        name: String,
        frame: IntArray,
        pixels: IntArray,
    ) {
        val picture = Bitmap.createBitmap(pixels, frame[0], frame[1], Bitmap.Config.ARGB_8888)
        File(folder, name).outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private companion object {
        const val WIDTH = 1080
        const val HEIGHT = 2280
        const val DENSITY = 2.625f
        const val COLORS = 16
        const val FRAMES = 60

        /** Generous: a frame of a phone's is 8 to 16 ms, and what shows it takes its share. */
        const val FRAME_BUDGET_MS = 33.0
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * The shared index as the phone runs it: the library packaged for the phone's processor loads,
 * keeps its file where an app keeps one, and asks back across the boundary on the runtime of
 * the phone. What the index answers is the JVM tests' to say ([MusicIndexTest] runs the same code
 * built for the machine); this says the packaged one is whole.
 */
@RunWith(AndroidJUnit4::class)
class MusicIndexOnDeviceTest {
    private val place = "content://media/external/audio/media/"

    private fun songs(count: Int) =
        List(count) { at ->
            val album = at / 12
            ListedTrack(
                "$at",
                "Song $at",
                "Artist ${album / 4}",
                "Album $album",
                "",
                "Rock",
                2000,
                at % 12 + 1,
                0,
                200_000,
                1_000L + at,
            )
        }

    @Test
    fun the_packaged_library_lists_a_catalog_into_a_file_and_answers() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val file = File(context.noBackupFilesDir, "music-index-test.db")
        listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        val all = songs(5_000)
        val phone = IndexCatalog("phone", "This phone", place, "1")
        try {
            MusicIndex.open(file).use { index ->
                val done =
                    index.scan(listOf(phone)) { _, page ->
                        val pages = all.chunked(2_000)
                        ListedPage(pages.getOrElse(page) { emptyList() }, more = page + 1 < pages.size)
                    }
                assertEquals(Scanned(listed = 5_000, written = 5_000, gone = 0, stopped = false), done)
                assertEquals(5_000, index.count(IndexView("phone")))
                assertEquals(105, index.artists("phone").size)
                assertEquals(listOf("Song 0", "Song 1"), index.tracks(IndexView("phone"), most = 2).map { it.title })
                assertEquals(listOf("Song 4999"), index.tracks(IndexView("phone", search = "4999")).map { it.title })
                assertEquals("Album 2", index.albumOf("phone", "${place}30")?.name)
            }
            // the file holds it: opened again, the catalog is as it was listed and is not asked
            MusicIndex.open(file).use { again ->
                assertFalse(again.scan(listOf(phone)) { _, _ -> error("not asked") }.changed)
                assertEquals(5_000, again.count(IndexView("phone")))
            }
        } finally {
            listOf("", "-wal", "-shm").forEach { File(file.path + it).delete() }
        }
    }

    @Test
    fun what_the_lister_throws_crosses_the_boundary_as_it_was_thrown() {
        MusicIndex.inMemory().use { index ->
            val thrown =
                assertThrows(SecurityException::class.java) {
                    index.scan(listOf(IndexCatalog("phone", "This phone", place, "1"))) { _, _ ->
                        throw SecurityException("no permission")
                    }
                }
            assertEquals("no permission", thrown.message)
            assertEquals(0, index.count(IndexView("phone")))
        }
    }
}

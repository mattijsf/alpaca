// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import nl.mattix.alpaca.backend.pack.PackDetails
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.TrackInfo
import nl.mattix.alpaca.core.shared.IndexTrack
import nl.mattix.alpaca.mobile.AlpacaFileInfoDialog
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.CoverLoader
import nl.mattix.alpaca.mobile.FileInfoSourceVm
import nl.mattix.alpaca.mobile.FileInfoVm
import nl.mattix.alpaca.state.TrackRelease
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class SourceFileInfoTest {
    @get:Rule val compose = createComposeRule()

    private val location = "example:track:7"
    private val track = Track("7", "Artist", "Song", 256000, 160, 44, location)
    private val info = TrackInfo("Song", emptyList(), location, track, 44100, 2)
    private val origin = FileInfoSourceVm.fromLocation(location).copy(name = "My Music")
    private val indexed = IndexTrack(location, "Song", "Artist", "Record", "", 2022, 1, 256000, 3)

    @Test
    fun originsAreAvailableBeforeTheProviderAnswers() {
        val wrapped = FileInfoSourceVm.fromLocation("source:example/track:7")
        assertEquals(FileInfoSourceVm.fromLocation(location), wrapped)
        assertEquals("music_source", wrapped.kind)
        assertEquals("Example", FileInfoVm(source = wrapped).sourceBadge())
        assertEquals("local_file", FileInfoSourceVm.fromLocation("content://media/1").kind)
        assertEquals("local_file", FileInfoSourceVm.fromLocation("/Music/Mix:1.flac").kind)
        assertEquals("network_stream", FileInfoSourceVm.fromLocation("https://server/song", false).kind)
        assertEquals("radio_stream", FileInfoSourceVm.fromLocation("https://radio", true).kind)
        assertEquals("unknown", FileInfoSourceVm.fromLocation("").kind)
    }

    @Test
    fun indexedMetadataSurvivesLegacyPacksAndProviderRepliesTakePrecedence() {
        val fallback = sourceFileInfo(info, origin, SourceDetails(indexed))
        assertEquals("My Music", fallback.sourceBadge())
        assertEquals("Artist", fallback.tag("artist"))
        assertEquals("Record", fallback.tag("album"))
        assertEquals("2022", fallback.tag("year"))
        assertEquals("", fallback.tag("track"))
        assertEquals(44100, fallback.technical.sampleRate)
        assertEquals(160, fallback.technical.bitrateKbps)
        assertEquals(3L, fallback.stats.playCount)
        val pack = PackDetails(track, mapOf("album" to "Record Deluxe", "track" to "6", "label" to "Label"))
        val enriched = sourceFileInfo(info, origin, SourceDetails(indexed, pack))
        assertEquals("6", enriched.tag("track"))
        assertEquals("Record Deluxe", enriched.tag("album"))
        assertEquals("Label", enriched.tag("label"))
        assertEquals("", enriched.tag("year"))
        assertEquals("Record", enriched.tag("also_on"))
    }

    @Test
    fun releaseSectionShowsOtherVerifiedAppearancesOnce() {
        val pack = PackDetails(track, mapOf("album" to "Studio", "also_on" to "Compilation\nStudio"))
        val pages = listOf(TrackRelease("Studio", 2021), TrackRelease("Compilation"))
        val doc = sourceFileInfo(info, origin, SourceDetails(indexed, pack, albums = pages))
        assertEquals("Studio", doc.tag("album"))
        assertEquals("2021", doc.tag("year"))
        assertEquals("Compilation\nRecord", doc.tag("also_on"))
        compose.setContent {
            AlpacaMobileTheme(darkTheme = true) {
                AlpacaFileInfoDialog(location = location, fallback = doc, inline = true) {}
            }
        }
        compose.onNodeWithText("Studio  ·  2021").assertExists()
        compose.onNodeWithText("Also on").assertExists()
        compose.onNodeWithText("Compilation\nRecord").assertExists()
    }

    @Test
    fun previewOpensArtworkAndNeverFollowsTheWrongRow() {
        val ratings =
            nl.mattix.alpaca.state
                .TrackRatings()
        val loader = CoverLoader { uri, _ -> if (uri == location) ImageBitmap(20, 20) else null }
        var doc by mutableStateOf(sourceFileInfo(info, origin, SourceDetails(indexed)))
        compose.setContent {
            AlpacaMobileTheme(darkTheme = true) {
                AlpacaFileInfoDialog(
                    location = doc.location,
                    fallback = doc,
                    inline = true,
                    coverLoader = loader,
                    ratings = ratings,
                ) {}
            }
        }
        compose.onNodeWithText("My Music").assertExists()
        compose.onNodeWithText("Local File").assertDoesNotExist()
        compose.waitUntil(5000) { compose.onNodeWithContentDescription("Album artwork").isDisplayed() }
        compose.onNodeWithTag("info.sleeve").performClick()
        compose.onNodeWithContentDescription("Full album artwork").assertExists()
        compose.onNodeWithText("+ Add Artwork").assertDoesNotExist()
        compose.onNodeWithTag("info.star.4").performClick()
        compose.runOnIdle { assertEquals(80, ratings.rating(location)) }
        compose.onNodeWithContentDescription("Clear rating").performClick()
        compose.runOnIdle { assertEquals(0, ratings.rating(location)) }
        compose.runOnIdle { doc = doc.copy(location = "example:track:8") }
        compose.onNodeWithContentDescription("Album artwork").assertDoesNotExist()
        compose.onNodeWithText("Artwork").assertDoesNotExist()
    }
}

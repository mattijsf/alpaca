// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import kotlinx.serialization.encodeToString
import nl.mattix.alpaca.mobile.AlbumRowVm
import nl.mattix.alpaca.mobile.AlpacaLibraryScreen
import nl.mattix.alpaca.mobile.ArtistHeaderVm
import nl.mattix.alpaca.mobile.ArtistRowVm
import nl.mattix.alpaca.mobile.CoverLoader
import nl.mattix.alpaca.mobile.DispatchSnapshot
import nl.mattix.alpaca.mobile.GroupRowVm
import nl.mattix.alpaca.mobile.LibraryViewKind
import nl.mattix.alpaca.mobile.LibraryVm
import nl.mattix.alpaca.mobile.MobileAction
import nl.mattix.alpaca.mobile.MobileCoreBridge
import nl.mattix.alpaca.mobile.MobileJson
import nl.mattix.alpaca.mobile.SettingsVm
import nl.mattix.alpaca.mobile.SourcesVm
import nl.mattix.alpaca.mobile.TrackRowVm
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Verifies initiating album playback and all-from-artist playback directly from the artist
 * discography screen (`AlbumsList`) and the artists list (`ArtistsList`).
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w411dp-h891dp-xhdpi")
class LibraryPlaybackActionsTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun `album and artist playback actions serialize matching Rust action tags`() {
        val playAlbumJson =
            MobileJson.encodeToString(
                MobileAction.serializer(),
                MobileAction.PlayAlbum(id = 42, sourceKey = null, remoteId = null),
            )
        assertTrue(playAlbumJson.contains("\"type\":\"play_album\""))
        assertTrue(playAlbumJson.contains("\"id\":42"))

        val playArtistJson =
            MobileJson.encodeToString(
                MobileAction.serializer(),
                MobileAction.PlayArtist(id = -1, sourceKey = "cloud", remoteId = "art-1"),
            )
        assertTrue(playArtistJson.contains("\"type\":\"play_artist\""))
        assertTrue(playArtistJson.contains("\"source_key\":\"cloud\""))
        assertTrue(playArtistJson.contains("\"remote_id\":\"art-1\""))

        val decodedVm =
            MobileJson.decodeFromString<LibraryVm>(
                """
                {
                  "title": "Pixel Forge",
                  "at_root": false,
                  "view": "albums_list",
                  "artist_header": { "name": "Pixel Forge", "subtitle": "1 album · 3 tracks" },
                  "item_count": 1
                }
                """.trimIndent(),
            )
        assertEquals(ArtistHeaderVm("Pixel Forge", "1 album · 3 tracks"), decodedVm.artistHeader)
    }

    @Test
    fun `artist discography screen initiates all-from-artist and direct album playback`() {
        val bridge =
            FakeLibraryBridge(
                vm =
                    LibraryVm(
                        title = "Pixel Forge",
                        atRoot = false,
                        view = LibraryViewKind.AlbumsList,
                        artistHeader = ArtistHeaderVm(name = "Pixel Forge", subtitle = "1 album · 3 tracks"),
                        itemCount = 1,
                    ),
                albums =
                    listOf(
                        AlbumRowVm(
                            id = 7L,
                            title = "8-Bit Odyssey",
                            subtitle = "Pixel Forge · 1998",
                            trackCount = 3L,
                        ),
                    ),
            )

        compose.setContent {
            AlpacaLibraryScreen(
                bridge = bridge,
                coverLoader = CoverLoader { _, _ -> null },
                darkTheme = true,
                revision = 0,
                playingLocation = null,
                playingActive = false,
                topPadding = 0.dp,
                bottomPadding = 0.dp,
                onEffect = {},
            )
        }
        compose.waitUntil(5_000) {
            compose.onAllNodesWithTag("library.row.play").fetchSemanticsNodes().isNotEmpty()
        }

        compose.onNodeWithText("Pixel Forge").assertIsDisplayed()
        compose.onNodeWithText("1 album · 3 tracks").assertIsDisplayed()
        compose.onNodeWithText("8-Bit Odyssey").assertIsDisplayed()

        // Play & + Queue all tracks from the artist
        compose.onNodeWithTag("library.artist.play").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 1 }
        assertEquals(listOf<MobileAction>(MobileAction.PlayAll), bridge.dispatched)

        compose.onNodeWithTag("library.artist.enqueue").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 2 }
        assertEquals(
            listOf<MobileAction>(MobileAction.PlayAll, MobileAction.EnqueueAll),
            bridge.dispatched,
        )

        // Direct 1-tap album playback and overflow Enqueue on the album row
        compose.onNodeWithTag("library.row.play").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 3 }
        assertEquals(MobileAction.PlayAlbum(id = 7L), bridge.dispatched.last())

        compose.onNodeWithTag("library.row.more").performClick()
        compose.waitUntil(5_000) {
            compose.onAllNodesWithText("Enqueue").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Enqueue").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 4 }
        assertEquals(MobileAction.EnqueueAlbum(id = 7L), bridge.dispatched.last())
    }

    @Test
    fun `artists list initiates direct artist playback and enqueue`() {
        val bridge =
            FakeLibraryBridge(
                vm =
                    LibraryVm(
                        title = "Library",
                        atRoot = true,
                        view = LibraryViewKind.ArtistsList,
                        itemCount = 1,
                    ),
                artists =
                    listOf(
                        ArtistRowVm(
                            id = 11L,
                            name = "Pixel Forge",
                            subtitle = "1 album · 3 tracks",
                        ),
                    ),
            )

        compose.setContent {
            AlpacaLibraryScreen(
                bridge = bridge,
                coverLoader = CoverLoader { _, _ -> null },
                darkTheme = true,
                revision = 0,
                playingLocation = null,
                playingActive = false,
                topPadding = 0.dp,
                bottomPadding = 0.dp,
                onEffect = {},
            )
        }
        compose.waitUntil(5_000) {
            compose.onAllNodesWithTag("library.row.play").fetchSemanticsNodes().isNotEmpty()
        }

        compose.onNodeWithTag("library.row.play").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 1 }
        assertEquals(MobileAction.PlayArtist(id = 11L), bridge.dispatched.last())

        compose.onNodeWithTag("library.row.more").performClick()
        compose.waitUntil(5_000) {
            compose.onAllNodesWithText("Enqueue").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Enqueue").performClick()
        compose.waitUntil(5_000) { bridge.dispatched.size >= 2 }
        assertEquals(MobileAction.EnqueueArtist(id = 11L), bridge.dispatched.last())
    }
}

private class FakeLibraryBridge(
    private val vm: LibraryVm,
    private val albums: List<AlbumRowVm> = emptyList(),
    private val artists: List<ArtistRowVm> = emptyList(),
) : MobileCoreBridge {
    val dispatched = CopyOnWriteArrayList<MobileAction>()

    override fun dispatch(action: MobileAction): DispatchSnapshot {
        dispatched += action
        return DispatchSnapshot(library = vm, effects = emptyList())
    }

    override fun setPlaying(
        location: String?,
        active: Boolean,
    ) = Unit

    override fun libraryVm(): LibraryVm = vm

    override fun sourcesVm(): SourcesVm = SourcesVm()

    override fun settingsVm(): SettingsVm = SettingsVm()

    override fun albumsPage(
        offset: Int,
        limit: Int,
    ): List<AlbumRowVm> = albums.drop(offset).take(limit)

    override fun artistsPage(
        offset: Int,
        limit: Int,
    ): List<ArtistRowVm> = artists.drop(offset).take(limit)

    override fun groupsPage(
        offset: Int,
        limit: Int,
    ): List<GroupRowVm> = emptyList()

    override fun tracksPage(
        offset: Int,
        limit: Int,
    ): List<TrackRowVm> = emptyList()

    override fun coverBytes(location: String): ByteArray? = null
}

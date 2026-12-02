// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.provider.MediaStore
import nl.mattix.alpaca.R
import nl.mattix.alpaca.core.model.LibraryAlbum
import nl.mattix.alpaca.core.model.LibraryArtist
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.shared.IndexGroup
import nl.mattix.alpaca.core.shared.IndexScope
import nl.mattix.alpaca.core.shared.IndexTrack
import nl.mattix.alpaca.core.shared.MusicIndex

/**
 * What the shared index answers of the phone's music, as the library window's rows.
 *
 * An artist and an album are known by their names, which the ids carry: the numbers the index
 * gives them change with a scan, and a page kept from before has to open still. Lists come in the
 * window's order, which is by name, and not in the index's.
 */
internal class PhoneRows(
    private val words: Words,
) {
    /** Artists by name, the two that are no artist last. */
    fun artists(found: List<IndexGroup>): List<LibraryArtist> =
        found.sortedWith(compareBy({ nameless(it.name) }, { LibraryNames.fold(it.name) })).map(::artist)

    /** Albums by title, and those of one title by who they are by. */
    fun albums(found: List<IndexGroup>): List<LibraryAlbum> =
        found.sortedWith(compareBy({ LibraryNames.fold(it.name) }, { LibraryNames.fold(it.by) })).map(::album)

    fun artist(found: IndexGroup) =
        LibraryArtist(
            id = ARTIST + found.name,
            name = nameOf(found.name),
            albumCount = found.albums.toInt(),
            trackCount = found.tracks.toInt(),
        )

    fun album(found: IndexGroup) =
        LibraryAlbum(
            id = ALBUM + found.by + SEPARATOR + found.name,
            title = found.name.ifEmpty { words.get(R.string.library_unknown_album) },
            artist = nameOf(found.by),
            year = found.year.takeIf { it > 0 },
            trackCount = found.tracks.toInt(),
        )

    fun track(found: IndexTrack) = track(found.location, found.artist, found.title, found.lengthMs)

    /** The artist an id of [artist] names; null for an id that is not one of these. */
    fun artistNamed(id: String): String? = id.takeIf { it.startsWith(ARTIST) }?.removePrefix(ARTIST)

    /** The album an id of [album] names; null for an id that is not one of these. */
    fun albumNamed(id: String): IndexScope.Album? {
        val named = id.removePrefix(ALBUM).split(SEPARATOR)
        if (!id.startsWith(ALBUM) || named.size != 2) return null
        return IndexScope.Album(title = named[1], by = named[0])
    }

    /** Whether [artist] is one of the two that are no artist: several of them, or nobody. */
    private fun nameless(artist: String) = artist.isEmpty() || several(artist)

    /**
     * Whether [artist] stands for several artists, however it is spelled: the index has one
     * artist for every spelling of a name, and files tagged so spell it their way.
     */
    private fun several(artist: String) = LibraryNames.fold(artist) == VARIOUS

    /** An artist's name, with the two that are no artist called what they are. */
    private fun nameOf(artist: String) =
        when {
            artist.isEmpty() -> words.get(R.string.library_unknown_artist)
            several(artist) -> words.get(R.string.library_various_artists)
            else -> artist
        }

    companion object {
        /** The phone's track at [location], as a list of the player has it. */
        fun track(
            location: String,
            artist: String,
            title: String,
            lengthMs: Int,
        ) = Track(
            id = MEDIA + location.removePrefix(PLACE),
            artist = artist,
            title = title,
            durationMs = lengthMs.toLong(),
            uri = location,
        )

        private val VARIOUS = LibraryNames.fold(MusicIndex.VARIOUS)

        /** What the address of every music file on the phone starts with; its id in the phone's media index follows. */
        val PLACE = "${MediaStore.Audio.Media.EXTERNAL_CONTENT_URI}/"

        /** What the ids start with. */
        private const val ARTIST = "artist:"
        private const val ALBUM = "album:"
        private const val MEDIA = "media:"

        /** Between who an album is by and its title, in its id. */
        private const val SEPARATOR = '\u001f'
    }
}

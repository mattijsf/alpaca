// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.shared.ListedTrack
import nl.mattix.alpaca.core.shared.MusicIndex

/**
 * The phone's audio files as the shared index takes a catalog's tracks: a file's id there is its
 * id in the phone's media index, so its location is the content URI that plays it.
 *
 * The index files an album under its album artist. A file that names none gets the one
 * [LibraryNames] works out from how the phone groups the album, which the index cannot
 * see: its only artist, [MusicIndex.VARIOUS] for a compilation, or nobody.
 */
internal object PhoneListing {
    fun of(files: List<PhoneFile>): List<ListedTrack> {
        val albumArtists = LibraryNames.albumArtists(files, various = MusicIndex.VARIOUS)
        return files.mapIndexed { at, file ->
            ListedTrack(
                id = file.mediaId.toString(),
                title = tidy(file.title),
                artist = tidy(file.artist),
                album = tidy(file.album),
                albumArtist = tidy(albumArtists[at]),
                genre = tidy(file.genre.orEmpty()),
                year = file.year ?: 0,
                number = file.number ?: 0,
                disc = file.disc ?: 0,
                lengthMs = file.durationMs.coerceIn(0, Int.MAX_VALUE.toLong()).toInt(),
                added = file.addedAt,
                folder = tidy(file.folder),
            )
        }
    }

    /**
     * [text] without space around it and with each run of space made one, so two spellings of a
     * name that differ only in that are one name to the index.
     */
    fun tidy(text: String): String {
        val out = StringBuilder(text.length)
        var gap = false
        for (c in text) {
            if (c.isWhitespace()) {
                gap = out.isNotEmpty()
            } else {
                if (gap) out.append(' ')
                gap = false
                out.append(c)
            }
        }
        return out.toString()
    }
}

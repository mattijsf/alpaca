// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.model.AlbumKind
import nl.mattix.alpaca.core.model.Track
import java.text.Normalizer
import java.util.Locale

/** One audio file as the phone's media index lists it, read once for the library's index of the phone. */
data class PhoneFile(
    val mediaId: Long,
    val uri: String,
    val title: String,
    /** Empty when the file names no artist. */
    val artist: String,
    val album: String,
    /** The album artist the file is tagged with; null when it has none. */
    val albumArtist: String?,
    /**
     * The album as the phone's index makes it: from the tags and the folder the file is in, so
     * the same album in two folders is two of these.
     */
    val folderAlbum: Long,
    /** The track's number on its disc; null when the file has none. */
    val number: Int?,
    val disc: Int?,
    val year: Int?,
    val durationMs: Long,
    /** When the file was added to the phone, in seconds. */
    val addedAt: Long,
    /** The folder the file is in. */
    val folder: String,
    val genre: String?,
)

/** A source's artists, albums and tracks, as [LibraryIndex] stores them. */
object Shelf {
    data class ShelfArtist(
        val id: String,
        val name: String,
        /** What it sorts and is found by; see [LibraryNames.fold]. */
        val key: String,
        val albumCount: Int,
        val trackCount: Int,
    )

    data class ShelfAlbum(
        val id: String,
        val title: String,
        val key: String,
        val artistId: String,
        /** The album artist's name. */
        val artist: String,
        val year: Int?,
        val trackCount: Int,
        /** When its newest file was added, in seconds; zero when the source does not say. */
        val addedAt: Long,
        val kind: AlbumKind = AlbumKind.ALBUM,
    )

    data class ShelfTrack(
        val track: Track,
        val albumId: String,
        /** Where it stands in its album: by disc, then number, then title. */
        val position: Int,
        val album: String,
        val number: Int?,
        val disc: Int?,
        val year: Int?,
        val genre: String?,
        val addedAt: Long,
        val folder: String,
        /** What a search finds it by: its title, artist and album, folded. */
        val foundBy: String,
    )
}

/**
 * What names in the library are compared by, and who an album of the phone's is by when its
 * files do not say.
 *
 * A file tagged with an album artist is on that artist's album. A file without one is on an
 * album of the artist of its album, as the phone's index groups it (tags and folder): when the
 * files of that album name more than one artist, it is a compilation.
 */
object LibraryNames {
    /** Lowercase, without accents, and with runs of space made one: what a name sorts and is found by. */
    fun fold(text: String): String {
        val lower = text.lowercase(Locale.ROOT)
        // plain ASCII, by far the most common, has no accents to take off
        val bare =
            if (lower.all { it.code < ASCII }) {
                lower
            } else {
                Normalizer.normalize(lower, Normalizer.Form.NFD).filterNot { Character.getType(it) == MARK }
            }
        val out = StringBuilder(bare.length)
        var gap = false
        for (c in bare) {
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

    private const val ASCII = 0x80
    private val MARK = Character.NON_SPACING_MARK.toInt()

    /**
     * Who the album of each file is by, by the file's place in [files]; see the class KDoc. The
     * name as the files spell it, [various] for a compilation, and empty for an album whose
     * files name nobody.
     */
    fun albumArtists(
        files: List<PhoneFile>,
        various: String,
    ): List<String> {
        val ofFolderAlbum = HashMap<Long, String>()
        files
            .filter { it.albumArtist.isNullOrBlank() }
            .groupBy { it.folderAlbum }
            .forEach { (folderAlbum, members) ->
                val named = members.map { it.artist.trim() }.filter { it.isNotEmpty() }
                ofFolderAlbum[folderAlbum] =
                    when (named.map(::fold).distinct().size) {
                        0 -> ""
                        1 -> named.first()
                        else -> various
                    }
            }
        return files.map { file ->
            file.albumArtist?.trim()?.takeIf { it.isNotEmpty() } ?: ofFolderAlbum.getValue(file.folderAlbum)
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Dedicated JSON codec for `alpaca_tags::FileInfo` and `TagEdit` payloads. */
val FileInfoJson: Json =
    Json {
        ignoreUnknownKeys = true
        encodeDefaults = false
    }

@Serializable
data class FileInfoSourceVm(
    val kind: String = "local_file",
    val id: String = "",
    val name: String = "",
    @SerialName("track_id") val trackId: String = "",
    val url: String = "",
    val version: String = "",
    val outputSampleRate: Int = 0,
    val outputChannels: Int = 0,
) {
    fun outputFormat(): List<String> = buildList {
        if (outputSampleRate > 0) add(formatSampleRate(outputSampleRate))
        when (outputChannels) {
            1 -> add("Mono")
            2 -> add("Stereo")
            in 3..Int.MAX_VALUE -> add("$outputChannels ch")
        }
    }

    companion object {
        /** Infer the origin before a provider answers, including the library's source:id/track spelling. */
        fun fromLocation(location: String, isStation: Boolean? = null): FileInfoSourceVm {
            val raw = location.trim()
            val scheme = raw.substringBefore(':', "").lowercase()
            val rest = raw.substringAfter(':', "")
            return when {
                raw.isBlank() -> FileInfoSourceVm(kind = "unknown")
                scheme == "source" && '/' in rest -> music(rest.substringBefore('/'), rest.substringAfter('/'))
                scheme in setOf("http", "https", "rtsp", "rtmp") ->
                    FileInfoSourceVm(kind = if (isStation == false) "network_stream" else "radio_stream", url = raw)
                scheme in setOf("file", "content", "asset", "android.resource") ||
                    scheme.length < 2 || scheme.any { !it.isLetterOrDigit() && it !in "+.-" } -> FileInfoSourceVm()
                scheme == "source" || rest.isBlank() -> FileInfoSourceVm(kind = "unknown")
                else -> music(scheme, rest)
            }
        }

        private fun music(id: String, trackId: String): FileInfoSourceVm =
            FileInfoSourceVm(kind = "music_source", id = id.lowercase(), trackId = trackId)
    }
}

@Serializable
data class ArtworkInfoVm(
    val id: String = "",
    val role: String = "front_cover",
    val origin: String = "embedded",
    val mime: String = "",
    val width: Int = 0,
    val height: Int = 0,
    @SerialName("size_bytes") val sizeBytes: Long = 0,
    val description: String = "",
    val path: String? = null,
    @SerialName("embedded_index") val embeddedIndex: Int? = null,
) {
    val isEmbedded: Boolean get() = origin == "embedded"

    fun roleLabel(): String =
        when (role) {
            "front_cover" -> "Front Cover"
            "back_cover" -> "Back Cover"
            "disc" -> "Disc / Media"
            "leaflet" -> "Leaflet / Booklet"
            "artist" -> "Artist"
            "backdrop" -> "Backdrop"
            "banner" -> "Banner"
            "logo" -> "Logo"
            "illustration" -> "Illustration"
            else -> "Other"
        }

    fun originLabel(): String =
        when (origin) {
            "embedded" -> "Embedded"
            "sidecar" -> "Folder"
            "source" -> "Source"
            else -> origin
        }

    fun detailsSummary(): String =
        buildList {
            if (width > 0 && height > 0) add("$width × $height")
            if (mime.isNotEmpty()) add(mime.removePrefix("image/").uppercase())
            if (sizeBytes > 0) add(formatByteSize(sizeBytes))
            if (description.isNotEmpty()) add(description)
        }.joinToString(" · ")
}

@Serializable
data class SyncedLineVm(
    @SerialName("time_ms") val timeMs: Long = 0,
    val text: String = "",
) {
    fun formattedStamp(): String {
        val totalSecs = (timeMs.coerceAtLeast(0L) / 1000L)
        val mins = totalSecs / 60L
        val secs = totalSecs % 60L
        return "[${mins.toString().padStart(2, '0')}:${secs.toString().padStart(2, '0')}]"
    }
}

@Serializable
data class LyricsInfoVm(
    val text: String = "",
    val synced: List<SyncedLineVm> = emptyList(),
    val language: String = "",
    val origin: String = "",
    @SerialName("is_synced") val isSynced: Boolean = false,
) {
    val isEmpty: Boolean get() = text.isBlank() && synced.isEmpty()

    fun editableText(): String {
        if (synced.isEmpty()) return text
        return synced.joinToString("\n") { line ->
            val mins = (line.timeMs / 60_000L).toString().padStart(2, '0')
            val secs = ((line.timeMs / 1000L) % 60L).toString().padStart(2, '0')
            val centis = ((line.timeMs % 1000L) / 10L).toString().padStart(2, '0')
            "[$mins:$secs.$centis] ${line.text}"
        }
    }
}

@Serializable
data class TechnicalInfoVm(
    val codec: String = "",
    val container: String = "",
    val profile: String = "",
    @SerialName("bitrate_kbps") val bitrateKbps: Int = 0,
    @SerialName("overall_bitrate_kbps") val overallBitrateKbps: Int = 0,
    @SerialName("sample_rate") val sampleRate: Int = 0,
    @SerialName("bit_depth") val bitDepth: Int = 0,
    val channels: Int = 0,
    @SerialName("channel_layout") val channelLayout: String = "",
    @SerialName("length_ms") val lengthMs: Int = 0,
    @SerialName("file_size") val fileSize: Long = 0,
    @SerialName("modified_unix") val modifiedUnix: Long = 0,
    val encoder: String = "",
    @SerialName("tag_formats") val tagFormats: List<String> = emptyList(),
    @SerialName("replay_gain_track") val replayGainTrack: String = "",
    @SerialName("replay_gain_album") val replayGainAlbum: String = "",
    @SerialName("replay_gain_track_peak") val replayGainTrackPeak: String = "",
    @SerialName("replay_gain_album_peak") val replayGainAlbumPeak: String = "",
    @SerialName("server_path") val serverPath: String = "",
)

@Serializable
data class TrackStatsVm(
    @SerialName("play_count") val playCount: Long = 0,
    val rating: Int = 0,
    val favorite: Boolean? = null,
)

@Serializable
data class EditCapabilitiesVm(
    @SerialName("editable_fields") val editableFields: List<String> = emptyList(),
    @SerialName("can_edit_custom_tags") val canEditCustomTags: Boolean = false,
    @SerialName("can_edit_lyrics") val canEditLyrics: Boolean = false,
    @SerialName("can_edit_artwork") val canEditArtwork: Boolean = false,
    @SerialName("can_rate") val canRate: Boolean = false,
    @SerialName("can_favorite") val canFavorite: Boolean = false,
    @SerialName("read_only_reason") val readOnlyReason: String = "",
) {
    val canEditAnything: Boolean
        get() = editableFields.isNotEmpty() || canEditLyrics || canEditArtwork
}

@Serializable
data class FileInfoVm(
    val location: String = "",
    @SerialName("display_name") val displayName: String = "",
    val source: FileInfoSourceVm = FileInfoSourceVm(),
    val tags: Map<String, String> = emptyMap(),
    @SerialName("raw_tags") val rawTags: List<List<String>> = emptyList(),
    val lyrics: LyricsInfoVm? = null,
    val artworks: List<ArtworkInfoVm> = emptyList(),
    val technical: TechnicalInfoVm = TechnicalInfoVm(),
    val stats: TrackStatsVm = TrackStatsVm(),
    val capabilities: EditCapabilitiesVm = EditCapabilitiesVm(),
) {
    fun tag(key: String): String = tags[key]?.takeIf { it.isNotBlank() } ?: ""

    fun titleOrName(): String = tag("title").ifEmpty { displayName.ifEmpty { "Track Info" } }

    fun subtitle(): String =
        buildList {
            tag("artist").takeIf { it.isNotEmpty() }?.let { add(it) }
            val album = tag("album")
            val year = tag("year")
            if (album.isNotEmpty() && year.isNotEmpty()) {
                add("$album ($year)")
            } else if (album.isNotEmpty()) {
                add(album)
            } else if (year.isNotEmpty()) {
                add(year)
            }
        }.joinToString(" · ")

    fun sourceBadge(): String =
        when (source.kind) {
            "music_source" -> source.name.ifBlank { source.id.replaceFirstChar { it.uppercase() }.ifBlank { "Music source" } }
            "radio_stream" -> "Internet radio"
            "network_stream" -> "Network stream"
            "local_file" -> "Local File"
            else -> "Track info"
        }

    fun qualityPills(includeDuration: Boolean = true): List<String> =
        buildList {
            val t = technical
            if (t.codec.isNotEmpty()) {
                add(t.codec.uppercase())
            } else if (t.container.isNotEmpty()) {
                add(t.container.uppercase())
            }
            val rate = formatSampleRate(t.sampleRate)
            if (t.bitDepth > 0 && rate.isNotEmpty()) {
                add("${t.bitDepth}-bit / $rate")
            } else if (t.bitDepth > 0) {
                add("${t.bitDepth}-bit")
            } else if (rate.isNotEmpty()) {
                add(rate)
            }
            val kbps = if (t.bitrateKbps > 0) t.bitrateKbps else t.overallBitrateKbps
            if (kbps > 0) add("$kbps kbps")
            val ch =
                t.channelLayout.ifEmpty {
                    when (t.channels) {
                        1 -> "Mono"
                        2 -> "Stereo"
                        6 -> "5.1"
                        8 -> "7.1"
                        in 3..Int.MAX_VALUE -> "${t.channels} ch"
                        else -> ""
                    }
                }
            if (ch.isNotEmpty()) add(ch)
            if (includeDuration && t.lengthMs > 0) add(formatTrackDuration(t.lengthMs))
        }

    companion object {
        /** Adapts a basic [TrackInfoVm] into a rich [FileInfoVm] fallback. */
        fun fromTrackInfo(info: TrackInfoVm): FileInfoVm {
            val tags =
                buildMap {
                    if (info.title.isNotEmpty()) put("title", info.title)
                    if (info.artist.isNotEmpty()) put("artist", info.artist)
                    if (info.album.isNotEmpty()) put("album", info.album)
                    if (info.genre.isNotEmpty()) put("genre", info.genre)
                    if (info.year.isNotEmpty()) put("year", info.year)
                }
            return FileInfoVm(
                location = info.location,
                displayName = info.title,
                source = FileInfoSourceVm.fromLocation(info.location),
                tags = tags,
                technical =
                    TechnicalInfoVm(
                        codec = info.codec.uppercase(),
                        bitrateKbps = info.bitrateKbps.coerceAtLeast(0),
                        sampleRate = info.sampleRate,
                        channels = info.channels,
                        lengthMs = info.lengthMs,
                    ),
            )
        }
    }
}

/** Partial tag/lyrics/artwork/rating edit serialized to `alpaca_tags::TagEdit` JSON. */
data class FileInfoEditPayload(
    val fields: Map<String, String?> = emptyMap(),
    val lyricsChanged: Boolean = false,
    val lyricsText: String? = null,
    val artworkOps: List<JsonObject> = emptyList(),
    val rating: Int? = null,
    val favorite: Boolean? = null,
) {
    fun toJsonString(): String {
        val obj =
            buildJsonObject {
                if (fields.isNotEmpty()) {
                    put(
                        "fields",
                        buildJsonObject {
                            fields.forEach { (k, v) ->
                                if (v == null) put(k, kotlinx.serialization.json.JsonNull)
                                else put(k, JsonPrimitive(v))
                            }
                        },
                    )
                }
                if (lyricsChanged) {
                    if (lyricsText.isNullOrBlank()) {
                        put("lyrics", kotlinx.serialization.json.JsonNull)
                    } else {
                        put("lyrics", JsonPrimitive(lyricsText))
                    }
                }
                if (artworkOps.isNotEmpty()) {
                    put("artwork_ops", kotlinx.serialization.json.JsonArray(artworkOps))
                }
                rating?.let { put("rating", it) }
                favorite?.let { put("favorite", it) }
            }
        return obj.toString()
    }
}

/**
 * Renderer-independent metadata and artwork for the host-selected track. Run I/O off the UI thread.
 */
interface FileInfoPort {
    fun inspect(location: String): FileInfoVm?

    fun artworkBytes(
        location: String,
        artId: String,
    ): ByteArray? = null

    fun save(location: String, edit: FileInfoEditPayload): Result<FileInfoVm>

    fun guessFilenameTags(location: String): Map<String, String> = emptyMap()
}

/** Only the existing host bridges need to serialize an edit. */
interface FileInfoActions : FileInfoPort {
    override fun save(location: String, edit: FileInfoEditPayload): Result<FileInfoVm> =
        saveEdit(location, edit.toJsonString())

    fun saveEdit(
        location: String,
        editJson: String,
    ): Result<FileInfoVm> = Result.failure(UnsupportedOperationException("Editing unavailable"))
}

internal val CoreTagFields: List<Triple<String, String, Boolean>> =
    listOf(
        Triple("title", "Title", false),
        Triple("artist", "Artist", false),
        Triple("album", "Album", false),
        Triple("albumartist", "Album Artist", false),
        Triple("track", "Track", true),
        Triple("tracktotal", "Total", true),
        Triple("disc", "Disc", true),
        Triple("disctotal", "Total", true),
        Triple("year", "Year", true),
        Triple("genre", "Genre", true),
        Triple("composer", "Composer", false),
        Triple("comment", "Comment", false),
    )

internal val ExtendedTagFields: List<Pair<String, String>> =
    listOf(
        "bpm" to "BPM",
        "key" to "Key",
        "mood" to "Mood",
        "grouping" to "Grouping",
        "label" to "Label",
        "isrc" to "ISRC",
        "copyright" to "Copyright",
        "conductor" to "Conductor",
        "remixer" to "Remixer",
        "lyricist" to "Lyricist",
        "catalognumber" to "Catalog #",
        "originalyear" to "Original Year",
        "musicbrainz_trackid" to "MusicBrainz Track",
    )

internal val ArtworkRoleChoices: List<Pair<String, String>> =
    listOf(
        "front_cover" to "Front Cover",
        "back_cover" to "Back Cover",
        "disc" to "Disc / Media",
        "leaflet" to "Leaflet / Booklet",
        "artist" to "Artist",
        "logo" to "Logo",
        "illustration" to "Illustration",
        "other" to "Other",
    )

internal fun formatSampleRate(hz: Int): String =
    when {
        hz <= 0 -> ""
        hz % 1000 == 0 -> "${hz / 1000} kHz"
        else -> {
            val tenths = (hz + 50) / 100
            "${tenths / 10}.${tenths % 10} kHz"
        }
    }

internal fun formatTrackDuration(ms: Int): String {
    val totalSecs = (ms.coerceAtLeast(0) / 1000)
    val h = totalSecs / 3600
    val m = (totalSecs / 60) % 60
    val s = totalSecs % 60
    return if (h > 0) {
        "$h:${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}"
    } else {
        "$m:${s.toString().padStart(2, '0')}"
    }
}

internal fun formatByteSize(bytes: Long): String {
    val kb = 1024.0
    val mb = kb * 1024.0
    val gb = mb * 1024.0
    val b = bytes.toDouble()
    return when {
        b >= gb -> "${((b / gb) * 100).toInt() / 100.0} GB"
        b >= mb -> "${((b / mb) * 10).toInt() / 10.0} MB"
        b >= kb -> "${(b / kb).toInt()} KB"
        else -> "$bytes B"
    }
}

/** One track score for the player and File Info, on the same 0..100 scale as a tag.
 * Null means no score known yet. Zero is an explicit clear. */
interface TrackRatingPort {
    fun rating(location: String): Int?
    fun rate(location: String, rating: Int)
    fun rememberTag(location: String, rating: Int) {}
}

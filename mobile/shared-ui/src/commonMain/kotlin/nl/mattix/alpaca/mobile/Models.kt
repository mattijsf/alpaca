// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

/** Top-level Media Library view model emitted by `core/mobile`. */
@Serializable
data class LibraryVm(
    val title: String,
    @SerialName("at_root") val atRoot: Boolean,
    @SerialName("source_switcher") val sourceSwitcher: SourceSwitcherVm? = null,
    val chips: List<ChipVm> = emptyList(),
    @SerialName("active_chip") val activeChip: Int = 0,
    @SerialName("search_open") val searchOpen: Boolean = false,
    @SerialName("search_query") val searchQuery: String = "",
    val view: LibraryViewKind = LibraryViewKind.AlbumsGrid,
    @SerialName("album_header") val albumHeader: AlbumHeaderVm? = null,
    @SerialName("artist_header") val artistHeader: ArtistHeaderVm? = null,
    @SerialName("item_count") val itemCount: Int = 0,
    @SerialName("playing_location") val playingLocation: String? = null,
    @SerialName("playing_active") val playingActive: Boolean = false,
    val asking: Boolean = false,
)

@Serializable
data class SourceSwitcherVm(
    @SerialName("active_label") val activeLabel: String,
    @SerialName("active_key") val activeKey: String,
    val options: List<SourceOptionVm> = emptyList(),
)

@Serializable
data class SourceOptionVm(
    val key: String,
    val label: String,
)

@Serializable
data class ChipVm(
    val id: String,
    val label: String,
)

@Serializable
enum class LibraryViewKind {
    @SerialName("albums_grid")
    AlbumsGrid,

    @SerialName("artists_list")
    ArtistsList,

    @SerialName("albums_list")
    AlbumsList,

    @SerialName("tracks_list")
    TracksList,

    @SerialName("genres_list")
    GenresList,

    @SerialName("folders_list")
    FoldersList,

    @SerialName("playlists_list")
    PlaylistsList,
}

@Serializable
data class AlbumHeaderVm(
    val title: String,
    val subtitle: String,
    @SerialName("cover_location") val coverLocation: String? = null,
)

@Serializable
data class ArtistHeaderVm(
    val name: String,
    val subtitle: String,
)

@Serializable
data class AlbumRowVm(
    val id: Long,
    val title: String,
    val subtitle: String,
    @SerialName("track_count") val trackCount: Long,
    @SerialName("cover_location") val coverLocation: String? = null,
    @SerialName("tint_seed") val tintSeed: String = "",
    @SerialName("source_key") val sourceKey: String? = null,
    @SerialName("remote_id") val remoteId: String? = null,
    @SerialName("is_playing") val isPlaying: Boolean = false,
)

@Serializable
data class ArtistRowVm(
    val id: Long,
    val name: String,
    val subtitle: String,
    @SerialName("source_key") val sourceKey: String? = null,
    @SerialName("remote_id") val remoteId: String? = null,
    @SerialName("is_playing") val isPlaying: Boolean = false,
)

@Serializable
data class GroupRowVm(
    val id: Long,
    val name: String,
    @SerialName("track_count") val trackCount: Long,
    @SerialName("source_key") val sourceKey: String? = null,
    @SerialName("remote_id") val remoteId: String? = null,
    val subtitle: String? = null,
)

@Serializable
data class TrackRowVm(
    val location: String,
    val title: String,
    val subtitle: String,
    val duration: String,
    @SerialName("length_ms") val lengthMs: Int,
    @SerialName("is_playing") val isPlaying: Boolean = false,
)

@Serializable
data class PlayTrackVm(
    val location: String,
    val title: String,
    val artist: String,
    @SerialName("length_ms") val lengthMs: Int,
)

/** Party-agnostic view model for Preferences -> Music Sources. */
@Serializable
data class SourcesVm(
    val addable: List<SourceDescriptorVm> = emptyList(),
    val added: List<AddedSourceVm> = emptyList(),
)

@Serializable
data class SourceDescriptorVm(
    val id: String,
    val name: String,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed interface SourceAccountVm {
    val isReady: Boolean

    @Serializable
    @SerialName("no_account")
    data object NoAccount : SourceAccountVm {
        override val isReady: Boolean get() = true
    }

    @Serializable
    @SerialName("signed_out")
    data object SignedOut : SourceAccountVm {
        override val isReady: Boolean get() = false
    }

    @Serializable
    @SerialName("signed_in")
    data class SignedIn(val name: String) : SourceAccountVm {
        override val isReady: Boolean get() = true
    }
}

@Serializable
data class AddedSourceVm(
    val id: String,
    val name: String,
    val account: SourceAccountVm = SourceAccountVm.SignedOut,
    @SerialName("sign_in_fields") val signInFields: List<SignInFieldVm> = emptyList(),
    val settings: List<SourceSettingVm> = emptyList(),
)

@Serializable
data class SignInFieldVm(
    val id: String,
    val label: String,
    val placeholder: String = "",
    val secret: Boolean = false,
    val value: String = "",
)

@Serializable
data class SourceSettingVm(
    val id: String,
    val label: String,
    val value: SettingValueVm,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed interface SettingValueVm {
    @Serializable
    @SerialName("toggle")
    data class Toggle(val on: Boolean) : SettingValueVm

    @Serializable
    @SerialName("choice")
    data class Choice(
        val picked: String,
        val options: List<List<String>>,
    ) : SettingValueVm

    @Serializable
    @SerialName("text")
    data class Text(val text: String) : SettingValueVm
}

@Serializable
data class SettingsVm(
    @SerialName("core_library") val coreLibrary: Boolean = true,
    @SerialName("album_order") val albumOrder: String = "title",
    val shuffle: Boolean = false,
    val repeat: String = "off",
    val locale: String = "system",
)

/** Live state of an asynchronous browser/PIN sign-in flow for a built-in music source. */
@Serializable
data class SourceAuthFlowVm(
    @SerialName("source_id") val sourceId: String? = null,
    val busy: Boolean = false,
    @SerialName("open_url") val openUrl: String? = null,
    @SerialName("status_note") val statusNote: String? = null,
    val error: String? = null,
    val completed: Boolean = false,
)

/** Actions sent from shared UI into `core/mobile`. */
@Serializable
sealed interface MobileAction {
    @Serializable
    @SerialName("select_chip")
    data class SelectChip(val index: Int) : MobileAction

    @Serializable
    @SerialName("select_source")
    data class SelectSource(val key: String) : MobileAction

    @Serializable
    @SerialName("open_artist")
    data class OpenArtist(val id: Long, val name: String) : MobileAction

    @Serializable
    @SerialName("open_album")
    data class OpenAlbum(val id: Long, val title: String, val subtitle: String) : MobileAction

    @Serializable
    @SerialName("open_genre")
    data class OpenGenre(val id: Long, val name: String) : MobileAction

    @Serializable
    @SerialName("open_folder")
    data class OpenFolder(val id: Long, val name: String) : MobileAction

    @Serializable
    @SerialName("open_playlist")
    data class OpenPlaylist(
        @SerialName("source_key") val sourceKey: String,
        val id: String,
        val name: String,
    ) : MobileAction

    @Serializable
    @SerialName("open_remote_artist")
    data class OpenRemoteArtist(
        @SerialName("source_key") val sourceKey: String,
        val id: String,
        val name: String,
    ) : MobileAction

    @Serializable
    @SerialName("open_remote_album")
    data class OpenRemoteAlbum(
        @SerialName("source_key") val sourceKey: String,
        val id: String,
        val title: String,
        val subtitle: String,
    ) : MobileAction

    @Serializable
    @SerialName("poll_shelves")
    data object PollShelves : MobileAction

    @Serializable
    @SerialName("back")
    data object Back : MobileAction

    @Serializable
    @SerialName("to_root")
    data object ToRoot : MobileAction

    @Serializable
    @SerialName("set_search_open")
    data class SetSearchOpen(val open: Boolean) : MobileAction

    @Serializable
    @SerialName("set_search_query")
    data class SetSearchQuery(val query: String) : MobileAction

    @Serializable
    @SerialName("play_track")
    data class PlayTrack(val index: Int) : MobileAction

    @Serializable
    @SerialName("play_all")
    data object PlayAll : MobileAction

    @Serializable
    @SerialName("enqueue_track")
    data class EnqueueTrack(val index: Int) : MobileAction

    @Serializable
    @SerialName("enqueue_all")
    data object EnqueueAll : MobileAction

    @Serializable
    @SerialName("play_album")
    data class PlayAlbum(
        val id: Long,
        @SerialName("source_key") val sourceKey: String? = null,
        @SerialName("remote_id") val remoteId: String? = null,
    ) : MobileAction

    @Serializable
    @SerialName("enqueue_album")
    data class EnqueueAlbum(
        val id: Long,
        @SerialName("source_key") val sourceKey: String? = null,
        @SerialName("remote_id") val remoteId: String? = null,
    ) : MobileAction

    @Serializable
    @SerialName("play_artist")
    data class PlayArtist(
        val id: Long,
        @SerialName("source_key") val sourceKey: String? = null,
        @SerialName("remote_id") val remoteId: String? = null,
    ) : MobileAction

    @Serializable
    @SerialName("enqueue_artist")
    data class EnqueueArtist(
        val id: Long,
        @SerialName("source_key") val sourceKey: String? = null,
        @SerialName("remote_id") val remoteId: String? = null,
    ) : MobileAction

    @Serializable
    @SerialName("add_source")
    data class AddSource(val id: String) : MobileAction

    @Serializable
    @SerialName("remove_source")
    data class RemoveSource(val id: String) : MobileAction

    @Serializable
    @SerialName("sign_in_form")
    data class SignInForm(
        val id: String,
        val fields: List<List<String>>,
    ) : MobileAction

    @Serializable
    @SerialName("sign_out")
    data class SignOut(val id: String) : MobileAction

    @Serializable
    @SerialName("set_source_setting")
    data class SetSourceSetting(
        val id: String,
        @SerialName("setting_id") val settingId: String,
        val value: String,
    ) : MobileAction

    @Serializable
    @SerialName("set_setting")
    data class SetSetting(
        val key: String,
        val value: String,
    ) : MobileAction
}

/** Side effects emitted by `core/mobile` for the thin OS shell (Android / iOS) to execute. */
@Serializable
sealed interface MobileEffect {
    @Serializable
    @SerialName("play_tracks")
    data class PlayTracks(
        val tracks: List<PlayTrackVm>,
        val from: Int,
    ) : MobileEffect

    @Serializable
    @SerialName("enqueue_tracks")
    data class EnqueueTracks(
        val tracks: List<PlayTrackVm>,
    ) : MobileEffect

    @Serializable
    @SerialName("sync_phone_media")
    data object SyncPhoneMedia : MobileEffect

    @Serializable
    @SerialName("close_library")
    data object CloseLibrary : MobileEffect
}

data class DispatchSnapshot(
    val library: LibraryVm,
    val effects: List<MobileEffect>,
)

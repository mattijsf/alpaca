// SPDX-License-Identifier: GPL-3.0-or-later

//! Direction B Media Library state machine, `alpaca-shelves` integration (smart shelves,
//! source playlists, and live remote search), and virtualized SQLite paging.

use std::path::Path;
use std::sync::Arc;

use alpaca_library::{Group, Index, Scope, Track, View, FILES};
use alpaca_shelves::lists::{self, Listed};
use alpaca_shelves::looks::{Lent, Look, Picked};
use alpaca_shelves::{Asks, Place, Shelf};
use alpaca_sources::{Group as SourceGroup, Kind as SourceKind, MusicSource};

use crate::sources::SourceManager;
use crate::vm::{
    AlbumHeaderVm, AlbumRowVm, ArtistHeaderVm, ArtistRowVm, ChipVm, GroupRowVm, LibraryViewKind,
    LibraryVm, PlayTrackVm, SourceOptionVm, SourceSwitcherVm, TrackRowVm,
};

/// Filter chips shown on compact root views, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ChipKind {
    #[default]
    Albums,
    Music,
    Folders,
    Genres,
    Playlists,
    Recent,
    MostPlayed,
    History,
    Unplayed,
}

const ALL_CHIPS: [ChipKind; 9] = [
    ChipKind::Albums,
    ChipKind::Music,
    ChipKind::Folders,
    ChipKind::Genres,
    ChipKind::Playlists,
    ChipKind::Recent,
    ChipKind::MostPlayed,
    ChipKind::History,
    ChipKind::Unplayed,
];

impl ChipKind {
    fn id(self) -> &'static str {
        match self {
            Self::Albums => "albums",
            Self::Music => "music",
            Self::Folders => "folders",
            Self::Genres => "genres",
            Self::Playlists => "playlists",
            Self::Recent => "recent",
            Self::MostPlayed => "most_played",
            Self::History => "history",
            Self::Unplayed => "unplayed",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Albums => "Albums",
            Self::Music => "Music",
            Self::Folders => "Folders",
            Self::Genres => "Genres",
            Self::Playlists => "Playlists",
            Self::Recent => "Recent",
            Self::MostPlayed => "Most Played",
            Self::History => "History",
            Self::Unplayed => "Unplayed",
        }
    }

    fn root_view(self) -> LibraryViewKind {
        match self {
            Self::Albums => LibraryViewKind::AlbumsGrid,
            Self::Music => LibraryViewKind::ArtistsList,
            Self::Folders => LibraryViewKind::FoldersList,
            Self::Genres => LibraryViewKind::GenresList,
            Self::Playlists => LibraryViewKind::PlaylistsList,
            Self::Recent | Self::MostPlayed | Self::History | Self::Unplayed => {
                LibraryViewKind::TracksList
            }
        }
    }

    fn place(self) -> Place {
        match self {
            Self::Albums => Place::Albums,
            Self::Music => Place::Audio,
            Self::Folders => Place::Folders,
            Self::Genres => Place::Genres,
            Self::Playlists => Place::Playlists,
            Self::Recent => Place::Added,
            Self::MostPlayed => Place::MostPlayed,
            Self::History => Place::LastPlayed,
            Self::Unplayed => Place::Unplayed,
        }
    }
}

/// One level in the drill-in navigation stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Drill {
    /// Viewing albums by a specific indexed artist.
    Artist { id: i64, name: String },
    /// Viewing tracks of a specific indexed album.
    Album {
        id: i64,
        title: String,
        subtitle: String,
        cover_location: Option<String>,
    },
    /// Viewing tracks in a specific genre.
    Genre { id: i64, name: String },
    /// Viewing tracks in a specific folder.
    Folder { id: i64, name: String },
    /// Viewing tracks of a remote music source playlist.
    Playlist {
        source_key: String,
        id: String,
        name: String,
    },
    /// Viewing albums of a live-searched remote artist.
    RemoteArtist {
        source_key: String,
        id: String,
        name: String,
    },
    /// Viewing tracks of a live-searched remote album.
    RemoteAlbum {
        source_key: String,
        id: String,
        title: String,
        subtitle: String,
    },
}

/// Cached `alpaca-shelves` state resolved against active music sources.
#[derive(Default)]
struct LiveShelves {
    shelves: Vec<Shelf>,
    playlists: Vec<Listed>,
    look: Look,
    asking: bool,
    has_sources: bool,
}

/// Unidirectional state for the mobile Media Library (opens directly on Albums grid).
#[derive(Default)]
pub(crate) struct LibraryState {
    pub(crate) active_chip: ChipKind,
    /// Selected source key (`""` = All Sources, `"files"`/`"phone"` = local device, or a source id).
    pub(crate) source_key: String,
    pub(crate) stack: Vec<Drill>,
    pub(crate) search_open: bool,
    pub(crate) search_query: String,
    pub(crate) playing_location: Option<String>,
    pub(crate) playing_active: bool,
    live: LiveShelves,
}

impl LibraryState {
    /// Available filter chips given whether any remote music sources are signed in.
    pub(crate) fn visible_chips(&self) -> Vec<ChipKind> {
        let show_playlists = self.live.has_sources || !self.live.playlists.is_empty();
        ALL_CHIPS
            .into_iter()
            .filter(|chip| *chip != ChipKind::Playlists || show_playlists)
            .collect()
    }

    /// Selects a chip by its index in [`LibraryState::visible_chips`].
    pub(crate) fn select_chip_index(&mut self, index: usize) {
        let chips = self.visible_chips();
        if let Some(&chip) = chips.get(index) {
            self.active_chip = chip;
            self.stack.clear();
        }
    }

    pub(crate) fn at_root(&self) -> bool {
        self.stack.is_empty()
    }

    pub(crate) fn view_kind(&self) -> LibraryViewKind {
        match self.stack.last() {
            None => self.active_chip.root_view(),
            Some(Drill::Artist { .. } | Drill::RemoteArtist { .. }) => LibraryViewKind::AlbumsList,
            Some(
                Drill::Album { .. }
                | Drill::Genre { .. }
                | Drill::Folder { .. }
                | Drill::Playlist { .. }
                | Drill::RemoteAlbum { .. },
            ) => LibraryViewKind::TracksList,
        }
    }

    /// Resolves `self.source_key` to a SQLite source id in `index` (or `None` for All Sources).
    fn source_id(&self, index: &Index) -> Option<i64> {
        if self.source_key.is_empty() {
            return None;
        }
        if self.source_key.eq_ignore_ascii_case("files") {
            return Some(FILES);
        }
        let catalogs = index.catalogs().unwrap_or_default();
        catalogs
            .into_iter()
            .find(|c| c.by.eq_ignore_ascii_case(&self.source_key))
            .map(|c| c.id)
    }

    /// Refreshes `alpaca-shelves` playlists and live remote search results against `sources`.
    pub(crate) fn refresh_shelves(
        &mut self,
        index: &Index,
        asks: &mut Asks,
        signed_in: &[(String, String, Arc<dyn MusicSource>)],
        signed_out: &[String],
    ) {
        asks.take();
        self.live.has_sources = !signed_in.is_empty();

        let catalogs = index.catalogs().unwrap_or_default();
        let mut shelves = alpaca_shelves::shelves(catalogs);
        // Ensure signed-in sources not yet synced into SQLite still participate in live
        // playlists and remote search.
        let mut synthetic_row: i64 = -100;
        for (id, name, _) in signed_in {
            if !shelves.iter().any(|s| s.key == *id) {
                shelves.push(Shelf {
                    row: synthetic_row,
                    key: id.clone(),
                    name: name.clone(),
                });
                synthetic_row -= 1;
            }
        }
        let handles: Vec<Arc<dyn MusicSource>> = signed_in
            .iter()
            .map(|(_, _, src)| Arc::clone(src))
            .collect();

        let want_lists = self.active_chip == ChipKind::Playlists
            || matches!(self.stack.last(), Some(Drill::Playlist { .. }));
        let mut asking = false;
        if !shelves.is_empty() && !handles.is_empty() {
            let mut src_pair = (asks, handles.as_slice());
            let (updated, lists_asking) = lists::gathered(
                &shelves,
                &mut src_pair,
                signed_out,
                want_lists,
                &self.live.playlists,
            );
            if let Some(lists) = updated {
                self.live.playlists = lists;
            }
            asking |= lists_asking;

            let typed = self.search_query.trim();
            let (place, list_item, found_artist, found_album) =
                self.shelf_pick(&shelves, index, typed);
            let picked = Picked {
                place,
                shelves: &shelves,
                list: list_item.as_ref(),
                artist: None,
                bare: false,
                album: None,
                found: (found_artist.as_ref(), found_album.as_ref()),
            };
            let mut look = picked.look(index, &mut src_pair, typed, (true, true), lists_asking);
            // Deduplicate remote search tracks against `<scheme>:<id>` locations stored in SQLite.
            if !matches!(
                self.stack.last(),
                Some(Drill::Playlist { .. } | Drill::RemoteAlbum { .. })
            ) {
                look.beyond
                    .retain(|track| !index_holds_track(index, &track.location));
            }
            asking |= look.asking;
            self.live.look = look;
        } else {
            self.live.playlists.clear();
            self.live.look = Look::default();
        }
        self.live.shelves = shelves;
        self.live.asking = asking;
    }

    fn shelf_pick(
        &self,
        shelves: &[Shelf],
        index: &Index,
        typed: &str,
    ) -> (Place, Option<Listed>, Option<Lent>, Option<Lent>) {
        let source_place = self.source_id(index).map_or(Place::Audio, Place::Source);
        match self.stack.last() {
            Some(Drill::Playlist {
                source_key,
                id,
                name,
            }) => {
                let item = (
                    source_key.clone(),
                    SourceGroup {
                        id: id.clone(),
                        name: name.clone(),
                        kind: SourceKind::Playlist,
                        ..SourceGroup::default()
                    },
                );
                (Place::List(0), Some(item), None, None)
            }
            Some(Drill::RemoteArtist {
                source_key,
                id,
                name,
            }) => {
                let lent = shelves.iter().position(|s| s.key == *source_key).map(|at| {
                    (
                        at,
                        SourceGroup {
                            id: id.clone(),
                            name: name.clone(),
                            kind: SourceKind::Artist,
                            ..SourceGroup::default()
                        },
                    )
                });
                (source_place, None, lent, None)
            }
            Some(Drill::RemoteAlbum {
                source_key,
                id,
                title,
                subtitle,
            }) => {
                let lent = shelves.iter().position(|s| s.key == *source_key).map(|at| {
                    (
                        at,
                        SourceGroup {
                            id: id.clone(),
                            name: title.clone(),
                            detail: subtitle.clone(),
                            kind: SourceKind::Album,
                        },
                    )
                });
                (source_place, None, None, lent)
            }
            None if self.active_chip == ChipKind::Playlists => (Place::Playlists, None, None, None),
            None if !typed.is_empty() => (source_place, None, None, None),
            _ => (self.active_chip.place(), None, None, None),
        }
    }

    /// Builds the active SQLite track [`View`] using `alpaca_shelves::Place::tracks`.
    pub(crate) fn track_view(&self, index: &Index) -> View {
        let narrowed = match self.stack.last() {
            Some(Drill::Album { id, .. }) => Scope::Album(*id),
            Some(Drill::Artist { id, .. }) => Scope::Artist(*id),
            Some(Drill::Genre { id, .. }) => Scope::Genre(*id),
            Some(Drill::Folder { id, .. }) => Scope::Folder(*id),
            _ => Scope::All,
        };
        let place = if self.stack.is_empty() {
            self.active_chip.place()
        } else {
            Place::Audio
        };
        let (scope, (sort, descending)) = place.tracks(narrowed);
        let mut view = View::of(scope).sorted(sort, descending);
        if let Some(src) = self.source_id(index) {
            view = view.within(Some(src));
        }
        let query = self.search_query.trim();
        if !query.is_empty() {
            view = view.searched(query);
        }
        view
    }

    /// Computes the full [`LibraryVm`] from current state and `index`.
    pub(crate) fn vm(&self, index: &Index) -> LibraryVm {
        let catalogs = index.catalogs().unwrap_or_default();
        let source_switcher = self.source_switcher(index, &catalogs);
        let at_root = self.at_root();
        let title = match self.stack.last() {
            None => "Library".to_string(),
            Some(
                Drill::Artist { name, .. }
                | Drill::Genre { name, .. }
                | Drill::Folder { name, .. }
                | Drill::Playlist { name, .. }
                | Drill::RemoteArtist { name, .. },
            ) => name.clone(),
            Some(Drill::Album { title, .. } | Drill::RemoteAlbum { title, .. }) => title.clone(),
        };
        let album_header = match self.stack.last() {
            Some(Drill::Album {
                title,
                subtitle,
                cover_location,
                ..
            }) => Some(AlbumHeaderVm {
                title: title.clone(),
                subtitle: subtitle.clone(),
                cover_location: cover_location.clone(),
            }),
            Some(Drill::RemoteAlbum {
                title, subtitle, ..
            }) => Some(AlbumHeaderVm {
                title: title.clone(),
                subtitle: subtitle.clone(),
                cover_location: self.live.look.beyond.first().map(|t| t.location.clone()),
            }),
            _ => None,
        };
        let artist_header = match self.stack.last() {
            Some(Drill::Artist { id, name }) => {
                let src = self.source_id(index);
                let q = self.search_query.trim();
                let albums = index.album_count(src, Some(*id), q).unwrap_or(0);
                let tracks = index.count(&self.track_view(index)).unwrap_or(0);
                Some(ArtistHeaderVm {
                    name: name.clone(),
                    subtitle: format_artist_counts(albums, tracks),
                })
            }
            Some(Drill::RemoteArtist { name, .. }) => {
                let albums = self.live.look.albums.len();
                let tracks = self.live.look.beyond.len();
                let subtitle = if tracks > 0 {
                    format_artist_counts(albums, tracks)
                } else if albums > 0 {
                    format!("{albums} {}", if albums == 1 { "album" } else { "albums" })
                } else {
                    String::new()
                };
                Some(ArtistHeaderVm {
                    name: name.clone(),
                    subtitle,
                })
            }
            _ => None,
        };
        let visible = self.visible_chips();
        let active_chip = visible
            .iter()
            .position(|c| *c == self.active_chip)
            .unwrap_or(0);
        let chips = visible
            .iter()
            .map(|c| ChipVm {
                id: c.id().to_string(),
                label: c.label().to_string(),
            })
            .collect();
        LibraryVm {
            title,
            at_root,
            source_switcher: at_root.then_some(source_switcher).flatten(),
            chips,
            active_chip,
            search_open: self.search_open,
            search_query: self.search_query.clone(),
            view: self.view_kind(),
            album_header,
            artist_header,
            item_count: self.item_count(index),
            playing_location: self.playing_location.clone(),
            playing_active: self.playing_active,
            asking: self.live.asking,
        }
    }

    /// Emits a source switcher when 2+ sources exist (including local `FILES` when present).
    fn source_switcher(&self, index: &Index, catalogs: &[Group]) -> Option<SourceSwitcherVm> {
        let has_files = index
            .count(&View::of(Scope::All).within(Some(FILES)))
            .unwrap_or(0)
            > 0;
        let has_phone_catalog = catalogs.iter().any(|c| c.by.eq_ignore_ascii_case("phone"));
        let local_files_extra = usize::from(has_files && !has_phone_catalog);
        let extra_shelves: Vec<&Shelf> = self
            .live
            .shelves
            .iter()
            .filter(|s| {
                !s.key.is_empty()
                    && !s.key.eq_ignore_ascii_case("phone")
                    && !catalogs.iter().any(|c| c.by.eq_ignore_ascii_case(&s.key))
            })
            .collect();
        if catalogs.len() + local_files_extra + extra_shelves.len() <= 1 {
            return None;
        }
        let mut options =
            Vec::with_capacity(catalogs.len() + local_files_extra + extra_shelves.len() + 1);
        options.push(SourceOptionVm {
            key: String::new(),
            label: "All Sources".to_string(),
        });
        if has_files && !has_phone_catalog {
            options.push(SourceOptionVm {
                key: "files".to_string(),
                label: "This Device".to_string(),
            });
        }
        for catalog in catalogs {
            let label = if catalog.by.eq_ignore_ascii_case("phone")
                || catalog.name.eq_ignore_ascii_case("phone")
            {
                "This Phone".to_string()
            } else {
                catalog.name.clone()
            };
            options.push(SourceOptionVm {
                key: catalog.by.clone(),
                label,
            });
        }
        for shelf in extra_shelves {
            options.push(SourceOptionVm {
                key: shelf.key.clone(),
                label: shelf.name.clone(),
            });
        }
        let active_label = options
            .iter()
            .find(|o| o.key.eq_ignore_ascii_case(&self.source_key))
            .map_or_else(|| "All Sources".to_string(), |o| o.label.clone());
        Some(SourceSwitcherVm {
            active_label,
            active_key: self.source_key.clone(),
            options,
        })
    }

    fn filtered_playlists(&self) -> Vec<&Listed> {
        let q = self.search_query.trim().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        self.live
            .playlists
            .iter()
            .filter(|(key, list)| {
                if !self.source_key.is_empty() && !key.eq_ignore_ascii_case(&self.source_key) {
                    return false;
                }
                if words.is_empty() {
                    return true;
                }
                let hay = format!("{} {}", list.name, list.detail).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .collect()
    }

    fn is_remote_tracks_drill(&self) -> bool {
        matches!(
            self.stack.last(),
            Some(Drill::Playlist { .. } | Drill::RemoteAlbum { .. })
        )
    }

    fn item_count(&self, index: &Index) -> usize {
        if matches!(self.stack.last(), Some(Drill::RemoteArtist { .. })) {
            return self.live.look.albums.len();
        }
        if self.is_remote_tracks_drill() {
            return self.live.look.beyond.len();
        }
        let src = self.source_id(index);
        let q = self.search_query.trim();
        match self.view_kind() {
            LibraryViewKind::AlbumsGrid => {
                index.album_count(src, None, q).unwrap_or(0) + self.live.look.albums.len()
            }
            LibraryViewKind::AlbumsList => {
                let artist = match self.stack.last() {
                    Some(Drill::Artist { id, .. }) => Some(*id),
                    _ => None,
                };
                index.album_count(src, artist, q).unwrap_or(0)
            }
            LibraryViewKind::ArtistsList => {
                index.artist_count(src, q).unwrap_or(0) + self.live.look.artists.len()
            }
            LibraryViewKind::FoldersList => index.folder_count(q).unwrap_or(0),
            LibraryViewKind::GenresList => index.genre_count().unwrap_or(0),
            LibraryViewKind::PlaylistsList => self.filtered_playlists().len(),
            LibraryViewKind::TracksList => {
                let local = index.count(&self.track_view(index)).unwrap_or(0);
                let remote = if self.stack.is_empty() && !q.is_empty() {
                    self.live.look.beyond.len()
                } else {
                    0
                };
                local + remote
            }
        }
    }

    /// Resolves the currently playing track metadata from SQLite or live remote results.
    fn playing_track(&self, index: &Index) -> Option<Track> {
        let loc = self.playing_location.as_ref()?;
        if let Some(found) = index
            .at(std::slice::from_ref(loc))
            .ok()
            .and_then(|mut v| v.pop())
        {
            return Some(found);
        }
        self.live
            .look
            .beyond
            .iter()
            .find(|t| &t.location == loc || &normalize_location(&t.location) == loc)
            .cloned()
    }

    /// Virtualized page of albums for `LazyVerticalGrid` / `LazyColumn`.
    pub(crate) fn albums_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<AlbumRowVm> {
        let playing = self.playing_track(index);
        if matches!(self.stack.last(), Some(Drill::RemoteArtist { .. })) {
            return self.remote_albums_slice(offset, limit, playing.as_ref());
        }
        let src = self.source_id(index);
        let artist = match self.stack.last() {
            Some(Drill::Artist { id, .. }) => Some(*id),
            _ => None,
        };
        let q = self.search_query.trim();
        let local_total = index.album_count(src, artist, q).unwrap_or(0);
        let mut out = if offset < local_total {
            let groups = index
                .albums(src, artist, q, offset, limit)
                .unwrap_or_default();
            groups
                .into_iter()
                .map(|g| {
                    let is_playing = playing.as_ref().is_some_and(|t| {
                        t.album_id == g.id
                            || (!g.name.is_empty()
                                && t.album.eq_ignore_ascii_case(&g.name)
                                && (g.by.is_empty() || t.artist.eq_ignore_ascii_case(&g.by)))
                    });
                    let title = if g.name.is_empty() {
                        "(no album)".to_string()
                    } else {
                        g.name.clone()
                    };
                    let subtitle = match (g.by.is_empty(), g.year > 0) {
                        (false, true) => format!("{} · {}", g.by, g.year),
                        (false, false) => g.by.clone(),
                        (true, true) => g.year.to_string(),
                        (true, false) => String::new(),
                    };
                    let cover_location = first_track_location(index, Scope::Album(g.id), src);
                    AlbumRowVm {
                        id: g.id,
                        title: title.clone(),
                        subtitle,
                        track_count: g.tracks,
                        cover_location,
                        tint_seed: title,
                        source_key: None,
                        remote_id: None,
                        is_playing,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        if artist.is_none() && out.len() < limit && !self.live.look.albums.is_empty() {
            let rem_offset = offset.saturating_sub(local_total);
            let rem_limit = limit - out.len();
            out.extend(self.remote_albums_slice(rem_offset, rem_limit, playing.as_ref()));
        }
        out
    }

    fn remote_albums_slice(
        &self,
        offset: usize,
        limit: usize,
        playing: Option<&Track>,
    ) -> Vec<AlbumRowVm> {
        self.live
            .look
            .albums
            .iter()
            .skip(offset)
            .take(limit)
            .enumerate()
            .map(|(idx, (at, group))| {
                let shelf = self.live.shelves.get(*at);
                let source_key = shelf.map(|s| s.key.clone());
                let subtitle = if group.detail.is_empty() {
                    shelf.map_or_else(String::new, |s| s.name.clone())
                } else {
                    group.detail.clone()
                };
                let is_playing = playing.is_some_and(|t| {
                    !group.name.is_empty() && t.album.eq_ignore_ascii_case(&group.name)
                });
                AlbumRowVm {
                    id: -((offset + idx + 1) as i64),
                    title: group.name.clone(),
                    subtitle,
                    track_count: 0,
                    cover_location: None,
                    tint_seed: group.name.clone(),
                    source_key,
                    remote_id: Some(group.id.clone()),
                    is_playing,
                }
            })
            .collect()
    }

    /// Virtualized page of artists.
    pub(crate) fn artists_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<ArtistRowVm> {
        let playing = self.playing_track(index);
        let src = self.source_id(index);
        let q = self.search_query.trim();
        let local_total = index.artist_count(src, q).unwrap_or(0);
        let mut out = if offset < local_total {
            let groups = index.artists(src, q, offset, limit).unwrap_or_default();
            groups
                .into_iter()
                .map(|g| {
                    let is_playing = playing.as_ref().is_some_and(|t| {
                        if g.name.is_empty() {
                            t.artist.is_empty()
                        } else {
                            t.artist.eq_ignore_ascii_case(&g.name)
                        }
                    });
                    let name = if g.name.is_empty() {
                        "(no artist)".to_string()
                    } else {
                        g.name
                    };
                    let subtitle = format!(
                        "{} {} · {} {}",
                        g.albums,
                        if g.albums == 1 { "album" } else { "albums" },
                        g.tracks,
                        if g.tracks == 1 { "track" } else { "tracks" },
                    );
                    ArtistRowVm {
                        id: g.id,
                        name,
                        subtitle,
                        source_key: None,
                        remote_id: None,
                        is_playing,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        if out.len() < limit && !self.live.look.artists.is_empty() {
            let rem_offset = offset.saturating_sub(local_total);
            let rem_limit = limit - out.len();
            out.extend(
                self.live
                    .look
                    .artists
                    .iter()
                    .skip(rem_offset)
                    .take(rem_limit)
                    .enumerate()
                    .map(|(idx, (at, group))| {
                        let shelf = self.live.shelves.get(*at);
                        let is_playing = playing.as_ref().is_some_and(|t| {
                            !group.name.is_empty() && t.artist.eq_ignore_ascii_case(&group.name)
                        });
                        ArtistRowVm {
                            id: -((rem_offset + idx + 1) as i64),
                            name: group.name.clone(),
                            subtitle: shelf.map_or_else(String::new, |s| s.name.clone()),
                            source_key: shelf.map(|s| s.key.clone()),
                            remote_id: Some(group.id.clone()),
                            is_playing,
                        }
                    }),
            );
        }
        out
    }

    /// Virtualized page of genres, folders, or remote source playlists.
    pub(crate) fn groups_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<GroupRowVm> {
        if self.view_kind() == LibraryViewKind::PlaylistsList {
            return self
                .filtered_playlists()
                .into_iter()
                .skip(offset)
                .take(limit)
                .enumerate()
                .map(|(idx, (source_key, list))| {
                    let source_name = self
                        .live
                        .shelves
                        .iter()
                        .find(|s| s.key == *source_key)
                        .map(|s| s.name.clone());
                    let subtitle = if list.detail.is_empty() {
                        source_name
                    } else {
                        Some(list.detail.clone())
                    };
                    GroupRowVm {
                        id: (offset + idx + 1) as i64,
                        name: list.name.clone(),
                        track_count: 0,
                        source_key: Some(source_key.clone()),
                        remote_id: Some(list.id.clone()),
                        subtitle,
                    }
                })
                .collect();
        }
        let q = self.search_query.trim();
        let groups = match self.view_kind() {
            LibraryViewKind::FoldersList => index.folders(q, offset, limit).unwrap_or_default(),
            LibraryViewKind::GenresList => index.genres(offset, limit).unwrap_or_default(),
            _ => Vec::new(),
        };
        groups
            .into_iter()
            .map(|g| GroupRowVm {
                id: g.id,
                name: if g.name.is_empty() {
                    "(unknown)".to_string()
                } else {
                    g.name
                },
                track_count: g.tracks,
                source_key: None,
                remote_id: None,
                subtitle: None,
            })
            .collect()
    }

    /// Virtualized page of tracks for the current view.
    pub(crate) fn tracks_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<TrackRowVm> {
        let in_album = matches!(
            self.stack.last(),
            Some(Drill::Album { .. } | Drill::RemoteAlbum { .. })
        );
        if self.is_remote_tracks_drill() {
            return self
                .live
                .look
                .beyond
                .iter()
                .skip(offset)
                .take(limit)
                .map(|t| self.track_row(t, in_album))
                .collect();
        }
        let view = self.track_view(index);
        let local_total = index.count(&view).unwrap_or(0);
        let mut out: Vec<TrackRowVm> = if offset < local_total {
            index
                .tracks(&view, offset, limit)
                .unwrap_or_default()
                .iter()
                .map(|t| self.track_row(t, in_album))
                .collect()
        } else {
            Vec::new()
        };
        if self.stack.is_empty()
            && !self.search_query.trim().is_empty()
            && out.len() < limit
            && !self.live.look.beyond.is_empty()
        {
            let rem_offset = offset.saturating_sub(local_total);
            let rem_limit = limit - out.len();
            out.extend(
                self.live
                    .look
                    .beyond
                    .iter()
                    .skip(rem_offset)
                    .take(rem_limit)
                    .map(|t| self.track_row(t, false)),
            );
        }
        out
    }

    fn track_row(&self, t: &Track, in_album: bool) -> TrackRowVm {
        let subtitle = if in_album || t.album.is_empty() {
            t.artist.clone()
        } else if t.artist.is_empty() {
            t.album.clone()
        } else {
            format!("{} · {}", t.artist, t.album)
        };
        let norm = normalize_location(&t.location);
        let is_playing = self
            .playing_location
            .as_deref()
            .is_some_and(|p| p == t.location || p == norm);
        TrackRowVm {
            location: t.location.clone(),
            title: t.title.clone(),
            subtitle,
            duration: format_duration(t.length_ms),
            length_ms: t.length_ms,
            is_playing,
        }
    }

    /// Collects all tracks in the active view for playback or enqueue effects.
    pub(crate) fn play_tracks(&self, index: &Index, sources: &SourceManager) -> Vec<PlayTrackVm> {
        if let Some(Drill::RemoteArtist { source_key, id, .. }) = self.stack.last() {
            if !self.live.look.beyond.is_empty() {
                return self
                    .live
                    .look
                    .beyond
                    .iter()
                    .cloned()
                    .map(play_track)
                    .collect();
            }
            return sources.group_tracks(source_key, id);
        }
        if self.is_remote_tracks_drill() {
            return self
                .live
                .look
                .beyond
                .iter()
                .cloned()
                .map(play_track)
                .collect();
        }
        let view = self.track_view(index);
        let count = index.count(&view).unwrap_or(0);
        let mut out: Vec<PlayTrackVm> = index
            .tracks(&view, 0, count)
            .unwrap_or_default()
            .into_iter()
            .map(play_track)
            .collect();
        if self.stack.is_empty() && !self.search_query.trim().is_empty() {
            out.extend(self.live.look.beyond.iter().cloned().map(play_track));
        }
        out
    }

    /// Collects all tracks for an indexed album or artist `scope` within the active source filter.
    pub(crate) fn scope_tracks(&self, index: &Index, scope: Scope) -> Vec<PlayTrackVm> {
        let (scope, (sort, descending)) = Place::Audio.tracks(scope);
        let mut view = View::of(scope).sorted(sort, descending);
        if let Some(src) = self.source_id(index) {
            view = view.within(Some(src));
        }
        let count = index.count(&view).unwrap_or(0);
        index
            .tracks(&view, 0, count)
            .unwrap_or_default()
            .into_iter()
            .map(play_track)
            .collect()
    }

    /// Collects a single track at `row` in the active view.
    pub(crate) fn single_track(&self, index: &Index, row: usize) -> Option<PlayTrackVm> {
        if self.is_remote_tracks_drill() {
            return self.live.look.beyond.get(row).cloned().map(play_track);
        }
        let view = self.track_view(index);
        let local_total = index.count(&view).unwrap_or(0);
        if row < local_total {
            return index
                .tracks(&view, row, 1)
                .unwrap_or_default()
                .into_iter()
                .next()
                .map(play_track);
        }
        if self.stack.is_empty() && !self.search_query.trim().is_empty() {
            return self
                .live
                .look
                .beyond
                .get(row - local_total)
                .cloned()
                .map(play_track);
        }
        None
    }

    /// Opens an album by id, building its editorial split header from `index`.
    pub(crate) fn open_album(&mut self, index: &Index, id: i64, title: String, subtitle: String) {
        let src = self.source_id(index);
        let cover_location = first_track_location(index, Scope::Album(id), src);
        self.stack.push(Drill::Album {
            id,
            title,
            subtitle,
            cover_location,
        });
    }
}

/// Normalizes `source:<scheme>/<id>` to `<scheme>:<id>` so comparisons match scanned SQLite rows.
pub(crate) fn normalize_location(location: &str) -> String {
    match alpaca_sources::parts(Path::new(location)) {
        Some((scheme, id)) => format!("{scheme}:{id}"),
        None => location.to_string(),
    }
}

fn index_holds_track(index: &Index, location: &str) -> bool {
    if index.holds(location).unwrap_or(false) {
        return true;
    }
    let normalized = normalize_location(location);
    normalized != location && index.holds(&normalized).unwrap_or(false)
}

fn first_track_location(index: &Index, scope: Scope, source: Option<i64>) -> Option<String> {
    let view = View::of(scope).within(source);
    index
        .tracks(&view, 0, 1)
        .ok()
        .and_then(|mut v| v.pop())
        .map(|t| t.location)
}

fn play_track(t: Track) -> PlayTrackVm {
    PlayTrackVm {
        location: t.location,
        title: t.title,
        artist: t.artist,
        length_ms: t.length_ms,
    }
}

fn format_artist_counts(albums: usize, tracks: usize) -> String {
    format!(
        "{albums} {} · {tracks} {}",
        if albums == 1 { "album" } else { "albums" },
        if tracks == 1 { "track" } else { "tracks" },
    )
}

fn format_duration(ms: i32) -> String {
    let total_secs = (ms.max(0) / 1000) as u32;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! Direction B Media Library state machine and virtualized SQLite paging.

use alpaca_library::{Group, Index, Scope, Sort, Track, View};

use crate::vm::{
    AlbumHeaderVm, AlbumRowVm, ArtistRowVm, ChipVm, GroupRowVm, LibraryViewKind, LibraryVm,
    PlayTrackVm, SourceOptionVm, SourceSwitcherVm, TrackRowVm,
};

/// Default filter chips shown on compact root views, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChipKind {
    Albums,
    Music,
    Folders,
    Genres,
    Recent,
    MostPlayed,
    History,
    Unplayed,
}

const CHIPS: [ChipKind; 8] = [
    ChipKind::Albums,
    ChipKind::Music,
    ChipKind::Folders,
    ChipKind::Genres,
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
            Self::Recent | Self::MostPlayed | Self::History | Self::Unplayed => {
                LibraryViewKind::TracksList
            }
        }
    }
}

/// One level in the drill-in navigation stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Drill {
    /// Viewing albums by a specific artist.
    Artist { id: i64, name: String },
    /// Viewing tracks of a specific album.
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
}

/// Unidirectional state for the mobile Media Library (opens directly on Albums grid).
#[derive(Default)]
pub(crate) struct LibraryState {
    pub(crate) active_chip: usize,
    /// Selected source key (`""` = All Sources, `"phone"` = local device, or a source id).
    pub(crate) source_key: String,
    pub(crate) stack: Vec<Drill>,
    pub(crate) search_open: bool,
    pub(crate) search_query: String,
    pub(crate) playing_location: Option<String>,
    pub(crate) playing_active: bool,
}

impl LibraryState {
    pub(crate) fn chip(&self) -> ChipKind {
        CHIPS
            .get(self.active_chip)
            .copied()
            .unwrap_or(ChipKind::Albums)
    }

    pub(crate) fn at_root(&self) -> bool {
        self.stack.is_empty()
    }

    pub(crate) fn view_kind(&self) -> LibraryViewKind {
        match self.stack.last() {
            None => self.chip().root_view(),
            Some(Drill::Artist { .. }) => LibraryViewKind::AlbumsList,
            Some(Drill::Album { .. } | Drill::Genre { .. } | Drill::Folder { .. }) => {
                LibraryViewKind::TracksList
            }
        }
    }

    /// Resolves `self.source_key` to a SQLite catalog row id in `index` (or `None` for All Sources).
    fn source_id(&self, index: &Index) -> Option<i64> {
        if self.source_key.is_empty() {
            return None;
        }
        let catalogs = index.catalogs().unwrap_or_default();
        catalogs
            .into_iter()
            .find(|c| c.by.eq_ignore_ascii_case(&self.source_key))
            .map(|c| c.id)
    }

    /// Builds the active track [`View`] for the current chip, source, drill-in, and search query.
    pub(crate) fn track_view(&self, index: &Index) -> View {
        let scope = match self.stack.last() {
            Some(Drill::Album { id, .. }) => Scope::Album(*id),
            Some(Drill::Artist { id, .. }) => Scope::Artist(*id),
            Some(Drill::Genre { id, .. }) => Scope::Genre(*id),
            Some(Drill::Folder { id, .. }) => Scope::Folder(*id),
            None => match self.chip() {
                ChipKind::Unplayed => Scope::Unplayed,
                _ => Scope::All,
            },
        };
        let mut view = View::of(scope);
        if let Some(src) = self.source_id(index) {
            view = view.within(Some(src));
        }
        let query = self.search_query.trim();
        if !query.is_empty() {
            view = view.searched(query);
        }
        if self.stack.is_empty() {
            match self.chip() {
                ChipKind::Recent => view = view.sorted(Sort::Added, true),
                ChipKind::MostPlayed => view = view.sorted(Sort::Plays, true),
                ChipKind::History => view = view.sorted(Sort::LastPlayed, true),
                _ => {}
            }
        }
        view
    }

    /// Computes the full [`LibraryVm`] from current state and `index`.
    pub(crate) fn vm(&self, index: &Index) -> LibraryVm {
        let catalogs = index.catalogs().unwrap_or_default();
        let source_switcher = self.source_switcher(&catalogs);
        let at_root = self.at_root();
        let title = match self.stack.last() {
            None => "Library".to_string(),
            Some(
                Drill::Artist { name, .. } | Drill::Genre { name, .. } | Drill::Folder { name, .. },
            ) => name.clone(),
            Some(Drill::Album { title, .. }) => title.clone(),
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
            _ => None,
        };
        let chips = CHIPS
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
            active_chip: self.active_chip,
            search_open: self.search_open,
            search_query: self.search_query.clone(),
            view: self.view_kind(),
            album_header,
            item_count: self.item_count(index),
            playing_location: self.playing_location.clone(),
            playing_active: self.playing_active,
        }
    }

    /// Only emits a source switcher when 2+ catalogs exist; normalizes raw `"phone"` to `"This Phone"`.
    fn source_switcher(&self, catalogs: &[Group]) -> Option<SourceSwitcherVm> {
        if catalogs.len() <= 1 {
            return None;
        }
        let mut options = Vec::with_capacity(catalogs.len() + 1);
        options.push(SourceOptionVm {
            key: String::new(),
            label: "All Sources".to_string(),
        });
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

    fn item_count(&self, index: &Index) -> usize {
        let src = self.source_id(index);
        let q = self.search_query.trim();
        match self.view_kind() {
            LibraryViewKind::AlbumsGrid => index.album_count(src, None, q).unwrap_or(0),
            LibraryViewKind::AlbumsList => {
                let artist = match self.stack.last() {
                    Some(Drill::Artist { id, .. }) => Some(*id),
                    _ => None,
                };
                index.album_count(src, artist, q).unwrap_or(0)
            }
            LibraryViewKind::ArtistsList => index.artist_count(src, q).unwrap_or(0),
            LibraryViewKind::FoldersList => index.folder_count(q).unwrap_or(0),
            LibraryViewKind::GenresList => index.genre_count().unwrap_or(0),
            LibraryViewKind::TracksList => index.count(&self.track_view(index)).unwrap_or(0),
        }
    }

    /// Virtualized page of albums for `LazyVerticalGrid` / `LazyColumn`.
    pub(crate) fn albums_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<AlbumRowVm> {
        let src = self.source_id(index);
        let artist = match self.stack.last() {
            Some(Drill::Artist { id, .. }) => Some(*id),
            _ => None,
        };
        let q = self.search_query.trim();
        let groups = index
            .albums(src, artist, q, offset, limit)
            .unwrap_or_default();
        groups
            .into_iter()
            .map(|g| {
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
        let src = self.source_id(index);
        let q = self.search_query.trim();
        let groups = index.artists(src, q, offset, limit).unwrap_or_default();
        groups
            .into_iter()
            .map(|g| {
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
                }
            })
            .collect()
    }

    /// Virtualized page of genres or folders.
    pub(crate) fn groups_page(
        &self,
        index: &Index,
        offset: usize,
        limit: usize,
    ) -> Vec<GroupRowVm> {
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
        let view = self.track_view(index);
        let in_album = matches!(self.stack.last(), Some(Drill::Album { .. }));
        let tracks = index.tracks(&view, offset, limit).unwrap_or_default();
        tracks
            .into_iter()
            .map(|t| {
                let subtitle = if in_album || t.album.is_empty() {
                    t.artist.clone()
                } else if t.artist.is_empty() {
                    t.album.clone()
                } else {
                    format!("{} · {}", t.artist, t.album)
                };
                let is_playing = self
                    .playing_location
                    .as_deref()
                    .is_some_and(|p| p == t.location);
                TrackRowVm {
                    location: t.location,
                    title: t.title,
                    subtitle,
                    duration: format_duration(t.length_ms),
                    length_ms: t.length_ms,
                    is_playing,
                }
            })
            .collect()
    }

    /// Collects all tracks in the active view for playback or enqueue effects.
    pub(crate) fn play_tracks(&self, index: &Index) -> Vec<PlayTrackVm> {
        let view = self.track_view(index);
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
        let view = self.track_view(index);
        index
            .tracks(&view, row, 1)
            .unwrap_or_default()
            .into_iter()
            .next()
            .map(play_track)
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

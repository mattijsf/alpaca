// SPDX-License-Identifier: GPL-3.0-or-later

//! In-app File Info Viewer & Editor window (`INFO_WINDOW`) integrated into [`App`].
//!
//! Works seamlessly for local audio files (full read + write of tags, lyrics, and embedded
//! multi-slot artwork via `alpaca-tags`), music source tracks (async `track_detail`,
//! multi-slot `artwork`, and `update_track` via `alpaca-sources`), and internet radio streams.

mod convert;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use alpaca_player::decode;
use alpaca_skin as skin;
use alpaca_sources::{MusicSource, TrackEdit as SourceEdit};
use alpaca_tags::{ArtworkAction, FileInfo, SourceOrigin, TagEdit};
use alpaca_ui::info::{InfoOutcome, InfoWindow, PendingSave, Spot};
use alpaca_ui::paint::{damage, draw, Shape};
use alpaca_ui::{Canvas, Rect};

use super::panels::Look;
use super::screens::Area;
use super::{App, Ask, Request, View};
use convert::{
    art_details_string, decode_preview, file_info_from_entry, file_info_from_source, role_from_key,
    to_info_doc,
};

/// The id of the File Info window among the windows a shell shows.
pub const INFO_WINDOW: u32 = 0x8000_0006;

/// Pending file picker action initiated from the File Info window.
#[derive(Debug, Clone)]
pub(super) enum PendingArtPick {
    Add { role_key: String },
    Replace { embedded_index: usize },
    Export { art_id: String },
}

/// Asynchronous reply from a background source fetch / save / artwork download.
enum AsyncReply {
    Detail {
        seq: u64,
        result: Result<FileInfo, String>,
    },
    Saved {
        seq: u64,
        result: Result<FileInfo, String>,
    },
    Art {
        seq: u64,
        art_id: String,
        result: Result<(String, Vec<u8>), String>,
    },
}

/// Live state for the open File Info window.
pub(super) struct InfoHost {
    window: InfoWindow,
    /// Playlist row when opened from the playlist (`None` when opened from the Media Library).
    row: Option<usize>,
    /// Latest full `FileInfo` backing the window (holds raw artwork bytes for export).
    data: FileInfo,
    /// Pending artwork add/replace/export picker action.
    pending_pick: Option<PendingArtPick>,
    /// Monotonic sequence number so stale async replies after Prev/Next are ignored.
    seq: u64,
    /// Channel receiving async source replies.
    rx: Option<Receiver<AsyncReply>>,
    /// Top-left corner on the desktop, in points.
    at: (i32, i32),
    canvas: Canvas,
    shapes: Vec<Shape>,
    generation: u64,
    changed: Rect,
    grab: Option<(i32, i32)>,
    pressed: bool,
    focused: bool,
}

impl InfoHost {
    fn frame(&self, look: Look) -> Area {
        let (w, h) = self.window.pixels(look.scale);
        Area::new(self.at.0, self.at.1, look.points(w), look.points(h))
    }

    fn holds(&self, look: Look, x: i32, y: i32) -> bool {
        let f = self.frame(look);
        x >= f.x && x < f.x + f.w && y >= f.y && y < f.y + f.h
    }

    fn local(&self, look: Look, x: i32, y: i32) -> (i32, i32) {
        (look.units(x - self.at.0), look.units(y - self.at.1))
    }

    fn draw(&mut self, fonts: &mut alpaca_ui::text::UiFonts, active: bool, scale: f32) -> bool {
        let (w, h) = self.window.pixels(scale);
        let shapes = self.window.draw(fonts, active && self.focused, scale);
        let whole = self.canvas.w != w || self.canvas.h != h || self.generation == 0;
        if whole {
            self.canvas = Canvas::new(w, h);
        }
        let part = if whole {
            None
        } else {
            damage(&self.shapes, &shapes)
        };
        let changed = match part {
            Some(part) if part.width <= 0 || part.height <= 0 => return false,
            Some(part) => part.cut_to(&Rect::new(0, 0, w, h)),
            None => Rect::new(0, 0, w, h),
        };
        draw(&mut self.canvas, fonts, &shapes, Some(changed));
        self.shapes = shapes;
        self.generation += 1;
        self.changed = changed;
        true
    }
}

impl App {
    /// Opens the rich File Info Viewer & Editor for playlist row `row`.
    pub fn show_file_info(&mut self, row: usize) {
        let entry = {
            let player = self.player.borrow();
            let total = player.entries().len();
            player.entries().get(row).cloned().map(|e| (e, total))
        };
        let Some((entry, total)) = entry else {
            return;
        };
        let path_str = entry.path.to_string_lossy().into_owned();
        self.open_info_target(&path_str, Some((row, total)), Some(&entry));
    }

    /// Opens the rich File Info Viewer & Editor for any track location (local file path,
    /// `source:<id>/<track>`, or radio stream URL), e.g. from the Media Library.
    pub fn show_file_info_for_location(&mut self, location: &str) {
        self.open_info_target(location, None, None);
    }

    /// Whether the File Info window is currently open.
    pub fn info_shown(&self) -> bool {
        self.info.is_some()
    }

    /// The playlist row currently shown in the File Info window, if opened from the playlist.
    pub fn info_row(&self) -> Option<usize> {
        self.info.as_ref().and_then(|h| h.row)
    }

    /// Closes the File Info window.
    pub fn close_file_info(&mut self) {
        if self.info.take().is_some() {
            self.info_moved = true;
        }
    }

    fn inspect_local_file(
        &self,
        path: &Path,
        location: &str,
        entry: Option<&alpaca_player::Entry>,
    ) -> FileInfo {
        let mut info = alpaca_tags::inspect(path).unwrap_or_else(|err| {
            let mut fallback = match entry {
                Some(e) => file_info_from_entry(e, false),
                None => FileInfo {
                    location: location.to_string(),
                    display_name: path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(location)
                        .to_string(),
                    ..FileInfo::default()
                },
            };
            fallback.capabilities = alpaca_tags::EditCapabilities::read_only(err);
            fallback
        });
        let db_rating = self.library_rating(path);
        if db_rating > 0 {
            info.stats.rating = db_rating;
        }
        info
    }

    fn open_info_target(
        &mut self,
        location: &str,
        nav: Option<(usize, usize)>,
        entry: Option<&alpaca_player::Entry>,
    ) {
        let win_title = self.tr(alpaca_i18n::Key::DialogTrackInfo).to_string();
        let path = PathBuf::from(location);
        let is_radio = decode::is_url(&path);
        let source_parts = alpaca_sources::parts(&path);

        let (data, loading, spawn_source) = if let Some((src_id, track_id)) = source_parts {
            let src = self.source_by_id(&src_id);
            let src_name = src
                .as_ref()
                .map_or_else(|| src_id.clone(), |s| s.name().to_string());
            let mut skeleton = match entry {
                Some(e) => file_info_from_entry(e, false),
                None => FileInfo {
                    location: location.to_string(),
                    display_name: track_id.clone(),
                    ..FileInfo::default()
                },
            };
            skeleton.source = SourceOrigin::MusicSource {
                id: src_id.clone(),
                name: src_name.clone(),
                track_id: track_id.clone(),
            };
            skeleton.capabilities.read_only_reason = "Loading from source…".into();
            (
                skeleton,
                src.is_some(),
                src.map(|s| (s, src_id, src_name, track_id)),
            )
        } else if is_radio {
            let info = match entry {
                Some(e) => file_info_from_entry(e, true),
                None => FileInfo {
                    location: location.to_string(),
                    display_name: location.to_string(),
                    source: SourceOrigin::RadioStream {
                        url: location.to_string(),
                    },
                    capabilities: alpaca_tags::EditCapabilities::read_only(
                        "Radio streams are read-only",
                    ),
                    ..FileInfo::default()
                },
            };
            (info, false, None)
        } else {
            (self.inspect_local_file(&path, location, entry), false, None)
        };

        let doc = to_info_doc(&data, &win_title, nav, loading);
        let row = nav.map(|(r, _)| r);

        let palette = self.palette();
        let seq = if let Some(host) = self.info.as_mut() {
            host.seq = host.seq.wrapping_add(1);
            host.row = row;
            host.data = data;
            host.pending_pick = None;
            host.rx = None;
            host.focused = true;
            host.window.palette = palette;
            host.window.set_doc(doc, true);
            host.window.status.clear();
            host.seq
        } else {
            let mut win = InfoWindow::new(doc, palette);
            win.close_left = cfg!(target_os = "macos");
            let look = self.panel_look;
            let (w, h) = win.pixels(look.scale);
            let (w, h) = (look.points(w), look.points(h));
            let view = self.view;
            let at = (
                view.x + (view.w - w).max(0) / 2,
                view.y + (view.h - h).max(0) / 3,
            );
            self.info = Some(InfoHost {
                window: win,
                row,
                data,
                pending_pick: None,
                seq: 1,
                rx: None,
                at,
                canvas: Canvas::new(0, 0),
                shapes: Vec::new(),
                generation: 0,
                changed: Rect::new(0, 0, 0, 0),
                grab: None,
                pressed: false,
                focused: true,
            });
            1
        };

        if let Some((source, src_id, src_name, track_id)) = spawn_source {
            self.spawn_source_detail(
                seq,
                source,
                location.to_string(),
                src_id,
                src_name,
                track_id,
            );
        }

        self.panel_focus(INFO_WINDOW);
        self.info_moved = true;
    }

    fn source_by_id(&self, id: &str) -> Option<Arc<dyn MusicSource>> {
        self.player
            .borrow()
            .sources()
            .iter()
            .find(|s| s.id() == id)
            .cloned()
    }

    fn spawn_source_detail(
        &mut self,
        seq: u64,
        source: Arc<dyn MusicSource>,
        location: String,
        src_id: String,
        src_name: String,
        track_id: String,
    ) {
        let (tx, rx) = channel();
        if let Some(host) = self.info.as_mut() {
            host.rx = Some(rx);
        }
        let _ = std::thread::Builder::new()
            .name("info-source-detail".into())
            .spawn(move || {
                let res = source.track_detail(&track_id).map(|detail| {
                    let mut info =
                        file_info_from_source(&location, &src_id, &src_name, &track_id, detail);
                    // Pre-fetch the primary cover art so the hero thumbnail displays immediately
                    if let Some(first) = info.artworks.first_mut() {
                        if let Ok(art) = source.artwork(&track_id, &first.id) {
                            let (w, h) =
                                alpaca_tags::image_dimensions(&art.bytes).unwrap_or((0, 0));
                            first.mime = art.mime;
                            first.width = w;
                            first.height = h;
                            first.size_bytes = art.bytes.len() as u64;
                            first.bytes = art.bytes;
                        }
                    }
                    info
                });
                let _ = tx.send(AsyncReply::Detail { seq, result: res });
            });
    }

    /// Steps the File Info window: polls async replies, updates palette, and redraws changed areas.
    pub(super) fn step_info(&mut self) -> u32 {
        let mut flags = 0;
        if std::mem::take(&mut self.info_moved) {
            flags |= skin::MOVED;
        }
        self.poll_info_async();
        let mut fonts = match self.ui_fonts.take() {
            Some(f) => f,
            None => self.ui_fonts(),
        };
        let active = self.active;
        let scale = self.panel_look.scale;
        let dark = self.dark;
        if let Some(host) = self.info.as_mut() {
            host.window.palette = if dark {
                alpaca_ui::panel::Palette::dark()
            } else {
                alpaca_ui::panel::Palette::light()
            };
            let before = (host.canvas.w, host.canvas.h);
            if host.draw(&mut fonts, active, scale) {
                flags |= skin::DRAWN;
                if before != (host.canvas.w, host.canvas.h) {
                    flags |= skin::MOVED;
                }
            }
        }
        self.ui_fonts = Some(fonts);
        flags
    }

    fn poll_info_async(&mut self) {
        let replies: Vec<AsyncReply> = self
            .info
            .as_ref()
            .and_then(|h| h.rx.as_ref())
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        if replies.is_empty() {
            return;
        }
        let win_title = self.tr(alpaca_i18n::Key::DialogTrackInfo).to_string();
        let total = self.player.borrow().entries().len();
        let mut saved_ratings: Vec<(PathBuf, u8)> = Vec::new();
        {
            let Some(host) = self.info.as_mut() else {
                return;
            };
            for reply in replies {
                match reply {
                    AsyncReply::Detail { seq, result } if seq == host.seq => match result {
                        Ok(info) => {
                            let nav = host.row.map(|r| (r, total));
                            let doc = to_info_doc(&info, &win_title, nav, false);
                            host.data = info;
                            host.window.set_doc(doc, true);
                            self.info_moved = true;
                        }
                        Err(err) => {
                            host.window.doc.loading = false;
                            host.window.set_status(err, true);
                        }
                    },
                    AsyncReply::Saved { seq, result } if seq == host.seq => match result {
                        Ok(info) => {
                            saved_ratings.push((PathBuf::from(&info.location), info.stats.rating));
                            let nav = host.row.map(|r| (r, total));
                            let doc = to_info_doc(&info, &win_title, nav, false);
                            host.data = info;
                            host.window.set_doc(doc, true);
                            host.window.set_status("Saved changes to source", false);
                            self.info_moved = true;
                        }
                        Err(err) => {
                            host.window.set_status(err, true);
                        }
                    },
                    AsyncReply::Art {
                        seq,
                        art_id,
                        result: Ok((mime, bytes)),
                    } if seq == host.seq => {
                        let (w, h) = alpaca_tags::image_dimensions(&bytes).unwrap_or((0, 0));
                        let details = art_details_string(&mime, w, h, bytes.len() as u64, "");
                        if let Some(pic) = decode_preview(&bytes, 432) {
                            host.window.set_artwork_picture(&art_id, pic, details);
                        }
                        if let Some(slot) = host.data.artworks.iter_mut().find(|a| a.id == art_id) {
                            slot.mime = mime;
                            slot.width = w;
                            slot.height = h;
                            slot.size_bytes = bytes.len() as u64;
                            slot.bytes = bytes;
                        }
                    }
                    _ => {}
                }
            }
        }
        for (loc_path, saved_rating) in saved_ratings {
            let _ = self.set_library_rating(&loc_path, saved_rating);
            self.player
                .borrow_mut()
                .set_rating_for_path(&loc_path, saved_rating);
        }
    }

    pub(super) fn info_view(&self) -> Option<View<'_>> {
        let host = self.info.as_ref().filter(|h| h.generation > 0)?;
        let look = self.panel_look;
        Some(View {
            id: INFO_WINDOW,
            frame: Area::new(
                host.at.0,
                host.at.1,
                look.points(host.canvas.w),
                look.points(host.canvas.h),
            ),
            w: host.canvas.w,
            h: host.canvas.h,
            pixels: &host.canvas.pixels,
            generation: host.generation,
            changed: host.changed,
            shadow: true,
            opacity: 100,
            passive: false,
        })
    }

    pub(super) fn info_at(&self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        self.info
            .as_ref()
            .is_some_and(|h| h.holds(self.panel_look, x, y))
    }

    pub(super) fn info_down(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let hit = self.info.as_ref().is_some_and(|h| h.holds(look, x, y));
        if let Some(host) = self.info.as_mut() {
            host.focused = hit;
        }
        if !hit {
            return false;
        }
        self.panel_focus(INFO_WINDOW);
        if let Some(host) = self.info.as_mut() {
            host.pressed = true;
            let local = host.local(look, x, y);
            if host.window.press(local.0, local.1) == Some(Spot::Title) {
                host.grab = Some((x - host.at.0, y - host.at.1));
            }
        }
        true
    }

    pub(super) fn info_move(&mut self, x: i32, y: i32) -> bool {
        if !self.info.as_ref().is_some_and(|h| h.pressed) {
            return false;
        }
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let view = self.view;
        let Some(host) = self.info.as_mut() else {
            return false;
        };
        if let Some((gx, gy)) = host.grab {
            let w = host.frame(look).w;
            let at = (
                (x - gx).clamp(view.x + 40 - w, view.x + view.w - 40),
                (y - gy).clamp(view.y, view.y + view.h - 16),
            );
            if at != host.at {
                host.at = at;
                self.info_moved = true;
            }
        } else {
            let local = host.local(look, x, y);
            host.window.hover_at(local.0, local.1);
        }
        true
    }

    pub(super) fn info_up(&mut self, x: i32, y: i32) -> bool {
        if !self.info.as_ref().is_some_and(|h| h.pressed) {
            return false;
        }
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let outcome = if let Some(host) = self.info.as_mut() {
            host.pressed = false;
            host.grab = None;
            let local = host.local(look, x, y);
            host.window.release(local.0, local.1)
        } else {
            InfoOutcome::Nothing
        };
        self.handle_info_outcome(outcome);
        true
    }

    pub(super) fn info_hover(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = self.point(x, y);
        let look = self.panel_look;
        let Some(host) = self.info.as_mut() else {
            return false;
        };
        if !host.holds(look, x, y) {
            host.window.leave();
            return false;
        }
        let local = host.local(look, x, y);
        host.window.hover_at(local.0, local.1);
        true
    }

    pub(super) fn info_leave(&mut self) {
        if let Some(host) = self.info.as_mut() {
            host.window.leave();
        }
    }

    pub(super) fn info_wheel(&mut self, at: (i32, i32), delta: f32, precise: bool) -> bool {
        let (x, y) = self.point(at.0, at.1);
        let look = self.panel_look;
        let Some(host) = self.info.as_mut() else {
            return false;
        };
        if !host.holds(look, x, y) {
            return false;
        }
        host.window.wheel(delta, precise);
        true
    }

    pub(super) fn info_key(&mut self, window: u32, key: &str) -> bool {
        if window != INFO_WINDOW {
            return false;
        }
        let Some(host) = self.info.as_mut() else {
            return false;
        };
        let outcome = host.window.key(key);
        self.handle_info_outcome(outcome);
        true
    }

    pub(super) fn info_takes_text(&self, window: u32) -> bool {
        window == INFO_WINDOW && self.info.as_ref().is_some_and(|h| h.window.takes_text())
    }

    pub(super) fn info_type_text(&mut self, text: &str) -> bool {
        self.info.as_mut().is_some_and(|h| h.window.type_text(text))
    }

    pub(super) fn info_selected_text(&self) -> Option<String> {
        self.info
            .as_ref()
            .filter(|h| h.window.takes_text())
            .map(|h| h.window.selected_text())
    }

    pub(super) fn info_focus(&mut self, window: u32) {
        if let Some(host) = self.info.as_mut() {
            host.focused = window == INFO_WINDOW;
        }
    }

    pub(super) fn move_info_by(&mut self, ids: &[u32], dx: i32, dy: i32) {
        if ids.contains(&INFO_WINDOW) {
            if let Some(host) = self.info.as_mut() {
                host.at.0 += dx;
                host.at.1 += dy;
            }
        }
    }

    pub(super) fn handle_info_picked(&mut self, ask: Ask, paths: &[PathBuf]) -> bool {
        if !matches!(ask, Ask::ArtworkImage | Ask::ExportArtwork) {
            return false;
        }
        let Some(chosen) = paths.first() else {
            if let Some(host) = self.info.as_mut() {
                host.pending_pick = None;
            }
            return true;
        };
        let pending = self.info.as_mut().and_then(|h| h.pending_pick.take());
        match pending {
            Some(PendingArtPick::Add { role_key }) => {
                self.apply_local_artwork_file(chosen, Some(&role_key), None);
            }
            Some(PendingArtPick::Replace { embedded_index }) => {
                self.apply_local_artwork_file(chosen, None, Some(embedded_index));
            }
            Some(PendingArtPick::Export { art_id }) => {
                self.export_artwork_to(chosen, &art_id);
            }
            None => {}
        }
        true
    }

    fn handle_info_outcome(&mut self, outcome: InfoOutcome) {
        match outcome {
            InfoOutcome::Nothing => {}
            InfoOutcome::Close => self.close_file_info(),
            InfoOutcome::StepTrack(delta) => {
                let target = self.info.as_ref().and_then(|h| h.row).and_then(|row| {
                    let len = self.player.borrow().entries().len() as isize;
                    let next = row as isize + delta as isize;
                    (next >= 0 && next < len).then_some(next as usize)
                });
                if let Some(next_row) = target {
                    self.show_file_info(next_row);
                }
            }
            InfoOutcome::Save(save) => self.save_info_edits(save),
            InfoOutcome::GuessFromFilename => {
                if let Some(host) = self.info.as_mut() {
                    let guessed = alpaca_tags::guess_from_filename(Path::new(&host.data.location));
                    host.window.apply_guessed_tags(&guessed);
                }
            }
            InfoOutcome::CopyText(text) => self.request(Request::Copy(text)),
            InfoOutcome::RevealFile => {
                if let Some(loc) = self.info.as_ref().map(|h| PathBuf::from(&h.data.location)) {
                    self.request(Request::Reveal(loc));
                }
            }
            InfoOutcome::AddArtwork(role_key) => {
                if let Some(host) = self.info.as_mut() {
                    host.pending_pick = Some(PendingArtPick::Add { role_key });
                }
                self.request(Request::Ask(Ask::ArtworkImage));
            }
            InfoOutcome::ReplaceArtwork(index) => {
                if let Some(host) = self.info.as_mut() {
                    host.pending_pick = Some(PendingArtPick::Replace {
                        embedded_index: index,
                    });
                }
                self.request(Request::Ask(Ask::ArtworkImage));
            }
            InfoOutcome::SetArtworkRole(index, role_key) => {
                self.write_local_edit(
                    &TagEdit {
                        artwork_ops: vec![ArtworkAction::SetRole {
                            index,
                            role: role_from_key(&role_key),
                            description: None,
                        }],
                        ..TagEdit::default()
                    },
                    "Updated artwork type",
                );
            }
            InfoOutcome::RemoveArtwork(index) => {
                self.write_local_edit(
                    &TagEdit {
                        artwork_ops: vec![ArtworkAction::Remove { index }],
                        ..TagEdit::default()
                    },
                    "Removed artwork",
                );
            }
            InfoOutcome::ExportArtwork(art_id) => {
                if let Some(host) = self.info.as_mut() {
                    host.pending_pick = Some(PendingArtPick::Export { art_id });
                }
                self.request(Request::Ask(Ask::ExportArtwork));
            }
            InfoOutcome::LoadArtwork(art_id) => self.load_source_artwork(&art_id),
            InfoOutcome::SetRating(rating) => {
                self.apply_rating_edit(rating);
            }
            InfoOutcome::ToggleFavorite(fav) => {
                self.save_source_edit(SourceEdit {
                    favorite: Some(fav),
                    ..SourceEdit::default()
                });
            }
        }
    }

    fn save_info_edits(&mut self, save: PendingSave) {
        let origin = self.info.as_ref().map(|h| h.data.source.clone());
        match origin {
            Some(SourceOrigin::LocalFile) => {
                self.write_local_edit(
                    &TagEdit {
                        fields: save.fields,
                        lyrics: save.lyrics,
                        ..TagEdit::default()
                    },
                    "Saved tags to file",
                );
            }
            Some(SourceOrigin::MusicSource { .. }) => {
                self.save_source_edit(SourceEdit {
                    fields: save.fields,
                    lyrics: save.lyrics,
                    ..SourceEdit::default()
                });
            }
            _ => {}
        }
    }

    fn apply_rating_edit(&mut self, rating: u8) {
        let clamped = rating.min(100);
        let origin = self.info.as_ref().map(|h| {
            (
                h.data.source.clone(),
                PathBuf::from(&h.data.location),
                h.row,
            )
        });
        let Some((source, path, row)) = origin else {
            return;
        };
        match source {
            SourceOrigin::LocalFile => {
                let in_library = self.set_library_rating(&path, clamped);
                self.player.borrow_mut().set_rating_for_path(&path, clamped);
                if self.write_ratings_to_files() {
                    self.write_local_edit(
                        &TagEdit {
                            rating: Some(clamped),
                            ..TagEdit::default()
                        },
                        if in_library {
                            "Saved rating to library and file"
                        } else {
                            "Saved rating to file"
                        },
                    );
                } else {
                    let win_title = self.tr(alpaca_i18n::Key::DialogTrackInfo).to_string();
                    let total = self.player.borrow().entries().len();
                    let nav = row.map(|r| (r, total));
                    if let Some(host) = self.info.as_mut() {
                        host.data.stats.rating = clamped;
                        let doc = to_info_doc(&host.data, &win_title, nav, false);
                        host.window.set_doc(doc, true);
                        host.window.set_status(
                            if in_library {
                                "Saved rating to library"
                            } else {
                                "Updated rating (not in library; enable file tag writing to persist)"
                            },
                            false,
                        );
                    }
                    self.info_moved = true;
                }
            }
            SourceOrigin::MusicSource { .. } => {
                self.save_source_edit(SourceEdit {
                    rating: Some(clamped),
                    ..SourceEdit::default()
                });
            }
            SourceOrigin::RadioStream { .. } => {}
        }
    }

    /// Persists a rating (`0..=100`) requested from a skin (e.g. Bento's star bar) without
    /// blocking the skin tick: updates the library DB immediately, spawns background tag or
    /// source writes as needed, and keeps an open File Info window in sync.
    pub(super) fn persist_skin_rating(&mut self, path: &Path, rating: u8) {
        let clamped = rating.min(100);
        let _ = self.set_library_rating(path, clamped);
        if let Some((src_id, track_id)) = alpaca_sources::parts(path) {
            if let Some(source) = self.source_by_id(&src_id) {
                let edit = SourceEdit {
                    rating: Some(clamped),
                    ..SourceEdit::default()
                };
                let _ = std::thread::Builder::new()
                    .name("skin-source-rate".into())
                    .spawn(move || {
                        let _ = source.update_track(&track_id, &edit);
                    });
            }
        } else if self.write_ratings_to_files() {
            let file = path.to_path_buf();
            let edit = TagEdit {
                rating: Some(clamped),
                ..TagEdit::default()
            };
            let _ = std::thread::Builder::new()
                .name("skin-tag-rate".into())
                .spawn(move || {
                    let _ = alpaca_tags::write(&file, &edit);
                });
        }
        let loc = path.to_string_lossy();
        let total = self.player.borrow().entries().len();
        let win_title = self.tr(alpaca_i18n::Key::DialogTrackInfo).to_string();
        if let Some(host) = self.info.as_mut() {
            if host.data.location == loc {
                host.data.stats.rating = clamped;
                let nav = host.row.map(|r| (r, total));
                let doc = to_info_doc(&host.data, &win_title, nav, false);
                host.window.set_doc(doc, true);
                self.info_moved = true;
            }
        }
    }

    fn write_local_edit(&mut self, edit: &TagEdit, ok_message: &str) {
        let Some((path, row)) = self
            .info
            .as_ref()
            .map(|h| (PathBuf::from(&h.data.location), h.row))
        else {
            return;
        };
        let win_title = self.tr(alpaca_i18n::Key::DialogTrackInfo).to_string();
        match alpaca_tags::write(&path, edit) {
            Ok(refreshed) => {
                // Refresh playlist metadata & skin title live
                if let Some(r) = row {
                    self.player.borrow_mut().reread(&[r]);
                    self.refresh_skin();
                } else {
                    let matching: Vec<usize> = self
                        .player
                        .borrow()
                        .entries()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, e)| (e.path == path).then_some(i))
                        .collect();
                    if !matching.is_empty() {
                        self.player.borrow_mut().reread(&matching);
                        self.refresh_skin();
                    }
                }
                let total = self.player.borrow().entries().len();
                let nav = row.map(|r| (r, total));
                let doc = to_info_doc(&refreshed, &win_title, nav, false);
                if let Some(host) = self.info.as_mut() {
                    host.data = refreshed;
                    host.window.set_doc(doc, true);
                    host.window.set_status(ok_message, false);
                }
                self.info_moved = true;
            }
            Err(err) => {
                if let Some(host) = self.info.as_mut() {
                    host.window.set_status(err, true);
                }
            }
        }
    }

    fn apply_local_artwork_file(
        &mut self,
        image_path: &Path,
        add_role: Option<&str>,
        replace_index: Option<usize>,
    ) {
        let bytes = match std::fs::read(image_path) {
            Ok(b) => b,
            Err(e) => {
                if let Some(host) = self.info.as_mut() {
                    host.window
                        .set_status(format!("Could not read image: {e}"), true);
                }
                return;
            }
        };
        let mime = alpaca_tags::sniff_image_mime(&bytes).to_string();
        let op = if let Some(index) = replace_index {
            let role = self
                .info
                .as_ref()
                .and_then(|h| {
                    h.data
                        .artworks
                        .iter()
                        .find(|a| a.embedded_index == Some(index))
                        .map(|a| a.role)
                })
                .unwrap_or(alpaca_tags::ArtworkRole::FrontCover);
            ArtworkAction::Replace {
                index,
                role,
                mime,
                description: String::new(),
                bytes,
            }
        } else {
            ArtworkAction::Add {
                role: role_from_key(add_role.unwrap_or("front")),
                mime,
                description: String::new(),
                bytes,
            }
        };
        self.write_local_edit(
            &TagEdit {
                artwork_ops: vec![op],
                ..TagEdit::default()
            },
            "Saved artwork to file",
        );
    }

    fn export_artwork_to(&mut self, dest: &Path, art_id: &str) {
        let bytes = self.info.as_ref().and_then(|h| {
            h.data
                .artworks
                .iter()
                .find(|a| a.id == art_id)
                .map(|a| a.bytes.clone())
        });
        let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
            if let Some(host) = self.info.as_mut() {
                host.window.set_status("Artwork not loaded yet", true);
            }
            return;
        };
        match std::fs::write(dest, bytes) {
            Ok(()) => {
                if let Some(host) = self.info.as_mut() {
                    host.window.set_status("Exported artwork", false);
                }
            }
            Err(e) => {
                if let Some(host) = self.info.as_mut() {
                    host.window.set_status(format!("Export failed: {e}"), true);
                }
            }
        }
    }

    fn save_source_edit(&mut self, edit: SourceEdit) {
        let Some((seq, loc, src_id, src_name, track_id)) = self.info.as_ref().and_then(|h| {
            if let SourceOrigin::MusicSource { id, name, track_id } = &h.data.source {
                Some((
                    h.seq,
                    h.data.location.clone(),
                    id.clone(),
                    name.clone(),
                    track_id.clone(),
                ))
            } else {
                None
            }
        }) else {
            return;
        };
        let Some(source) = self.source_by_id(&src_id) else {
            return;
        };
        let (tx, rx) = channel();
        if let Some(host) = self.info.as_mut() {
            host.rx = Some(rx);
            host.window.set_status("Saving to source…", false);
        }
        let _ = std::thread::Builder::new()
            .name("info-source-save".into())
            .spawn(move || {
                let res = source.update_track(&track_id, &edit).map(|detail| {
                    file_info_from_source(&loc, &src_id, &src_name, &track_id, detail)
                });
                let _ = tx.send(AsyncReply::Saved { seq, result: res });
            });
    }

    fn load_source_artwork(&mut self, art_id: &str) {
        let Some((seq, src_id, track_id)) = self.info.as_ref().and_then(|h| {
            if let SourceOrigin::MusicSource { id, track_id, .. } = &h.data.source {
                Some((h.seq, id.clone(), track_id.clone()))
            } else {
                None
            }
        }) else {
            return;
        };
        let Some(source) = self.source_by_id(&src_id) else {
            return;
        };
        let (tx, rx) = channel();
        if let Some(host) = self.info.as_mut() {
            host.rx = Some(rx);
        }
        let art_id = art_id.to_string();
        let _ = std::thread::Builder::new()
            .name("info-source-art".into())
            .spawn(move || {
                let res = source
                    .artwork(&track_id, &art_id)
                    .map(|a| (a.mime, a.bytes));
                let _ = tx.send(AsyncReply::Art {
                    seq,
                    art_id,
                    result: res,
                });
            });
    }
}

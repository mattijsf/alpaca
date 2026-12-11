// SPDX-License-Identifier: GPL-3.0-or-later

//! Compact, adaptive File Info Viewer & Editor window drawn by `alpaca-ui`.
//!
//! Displays a hero header (artwork thumbnail, title/artist/album, quality pills, source
//! badge, optional Prev/Next navigation), adaptive tabs (only showing Artwork/Lyrics when
//! present or in Edit mode), inline tag & multiline lyrics editing, multi-slot artwork
//! gallery (Front, Back, Disc, Leaflet, Backdrop, Folder art), technical specs with
//! loudness/`ReplayGain`, and a collapsible Raw Tags drawer.

mod draw;
mod draw_tabs;
mod model;

pub use model::{
    InfoArt, InfoDoc, InfoField, InfoLyricLine, InfoLyrics, InfoOutcome, InfoTab, PendingSave,
};

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::field::Field;
use crate::paint::{Picture, Shape};
use crate::panel::Palette;
use crate::parts::CLOSE_DOT;
use crate::text::UiFonts;
use crate::Rect;

/// Window width in units (compact, fits beside classic/modern skins).
pub(super) const WIN_W: i32 = 560;
/// Minimum and maximum window heights in units.
pub(super) const MIN_H: i32 = 380;
pub(super) const MAX_H: i32 = 620;
/// Top draggable title bar height.
pub(super) const TOP_H: i32 = 40;
/// Hero header height (cover + title/subtitle + quality pills).
pub(super) const HERO_H: i32 = 96;
/// Adaptive segmented tab strip height.
pub(super) const TAB_H: i32 = 36;
/// Optional footer status strip height.
pub(super) const FOOTER_H: i32 = 28;
/// Horizontal padding inside the window.
pub(super) const PAD: i32 = 16;
/// Corner radius of the outer window.
pub(super) const RADIUS: f32 = 10.0;
/// Close button size when on the right (Windows/Linux).
pub(super) const CLOSE_BTN: i32 = 26;
/// Thumbnail size in the hero header.
pub(super) const HERO_ART: i32 = 76;
/// Large artwork preview side in the Artwork tab.
pub(super) const ART_PREVIEW: i32 = 216;
/// Small artwork thumbnail strip tile size.
pub(super) const ART_THUMB: i32 = 48;
/// Height of one read-only key/value row.
pub(super) const KV_ROW_H: i32 = 28;
/// Height of one editable field row (label + box).
pub(super) const EDIT_ROW_H: i32 = 48;
/// Line height inside the Lyrics viewer/editor.
pub(super) const LYRIC_LINE_H: i32 = 20;

/// Standard artwork role cycle order when clicking the Role button.
const ART_ROLES: &[(&str, &str)] = &[
    ("front", "Front Cover"),
    ("back", "Back Cover"),
    ("disc", "Disc / Media"),
    ("leaflet", "Leaflet / Booklet"),
    ("artist", "Artist"),
    ("logo", "Logo"),
    ("illustration", "Illustration"),
    ("other", "Other"),
];

/// Interactive hit spot in the File Info window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Draggable title bar.
    Title,
    /// Window close button.
    Close,
    /// Previous track arrow.
    PrevTrack,
    /// Next track arrow.
    NextTrack,
    /// Hero cover thumbnail (jumps to Artwork tab).
    HeroArt,
    /// Segmented tab button.
    Tab(InfoTab),
    /// Toggle Edit mode on.
    Edit,
    /// Cancel edits and exit Edit mode.
    CancelEdit,
    /// Save edits.
    Save,
    /// Read-only tag or spec row (copies value).
    CopyValue(usize),
    /// Editable tag input field by index into `edit_fields`.
    EditField(usize),
    /// Add-field chip by index into `addable_fields`.
    AddField(usize),
    /// Guess tags from filename button.
    GuessFilename,
    /// Star rating button (1..=5).
    Star(u8),
    /// Favorite / heart button.
    Favorite,
    /// Select artwork thumbnail at index.
    ArtThumb(usize),
    /// Add new embedded artwork.
    ArtAdd,
    /// Replace selected embedded artwork.
    ArtReplace,
    /// Cycle role of selected embedded artwork.
    ArtRole,
    /// Remove selected embedded artwork.
    ArtRemove,
    /// Export selected artwork to disk.
    ArtExport,
    /// Toggle LRC timestamps in Lyrics view.
    LyricsTimestamps,
    /// Copy lyrics to clipboard.
    LyricsCopy,
    /// Multiline lyrics editor area.
    LyricsEditor,
    /// Copy file / source location.
    CopyLocation,
    /// Reveal local file in system file manager.
    RevealFile,
    /// Toggle collapsible Raw Tags drawer.
    RawTagsToggle,
    /// Vertical scrollbar.
    Scroll,
}

/// One clickable rectangle paired with its [`Spot`], rebuilt each layout pass.
#[derive(Debug, Clone)]
pub(super) struct HitBox {
    pub(super) rect: Rect,
    pub(super) spot: Spot,
}

/// Editable field state while in Edit mode.
#[derive(Debug, Clone)]
pub(super) struct EditSlot {
    pub(super) key: String,
    pub(super) label: String,
    pub(super) original: String,
    pub(super) field: Field,
    pub(super) scroll: i32,
    pub(super) compact: bool,
    pub(super) editable: bool,
}

/// Self-contained File Info Viewer & Editor window.
pub struct InfoWindow {
    /// Current inspected document.
    pub doc: InfoDoc,
    /// Active light/dark color palette.
    pub palette: Palette,
    /// Whether the close button sits on the top-left (macOS) or top-right (Windows/Linux).
    pub close_left: bool,
    /// Active tab.
    pub tab: InfoTab,
    /// True when in Edit mode.
    pub editing: bool,
    /// Selected artwork slot index in the Artwork tab.
    pub selected_art: usize,
    /// Whether LRC timestamps are shown in the Lyrics viewer.
    pub show_timestamps: bool,
    /// Whether the Raw Tags drawer in Technical is expanded.
    pub raw_expanded: bool,
    /// Transient status line shown in the slim footer (`"Saved"`, `"Copied"`, error message).
    pub status: String,
    /// True when `status` represents an error (rendered in warning tint).
    pub status_error: bool,
    /// Current vertical scroll offset in units for the content viewport.
    pub(super) scroll: i32,
    /// Maximum vertical scroll for the current content.
    pub(super) max_scroll: i32,
    /// Computed total window height in units.
    pub(super) height: i32,
    /// Active edit slots for tag fields when `editing` is true.
    pub(super) edit_slots: Vec<EditSlot>,
    /// Index of the focused tag edit slot (`None` if lyrics editor or nothing is focused).
    pub(super) focused_slot: Option<usize>,
    /// Multiline lyrics draft text while editing.
    pub(super) lyrics_draft: String,
    /// Original lyrics text for dirty tracking.
    pub(super) lyrics_original: String,
    /// Byte caret index inside `lyrics_draft`.
    pub(super) lyrics_caret: usize,
    /// True when the multiline lyrics editor has keyboard focus.
    pub(super) lyrics_focused: bool,
    /// Copyable values indexed by `Spot::CopyValue(i)`.
    pub(super) copy_values: Vec<String>,
    /// Cached hit targets from the latest layout.
    pub(super) hits: Vec<HitBox>,
    /// Hovered spot.
    pub(super) hover: Option<Spot>,
    /// Pressed spot.
    pub(super) pressed: Option<Spot>,
    /// Active scrollbar drag grab offset.
    pub(super) scroll_drag: Option<i32>,
}

impl InfoWindow {
    /// Creates a new File Info window for `doc`.
    pub fn new(doc: InfoDoc, palette: Palette) -> InfoWindow {
        let mut win = InfoWindow {
            doc,
            palette,
            close_left: false,
            tab: InfoTab::Tags,
            editing: false,
            selected_art: 0,
            show_timestamps: true,
            raw_expanded: false,
            status: String::new(),
            status_error: false,
            scroll: 0,
            max_scroll: 0,
            height: 460,
            edit_slots: Vec::new(),
            focused_slot: None,
            lyrics_draft: String::new(),
            lyrics_original: String::new(),
            lyrics_caret: 0,
            lyrics_focused: false,
            copy_values: Vec::new(),
            hits: Vec::new(),
            hover: None,
            pressed: None,
            scroll_drag: None,
        };
        win.recompute_height();
        win
    }

    /// Replaces the displayed document (for Prev/Next navigation, async load, or post-save refresh).
    pub fn set_doc(&mut self, doc: InfoDoc, keep_tab: bool) {
        self.doc = doc;
        self.editing = false;
        self.edit_slots.clear();
        self.focused_slot = None;
        self.lyrics_focused = false;
        self.scroll = 0;
        self.raw_expanded = false;
        if self.selected_art >= self.doc.artworks.len() {
            self.selected_art = 0;
        }
        if !keep_tab || !self.visible_tabs().contains(&self.tab) {
            self.tab = InfoTab::Tags;
        }
        self.recompute_height();
    }

    /// Updates a single artwork slot's decoded picture (after async source fetch).
    pub fn set_artwork_picture(&mut self, art_id: &str, picture: Arc<Picture>, details: String) {
        if let Some(art) = self.doc.artworks.iter_mut().find(|a| a.id == art_id) {
            art.picture = Some(picture);
            if !details.is_empty() {
                art.details = details;
            }
        }
    }

    /// Applies guessed tag values into the current edit fields (entering Edit mode if needed).
    pub fn apply_guessed_tags(&mut self, guessed: &BTreeMap<String, String>) {
        if !self.doc.can_edit_tags {
            return;
        }
        if !self.editing {
            self.begin_edit();
        }
        let mut applied = 0usize;
        for (key, val) in guessed {
            if val.trim().is_empty() {
                continue;
            }
            if let Some(slot) = self
                .edit_slots
                .iter_mut()
                .find(|s| s.key == *key && s.editable)
            {
                if slot.field.text().trim().is_empty() {
                    slot.field = Field::new(val);
                    slot.field.place(val.len(), false);
                    applied += 1;
                }
            }
        }
        self.status_error = false;
        self.status = if applied > 0 {
            format!("Filled {applied} empty field(s) from filename")
        } else {
            "All matching fields already have values".into()
        };
    }

    /// Sets a transient status or error message in the footer.
    pub fn set_status(&mut self, message: impl Into<String>, is_error: bool) {
        self.status = message.into();
        self.status_error = is_error;
        self.recompute_height();
    }

    /// Returns the window dimensions in device pixels at `scale`.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        (
            (WIN_W as f32 * scale).round() as i32,
            (self.height as f32 * scale).round() as i32,
        )
    }

    /// Returns which tabs are currently visible (adaptive: hides empty Artwork/Lyrics in View mode).
    pub fn visible_tabs(&self) -> Vec<InfoTab> {
        let mut tabs = vec![InfoTab::Tags];
        if !self.doc.artworks.is_empty() || (self.editing && self.doc.can_edit_artwork) {
            tabs.push(InfoTab::Artwork);
        }
        let has_lyrics = self.doc.lyrics.as_ref().is_some_and(|l| !l.is_empty());
        if has_lyrics || (self.editing && self.doc.can_edit_lyrics) {
            tabs.push(InfoTab::Lyrics);
        }
        tabs.push(InfoTab::Technical);
        tabs
    }

    /// True if any editable tag field or lyrics draft differs from the loaded document.
    pub fn is_dirty(&self) -> bool {
        if !self.editing {
            return false;
        }
        self.edit_slots
            .iter()
            .any(|s| s.editable && s.field.text().trim() != s.original.trim())
            || (self.doc.can_edit_lyrics && self.lyrics_draft.trim() != self.lyrics_original.trim())
    }

    /// True when keyboard text input should route into an active field or the lyrics editor.
    pub fn takes_text(&self) -> bool {
        self.editing && (self.focused_slot.is_some() || self.lyrics_focused)
    }

    /// Currently selected text in the focused field (for Copy / Cut).
    pub fn selected_text(&self) -> String {
        if let Some(idx) = self.focused_slot {
            if let Some(slot) = self.edit_slots.get(idx) {
                return slot.field.selected().to_string();
            }
        }
        if self.lyrics_focused {
            return self.lyrics_draft.clone();
        }
        String::new()
    }

    /// Enters Edit mode and prepares inline `Field` buffers for core + populated extended tags.
    pub fn begin_edit(&mut self) {
        if !self.doc.can_edit_anything() || self.editing {
            return;
        }
        self.editing = true;
        self.edit_slots = self
            .doc
            .fields
            .iter()
            .filter(|f| !f.extended || !f.value.is_empty())
            .map(|f| {
                let mut field = Field::new(&f.value);
                field.place(f.value.len(), false);
                EditSlot {
                    key: f.key.clone(),
                    label: f.label.clone(),
                    original: f.value.clone(),
                    field,
                    scroll: 0,
                    compact: f.compact,
                    editable: f.editable,
                }
            })
            .collect();
        self.lyrics_original = self
            .doc
            .lyrics
            .as_ref()
            .map(|l| l.editable_text.clone())
            .unwrap_or_default();
        self.lyrics_draft.clone_from(&self.lyrics_original);
        self.lyrics_caret = self.lyrics_draft.len();
        if self.tab == InfoTab::Lyrics && self.doc.can_edit_lyrics {
            self.lyrics_focused = true;
            self.focused_slot = None;
        } else {
            self.focused_slot = self.edit_slots.iter().position(|s| s.editable);
            self.lyrics_focused = false;
        }
        self.status.clear();
        self.status_error = false;
        self.recompute_height();
    }

    /// Cancels Edit mode without saving.
    pub fn cancel_edit(&mut self) {
        self.editing = false;
        self.edit_slots.clear();
        self.focused_slot = None;
        self.lyrics_focused = false;
        self.scroll = 0;
        if !self.visible_tabs().contains(&self.tab) {
            self.tab = InfoTab::Tags;
        }
        self.recompute_height();
    }

    /// Builds a [`PendingSave`] of all modified fields and lyrics.
    pub fn collect_save(&self) -> PendingSave {
        let mut fields = BTreeMap::new();
        for slot in &self.edit_slots {
            if !slot.editable {
                continue;
            }
            let now = slot.field.text().trim();
            let orig = slot.original.trim();
            if now != orig {
                fields.insert(slot.key.clone(), (!now.is_empty()).then(|| now.to_string()));
            }
        }
        let lyrics = if self.doc.can_edit_lyrics
            && self.lyrics_draft.trim() != self.lyrics_original.trim()
        {
            let trimmed = self.lyrics_draft.trim();
            Some((!trimmed.is_empty()).then(|| trimmed.to_string()))
        } else {
            None
        };
        PendingSave { fields, lyrics }
    }

    /// Remaining addable extended fields not yet present in `edit_slots`.
    pub(super) fn remaining_addable(&self) -> Vec<(String, String)> {
        self.doc
            .addable_fields
            .iter()
            .filter(|(k, _)| !self.edit_slots.iter().any(|s| s.key == *k))
            .cloned()
            .collect()
    }

    /// True if the slim status footer should be shown.
    pub(super) fn has_footer(&self) -> bool {
        !self.status.is_empty()
            || (!self.doc.can_edit_anything() && !self.doc.read_only_reason.is_empty())
    }

    /// Content viewport rectangle in window units.
    pub(super) fn content_rect(&self) -> Rect {
        let top = TOP_H + HERO_H + TAB_H;
        let bottom = self.height - if self.has_footer() { FOOTER_H } else { 0 };
        Rect::new(0, top, WIN_W, (bottom - top).max(80))
    }

    /// Recomputes an adaptive window height that stays compact for sparse files.
    pub(super) fn recompute_height(&mut self) {
        let chrome = TOP_H + HERO_H + TAB_H + if self.has_footer() { FOOTER_H } else { 0 };
        let desired_content = match self.tab {
            InfoTab::Tags if self.editing => {
                let rows = self.count_edit_rows();
                let addable = i32::from(!self.remaining_addable().is_empty());
                rows * EDIT_ROW_H + addable * 38 + 56
            }
            InfoTab::Tags => {
                let populated = self
                    .doc
                    .fields
                    .iter()
                    .filter(|f| !f.value.is_empty())
                    .count() as i32;
                let stats_h = if self.doc.play_count > 0
                    || self.doc.rating > 0
                    || self.doc.favorite.is_some()
                    || self.doc.can_rate
                    || self.doc.can_favorite
                {
                    44
                } else {
                    0
                };
                populated.max(2) * KV_ROW_H + 54 + stats_h
            }
            InfoTab::Artwork => {
                let strip = if self.doc.artworks.len() > 1 {
                    ART_THUMB + 16
                } else {
                    0
                };
                ART_PREVIEW + strip + 112
            }
            InfoTab::Lyrics => {
                let lines = if self.editing {
                    12
                } else {
                    self.doc.lyrics.as_ref().map_or(4, |l| {
                        let n = if l.synced_lines.is_empty() {
                            l.plain_lines.len()
                        } else {
                            l.synced_lines.len()
                        };
                        n.clamp(4, 16)
                    })
                };
                (lines as i32) * LYRIC_LINE_H + 74
            }
            InfoTab::Technical => {
                let tech_rows = self.doc.tech_specs.len().div_ceil(2) as i32;
                let loud = if self.doc.loudness_specs.is_empty() {
                    0
                } else {
                    self.doc.loudness_specs.len().div_ceil(2) as i32 * KV_ROW_H + 38
                };
                let raw = if self.raw_expanded {
                    (self.doc.raw_tags.len().min(10) as i32) * 24 + 38
                } else if !self.doc.raw_tags.is_empty() {
                    38
                } else {
                    0
                };
                tech_rows * KV_ROW_H + loud + raw + 150
            }
        };
        self.height = (chrome + desired_content).clamp(MIN_H, MAX_H);
    }

    fn count_edit_rows(&self) -> i32 {
        let mut rows = 0i32;
        let mut i = 0usize;
        while i < self.edit_slots.len() {
            if self.edit_slots[i].compact
                && i + 1 < self.edit_slots.len()
                && self.edit_slots[i + 1].compact
            {
                rows += 1;
                i += 2;
            } else {
                rows += 1;
                i += 1;
            }
        }
        rows
    }

    /// Returns the interactive [`Spot`] under `(x, y)` in window units, if any.
    pub fn hit(&self, x: i32, y: i32) -> Option<Spot> {
        let content = self.content_rect();
        for hb in self.hits.iter().rev() {
            if x >= hb.rect.left && x < hb.rect.right() && y >= hb.rect.top && y < hb.rect.bottom()
            {
                // Ignore content hit boxes scrolled outside the visible viewport
                if is_content_spot(&hb.spot) && (y < content.top || y >= content.bottom()) {
                    continue;
                }
                return Some(hb.spot);
            }
        }
        if (0..TOP_H).contains(&y) && (0..WIN_W).contains(&x) {
            return Some(Spot::Title);
        }
        None
    }

    /// Updates hovered spot on pointer move.
    pub fn hover_at(&mut self, x: i32, y: i32) {
        if let Some(grab) = self.scroll_drag {
            let vp = self.content_rect();
            let track_h = (vp.height - 16).max(1);
            let frac = ((y - vp.top - 8 - grab) as f32 / track_h as f32).clamp(0.0, 1.0);
            self.scroll = (frac * self.max_scroll as f32).round() as i32;
            return;
        }
        self.hover = self.hit(x, y);
    }

    /// Clears hover state when pointer leaves the window.
    pub fn leave(&mut self) {
        self.hover = None;
    }

    /// Handles mouse press at `(x, y)` in window units.
    pub fn press(&mut self, x: i32, y: i32) -> Option<Spot> {
        let spot = self.hit(x, y);
        self.pressed.clone_from(&spot);
        if spot == Some(Spot::Scroll) {
            let vp = self.content_rect();
            self.scroll_drag = Some((y - vp.top - 8).max(0));
        }
        if let Some(Spot::EditField(idx)) = spot {
            if self.edit_slots.get(idx).is_some_and(|s| s.editable) {
                self.focused_slot = Some(idx);
                self.lyrics_focused = false;
            }
        } else if spot == Some(Spot::LyricsEditor) && self.editing && self.doc.can_edit_lyrics {
            self.lyrics_focused = true;
            self.focused_slot = None;
        }
        spot
    }

    /// Handles mouse release at `(x, y)` in window units and returns an [`InfoOutcome`].
    pub fn release(&mut self, x: i32, y: i32) -> InfoOutcome {
        self.scroll_drag = None;
        let down = self.pressed.take();
        let up = self.hit(x, y);
        let Some(spot) = down.filter(|d| Some(d) == up.as_ref()) else {
            return InfoOutcome::Nothing;
        };
        self.activate_spot(spot)
    }

    /// Scrolls the content viewport by `delta` notches (positive = up) or points if `precise`.
    pub fn wheel(&mut self, delta: f32, precise: bool) {
        if self.max_scroll <= 0 {
            return;
        }
        let step = if precise { delta } else { delta * 36.0 };
        self.scroll = (self.scroll - step.round() as i32).clamp(0, self.max_scroll);
    }

    /// Inserts typed or pasted UTF-8 text into the currently focused field or lyrics editor.
    pub fn type_text(&mut self, text: &str) -> bool {
        if !self.editing {
            return false;
        }
        if let Some(idx) = self.focused_slot {
            if let Some(slot) = self.edit_slots.get_mut(idx) {
                if slot.editable {
                    slot.field.insert(text);
                    return true;
                }
            }
        }
        if self.lyrics_focused && self.doc.can_edit_lyrics {
            let clean: String = text
                .chars()
                .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
                .collect();
            if clean.is_empty() {
                return false;
            }
            let at = self.lyrics_caret.min(self.lyrics_draft.len());
            self.lyrics_draft.insert_str(at, &clean);
            self.lyrics_caret = at + clean.len();
            return true;
        }
        false
    }

    /// Handles a key press by name (`"escape"`, `"tab"`, `"shift+tab"`, `"ctrl+s"`, `"alt+left"`,
    /// `"alt+right"`, editing keys, etc.).
    pub fn key(&mut self, key: &str) -> InfoOutcome {
        match key {
            "escape" => {
                if self.editing {
                    self.cancel_edit();
                    return InfoOutcome::Nothing;
                }
                return InfoOutcome::Close;
            }
            "ctrl+s" | "cmd+s" if self.editing => {
                let save = self.collect_save();
                if save.fields.is_empty() && save.lyrics.is_none() {
                    self.cancel_edit();
                    return InfoOutcome::Nothing;
                }
                return InfoOutcome::Save(save);
            }
            "alt+left" if self.doc.can_prev && !self.editing => {
                return InfoOutcome::StepTrack(-1);
            }
            "alt+right" if self.doc.can_next && !self.editing => {
                return InfoOutcome::StepTrack(1);
            }
            _ => {}
        }

        if self.editing {
            if key == "tab" || key == "shift+tab" {
                self.cycle_focus(key == "shift+tab");
                return InfoOutcome::Nothing;
            }
            if let Some(idx) = self.focused_slot {
                if let Some(slot) = self.edit_slots.get_mut(idx) {
                    if slot.editable && slot.field.key(key) {
                        return InfoOutcome::Nothing;
                    }
                }
            } else if self.lyrics_focused && self.doc.can_edit_lyrics {
                self.lyrics_key(key);
                return InfoOutcome::Nothing;
            }
        }
        InfoOutcome::Nothing
    }

    fn cycle_focus(&mut self, reverse: bool) {
        let editable: Vec<usize> = self
            .edit_slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.editable.then_some(i))
            .collect();
        if editable.is_empty() {
            return;
        }
        let next = match self
            .focused_slot
            .and_then(|cur| editable.iter().position(|&i| i == cur))
        {
            Some(pos) => {
                if reverse {
                    editable[(pos + editable.len() - 1) % editable.len()]
                } else {
                    editable[(pos + 1) % editable.len()]
                }
            }
            None => editable[0],
        };
        self.focused_slot = Some(next);
        self.lyrics_focused = false;
    }

    fn lyrics_key(&mut self, key: &str) {
        let len = self.lyrics_draft.len();
        self.lyrics_caret = self.lyrics_caret.min(len);
        match key {
            "return" => {
                self.lyrics_draft.insert(self.lyrics_caret, '\n');
                self.lyrics_caret += 1;
            }
            "delete" => {
                if self.lyrics_caret > 0 {
                    if let Some((prev, _)) = self.lyrics_draft[..self.lyrics_caret]
                        .char_indices()
                        .next_back()
                    {
                        self.lyrics_draft.replace_range(prev..self.lyrics_caret, "");
                        self.lyrics_caret = prev;
                    }
                }
            }
            "forwarddelete" => {
                if self.lyrics_caret < len {
                    if let Some(ch) = self.lyrics_draft[self.lyrics_caret..].chars().next() {
                        self.lyrics_draft.replace_range(
                            self.lyrics_caret..self.lyrics_caret + ch.len_utf8(),
                            "",
                        );
                    }
                }
            }
            "left" => {
                if let Some((prev, _)) = self.lyrics_draft[..self.lyrics_caret]
                    .char_indices()
                    .next_back()
                {
                    self.lyrics_caret = prev;
                }
            }
            "right" => {
                if let Some(ch) = self.lyrics_draft[self.lyrics_caret..].chars().next() {
                    self.lyrics_caret += ch.len_utf8();
                }
            }
            "home" => {
                self.lyrics_caret = self.lyrics_draft[..self.lyrics_caret]
                    .rfind('\n')
                    .map_or(0, |p| p + 1);
            }
            "end" => {
                self.lyrics_caret = self.lyrics_draft[self.lyrics_caret..]
                    .find('\n')
                    .map_or(len, |p| self.lyrics_caret + p);
            }
            "ctrl+a" => {
                self.lyrics_caret = len;
            }
            _ => {}
        }
    }

    fn activate_spot(&mut self, spot: Spot) -> InfoOutcome {
        match spot {
            Spot::Close => InfoOutcome::Close,
            Spot::PrevTrack if self.doc.can_prev => InfoOutcome::StepTrack(-1),
            Spot::NextTrack if self.doc.can_next => InfoOutcome::StepTrack(1),
            Spot::HeroArt => self.select_tab(InfoTab::Artwork),
            Spot::Tab(tab) => self.select_tab(tab),
            Spot::Edit => {
                self.begin_edit();
                InfoOutcome::Nothing
            }
            Spot::CancelEdit => {
                self.cancel_edit();
                InfoOutcome::Nothing
            }
            Spot::Save => self.finish_save(),
            Spot::AddField(idx) => {
                self.add_extended_field(idx);
                InfoOutcome::Nothing
            }
            Spot::GuessFilename => InfoOutcome::GuessFromFilename,
            Spot::CopyValue(idx) => self.copy_value_at(idx),
            Spot::Star(star) if self.doc.can_rate => {
                let target = star.saturating_mul(20);
                let next = if self.doc.rating == target { 0 } else { target };
                InfoOutcome::SetRating(next)
            }
            Spot::Favorite if self.doc.can_favorite => {
                InfoOutcome::ToggleFavorite(!self.doc.favorite.unwrap_or(false))
            }
            Spot::ArtThumb(_)
            | Spot::ArtAdd
            | Spot::ArtReplace
            | Spot::ArtRole
            | Spot::ArtRemove
            | Spot::ArtExport => self.activate_art_spot(spot),
            Spot::LyricsTimestamps => {
                self.show_timestamps = !self.show_timestamps;
                InfoOutcome::Nothing
            }
            Spot::LyricsCopy => self.copy_lyrics(),
            Spot::CopyLocation if !self.doc.location.is_empty() => {
                self.set_status("Copied location to clipboard", false);
                InfoOutcome::CopyText(self.doc.location.clone())
            }
            Spot::RevealFile if self.doc.can_reveal => InfoOutcome::RevealFile,
            Spot::RawTagsToggle => {
                self.raw_expanded = !self.raw_expanded;
                self.recompute_height();
                InfoOutcome::Nothing
            }
            _ => InfoOutcome::Nothing,
        }
    }

    fn select_tab(&mut self, tab: InfoTab) -> InfoOutcome {
        if !self.visible_tabs().contains(&tab) {
            return InfoOutcome::Nothing;
        }
        self.tab = tab;
        self.scroll = 0;
        if self.editing {
            if tab == InfoTab::Lyrics && self.doc.can_edit_lyrics {
                self.lyrics_focused = true;
                self.focused_slot = None;
            } else if tab == InfoTab::Tags {
                self.lyrics_focused = false;
                if self.focused_slot.is_none() {
                    self.focused_slot = self.edit_slots.iter().position(|s| s.editable);
                }
            }
        }
        self.recompute_height();
        if tab == InfoTab::Artwork {
            return self.maybe_request_selected_art();
        }
        InfoOutcome::Nothing
    }

    fn finish_save(&mut self) -> InfoOutcome {
        let save = self.collect_save();
        if save.fields.is_empty() && save.lyrics.is_none() {
            self.cancel_edit();
            return InfoOutcome::Nothing;
        }
        InfoOutcome::Save(save)
    }

    fn add_extended_field(&mut self, idx: usize) {
        let remaining = self.remaining_addable();
        if let Some((key, label)) = remaining.get(idx) {
            let compact = matches!(key.as_str(), "bpm" | "key" | "originalyear");
            self.edit_slots.push(EditSlot {
                key: key.clone(),
                label: label.clone(),
                original: String::new(),
                field: Field::default(),
                scroll: 0,
                compact,
                editable: true,
            });
            self.focused_slot = Some(self.edit_slots.len() - 1);
            self.lyrics_focused = false;
            self.recompute_height();
        }
    }

    fn copy_value_at(&mut self, idx: usize) -> InfoOutcome {
        if let Some(val) = self.copy_values.get(idx).cloned() {
            self.set_status("Copied to clipboard", false);
            return InfoOutcome::CopyText(val);
        }
        InfoOutcome::Nothing
    }

    fn copy_lyrics(&mut self) -> InfoOutcome {
        if let Some(lyrics) = &self.doc.lyrics {
            let text = if self.show_timestamps && !lyrics.synced_lines.is_empty() {
                lyrics.editable_text.clone()
            } else {
                lyrics.plain_lines.join("\n")
            };
            if !text.is_empty() {
                self.set_status("Copied lyrics to clipboard", false);
                return InfoOutcome::CopyText(text);
            }
        }
        InfoOutcome::Nothing
    }

    fn activate_art_spot(&mut self, spot: Spot) -> InfoOutcome {
        match spot {
            Spot::ArtThumb(idx) if idx < self.doc.artworks.len() => {
                self.selected_art = idx;
                self.maybe_request_selected_art()
            }
            Spot::ArtAdd if self.doc.can_edit_artwork => {
                let role = if self.doc.artworks.iter().any(|a| a.role_key == "front") {
                    "back"
                } else {
                    "front"
                };
                InfoOutcome::AddArtwork(role.into())
            }
            Spot::ArtReplace if self.doc.can_edit_artwork => self
                .doc
                .artworks
                .get(self.selected_art)
                .and_then(|a| a.embedded_index)
                .map_or(InfoOutcome::Nothing, InfoOutcome::ReplaceArtwork),
            Spot::ArtRole if self.doc.can_edit_artwork => {
                let Some(art) = self.doc.artworks.get(self.selected_art) else {
                    return InfoOutcome::Nothing;
                };
                let Some(emb) = art.embedded_index else {
                    return InfoOutcome::Nothing;
                };
                let pos = ART_ROLES
                    .iter()
                    .position(|(k, _)| *k == art.role_key)
                    .unwrap_or(0);
                let (next_key, _) = ART_ROLES[(pos + 1) % ART_ROLES.len()];
                InfoOutcome::SetArtworkRole(emb, next_key.to_string())
            }
            Spot::ArtRemove if self.doc.can_edit_artwork => self
                .doc
                .artworks
                .get(self.selected_art)
                .and_then(|a| a.embedded_index)
                .map_or(InfoOutcome::Nothing, InfoOutcome::RemoveArtwork),
            Spot::ArtExport => self
                .doc
                .artworks
                .get(self.selected_art)
                .map_or(InfoOutcome::Nothing, |a| {
                    InfoOutcome::ExportArtwork(a.id.clone())
                }),
            _ => InfoOutcome::Nothing,
        }
    }

    fn maybe_request_selected_art(&self) -> InfoOutcome {
        if let Some(art) = self.doc.artworks.get(self.selected_art) {
            if art.picture.is_none() {
                return InfoOutcome::LoadArtwork(art.id.clone());
            }
        }
        InfoOutcome::Nothing
    }

    /// Produces the shape draw list for the entire File Info window at device `scale`.
    pub fn draw(&mut self, fonts: &mut UiFonts, active: bool, scale: f32) -> Vec<Shape> {
        draw::draw_window(self, fonts, active, scale)
    }

    /// Helper for the close button rect in the title strip.
    pub(super) fn close_rect(&self) -> Rect {
        if self.close_left {
            Rect::new(14, (TOP_H - CLOSE_DOT) / 2, CLOSE_DOT, CLOSE_DOT)
        } else {
            Rect::new(
                WIN_W - 10 - CLOSE_BTN,
                (TOP_H - CLOSE_BTN) / 2,
                CLOSE_BTN,
                CLOSE_BTN,
            )
        }
    }
}

fn is_content_spot(spot: &Spot) -> bool {
    !matches!(
        spot,
        Spot::Title
            | Spot::Close
            | Spot::PrevTrack
            | Spot::NextTrack
            | Spot::HeroArt
            | Spot::Tab(_)
            | Spot::Edit
            | Spot::CancelEdit
            | Spot::Save
            | Spot::Scroll
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::draw as paint_draw;
    use crate::Canvas;

    fn sample_doc() -> InfoDoc {
        InfoDoc {
            window_title: "File Info".into(),
            title: "Autobahn".into(),
            subtitle: "Kraftwerk · Autobahn (1974)".into(),
            quality_pills: vec!["FLAC".into(), "16-bit / 44.1 kHz".into(), "Stereo".into()],
            source_badge: "Local File".into(),
            nav_label: "1 / 4".into(),
            can_prev: false,
            can_next: true,
            fields: vec![
                InfoField {
                    key: "title".into(),
                    label: "Title".into(),
                    value: "Autobahn".into(),
                    extended: false,
                    editable: true,
                    compact: false,
                },
                InfoField {
                    key: "artist".into(),
                    label: "Artist".into(),
                    value: "Kraftwerk".into(),
                    extended: false,
                    editable: true,
                    compact: false,
                },
                InfoField {
                    key: "bpm".into(),
                    label: "BPM".into(),
                    value: String::new(),
                    extended: true,
                    editable: true,
                    compact: true,
                },
            ],
            addable_fields: vec![("bpm".into(), "BPM".into())],
            tech_specs: vec![
                ("Codec".into(), "FLAC".into()),
                ("Sample Rate".into(), "44.1 kHz".into()),
            ],
            location: "/music/Autobahn.flac".into(),
            can_reveal: true,
            can_edit_tags: true,
            can_edit_lyrics: true,
            can_edit_artwork: true,
            can_guess_filename: true,
            ..InfoDoc::default()
        }
    }

    #[test]
    fn adaptive_tabs_hide_empty_artwork_and_lyrics_until_edit_mode() {
        let mut win = InfoWindow::new(sample_doc(), Palette::dark());
        assert_eq!(win.visible_tabs(), vec![InfoTab::Tags, InfoTab::Technical]);

        win.begin_edit();
        assert_eq!(
            win.visible_tabs(),
            vec![
                InfoTab::Tags,
                InfoTab::Artwork,
                InfoTab::Lyrics,
                InfoTab::Technical
            ]
        );
        assert!(win.takes_text());

        // Type into focused field (Title) and collect save diff
        assert!(win.type_text(" (Remaster)"));
        assert!(win.is_dirty());
        let saved = win.collect_save();
        assert_eq!(
            saved.fields.get("title"),
            Some(&Some("Autobahn (Remaster)".into()))
        );
    }

    #[test]
    fn renders_cleanly_at_1x_and_2x_scale() {
        let mut win = InfoWindow::new(sample_doc(), Palette::dark());
        let mut fonts = UiFonts::new(None, None);
        for scale in [1.0, 2.0] {
            let shapes = win.draw(&mut fonts, true, scale);
            let (w, h) = win.pixels(scale);
            let mut canvas = Canvas::new(w, h);
            paint_draw(&mut canvas, &mut fonts, &shapes, None);
            assert!(w > 0 && h > 0);
            assert_eq!(canvas.pixels[(h / 2 * w + w / 2) as usize] >> 24, 0xff);
        }
    }
}

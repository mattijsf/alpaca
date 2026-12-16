// SPDX-License-Identifier: GPL-3.0-or-later

//! A window of controls the core draws itself: pages of rows, laid out, drawn and answered
//! here, the same on every system. A shell shows its pixels as it shows a skin window's.
//!
//! The rows are of several kinds ([`Kind`]): a heading, a collapsible group header, a toggle,
//! a choice, a slider, a vertical fader bank, side-by-side columns, an action and text to read.
//! What a row means is the app's; a panel only says which row the listener set to what
//! ([`Change`]).
//!
//! A panel looks the same under every skin: the pages listed at its left, the rows of the
//! page shown in groups at its right, light or dark as the system is ([`Palette`]). It is
//! drawn with [`crate::paint`] at the screen's own pixels, however large the skin is shown.
//!
//! The keys work it too ([`Panel::key`]): Tab goes through the list of pages and the rows
//! that can be set, the arrows set what has the keys, Space or Return presses it.
//!
//! Everything is in units from the panel's top left corner: a unit is a point on a screen of
//! the usual sharpness, and [`Panel::draw`] takes how many pixels one is.

mod draw;
pub(crate) mod fader;
mod palette;
mod rows;

pub use palette::Palette;
pub use rows::{Change, Fader, Kind, Outcome, Page, Row, Spot};

use crate::Rect;

/// How wide the list of pages is.
const SIDE_W: i32 = 190;
/// Default width of the part with the rows.
const CONTENT_W: i32 = 480;
/// Wider content width for pages with side-by-side columns.
const COLUMNS_CONTENT_W: i32 = 620;
/// Minimum width of one side-by-side column before [`Kind::Columns`] stacks vertically.
const MIN_COL_WIDTH: i32 = 220;
/// Gap between side-by-side columns inside [`Kind::Columns`].
const COL_GAP: i32 = 12;
/// The strip along the top, which the panel is dragged by: the close button, the panel's
/// title and the title of the page shown.
const TOP: i32 = 52;
/// The room left and right of the rows.
const PAD: i32 = 28;
/// The room under the last row.
const BOTTOM: i32 = 24;
/// The least a panel is high.
const MIN_H: i32 = 380;
/// Default cap on height for panels that use studio layouts (fader banks / columns / groups).
const STUDIO_MAX_H: i32 = 680;
/// Width reserved for the vertical scrollbar inside the right padding when content overflows.
const VSCROLL_W: i32 = 6;
/// How round the panel's corners are.
const RADIUS: i32 = 10;
/// A page's name in the list: how high, and how far one is from the next.
const ITEM_H: i32 = 30;
const ITEM_PITCH: i32 = 32;
/// The room left and right of the names.
const ITEM_PAD: i32 = 10;
/// A row's height.
const ROW_H: i32 = 38;
/// A stacked compact slider's height inside a narrow column.
const COMPACT_SLIDER_H: i32 = 52;
/// A group header's height.
const GROUP_HEAD_H: i32 = 36;
/// A heading's height: the first of a page stands closer to the top.
const HEAD_H: i32 = 42;
const HEAD_FIRST_H: i32 = 28;
/// The room between two groups of rows when the second has no title.
const HEAD_GAP: i32 = 18;
/// Vertical gap before a standalone group header card.
const GROUP_GAP: i32 = 12;
/// The room between a group's edge and what its rows show.
const INSET: i32 = 14;
/// A choice's button.
const CHOICE_W: i32 = 170;
const CONTROL_H: i32 = 26;
/// A toggle's switch and the knob in it.
const SWITCH_W: i32 = 36;
const SWITCH_H: i32 = 20;
const KNOB: i32 = 16;
/// Where a slider's track starts in its row, and how wide its value is shown.
const TRACK_X: i32 = 160;
/// Width threshold below which a slider switches to a stacked label+readout / full-width track.
const COMPACT_SLIDER_W: i32 = 380;
/// How much of its box's color lies over a row that is switched off, of 255.
const OFF_WASH: u8 = 150;
const VALUE_W: i32 = 56;
/// The close button where it is a button with a cross, and where it is the red dot of a Mac.
const CLOSE: i32 = 28;
const CLOSE_DOT: i32 = 12;
/// The sizes of the text.
const TEXT: f32 = 13.0;
const SMALL: f32 = 12.0;
const TITLE: f32 = 18.0;

/// Active drag state for a slider, fader, or cell slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Row(usize, i32),
    Fader(usize, usize, i32),
    Cell(usize, usize, usize, i32),
    FaderScroll(usize),
    VScroll { grab_offset: i32 },
}

/// A window of controls.
pub struct Panel {
    /// The window's title.
    pub title: String,
    pages: Vec<Page>,
    page: usize,
    /// The colors it draws in.
    pub palette: Palette,
    /// Where the mouse went down, while it is down.
    pressed: Option<Spot>,
    /// The spot under the mouse with no button down.
    hover: Option<Spot>,
    /// Active drag target and its live value while the mouse button is held.
    dragged: Option<DragTarget>,
    /// Last pointer position seen during drag, for fine (Shift) relative drags.
    last_drag_pos: Option<(i32, i32)>,
    /// Whether Shift is held for fine adjustment.
    fine: bool,
    /// What the keys go to, once Tab was pressed: the list of pages, or a row. A press of
    /// the mouse takes it away again.
    focus: Option<Spot>,
    /// Whether the close button is the red dot at the top left, as a Mac's windows have it;
    /// else a cross at the top right.
    close_left: bool,
    /// Optional maximum outer `(width, height)` in panel units (for fitting smaller screens).
    max_size: Option<(i32, i32)>,
    /// Vertical scroll offset of the active page's content pane, in units.
    scroll_y: i32,
    /// Vertical scroll offset of the sidebar list, in units.
    side_scroll_y: i32,
    /// Per-`(page, row)` horizontal scroll offsets for [`Kind::FaderBank`] rows.
    fader_scrolls: Vec<((usize, usize), i32)>,
}

impl Panel {
    /// A panel titled `title` with `pages`, its first page shown.
    pub fn new(title: &str, pages: Vec<Page>, palette: Palette) -> Panel {
        Panel {
            title: title.to_string(),
            pages,
            page: 0,
            palette,
            pressed: None,
            hover: None,
            dragged: None,
            last_drag_pos: None,
            fine: false,
            focus: None,
            close_left: cfg!(target_os = "macos"),
            max_size: None,
            scroll_y: 0,
            side_scroll_y: 0,
            fader_scrolls: Vec::new(),
        }
    }

    /// Puts the close button at the top left, as a Mac's windows have it, or at the top
    /// right. A new panel has it where the system it is built for has it.
    pub fn set_close_left(&mut self, left: bool) {
        self.close_left = left;
    }

    /// Sets the largest outer `(width, height)` in panel units that this panel may take.
    /// Pages taller than the cap scroll vertically; fader banks wider than the cap scroll
    /// horizontally.
    pub fn set_max_size(&mut self, max_w: i32, max_h: i32) {
        self.max_size = Some((max_w.max(SIDE_W + 320), max_h.max(MIN_H)));
        self.clamp_scrolls();
    }

    /// Says whether the Shift key is held for fine drag adjustments.
    pub fn set_fine(&mut self, fine: bool) {
        self.fine = fine;
    }

    /// Gives the panel its pages anew, as their values are now. The page shown stays shown.
    pub fn set_pages(&mut self, pages: Vec<Page>) {
        self.pages = pages;
        self.page = self.page.min(self.pages.len().saturating_sub(1));
        self.clamp_scrolls();
    }

    /// The pages.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// The place of the page shown.
    pub fn page(&self) -> usize {
        self.page
    }

    /// Shows the page at `page`.
    pub fn show_page(&mut self, page: usize) {
        if page < self.pages.len() {
            if self.page != page {
                self.scroll_y = 0;
            }
            self.page = page;
            self.clamp_scrolls();
            // the keys do not stay on a row of the page that went
            if let Some(
                Spot::Row(_)
                | Spot::Tab(_)
                | Spot::GroupToggle(_)
                | Spot::Fader(_, _)
                | Spot::Cell(_, _, _)
                | Spot::CellToggle(_, _, _),
            ) = self.focus
            {
                self.focus = Some(Spot::Tab(page));
            }
        }
    }

    /// Whether any page uses studio layout controls (fader banks, columns, or group headers).
    fn has_studio_layout(&self) -> bool {
        self.pages.iter().any(|p| {
            p.rows.iter().any(|r| {
                matches!(
                    r.kind,
                    Kind::FaderBank { .. } | Kind::Columns(_) | Kind::GroupHeader { .. }
                )
            })
        })
    }

    /// Width of the right-hand content pane, widening cleanly for the active page's fader
    /// banks and side-by-side columns while keeping standard pages at [`CONTENT_W`].
    pub(super) fn content_w(&self) -> i32 {
        let mut desired = CONTENT_W;
        if let Some(page) = self.pages.get(self.page) {
            for row in &page.rows {
                match &row.kind {
                    Kind::FaderBank { faders, scale } => {
                        let w = fader::desired_content_width(faders.len(), !scale.is_empty(), PAD);
                        desired = desired.max(w);
                    }
                    Kind::Columns(cols) if cols.len() >= 2 => {
                        desired = desired.max(COLUMNS_CONTENT_W);
                    }
                    _ => {}
                }
            }
        }
        if let Some((max_w, _)) = self.max_size {
            desired = desired.min((max_w - SIDE_W).max(320));
        }
        desired
    }

    /// Unclamped content bottom for `rows` at the panel's current content width.
    fn content_bottom(&self, rows: &[Row]) -> i32 {
        layout_rows(rows, self.content_w())
            .last()
            .map_or(TOP, Rect::bottom)
    }

    /// The panel's size: as high as its longest page and its list of pages need, capped to the
    /// maximum size when scrolling is enabled.
    pub fn size(&self) -> (i32, i32) {
        let cw = self.content_w();
        let rows = self
            .pages
            .iter()
            .filter_map(|page| layout_rows(&page.rows, cw).last().map(Rect::bottom))
            .max()
            .unwrap_or(0);
        let list = TOP + self.pages.len() as i32 * ITEM_PITCH;
        let mut h = (rows + BOTTOM).max(list + ITEM_PAD).max(MIN_H);
        let cap = match self.max_size {
            Some((_, max_h)) => Some(max_h),
            None if self.has_studio_layout() => Some(STUDIO_MAX_H),
            None => None,
        };
        if let Some(cap) = cap {
            h = h.min(cap).max(MIN_H);
        }
        (SIDE_W + cw, h)
    }

    /// Maximum vertical scroll offset for the active page's content pane.
    pub(super) fn max_scroll_y(&self) -> i32 {
        let (_, h) = self.size();
        let total = self.content_bottom(self.rows()) + BOTTOM;
        (total - h).max(0)
    }

    /// Maximum vertical scroll offset for the left sidebar page list.
    pub(super) fn max_side_scroll_y(&self) -> i32 {
        let (_, h) = self.size();
        let total = TOP + self.pages.len() as i32 * ITEM_PITCH + ITEM_PAD;
        (total - h).max(0)
    }

    fn clamp_scrolls(&mut self) {
        let max_y = self.max_scroll_y();
        self.scroll_y = self.scroll_y.clamp(0, max_y);
        let max_side = self.max_side_scroll_y();
        self.side_scroll_y = self.side_scroll_y.clamp(0, max_side);
        let row_w = self.content_w() - 2 * PAD;
        let page = self.page;
        let rows = self.pages.get(page).map_or(&[][..], |p| &p.rows);
        let mut limits = Vec::new();
        for (idx, row) in rows.iter().enumerate() {
            if let Kind::FaderBank { faders, scale } = &row.kind {
                let layout = fader::BankLayout::compute(row_w, faders.len(), !scale.is_empty());
                limits.push((idx, layout.max_scroll));
            }
        }
        for ((p, r), off) in &mut self.fader_scrolls {
            if *p == page {
                if let Some((_, lim)) = limits.iter().find(|(idx, _)| idx == r) {
                    *off = (*off).clamp(0, *lim);
                }
            }
        }
    }

    pub(super) fn fader_scroll(&self, row_index: usize) -> i32 {
        self.fader_scrolls
            .iter()
            .find(|((p, r), _)| *p == self.page && *r == row_index)
            .map_or(0, |(_, v)| *v)
    }

    fn set_fader_scroll(&mut self, row_index: usize, value: i32) {
        let row_w = self.content_w() - 2 * PAD;
        let max_s = self.rows().get(row_index).map_or(0, |row| match &row.kind {
            Kind::FaderBank { faders, scale } => {
                fader::BankLayout::compute(row_w, faders.len(), !scale.is_empty()).max_scroll
            }
            _ => 0,
        });
        let clamped = value.clamp(0, max_s);
        if let Some((_, slot)) = self
            .fader_scrolls
            .iter_mut()
            .find(|((p, r), _)| *p == self.page && *r == row_index)
        {
            *slot = clamped;
        } else {
            self.fader_scrolls.push(((self.page, row_index), clamped));
        }
    }

    /// Vertical scrollbar track rectangle when the active page overflows vertically.
    pub(super) fn vscroll_track(&self) -> Option<Rect> {
        if self.max_scroll_y() <= 0 {
            return None;
        }
        let (w, h) = self.size();
        Some(Rect::new(
            w - VSCROLL_W - 6,
            TOP + 6,
            VSCROLL_W,
            h - TOP - 12,
        ))
    }

    /// Vertical scrollbar thumb rectangle when the active page overflows vertically.
    pub(super) fn vscroll_thumb(&self) -> Option<Rect> {
        let track = self.vscroll_track()?;
        let max_s = self.max_scroll_y();
        let (_, h) = self.size();
        let view_h = (h - TOP).max(1) as f32;
        let total_h = (view_h + max_s as f32).max(1.0);
        let thumb_h = ((view_h / total_h) * track.height as f32).clamp(28.0, track.height as f32);
        let frac = (self.scroll_y as f32 / max_s.max(1) as f32).clamp(0.0, 1.0);
        let thumb_y = track.top + ((track.height as f32 - thumb_h) * frac).round() as i32;
        Some(Rect::new(
            track.left,
            thumb_y,
            track.width,
            thumb_h.round() as i32,
        ))
    }

    /// The panel's size in pixels where a unit is `scale` pixels.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        let (w, h) = self.size();
        (
            (w as f32 * scale).round() as i32,
            (h as f32 * scale).round() as i32,
        )
    }

    fn rows(&self) -> &[Row] {
        self.pages.get(self.page).map_or(&[], |p| &p.rows)
    }

    /// Visual rectangles of the active page's rows, shifted by `scroll_y`.
    pub(super) fn scrolled_rects(&self) -> Vec<Rect> {
        let mut rects = layout_rows(self.rows(), self.content_w());
        if self.scroll_y != 0 {
            for r in &mut rects {
                r.top -= self.scroll_y;
            }
        }
        rects
    }

    /// Where row `index` of the page shown is (in current panel coordinates).
    pub fn row_rect(&self, index: usize) -> Rect {
        self.scrolled_rects()
            .get(index)
            .copied()
            .unwrap_or(Rect::new(0, 0, 0, 0))
    }

    /// The row of the page shown that `x`, `y` is in, when it has something to say of
    /// itself: its place and its help. For a [`Kind::FaderBank`], returns the individual
    /// fader's help when hovering over one; for [`Kind::Columns`], returns the sub-row's help.
    pub fn help_at(&self, x: i32, y: i32) -> Option<(usize, &str)> {
        if y < TOP || x < SIDE_W {
            return None;
        }
        let rows = self.rows();
        let rects = self.scrolled_rects();
        let index = rects.iter().position(|rect| inside(*rect, x, y))?;
        let rect = rects[index];
        let row = &rows[index];
        match &row.kind {
            Kind::FaderBank { faders, scale } => {
                let scroll_x = self.fader_scroll(index);
                if let Some(Spot::Fader(_, f_idx)) =
                    fader::hit_test(rect, faders, !scale.is_empty(), scroll_x, index, x, y)
                {
                    let help = faders[f_idx].help.as_str();
                    if !help.is_empty() {
                        // Distinct key per fader so hovering across bands refreshes tooltip.
                        return Some((index * 1024 + f_idx + 1, help));
                    }
                }
                let help = row.help.as_str();
                (!help.is_empty()).then_some((index, help))
            }
            Kind::Columns(cols) => {
                for (c_idx, (col_rows, col_rects)) in
                    cols.iter().zip(layout_columns(cols, rect)).enumerate()
                {
                    for (s_idx, (sub, sub_rect)) in col_rows.iter().zip(col_rects).enumerate() {
                        if inside(sub_rect, x, y) && !sub.help.is_empty() {
                            return Some((
                                index * 1024 + c_idx * 32 + s_idx + 1,
                                sub.help.as_str(),
                            ));
                        }
                    }
                }
                let help = row.help.as_str();
                (!help.is_empty()).then_some((index, help))
            }
            _ => {
                let help = row.help.as_str();
                (!help.is_empty()).then_some((index, help))
            }
        }
    }

    /// Where the name of page `index` is in the list at the side.
    pub fn tab_rect(&self, index: usize) -> Rect {
        Rect::new(
            ITEM_PAD,
            TOP + index as i32 * ITEM_PITCH - self.side_scroll_y,
            SIDE_W - 2 * ITEM_PAD,
            ITEM_H,
        )
    }

    /// Where the close button is.
    pub fn close_rect(&self) -> Rect {
        if self.close_left {
            Rect::new(18, (TOP - CLOSE_DOT) / 2, CLOSE_DOT, CLOSE_DOT)
        } else {
            Rect::new(self.size().0 - 12 - CLOSE, 12, CLOSE, CLOSE)
        }
    }

    /// A slider's track in its row `row`: its value runs from the left end to the right.
    pub fn track(&self, row: Rect) -> Rect {
        slider_track(row)
    }

    /// A choice's button in its row `row`.
    fn choice_rect(row: Rect) -> Rect {
        let w = CHOICE_W.min((row.width - 2 * INSET) / 2 + 24).max(96);
        Rect::new(
            row.right() - INSET - w,
            row.top + (row.height - CONTROL_H) / 2,
            w,
            CONTROL_H,
        )
    }

    /// The enabling switch box inside a [`Kind::GroupHeader`] row.
    pub(super) fn group_toggle_rect(row: Rect) -> Rect {
        Rect::new(
            row.right() - INSET - SWITCH_W - 4,
            row.top + (row.height - SWITCH_H) / 2 - 4,
            SWITCH_W + 8,
            SWITCH_H + 8,
        )
    }

    /// The part of the panel at `x`, `y` that answers the mouse; `None` for the rest.
    pub fn spot(&self, x: i32, y: i32) -> Option<Spot> {
        let (w, h) = self.size();
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        if inside(self.close_rect(), x, y) {
            return Some(Spot::Close);
        }
        if y < TOP {
            return Some(Spot::Title);
        }
        if x < SIDE_W {
            return (0..self.pages.len())
                .find(|i| {
                    let r = self.tab_rect(*i);
                    r.bottom() > TOP && r.top < h && inside(r, x, y)
                })
                .map(Spot::Tab);
        }
        if let Some(track) = self.vscroll_track() {
            let hit = Rect::new(track.left - 4, track.top, track.width + 8, track.height);
            if inside(hit, x, y) {
                return Some(Spot::Scroll);
            }
        }
        let rects = self.scrolled_rects();
        let index = rects.iter().position(|rect| inside(*rect, x, y))?;
        let rect = rects[index];
        let row = &self.rows()[index];
        self.spot_in_row(index, row, rect, x, y)
    }

    fn spot_in_row(&self, index: usize, row: &Row, rect: Rect, x: i32, y: i32) -> Option<Spot> {
        if row.off {
            return None;
        }
        match &row.kind {
            Kind::Heading | Kind::Text(_) => None,
            Kind::GroupHeader { toggle, .. } => {
                if toggle.is_some() && inside(Panel::group_toggle_rect(rect), x, y) {
                    return Some(Spot::GroupToggle(index));
                }
                (!row.id.is_empty()).then_some(Spot::Row(index))
            }
            Kind::Toggle(_) | Kind::Action => Some(Spot::Row(index)),
            Kind::Choice { .. } => {
                inside(Panel::choice_rect(rect), x, y).then_some(Spot::Row(index))
            }
            Kind::Slider { .. } => {
                let track = slider_track(rect);
                let hit_x = x >= track.left - KNOB / 2 && x < track.right() + KNOB / 2;
                let hit_y = y >= track.top && y < track.bottom();
                (hit_x && hit_y).then_some(Spot::Row(index))
            }
            Kind::FaderBank { faders, scale } => {
                let scroll_x = self.fader_scroll(index);
                fader::hit_test(rect, faders, !scale.is_empty(), scroll_x, index, x, y)
            }
            Kind::Columns(cols) => {
                for (c_idx, (col_rows, col_rects)) in
                    cols.iter().zip(layout_columns(cols, rect)).enumerate()
                {
                    for (s_idx, (sub, sub_rect)) in col_rows.iter().zip(col_rects).enumerate() {
                        if sub.off || !inside(sub_rect, x, y) {
                            continue;
                        }
                        match &sub.kind {
                            Kind::Heading
                            | Kind::Text(_)
                            | Kind::FaderBank { .. }
                            | Kind::Columns(_) => {}
                            Kind::GroupHeader { toggle, .. } => {
                                if toggle.is_some()
                                    && inside(Panel::group_toggle_rect(sub_rect), x, y)
                                {
                                    return Some(Spot::CellToggle(index, c_idx, s_idx));
                                }
                                if !sub.id.is_empty() {
                                    return Some(Spot::Cell(index, c_idx, s_idx));
                                }
                            }
                            Kind::Toggle(_) | Kind::Action => {
                                return Some(Spot::Cell(index, c_idx, s_idx));
                            }
                            Kind::Choice { .. } => {
                                if inside(Panel::choice_rect(sub_rect), x, y) {
                                    return Some(Spot::Cell(index, c_idx, s_idx));
                                }
                            }
                            Kind::Slider { .. } => {
                                let track = slider_track(sub_rect);
                                if x >= track.left - KNOB / 2
                                    && x < track.right() + KNOB / 2
                                    && y >= track.top
                                    && y < track.bottom()
                                {
                                    return Some(Spot::Cell(index, c_idx, s_idx));
                                }
                            }
                        }
                    }
                }
                None
            }
        }
    }

    /// The mouse moved to `x`, `y` with no button down. True when what the panel shows changed.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let spot = self.spot(x, y);
        let changed = spot != self.hover;
        self.hover = spot;
        changed
    }

    /// The mouse left the panel.
    pub fn leave(&mut self) -> bool {
        let changed = self.hover.is_some();
        self.hover = None;
        changed
    }

    /// The mouse went down at `x`, `y`. Gives the spot it went down on.
    pub fn press(&mut self, x: i32, y: i32) -> Option<Spot> {
        self.focus = None;
        self.last_drag_pos = Some((x, y));
        self.pressed = self.spot(x, y);
        if self.pressed == Some(Spot::Scroll) {
            if let Some(thumb) = self.vscroll_thumb() {
                let grab_offset = if y >= thumb.top && y < thumb.bottom() {
                    y - thumb.top
                } else {
                    thumb.height / 2
                };
                self.dragged = Some(DragTarget::VScroll { grab_offset });
            }
        }
        self.pressed
    }

    /// The mouse moved to `x`, `y` with the button down, or went down there: a slider, fader,
    /// or scrollbar pressed follows it, and says what it is set to now when that changed.
    pub fn drag(&mut self, x: i32, y: i32) -> Option<Change> {
        let prev_pos = self.last_drag_pos.replace((x, y));
        let dy = prev_pos.map_or(0, |(_, py)| y - py);
        let dx = prev_pos.map_or(0, |(px, _)| x - px);
        let pressed = self.pressed?;
        match pressed {
            Spot::Scroll => {
                let grab = match self.dragged {
                    Some(DragTarget::VScroll { grab_offset }) => grab_offset,
                    _ => 0,
                };
                if let (Some(track), Some(thumb)) = (self.vscroll_track(), self.vscroll_thumb()) {
                    let travel = (track.height - thumb.height).max(1) as f32;
                    let frac = ((y - grab - track.top) as f32 / travel).clamp(0.0, 1.0);
                    self.scroll_y = (frac * self.max_scroll_y() as f32).round() as i32;
                }
                None
            }
            Spot::FaderScroll(row_idx) => {
                let rect = self.row_rect(row_idx);
                if let Some(Kind::FaderBank { faders, scale }) =
                    self.rows().get(row_idx).map(|r| &r.kind)
                {
                    let next = fader::scroll_from_bar(rect, faders.len(), !scale.is_empty(), x);
                    self.set_fader_scroll(row_idx, next);
                    self.dragged = Some(DragTarget::FaderScroll(row_idx));
                }
                None
            }
            Spot::Fader(row_idx, f_idx) => {
                let rect = self.row_rect(row_idx);
                let fader = match self.rows().get(row_idx).map(|r| &r.kind) {
                    Some(Kind::FaderBank { faders, .. }) => faders.get(f_idx)?.clone(),
                    _ => return None,
                };
                let current = match self.dragged {
                    Some(DragTarget::Fader(r, f, v)) if r == row_idx && f == f_idx => v,
                    _ => fader.value,
                };
                let next = if self.fine && prev_pos.is_some() && dy != 0 {
                    fader::value_by_fine_delta(&fader, current, dy)
                } else if self.fine {
                    current
                } else {
                    fader::value_at_y(&fader, rect.top, y, true)
                };
                let changed = (next != current).then(|| Change {
                    id: fader.id.clone(),
                    value: next.to_string(),
                });
                self.dragged = Some(DragTarget::Fader(row_idx, f_idx, next));
                changed
            }
            Spot::Row(index) => {
                let row = self.rows().get(index)?.clone();
                let rect = self.row_rect(index);
                let current = match self.dragged {
                    Some(DragTarget::Row(r, v)) if r == index => v,
                    _ => match row.kind {
                        Kind::Slider { value, .. } => value,
                        _ => return None,
                    },
                };
                let next = drag_slider(&row.kind, rect, x, dx, current, self.fine)?;
                let before = match self.dragged {
                    Some(DragTarget::Row(r, v)) if r == index => v.to_string(),
                    _ => row.value(),
                };
                let change = (before != next.to_string()).then(|| Change {
                    id: row.id.clone(),
                    value: next.to_string(),
                });
                self.dragged = Some(DragTarget::Row(index, next));
                change
            }
            Spot::Cell(row_idx, col_idx, sub_idx) => {
                let rect = self.row_rect(row_idx);
                let (sub, sub_rect) = self.cell_with_rect(row_idx, col_idx, sub_idx, rect)?;
                let sub = sub.clone();
                let current = match self.dragged {
                    Some(DragTarget::Cell(r, c, s, v))
                        if r == row_idx && c == col_idx && s == sub_idx =>
                    {
                        v
                    }
                    _ => match sub.kind {
                        Kind::Slider { value, .. } => value,
                        _ => return None,
                    },
                };
                let next = drag_slider(&sub.kind, sub_rect, x, dx, current, self.fine)?;
                let before = match self.dragged {
                    Some(DragTarget::Cell(r, c, s, v))
                        if r == row_idx && c == col_idx && s == sub_idx =>
                    {
                        v.to_string()
                    }
                    _ => sub.value(),
                };
                let change = (before != next.to_string()).then(|| Change {
                    id: sub.id.clone(),
                    value: next.to_string(),
                });
                self.dragged = Some(DragTarget::Cell(row_idx, col_idx, sub_idx, next));
                change
            }
            _ => None,
        }
    }

    /// The mouse came up at `x`, `y`: what was pressed is done when the mouse is still on it.
    pub fn release(&mut self, x: i32, y: i32) -> Outcome {
        let pressed = self.pressed.take();
        let dragged = self.dragged.take();
        self.last_drag_pos = None;
        let on = self.spot(x, y);
        self.hover = on;
        let Some(spot) = pressed else {
            return Outcome::Nothing;
        };
        // a slider, fader, or scrollbar was set as it was dragged, wherever the mouse came up
        if dragged.is_some() {
            return Outcome::Nothing;
        }
        if on != Some(spot) {
            return Outcome::Nothing;
        }
        match spot {
            Spot::Title | Spot::Scroll | Spot::FaderScroll(_) | Spot::Fader(_, _) => {
                Outcome::Nothing
            }
            Spot::Close => Outcome::Close,
            Spot::Tab(page) => {
                self.show_page(page);
                Outcome::Nothing
            }
            Spot::GroupToggle(index) => match self.rows().get(index) {
                Some(Row {
                    kind:
                        Kind::GroupHeader {
                            toggle: Some((id, on)),
                            ..
                        },
                    ..
                }) => Outcome::Changed(Change {
                    id: id.clone(),
                    value: u8::from(!on).to_string(),
                }),
                _ => Outcome::Nothing,
            },
            Spot::Row(index) => match self.rows().get(index) {
                Some(row) => click_row(row, index, None),
                None => Outcome::Nothing,
            },
            Spot::CellToggle(row_idx, col_idx, sub_idx) => {
                match self.cell_row(row_idx, col_idx, sub_idx) {
                    Some(Row {
                        kind:
                            Kind::GroupHeader {
                                toggle: Some((id, on)),
                                ..
                            },
                        ..
                    }) => Outcome::Changed(Change {
                        id: id.clone(),
                        value: u8::from(!on).to_string(),
                    }),
                    _ => Outcome::Nothing,
                }
            }
            Spot::Cell(row_idx, col_idx, sub_idx) => {
                match self.cell_row(row_idx, col_idx, sub_idx) {
                    Some(sub) => click_row(sub, row_idx, Some((col_idx, sub_idx))),
                    None => Outcome::Nothing,
                }
            }
        }
    }

    /// A double click at `x`, `y`: resets a vertical fader to its declared default, or requests
    /// reset of a horizontal slider via `reset.<id>`.
    pub fn double_click(&mut self, x: i32, y: i32) -> Outcome {
        // End any drag started by the second click's preceding pointer_down.
        self.pressed = None;
        self.dragged = None;
        self.last_drag_pos = None;
        match self.spot(x, y) {
            Some(Spot::Fader(row_idx, f_idx)) => {
                if let Some(Kind::FaderBank { faders, .. }) =
                    self.rows().get(row_idx).map(|r| &r.kind)
                {
                    if let Some(fader) = faders.get(f_idx) {
                        return Outcome::Changed(Change {
                            id: fader.id.clone(),
                            value: fader.default.to_string(),
                        });
                    }
                }
                Outcome::Nothing
            }
            Some(Spot::Row(index)) => match self.rows().get(index) {
                Some(row) if matches!(row.kind, Kind::Slider { .. }) && !row.id.is_empty() => {
                    Outcome::Changed(Change {
                        id: format!("reset.{}", row.id),
                        value: String::new(),
                    })
                }
                _ => Outcome::Nothing,
            },
            Some(Spot::Cell(row_idx, col_idx, sub_idx)) => {
                match self.cell_row(row_idx, col_idx, sub_idx) {
                    Some(sub) if matches!(sub.kind, Kind::Slider { .. }) && !sub.id.is_empty() => {
                        Outcome::Changed(Change {
                            id: format!("reset.{}", sub.id),
                            value: String::new(),
                        })
                    }
                    _ => Outcome::Nothing,
                }
            }
            _ => Outcome::Nothing,
        }
    }

    /// Mouse wheel or trackpad scroll over the panel at `x`, `y`: scrolls the sidebar, the
    /// content pane vertically, a fader bank horizontally, or nudges a hovered fader when the
    /// page does not overflow vertically. Returns a parameter change if a fader was nudged.
    pub fn wheel(&mut self, x: i32, y: i32, dx: f32, dy: f32, precise: bool) -> Option<Change> {
        let (w, h) = self.size();
        if x < 0 || y < TOP || x >= w || y >= h {
            return None;
        }
        let step_px = if precise { 1.0 } else { 28.0 };
        if x < SIDE_W {
            let max_side = self.max_side_scroll_y();
            if max_side > 0 {
                let delta = (-dy * step_px).round() as i32;
                self.side_scroll_y = (self.side_scroll_y + delta).clamp(0, max_side);
            }
            return None;
        }
        // Horizontal swipe (or Shift + vertical wheel) over a fader bank scrolls horizontally.
        let horiz = if dx.abs() > dy.abs() {
            dx
        } else if self.fine {
            dy
        } else {
            0.0
        };
        if horiz.abs() > 0.01 {
            if let Some(row_idx) = self.fader_bank_at(x, y) {
                let cur = self.fader_scroll(row_idx);
                let delta = (-horiz * step_px).round() as i32;
                self.set_fader_scroll(row_idx, cur + delta);
                return None;
            }
        }
        // Vertical wheel scrolls the content pane when it overflows vertically.
        let max_y = self.max_scroll_y();
        if max_y > 0 {
            let delta = (-dy * step_px).round() as i32;
            self.scroll_y = (self.scroll_y + delta).clamp(0, max_y);
            return None;
        }
        // When the page fits without vertical scrolling, wheel over a fader nudges its value.
        if dy.abs() > 0.01 {
            if let Some(Spot::Fader(row_idx, f_idx)) = self.spot(x, y) {
                if let Some(Kind::FaderBank { faders, .. }) =
                    self.rows().get(row_idx).map(|r| &r.kind)
                {
                    if let Some(fader) = faders.get(f_idx) {
                        let span = (fader.max - fader.min).max(1) as f32;
                        let frac = if self.fine { 0.005 } else { 0.025 };
                        let nudge = (dy.signum() * span * frac).round() as i32;
                        let next = (fader.value + nudge).clamp(fader.min, fader.max);
                        if next != fader.value {
                            return Some(Change {
                                id: fader.id.clone(),
                                value: next.to_string(),
                            });
                        }
                    }
                }
            }
        }
        None
    }

    fn fader_bank_at(&self, x: i32, y: i32) -> Option<usize> {
        let rects = self.scrolled_rects();
        rects.iter().enumerate().find_map(|(idx, rect)| {
            (inside(*rect, x, y) && matches!(self.rows()[idx].kind, Kind::FaderBank { .. }))
                .then_some(idx)
        })
    }

    /// What the keys go to: a page's name in the list, or a row; `None` until Tab is
    /// pressed, and after a press of the mouse.
    pub fn focus(&self) -> Option<Spot> {
        self.focus
    }

    /// The spots of the page shown that the keys can go to: those that can be set or pressed.
    fn stops(&self) -> Vec<Spot> {
        let mut out = Vec::new();
        for (i, row) in self.rows().iter().enumerate() {
            if row.off {
                continue;
            }
            match &row.kind {
                Kind::Heading | Kind::Text(_) => {}
                Kind::GroupHeader { toggle, .. } => {
                    if !row.id.is_empty() {
                        out.push(Spot::Row(i));
                    }
                    if toggle.is_some() {
                        out.push(Spot::GroupToggle(i));
                    }
                }
                Kind::FaderBank { faders, .. } => {
                    if !faders.is_empty() {
                        out.push(Spot::Fader(i, 0));
                    }
                }
                Kind::Columns(cols) => {
                    for (c_idx, col) in cols.iter().enumerate() {
                        for (s_idx, sub) in col.iter().enumerate() {
                            if sub.off {
                                continue;
                            }
                            match &sub.kind {
                                Kind::Heading
                                | Kind::Text(_)
                                | Kind::FaderBank { .. }
                                | Kind::Columns(_) => {}
                                Kind::GroupHeader { toggle, .. } => {
                                    if !sub.id.is_empty() {
                                        out.push(Spot::Cell(i, c_idx, s_idx));
                                    }
                                    if toggle.is_some() {
                                        out.push(Spot::CellToggle(i, c_idx, s_idx));
                                    }
                                }
                                _ => out.push(Spot::Cell(i, c_idx, s_idx)),
                            }
                        }
                    }
                }
                _ => out.push(Spot::Row(i)),
            }
        }
        out
    }

    /// Moves the keys on to the next stop, or back: the list of pages, then each control that
    /// can be set, and round again.
    fn tab(&mut self, back: bool) {
        let mut ring = vec![Spot::Tab(self.page)];
        ring.extend(self.stops());
        let at = self.focus.and_then(|focus| {
            // Any fader in a bank matches that bank's tab stop.
            ring.iter().position(|stop| match (stop, focus) {
                (Spot::Fader(r1, _), Spot::Fader(r2, _)) => *r1 == r2,
                _ => *stop == focus,
            })
        });
        let count = ring.len();
        let next = match (at, back) {
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        self.focus = Some(ring[next]);
    }

    /// Answers a key by its name. `tab` and `shift+tab` go through the list of pages and
    /// the rows that can be set. With the keys on the list, `up` and `down` show another
    /// page. On a row, `up` and `down` go to the row before and after, `left` and `right`
    /// set a slider a step lower or higher, a choice to the option before or after and a
    /// switch off or on, and `space` or `return` flips a switch, presses an action or asks
    /// for a choice's options. On a fader bank, `left` and `right` move between faders,
    /// `up` and `down` nudge the focused fader, and `space` or `return` resets it to default.
    /// Until Tab is pressed no other key is the panel's: `None` says the key was not, and is
    /// the caller's to give to something else.
    pub fn key(&mut self, key: &str) -> Option<Outcome> {
        match (key, self.focus) {
            ("tab", _) => self.tab(false),
            ("shift+tab", _) => self.tab(true),
            ("up" | "down", Some(Spot::Tab(_))) => {
                let count = self.pages.len().max(1);
                let step = if key == "up" { count - 1 } else { 1 };
                self.page = (self.page + step) % count;
                self.scroll_y = 0;
                self.focus = Some(Spot::Tab(self.page));
            }
            ("left" | "right", Some(Spot::Fader(row_idx, f_idx))) => {
                let count = match self.rows().get(row_idx).map(|r| &r.kind) {
                    Some(Kind::FaderBank { faders, .. }) => faders.len(),
                    _ => 0,
                };
                if count > 0 {
                    let next = if key == "right" {
                        (f_idx + 1).min(count - 1)
                    } else {
                        f_idx.saturating_sub(1)
                    };
                    self.focus = Some(Spot::Fader(row_idx, next));
                }
            }
            ("up" | "down" | "space" | "return", Some(Spot::Fader(row_idx, f_idx))) => {
                return Some(self.set_fader_by_key(row_idx, f_idx, key));
            }
            (
                "up",
                Some(
                    Spot::Row(_)
                    | Spot::GroupToggle(_)
                    | Spot::Cell(_, _, _)
                    | Spot::CellToggle(_, _, _),
                ),
            ) => {
                self.tab(true);
            }
            (
                "down",
                Some(
                    Spot::Row(_)
                    | Spot::GroupToggle(_)
                    | Spot::Cell(_, _, _)
                    | Spot::CellToggle(_, _, _),
                ),
            ) => {
                self.tab(false);
            }
            ("left" | "right" | "space" | "return", Some(Spot::Row(index))) => {
                return Some(self.set_by_key(index, None, key));
            }
            ("left" | "right" | "space" | "return", Some(Spot::GroupToggle(index))) => {
                return Some(self.set_toggle_by_key(index, None, key));
            }
            ("left" | "right" | "space" | "return", Some(Spot::Cell(r, c, s))) => {
                return Some(self.set_by_key(r, Some((c, s)), key));
            }
            ("left" | "right" | "space" | "return", Some(Spot::CellToggle(r, c, s))) => {
                return Some(self.set_toggle_by_key(r, Some((c, s)), key));
            }
            ("left" | "right" | "space" | "return", Some(_)) => {}
            _ => return None,
        }
        Some(Outcome::Nothing)
    }

    fn set_fader_by_key(&self, row_idx: usize, f_idx: usize, key: &str) -> Outcome {
        let Some(Kind::FaderBank { faders, .. }) = self.rows().get(row_idx).map(|r| &r.kind) else {
            return Outcome::Nothing;
        };
        let Some(fader) = faders.get(f_idx) else {
            return Outcome::Nothing;
        };
        let next = match key {
            "space" | "return" => fader.default,
            "up" | "down" => {
                let span = (fader.max - fader.min).max(1);
                let step = (span / 40).max(1);
                let delta = if key == "up" { step } else { -step };
                (fader.value + delta).clamp(fader.min, fader.max)
            }
            _ => return Outcome::Nothing,
        };
        if next == fader.value {
            Outcome::Nothing
        } else {
            Outcome::Changed(Change {
                id: fader.id.clone(),
                value: next.to_string(),
            })
        }
    }

    fn set_toggle_by_key(
        &self,
        row_idx: usize,
        cell: Option<(usize, usize)>,
        key: &str,
    ) -> Outcome {
        let target = match cell {
            Some((c, s)) => self.cell_row(row_idx, c, s),
            None => self.rows().get(row_idx),
        };
        let Some(Row {
            kind:
                Kind::GroupHeader {
                    toggle: Some((id, on)),
                    ..
                },
            ..
        }) = target
        else {
            return Outcome::Nothing;
        };
        let up = key == "right";
        let press = key == "space" || key == "return";
        if press {
            Outcome::Changed(Change {
                id: id.clone(),
                value: u8::from(!on).to_string(),
            })
        } else if *on != up {
            Outcome::Changed(Change {
                id: id.clone(),
                value: u8::from(up).to_string(),
            })
        } else {
            Outcome::Nothing
        }
    }

    /// What a key does to a row or cell: see [`Panel::key`].
    fn set_by_key(&self, row_idx: usize, cell: Option<(usize, usize)>, key: &str) -> Outcome {
        let row = match cell {
            Some((c, s)) => self.cell_row(row_idx, c, s),
            None => self.rows().get(row_idx),
        };
        let Some(row) = row else {
            return Outcome::Nothing;
        };
        let changed = |value: String| {
            Outcome::Changed(Change {
                id: row.id.clone(),
                value,
            })
        };
        let up = key == "right";
        let press = key == "space" || key == "return";
        match &row.kind {
            Kind::Toggle(on) if press => changed(u8::from(!on).to_string()),
            Kind::Toggle(on) if *on != up => changed(u8::from(up).to_string()),
            Kind::GroupHeader { collapsed, .. } if press => {
                changed(u8::from(!collapsed).to_string())
            }
            Kind::Action if press => changed(String::new()),
            Kind::Choice { .. } if press => match cell {
                Some((c, s)) => Outcome::ChooseCell(row_idx, c, s),
                None => Outcome::Choose(row_idx),
            },
            Kind::Choice { value, options } => {
                let now = options.iter().position(|(_, v)| v == value).unwrap_or(0);
                let next = if up { now + 1 } else { now.wrapping_sub(1) };
                match options.get(next) {
                    Some((_, picked)) => changed(picked.clone()),
                    None => Outcome::Nothing,
                }
            }
            Kind::Slider {
                value,
                min,
                max,
                step,
                ..
            } if !press => {
                let step = (*step).max(1);
                let next = if up { value + step } else { value - step };
                let next = next.clamp(*min, *max);
                if next == *value {
                    Outcome::Nothing
                } else {
                    changed(next.to_string())
                }
            }
            _ => Outcome::Nothing,
        }
    }

    /// The row at `index` of the page shown.
    pub fn row(&self, index: usize) -> Option<&Row> {
        self.rows().get(index)
    }

    /// The sub-row at `(row, column, sub_row)` inside a [`Kind::Columns`] row of the page shown.
    pub fn cell_row(&self, row: usize, column: usize, sub_row: usize) -> Option<&Row> {
        match self.rows().get(row).map(|r| &r.kind) {
            Some(Kind::Columns(cols)) => cols.get(column)?.get(sub_row),
            _ => None,
        }
    }

    fn cell_with_rect(
        &self,
        row_idx: usize,
        col_idx: usize,
        sub_idx: usize,
        row_rect: Rect,
    ) -> Option<(&Row, Rect)> {
        let Kind::Columns(cols) = &self.rows().get(row_idx)?.kind else {
            return None;
        };
        let col_rects = layout_columns(cols, row_rect);
        let sub = cols.get(col_idx)?.get(sub_idx)?;
        let rect = *col_rects.get(col_idx)?.get(sub_idx)?;
        Some((sub, rect))
    }

    /// Live slider value while dragged, else `fallback`.
    pub(super) fn slider_value(&self, index: usize, fallback: i32) -> (i32, bool) {
        match self.dragged {
            Some(DragTarget::Row(r, v)) if r == index => (v, true),
            _ => (fallback, false),
        }
    }

    /// Live cell slider value while dragged, else `fallback`.
    pub(super) fn cell_slider_value(
        &self,
        row_idx: usize,
        col_idx: usize,
        sub_idx: usize,
        fallback: i32,
    ) -> (i32, bool) {
        match self.dragged {
            Some(DragTarget::Cell(r, c, s, v)) if r == row_idx && c == col_idx && s == sub_idx => {
                (v, true)
            }
            _ => (fallback, false),
        }
    }

    /// Live fader value while dragged, else `fallback`.
    pub(super) fn fader_value(&self, row_idx: usize, f_idx: usize, fallback: i32) -> i32 {
        match self.dragged {
            Some(DragTarget::Fader(r, f, v)) if r == row_idx && f == f_idx => v,
            _ => fallback,
        }
    }

    pub(super) fn is_fader_dragged(&self, row_idx: usize, f_idx: usize) -> bool {
        matches!(self.dragged, Some(DragTarget::Fader(r, f, _)) if r == row_idx && f == f_idx)
    }

    /// Whether `spot` is under the mouse, or held by it.
    pub(super) fn over(&self, spot: Spot) -> bool {
        match self.pressed {
            Some(pressed) => pressed == spot && self.hover == Some(spot),
            None => self.hover == Some(spot),
        }
    }
}

/// Clicking a row or column cell.
fn click_row(row: &Row, row_idx: usize, cell: Option<(usize, usize)>) -> Outcome {
    match &row.kind {
        Kind::Toggle(on) => Outcome::Changed(Change {
            id: row.id.clone(),
            value: u8::from(!on).to_string(),
        }),
        Kind::GroupHeader { collapsed, .. } => Outcome::Changed(Change {
            id: row.id.clone(),
            value: u8::from(!collapsed).to_string(),
        }),
        Kind::Action => Outcome::Changed(Change {
            id: row.id.clone(),
            value: String::new(),
        }),
        Kind::Choice { .. } => match cell {
            Some((c, s)) => Outcome::ChooseCell(row_idx, c, s),
            None => Outcome::Choose(row_idx),
        },
        _ => Outcome::Nothing,
    }
}

/// Computes a slider's track rectangle for `row`: inline for wide rows, full-width lower strip
/// for compact narrow columns.
pub(super) fn slider_track(row: Rect) -> Rect {
    if row.width < COMPACT_SLIDER_W {
        let left = row.left + INSET;
        let width = (row.width - 2 * INSET).max(20);
        Rect::new(left, row.top + 24, width, row.height - 24)
    } else {
        let left = row.left + TRACK_X;
        Rect::new(
            left,
            row.top,
            row.right() - INSET - VALUE_W - 14 - left,
            row.height,
        )
    }
}

/// Maps pointer drag on a horizontal slider (supporting Shift fine adjustment).
fn drag_slider(kind: &Kind, rect: Rect, x: i32, dx: i32, current: i32, fine: bool) -> Option<i32> {
    let Kind::Slider { min, max, step, .. } = kind else {
        return None;
    };
    let track = slider_track(rect);
    let span_px = (track.width - 1).max(1);
    let step = (*step).max(1);
    if fine {
        if dx == 0 {
            return Some(current);
        }
        let delta_val = (dx as f32 / span_px as f32) * 0.2 * (*max - *min) as f32;
        let move_by = if delta_val.abs() < step as f32 {
            dx.signum() * step
        } else {
            (delta_val / step as f32).round() as i32 * step
        };
        return Some((current + move_by).clamp(*min, *max));
    }
    let part = (x - track.left).clamp(0, span_px);
    let raw = *min + ((max - min) * part + span_px / 2) / span_px;
    Some((*min + ((raw - min + step / 2) / step) * step).clamp(*min, *max))
}

/// Height of one single non-Columns row at `row_w`.
fn single_row_height(row: &Row, i: usize, row_w: i32) -> i32 {
    match &row.kind {
        Kind::Heading if i == 0 => HEAD_FIRST_H,
        Kind::Heading if row.label.is_empty() => HEAD_GAP,
        Kind::Heading => HEAD_H,
        Kind::GroupHeader { .. } => GROUP_HEAD_H,
        Kind::FaderBank { faders, scale } => {
            fader::bank_height(row_w, faders.len(), !scale.is_empty())
        }
        Kind::Slider { .. } if row_w < COMPACT_SLIDER_W => COMPACT_SLIDER_H,
        _ => ROW_H,
    }
}

/// Lays out each column of [`Kind::Columns`] within `rect` (side-by-side when wide enough,
/// stacked vertically when narrow).
pub(super) fn layout_columns(cols: &[Vec<Row>], rect: Rect) -> Vec<Vec<Rect>> {
    if cols.is_empty() {
        return Vec::new();
    }
    let count = cols.len() as i32;
    let total_gaps = (count - 1) * COL_GAP;
    let side_by_side = cols.len() >= 2 && (rect.width - total_gaps) / count >= MIN_COL_WIDTH;
    if side_by_side {
        let col_w = (rect.width - total_gaps) / count;
        let mut out = Vec::with_capacity(cols.len());
        for (c_idx, col) in cols.iter().enumerate() {
            let x = rect.left + c_idx as i32 * (col_w + COL_GAP);
            // Last column absorbs any rounding remainder pixel.
            let w = if c_idx + 1 == cols.len() {
                rect.right() - x
            } else {
                col_w
            };
            let mut y = rect.top;
            let mut rects = Vec::with_capacity(col.len());
            for (s_idx, sub) in col.iter().enumerate() {
                let h = single_row_height(sub, s_idx, w);
                rects.push(Rect::new(x, y, w, h));
                y += h;
            }
            out.push(rects);
        }
        out
    } else {
        let mut y = rect.top;
        let mut out = Vec::with_capacity(cols.len());
        for (c_idx, col) in cols.iter().enumerate() {
            if c_idx > 0 {
                y += GROUP_GAP;
            }
            let mut rects = Vec::with_capacity(col.len());
            for (s_idx, sub) in col.iter().enumerate() {
                let h = single_row_height(sub, s_idx, rect.width);
                rects.push(Rect::new(rect.left, y, rect.width, h));
                y += h;
            }
            out.push(rects);
        }
        out
    }
}

/// Total height required by a [`Kind::Columns`] row at `row_w`.
fn columns_height(cols: &[Vec<Row>], row_w: i32) -> i32 {
    let dummy = Rect::new(0, 0, row_w, 0);
    layout_columns(cols, dummy)
        .iter()
        .filter_map(|col| col.last().map(Rect::bottom))
        .max()
        .unwrap_or(0)
}

/// Where the rows of a page are, top to bottom, at content width `content_w`.
pub(super) fn layout_rows(rows: &[Row], content_w: i32) -> Vec<Rect> {
    let row_w = content_w - 2 * PAD;
    let mut y = TOP + 4;
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            // a page that starts with no heading leaves the room of one
            if i == 0 && !matches!(row.kind, Kind::Heading) {
                y += 8;
            } else if i > 0
                && !matches!(rows[i - 1].kind, Kind::Heading)
                && (matches!(row.kind, Kind::GroupHeader { .. } | Kind::Columns(_))
                    || matches!(rows[i - 1].kind, Kind::Columns(_)))
            {
                y += GROUP_GAP;
            }
            let h = match &row.kind {
                Kind::Columns(cols) => columns_height(cols, row_w),
                _ => single_row_height(row, i, row_w),
            };
            let rect = Rect::new(SIDE_W + PAD, y, row_w, h);
            y += h;
            rect
        })
        .collect()
}

fn inside(rect: Rect, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right() && y >= rect.top && y < rect.bottom()
}

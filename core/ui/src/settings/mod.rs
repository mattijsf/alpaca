// SPDX-License-Identifier: GPL-3.0-or-later

//! Modern `design/tokens.json`-driven Settings, Signal-Chain Effects Rack, and Source Detail view.
//!
//! Renders any [`alpaca_prefs::SettingsModel`] into smooth shapes (`Vec<Shape>`) at any display
//! scale, adapting automatically between a wide 2-pane master-detail desktop layout and a compact
//! 1-pane mobile layout.

mod controls;
mod draw;
mod input;
mod rack;
mod source;
mod types;

use std::collections::BTreeMap;

use alpaca_prefs::{PageContent, RackParamKind, Route, SettingsModel};

use crate::field::Field;
use crate::paint::Shape;
use crate::panel::Palette;
use crate::text::UiFonts;
use crate::Rect;

use types::{
    ActiveDrag, FieldState, HitBox, HitSpot, SwitchAnim, ANIM_MS, COMPACT_THRESHOLD,
    DEFAULT_WIDE_SIZE, HEADER_H, SIDEBAR_W,
};
pub use types::{RackEvent, SettingsOutcome};

/// Unified Settings, Effects Rack, and Source Detail UI widget.
pub struct SettingsView {
    model: SettingsModel,
    /// Color palette (`dark` or `light`).
    pub palette: Palette,
    close_left: bool,
    max_size: Option<(i32, i32)>,
    compact_root: bool,
    sidebar_scroll: i32,
    content_scroll: i32,
    max_sidebar_scroll: i32,
    max_content_scroll: i32,
    expanded_effects: BTreeMap<String, bool>,
    collapsed_groups: BTreeMap<(String, String), bool>,
    fader_scrolls: BTreeMap<(String, usize), i32>,
    fields: BTreeMap<(String, String), FieldState>,
    focused_field: Option<(String, String)>,
    hover: Option<HitSpot>,
    pressed: Option<HitSpot>,
    drag: Option<ActiveDrag>,
    fine: bool,
    focus: Option<HitSpot>,
    last_drag_pos: Option<(i32, i32)>,
    live_sliders: BTreeMap<String, i32>,
    live_rack_params: BTreeMap<(usize, usize), f32>,
    switch_anims: BTreeMap<String, SwitchAnim>,
    last_switch_state: BTreeMap<String, bool>,
    now_ms: u64,
    hits: Vec<HitBox>,
    dirty: bool,
}

impl SettingsView {
    /// Creates a new [`SettingsView`] from `model` and `palette`.
    pub fn new(model: SettingsModel, palette: Palette) -> SettingsView {
        let mut view = SettingsView {
            model,
            palette,
            close_left: cfg!(target_os = "macos"),
            max_size: None,
            compact_root: false,
            sidebar_scroll: 0,
            content_scroll: 0,
            max_sidebar_scroll: 0,
            max_content_scroll: 0,
            expanded_effects: BTreeMap::new(),
            collapsed_groups: BTreeMap::new(),
            fader_scrolls: BTreeMap::new(),
            fields: BTreeMap::new(),
            focused_field: None,
            hover: None,
            pressed: None,
            drag: None,
            fine: false,
            focus: None,
            last_drag_pos: None,
            live_sliders: BTreeMap::new(),
            live_rack_params: BTreeMap::new(),
            switch_anims: BTreeMap::new(),
            last_switch_state: BTreeMap::new(),
            now_ms: 0,
            hits: Vec::new(),
            dirty: true,
        };
        view.sync_from_model();
        view
    }

    /// Places the close dot on the top-left (macOS) or cross on the top-right.
    pub fn set_close_left(&mut self, left: bool) {
        if self.close_left != left {
            self.close_left = left;
            self.dirty = true;
        }
    }

    /// Caps the outer size `(width, height)` in panel units.
    pub fn set_max_size(&mut self, max_w: i32, max_h: i32) {
        let capped = (max_w.max(320), max_h.max(360));
        if self.max_size != Some(capped) {
            self.max_size = Some(capped);
            self.dirty = true;
        }
    }

    /// Updates the view model; preserves local scroll, field drafts, and animations.
    pub fn set_model(&mut self, model: SettingsModel) {
        let route_changed = self.model.active_route != model.active_route;
        if route_changed {
            self.content_scroll = 0;
            self.focused_field = None;
            self.focus = None;
        }
        self.model = model;
        self.live_sliders.clear();
        self.live_rack_params.clear();
        self.sync_from_model();
        self.dirty = true;
    }

    /// Updates the color palette.
    pub fn set_palette(&mut self, palette: Palette) {
        if self.palette != palette {
            self.palette = palette;
            self.dirty = true;
        }
    }

    /// Enables or disables fine (Shift) drag mode.
    pub fn set_fine(&mut self, fine: bool) {
        self.fine = fine;
    }

    /// Current active view model.
    pub fn model(&self) -> &SettingsModel {
        &self.model
    }

    /// Active route.
    pub fn active_route(&self) -> &Route {
        &self.model.active_route
    }

    /// Current outer size `(width, height)` in panel units.
    pub fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = DEFAULT_WIDE_SIZE;
        if let Some((mw, mh)) = self.max_size {
            w = w.min(mw).max(320);
            h = h.min(mh).max(360);
        }
        (w, h)
    }

    /// Current outer size in device pixels at `scale`.
    pub fn pixels(&self, scale: f32) -> (i32, i32) {
        let (w, h) = self.size();
        (
            (w as f32 * scale).round() as i32,
            (h as f32 * scale).round() as i32,
        )
    }

    /// Whether the view is currently in compact 1-pane layout.
    pub fn is_compact(&self) -> bool {
        self.size().0 < COMPACT_THRESHOLD
    }

    /// Sets whether an effect card is expanded in the Effects Rack.
    pub fn set_effect_expanded(&mut self, effect_id: &str, expanded: bool) {
        if self.expanded_effects.get(effect_id).copied() != Some(expanded) {
            self.expanded_effects
                .insert(effect_id.to_string(), expanded);
            self.dirty = true;
        }
    }

    /// Marks the view as needing redraw when an external state change occurred.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Returns `true` if a redraw is needed (input, model change, or active animation).
    pub fn needs_draw(&self) -> bool {
        self.dirty || self.animating()
    }

    /// Advances internal animation clock to `now_ms`. Returns `true` while animating.
    pub fn tick(&mut self, now_ms: u64) -> bool {
        self.now_ms = now_ms;
        self.switch_anims
            .retain(|_, a| now_ms.saturating_sub(a.start_ms) < ANIM_MS);
        let active = !self.switch_anims.is_empty();
        if active {
            self.dirty = true;
        }
        active
    }

    /// True while short switch/transition animations are running.
    pub fn animating(&self) -> bool {
        !self.switch_anims.is_empty()
    }

    /// Milliseconds until the next animation frame, or `None` when idle at rest.
    pub fn next_due_ms(&self) -> Option<i64> {
        self.animating().then_some(16)
    }

    /// Renders all shapes for this view and clears the dirty flag.
    pub fn draw(&mut self, fonts: &mut UiFonts, active: bool, scale: f32) -> Vec<Shape> {
        self.dirty = false;
        draw::render_frame(self, fonts, active, scale)
    }

    /// Ensures hit-test boxes exist even before an external draw call (used by headless tests).
    pub(crate) fn ensure_hits(&mut self) {
        if self.hits.is_empty() || self.dirty {
            let mut dummy_fonts = UiFonts::new(None, None);
            let _ = draw::render_frame(self, &mut dummy_fonts, true, 1.0);
        }
    }

    /// Current close button rectangle in panel units.
    pub fn close_rect(&self) -> Rect {
        if self.is_compact() {
            let (w, _) = self.size();
            return Rect::new(w - 46, 11, 32, 32);
        }
        if self.close_left {
            Rect::new(16, (HEADER_H - 12) / 2, 12, 12)
        } else {
            let (w, _) = self.size();
            Rect::new(w - 38, (HEADER_H - 28) / 2, 28, 28)
        }
    }

    /// Returns the hit-box center `(x, y)` in panel units for a sidebar route (useful in tests).
    pub fn sidebar_item_center(&mut self, route: &Route) -> Option<(i32, i32)> {
        self.ensure_hits();
        let target = route.sidebar_route();
        self.hits.iter().find_map(|h| match &h.meta {
            types::HitMeta::SidebarRoute(r)
                if matches!(h.spot, HitSpot::SidebarItem(_, _)) && *r == target =>
            {
                Some((
                    h.rect.left + h.rect.width / 2,
                    h.rect.top + h.rect.height / 2,
                ))
            }
            _ => None,
        })
    }

    /// Returns the hit-box center `(x, y)` in panel units for a rack effect parameter control.
    pub fn effect_param_center(
        &mut self,
        effect_index: usize,
        param_index: usize,
    ) -> Option<(i32, i32)> {
        self.ensure_hits();
        self.hits.iter().find_map(|h| match &h.spot {
            HitSpot::EffectParam(ei, pi) | HitSpot::EffectParamChoice(ei, pi)
                if *ei == effect_index && *pi == param_index =>
            {
                Some((
                    h.rect.left + h.rect.width / 2,
                    h.rect.top + h.rect.height / 2,
                ))
            }
            _ => None,
        })
    }

    /// Returns the hit-box center `(x, y)` in panel units for an item id (useful in tests).
    pub fn item_center(&mut self, id: &str) -> Option<(i32, i32)> {
        self.ensure_hits();
        self.hits.iter().find_map(|h| match &h.spot {
            HitSpot::Item(item_id)
            | HitSpot::ItemAction(item_id)
            | HitSpot::ItemChoice(item_id)
            | HitSpot::ItemSlider(item_id)
            | HitSpot::Disclosure(item_id)
                if item_id == id =>
            {
                Some((
                    h.rect.left + h.rect.width / 2,
                    h.rect.top + h.rect.height / 2,
                ))
            }
            _ => None,
        })
    }

    /// Returns whether `spot` is currently hovered.
    pub(crate) fn is_over(&self, spot: &HitSpot) -> bool {
        self.hover.as_ref() == Some(spot)
    }

    pub(crate) fn is_effect_expanded(&self, effect_id: &str) -> bool {
        self.expanded_effects
            .get(effect_id)
            .copied()
            .unwrap_or(false)
    }

    pub(crate) fn is_group_collapsed(&self, effect_id: &str, key: &str, default_val: bool) -> bool {
        self.collapsed_groups
            .get(&(effect_id.to_string(), key.to_string()))
            .copied()
            .unwrap_or(default_val)
    }

    pub(crate) fn rack_fader_scroll(&self, effect_id: &str, bank_idx: usize) -> i32 {
        self.fader_scrolls
            .get(&(effect_id.to_string(), bank_idx))
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn live_slider_value(&self, id: &str) -> Option<i32> {
        self.live_sliders.get(id).copied()
    }

    pub(crate) fn live_rack_param(&self, effect_index: usize, param_index: usize) -> Option<f32> {
        self.live_rack_params
            .get(&(effect_index, param_index))
            .copied()
    }

    pub(crate) fn switch_progress(&self, id: &str, current: bool) -> f32 {
        if let Some(anim) = self.switch_anims.get(id) {
            let elapsed = self.now_ms.saturating_sub(anim.start_ms) as f32;
            let raw = (elapsed / ANIM_MS as f32).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - raw).powi(3);
            anim.from + (anim.to - anim.from) * eased
        } else if current {
            1.0
        } else {
            0.0
        }
    }

    fn record_switch(&mut self, id: &str, on: bool) {
        let prev = self.last_switch_state.insert(id.to_string(), on);
        if let Some(was) = prev {
            if was != on {
                let from = self.switch_progress(id, was);
                let to = if on { 1.0 } else { 0.0 };
                self.switch_anims.insert(
                    id.to_string(),
                    SwitchAnim {
                        from,
                        to,
                        start_ms: self.now_ms,
                    },
                );
            }
        }
    }

    fn sync_from_model(&mut self) {
        // Track switch states for smooth animations and initialize source sign-in fields.
        let page = self.model.page.clone();
        match &page {
            PageContent::Items { sections, .. } => {
                for sec in sections {
                    for it in &sec.items {
                        if let alpaca_prefs::ItemKind::Toggle { on } = it.kind {
                            if !it.id.is_empty() {
                                self.record_switch(&it.id, on);
                            }
                        }
                    }
                }
            }
            PageContent::Effects(rack) => {
                self.record_switch("rack.limiter", rack.limiter.on);
                for eff in rack.input_effects.iter().chain(&rack.chain_effects) {
                    self.record_switch(&format!("rack.on.{}", eff.id), eff.on);
                }
            }
            PageContent::SourceDetail(src) => {
                for f in &src.sign_in_fields {
                    let key = (src.id.clone(), f.id.clone());
                    self.fields.entry(key).or_insert_with(|| FieldState {
                        field: Field::new(&f.value),
                        scroll: 0,
                        secret: f.secret,
                    });
                }
            }
        }
    }

    /// True when `(x, y)` is inside the draggable window title strip.
    pub fn is_title_at(&mut self, x: i32, y: i32) -> bool {
        self.hit_at(x, y).is_some_and(|h| h.spot == HitSpot::Title)
    }

    pub(crate) fn hit_at(&mut self, x: i32, y: i32) -> Option<HitBox> {
        self.ensure_hits();
        // Search reverse so child / trailing controls (like Remove or Switch) win over container rows.
        self.hits.iter().rev().find(|h| h.contains(x, y)).cloned()
    }

    pub(crate) fn in_sidebar(&self, x: i32) -> bool {
        if self.is_compact() {
            self.compact_root
        } else {
            x < SIDEBAR_W
        }
    }

    pub(crate) fn clear_field_focus(&mut self) {
        if self.focused_field.take().is_some() {
            self.dirty = true;
        }
    }

    pub(crate) fn find_rack_param(
        &self,
        effect_index: usize,
        param_index: usize,
    ) -> Option<RackParamKind> {
        let PageContent::Effects(rack) = &self.model.page else {
            return None;
        };
        rack.input_effects
            .iter()
            .chain(&rack.chain_effects)
            .find(|e| e.index == effect_index)
            .and_then(|e| e.params.iter().find(|p| p.index == param_index))
            .map(|p| p.kind.clone())
    }
}

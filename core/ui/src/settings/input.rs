// SPDX-License-Identifier: GPL-3.0-or-later

//! Pointer, wheel, keyboard, and text input handling for [`super::SettingsView`].

use alpaca_prefs::{PageContent, RackParamKind};

use crate::panel::{fader as panel_fader, Fader};
use crate::parts;
use crate::text::UiFonts;
use crate::Rect;

use super::rack::rack_param_from_norm;
use super::types::{ActiveDrag, HitMeta, HitSpot, RackEvent, SettingsOutcome};
use super::SettingsView;

impl SettingsView {
    /// Mouse button pressed at `(x, y)` in panel units. Returns `true` if `Title` drag started.
    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.focus = None;
        self.last_drag_pos = Some((x, y));
        let Some(hit) = self.hit_at(x, y) else {
            self.clear_field_focus();
            return false;
        };
        if !matches!(hit.spot, HitSpot::SourceField(_, _)) {
            self.clear_field_focus();
        }
        self.pressed = Some(hit.spot.clone());
        self.dirty = true;

        match &hit.spot {
            HitSpot::Title => return true,
            HitSpot::ContentScroll => {
                self.drag = Some(ActiveDrag::ContentScroll);
            }
            HitSpot::SideScroll => {
                self.drag = Some(ActiveDrag::SideScroll);
            }
            HitSpot::ItemSlider(id) => {
                if let HitMeta::Slider { min, max, step } = hit.meta {
                    let next = slider_value_at(hit.rect, min, max, step, x);
                    self.live_sliders.insert(id.clone(), next);
                    self.drag = Some(ActiveDrag::Slider {
                        id: id.clone(),
                        rect: hit.rect,
                        min,
                        max,
                        step,
                        value: next,
                    });
                }
            }
            HitSpot::EffectDrag(idx) => {
                if let PageContent::Effects(rack) = &self.model.page {
                    if let Some(eff) = rack.chain_effects.iter().find(|e| e.index == *idx) {
                        self.drag = Some(ActiveDrag::EffectOrder {
                            effect_index: *idx,
                            effect_id: eff.id.clone(),
                            start_y: y,
                            current_y: y,
                        });
                    }
                }
            }
            HitSpot::EffectParam(ei, pi) => {
                if let HitMeta::RackParam {
                    kind: kind @ RackParamKind::Number { .. },
                    ..
                } = hit.meta
                {
                    let norm =
                        ((x - hit.rect.left) as f32 / hit.rect.width.max(1) as f32).clamp(0.0, 1.0);
                    let next = rack_param_from_norm(&kind, norm);
                    self.live_rack_params.insert((*ei, *pi), next);
                    self.drag = Some(ActiveDrag::RackSlider {
                        effect_index: *ei,
                        param_index: *pi,
                        rect: hit.rect,
                        kind,
                        value: next,
                    });
                }
            }
            HitSpot::EffectFader(_, _, _) => {
                self.start_fader_drag(&hit.meta, hit.rect, x, y);
            }
            HitSpot::SourceField(src_id, field_id) => {
                let key = (src_id.clone(), field_id.clone());
                self.focused_field = Some(key.clone());
                if let Some(state) = self.fields.get_mut(&key) {
                    let mut fonts = UiFonts::new(None, None);
                    let pos =
                        parts::place_at(&mut fonts, &state.field, hit.rect, state.scroll, x, 1.0);
                    state.field.place(pos, false);
                }
            }
            _ => {}
        }
        false
    }

    fn start_fader_drag(&mut self, meta: &HitMeta, bank_rect: Rect, x: i32, y: i32) {
        let HitMeta::FaderBank {
            effect_index,
            effect_id,
            bank_idx,
            param_indices,
            has_scale,
        } = meta
        else {
            return;
        };
        let scroll_x = self.rack_fader_scroll(effect_id, *bank_idx);
        let Some(hit) =
            panel_fader::hit_test_local(bank_rect, param_indices.len(), *has_scale, scroll_x, x, y)
        else {
            return;
        };
        match hit {
            Err(()) => {
                let s = panel_fader::scroll_from_bar(bank_rect, param_indices.len(), *has_scale, x);
                self.fader_scrolls.insert((effect_id.clone(), *bank_idx), s);
                self.drag = Some(ActiveDrag::RackFaderScroll {
                    effect_id: effect_id.clone(),
                    bank_idx: *bank_idx,
                    bank_rect,
                    count: param_indices.len(),
                    has_scale: *has_scale,
                });
            }
            Ok(col_idx) => {
                let Some(&param_index) = param_indices.get(col_idx) else {
                    return;
                };
                let Some(kind @ RackParamKind::Number { min, max, .. }) =
                    self.find_rack_param(*effect_index, param_index)
                else {
                    return;
                };
                let zero = (min < 0.0 && max > 0.0)
                    .then(|| (alpaca_prefs::to_normalized(&kind, 0.0) * 1000.0).round() as i32);
                let dummy = Fader {
                    id: String::new(),
                    label: String::new(),
                    value: 0,
                    default: 0,
                    min: 0,
                    max: 1000,
                    zero,
                    text: String::new(),
                    help: String::new(),
                };
                let vi = panel_fader::value_at_y(&dummy, bank_rect.top, y, !self.fine);
                let val = rack_param_from_norm(&kind, vi as f32 / 1000.0);
                self.live_rack_params
                    .insert((*effect_index, param_index), val);
                self.drag = Some(ActiveDrag::RackFader {
                    effect_index: *effect_index,
                    param_index,
                    bank_rect,
                    fader_min: 0,
                    fader_max: 1000,
                    fader_zero: zero,
                    value_i: vi,
                    kind,
                });
            }
        }
    }

    /// Pointer dragged to `(x, y)` while button is held. Returns live change if any.
    pub fn drag(&mut self, x: i32, y: i32) -> Option<SettingsOutcome> {
        let prev = self.last_drag_pos.replace((x, y)).unwrap_or((x, y));
        let (dx, dy) = (x - prev.0, y - prev.1);
        let drag = self.drag.clone()?;
        self.dirty = true;

        match drag {
            ActiveDrag::ContentScroll => {
                self.content_scroll =
                    (self.content_scroll + dy * 2).clamp(0, self.max_content_scroll);
                None
            }
            ActiveDrag::SideScroll => {
                self.sidebar_scroll =
                    (self.sidebar_scroll + dy * 2).clamp(0, self.max_sidebar_scroll);
                None
            }
            ActiveDrag::Slider {
                id,
                rect,
                min,
                max,
                step,
                value,
            } => {
                let delta = match dx.cmp(&0) {
                    std::cmp::Ordering::Greater => step,
                    std::cmp::Ordering::Less => -step,
                    std::cmp::Ordering::Equal => 0,
                };
                let next = if self.fine {
                    (value + delta).clamp(min, max)
                } else {
                    slider_value_at(rect, min, max, step, x)
                };
                if let Some(ActiveDrag::Slider { value: v, .. }) = &mut self.drag {
                    *v = next;
                }
                self.live_sliders.insert(id.clone(), next);
                (next != value).then_some(SettingsOutcome::Changed {
                    id,
                    value: next.to_string(),
                })
            }
            ActiveDrag::RackSlider {
                effect_index,
                param_index,
                rect,
                kind,
                value,
            } => {
                let next = if self.fine {
                    let cur_norm = alpaca_prefs::to_normalized(&kind, value);
                    let d = dx as f32 / (rect.width.max(1) as f32 * 5.0);
                    rack_param_from_norm(&kind, (cur_norm + d).clamp(0.0, 1.0))
                } else {
                    let norm = ((x - rect.left) as f32 / rect.width.max(1) as f32).clamp(0.0, 1.0);
                    rack_param_from_norm(&kind, norm)
                };
                if let Some(ActiveDrag::RackSlider { value: v, .. }) = &mut self.drag {
                    *v = next;
                }
                self.live_rack_params
                    .insert((effect_index, param_index), next);
                ((next - value).abs() > 1e-5).then_some(SettingsOutcome::Rack(
                    RackEvent::SetParam {
                        effect_index,
                        param_index,
                        value: next,
                    },
                ))
            }
            ActiveDrag::RackFader {
                effect_index,
                param_index,
                bank_rect,
                fader_min,
                fader_max,
                fader_zero,
                value_i,
                kind,
            } => self.drag_rack_fader(
                effect_index,
                param_index,
                bank_rect,
                (fader_min, fader_max, fader_zero, value_i),
                &kind,
                y,
                dy,
            ),
            ActiveDrag::RackFaderScroll {
                effect_id,
                bank_idx,
                bank_rect,
                count,
                has_scale,
            } => {
                let s = panel_fader::scroll_from_bar(bank_rect, count, has_scale, x);
                self.fader_scrolls.insert((effect_id, bank_idx), s);
                None
            }
            ActiveDrag::EffectOrder { .. } => {
                if let Some(ActiveDrag::EffectOrder { current_y, .. }) = &mut self.drag {
                    *current_y = y;
                }
                None
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "fader drag state update")]
    fn drag_rack_fader(
        &mut self,
        effect_index: usize,
        param_index: usize,
        bank_rect: Rect,
        (fader_min, fader_max, fader_zero, value_i): (i32, i32, Option<i32>, i32),
        kind: &RackParamKind,
        y: i32,
        dy: i32,
    ) -> Option<SettingsOutcome> {
        let dummy = Fader {
            id: String::new(),
            label: String::new(),
            value: value_i,
            default: 0,
            min: fader_min,
            max: fader_max,
            zero: fader_zero,
            text: String::new(),
            help: String::new(),
        };
        let next_i = if self.fine {
            panel_fader::value_by_fine_delta(&dummy, value_i, dy)
        } else {
            panel_fader::value_at_y(&dummy, bank_rect.top, y, true)
        };
        if let Some(ActiveDrag::RackFader { value_i: vi, .. }) = &mut self.drag {
            *vi = next_i;
        }
        let next_val = rack_param_from_norm(kind, next_i as f32 / 1000.0);
        self.live_rack_params
            .insert((effect_index, param_index), next_val);
        (next_i != value_i).then_some(SettingsOutcome::Rack(RackEvent::SetParam {
            effect_index,
            param_index,
            value: next_val,
        }))
    }

    /// Mouse button released at `(x, y)` in panel units.
    pub fn release(&mut self, x: i32, y: i32) -> SettingsOutcome {
        let drag = self.drag.take();
        let pressed = self.pressed.take();
        self.dirty = true;

        if let Some(ActiveDrag::EffectOrder {
            effect_index,
            start_y,
            current_y,
            ..
        }) = drag
        {
            let delta_slots = ((current_y - start_y) as f32 / 68.0).round() as isize;
            if delta_slots != 0 {
                if let PageContent::Effects(rack) = &self.model.page {
                    if let Some(pos) = rack
                        .chain_effects
                        .iter()
                        .position(|e| e.index == effect_index)
                    {
                        let target_pos = (pos as isize + delta_slots)
                            .clamp(0, rack.chain_effects.len().saturating_sub(1) as isize)
                            as usize;
                        if target_pos != pos {
                            return SettingsOutcome::Rack(RackEvent::MoveEffect {
                                from_index: effect_index,
                                to_index: rack.chain_effects[target_pos].index,
                            });
                        }
                    }
                }
            }
            return SettingsOutcome::Nothing;
        }
        if let Some(ActiveDrag::Slider { id, value, .. }) = drag {
            return SettingsOutcome::Changed {
                id,
                value: value.to_string(),
            };
        }
        if let Some(ActiveDrag::RackSlider {
            effect_index,
            param_index,
            value,
            ..
        }) = drag
        {
            return SettingsOutcome::Rack(RackEvent::SetParam {
                effect_index,
                param_index,
                value,
            });
        }
        if let Some(ActiveDrag::RackFader {
            effect_index,
            param_index,
            value_i,
            kind,
            ..
        }) = drag
        {
            return SettingsOutcome::Rack(RackEvent::SetParam {
                effect_index,
                param_index,
                value: rack_param_from_norm(&kind, value_i as f32 / 1000.0),
            });
        }

        let Some(pressed_spot) = pressed else {
            return SettingsOutcome::Nothing;
        };
        let Some(hit) = self.hit_at(x, y) else {
            return SettingsOutcome::Nothing;
        };
        if hit.spot != pressed_spot {
            return SettingsOutcome::Nothing;
        }
        self.activate_hit(&hit)
    }

    fn activate_hit(&mut self, hit: &super::types::HitBox) -> SettingsOutcome {
        match &hit.spot {
            HitSpot::Close => SettingsOutcome::Close,
            HitSpot::Back => self.activate_back(),
            HitSpot::SidebarItem(_, _) => {
                if let HitMeta::SidebarRoute(route) = &hit.meta {
                    self.compact_root = false;
                    SettingsOutcome::Navigate(route.clone())
                } else {
                    SettingsOutcome::Nothing
                }
            }
            HitSpot::Disclosure(id) => SettingsOutcome::Changed {
                id: id.clone(),
                value: "toggle".into(),
            },
            HitSpot::Item(id) | HitSpot::ItemAction(id) => self.activate_item_id(id, &hit.meta),
            HitSpot::ItemSegmented(id, _) => Self::activate_segmented(id, &hit.meta),
            HitSpot::ItemChoice(id) => {
                if let HitMeta::Choice { value, options } = &hit.meta {
                    SettingsOutcome::Choose {
                        id: id.clone(),
                        value: value.clone(),
                        options: options.clone(),
                    }
                } else {
                    SettingsOutcome::Nothing
                }
            }
            HitSpot::SourceSignIn(id) => self.submit_source_sign_in(id),
            HitSpot::SourceSignInCancel(id) => SettingsOutcome::CancelSignIn {
                source_id: id.clone(),
            },
            HitSpot::SourceSignOut(id) => SettingsOutcome::SignOut {
                source_id: id.clone(),
            },
            HitSpot::SourceCheckUpdate(id) => SettingsOutcome::CheckSourceUpdate {
                source_id: id.clone(),
            },
            HitSpot::SourceRemove(id) => SettingsOutcome::RemoveSource {
                source_id: id.clone(),
            },
            HitSpot::ToastUndo => SettingsOutcome::UndoToast,
            HitSpot::ToastClose => SettingsOutcome::DismissToast,
            _ => self.activate_rack_hit(hit),
        }
    }

    fn activate_back(&mut self) -> SettingsOutcome {
        if let PageContent::Items {
            back: Some(parent), ..
        } = &self.model.page
        {
            SettingsOutcome::Navigate(parent.clone())
        } else if self.is_compact() && !self.compact_root {
            self.compact_root = true;
            SettingsOutcome::Nothing
        } else {
            SettingsOutcome::Close
        }
    }

    fn activate_segmented(id: &str, meta: &HitMeta) -> SettingsOutcome {
        let HitMeta::Choice { value, .. } = meta else {
            return SettingsOutcome::Nothing;
        };
        if let Some((ei, pi)) = parse_rack_seg_id(id) {
            if let Ok(v) = value.parse::<f32>() {
                return SettingsOutcome::Rack(RackEvent::SetParam {
                    effect_index: ei,
                    param_index: pi,
                    value: v,
                });
            }
        }
        SettingsOutcome::Changed {
            id: id.to_string(),
            value: value.clone(),
        }
    }

    fn activate_rack_hit(&mut self, hit: &super::types::HitBox) -> SettingsOutcome {
        match &hit.spot {
            HitSpot::EffectHeader(id) => {
                let cur = self.is_effect_expanded(id);
                self.expanded_effects.insert(id.clone(), !cur);
                SettingsOutcome::Nothing
            }
            HitSpot::EffectSwitch(idx) => {
                let next = !self.effect_is_on(*idx);
                if next {
                    if let Some(eid) = self.effect_id_for(*idx) {
                        self.expanded_effects.insert(eid, true);
                    }
                }
                SettingsOutcome::Rack(RackEvent::ToggleEffect {
                    index: *idx,
                    on: next,
                })
            }
            HitSpot::EffectMenu(idx) => self.build_effect_menu(*idx),
            HitSpot::EffectPreset(ei, pi) => SettingsOutcome::Rack(RackEvent::ApplyPreset {
                effect_index: *ei,
                preset_index: *pi,
            }),
            HitSpot::EffectSave(ei) => {
                SettingsOutcome::Rack(RackEvent::SaveEffect { effect_index: *ei })
            }
            HitSpot::EffectRestore(ei) => {
                SettingsOutcome::Rack(RackEvent::RestoreEffect { effect_index: *ei })
            }
            HitSpot::EffectReset(ei) => {
                SettingsOutcome::Rack(RackEvent::ResetEffect { effect_index: *ei })
            }
            HitSpot::EffectParam(ei, pi) => {
                if let HitMeta::RackParam {
                    kind: RackParamKind::Toggle,
                    value,
                } = &hit.meta
                {
                    SettingsOutcome::Rack(RackEvent::SetParam {
                        effect_index: *ei,
                        param_index: *pi,
                        value: if *value >= 0.5 { 0.0 } else { 1.0 },
                    })
                } else {
                    SettingsOutcome::Nothing
                }
            }
            HitSpot::EffectParamChoice(ei, pi) => {
                if let HitMeta::Choice { value, options } = &hit.meta {
                    SettingsOutcome::Choose {
                        id: format!("rack.choice.{ei}.{pi}"),
                        value: value.clone(),
                        options: options.clone(),
                    }
                } else {
                    SettingsOutcome::Nothing
                }
            }
            HitSpot::EffectGroup(eid, key) => {
                let cur = self.is_group_collapsed(eid, key, false);
                self.collapsed_groups
                    .insert((eid.clone(), key.clone()), !cur);
                SettingsOutcome::Nothing
            }
            HitSpot::EffectGroupToggle(ei, param_idx) => {
                let cur = self
                    .find_rack_param_value(*ei, *param_idx)
                    .is_some_and(|v| v >= 0.5);
                if !cur {
                    if let Some(eid) = self.effect_id_for(*ei) {
                        for k in self.collapsed_groups.keys().cloned().collect::<Vec<_>>() {
                            if k.0 == eid {
                                self.collapsed_groups.insert(k, false);
                            }
                        }
                    }
                }
                SettingsOutcome::Rack(RackEvent::SetParam {
                    effect_index: *ei,
                    param_index: *param_idx,
                    value: if cur { 0.0 } else { 1.0 },
                })
            }
            HitSpot::ManagePlugins => SettingsOutcome::Rack(RackEvent::OpenPlugins),
            HitSpot::LimiterSwitch => {
                let cur = matches!(&self.model.page, PageContent::Effects(r) if r.limiter.on);
                SettingsOutcome::Rack(RackEvent::ToggleLimiter { on: !cur })
            }
            _ => SettingsOutcome::Nothing,
        }
    }

    fn activate_item_id(&self, id: &str, meta: &HitMeta) -> SettingsOutcome {
        if let HitMeta::SidebarRoute(target) = meta {
            if let Some(src_id) = id.strip_prefix("sources.add.") {
                return SettingsOutcome::Changed {
                    id: format!("sources.add.{src_id}"),
                    value: "1".into(),
                };
            }
            return SettingsOutcome::Navigate(target.clone());
        }
        if let Some(rest) = id.strip_prefix("source.set.") {
            if let Some((src_id, set_id)) = rest.split_once('/') {
                let cur = self.toggle_item_state(id).unwrap_or(false);
                return SettingsOutcome::SetSourceSetting {
                    source_id: src_id.to_string(),
                    setting_id: set_id.to_string(),
                    value: if cur { "0" } else { "1" }.to_string(),
                };
            }
        }
        if let Some(skin) = id.strip_prefix("skin.pick.") {
            return SettingsOutcome::Changed {
                id: "skin".into(),
                value: skin.to_string(),
            };
        }
        if let Some(engine) = id.strip_prefix("vis.engine.") {
            return SettingsOutcome::Changed {
                id: "vis.engine".into(),
                value: engine.to_string(),
            };
        }
        if let Some(source) = id.strip_prefix("milk.source.") {
            return SettingsOutcome::Changed {
                id: "milk.source".into(),
                value: source.to_string(),
            };
        }
        if let Some(loc) = id.strip_prefix("locale.") {
            return SettingsOutcome::Changed {
                id: "locale".into(),
                value: loc.to_string(),
            };
        }
        let val = match self.toggle_item_state(id) {
            Some(cur) => if cur { "0" } else { "1" }.to_string(),
            None => "1".to_string(),
        };
        SettingsOutcome::Changed {
            id: id.to_string(),
            value: val,
        }
    }

    fn toggle_item_state(&self, id: &str) -> Option<bool> {
        let PageContent::Items { sections, .. } = &self.model.page else {
            return None;
        };
        for sec in sections {
            for item in &sec.items {
                if item.id == id {
                    if let alpaca_prefs::ItemKind::Toggle { on } = item.kind {
                        return Some(on);
                    }
                }
            }
        }
        None
    }

    fn submit_source_sign_in(&self, source_id: &str) -> SettingsOutcome {
        if let PageContent::SourceDetail(src) = &self.model.page {
            if src.id == source_id && !src.sign_in_fields.is_empty() {
                let values = src
                    .sign_in_fields
                    .iter()
                    .map(|f| {
                        let v = self
                            .fields
                            .get(&(source_id.to_string(), f.id.clone()))
                            .map_or_else(|| f.value.clone(), |st| st.field.text().to_string());
                        (f.id.clone(), v)
                    })
                    .collect();
                return SettingsOutcome::SubmitSignIn {
                    source_id: source_id.to_string(),
                    values,
                };
            }
        }
        SettingsOutcome::StartSignIn {
            source_id: source_id.to_string(),
        }
    }

    fn effect_is_on(&self, index: usize) -> bool {
        let PageContent::Effects(rack) = &self.model.page else {
            return false;
        };
        rack.input_effects
            .iter()
            .chain(&rack.chain_effects)
            .find(|e| e.index == index)
            .is_some_and(|e| e.on)
    }

    fn effect_id_for(&self, index: usize) -> Option<String> {
        let PageContent::Effects(rack) = &self.model.page else {
            return None;
        };
        rack.input_effects
            .iter()
            .chain(&rack.chain_effects)
            .find(|e| e.index == index)
            .map(|e| e.id.clone())
    }

    fn find_rack_param_value(&self, effect_index: usize, param_index: usize) -> Option<f32> {
        let PageContent::Effects(rack) = &self.model.page else {
            return None;
        };
        rack.input_effects
            .iter()
            .chain(&rack.chain_effects)
            .find(|e| e.index == effect_index)
            .and_then(|e| e.params.iter().find(|p| p.index == param_index))
            .map(|p| p.value)
    }

    fn build_effect_menu(&self, effect_index: usize) -> SettingsOutcome {
        let PageContent::Effects(rack) = &self.model.page else {
            return SettingsOutcome::Nothing;
        };
        if let Some(pos) = rack
            .chain_effects
            .iter()
            .position(|e| e.index == effect_index)
        {
            let eff = &rack.chain_effects[pos];
            return SettingsOutcome::Rack(RackEvent::ShowEffectMenu {
                effect_index,
                can_move_up: pos > 0,
                can_move_down: pos + 1 < rack.chain_effects.len(),
                is_own: eff.is_own,
                has_remembered: eff.has_remembered,
            });
        }
        if let Some(eff) = rack.input_effects.iter().find(|e| e.index == effect_index) {
            return SettingsOutcome::Rack(RackEvent::ShowEffectMenu {
                effect_index,
                can_move_up: false,
                can_move_down: false,
                is_own: eff.is_own,
                has_remembered: eff.has_remembered,
            });
        }
        SettingsOutcome::Nothing
    }

    /// Double click at `(x, y)` resets a rack slider or fader to its default value.
    pub fn double_click(&mut self, x: i32, y: i32) -> SettingsOutcome {
        let Some(hit) = self.hit_at(x, y) else {
            return SettingsOutcome::Nothing;
        };
        match hit.spot {
            HitSpot::EffectParam(ei, pi) => {
                if matches!(
                    hit.meta,
                    HitMeta::RackParam {
                        kind: RackParamKind::Number { .. },
                        ..
                    }
                ) {
                    self.live_rack_params.remove(&(ei, pi));
                    self.dirty = true;
                    return SettingsOutcome::Rack(RackEvent::ResetParam {
                        effect_index: ei,
                        param_index: pi,
                    });
                }
            }
            HitSpot::EffectFader(_, _, _) => {
                if let HitMeta::FaderBank {
                    effect_index,
                    effect_id,
                    bank_idx,
                    param_indices,
                    has_scale,
                } = hit.meta
                {
                    let scroll_x = self.rack_fader_scroll(&effect_id, bank_idx);
                    if let Some(Ok(col)) = panel_fader::hit_test_local(
                        hit.rect,
                        param_indices.len(),
                        has_scale,
                        scroll_x,
                        x,
                        y,
                    ) {
                        if let Some(&param_index) = param_indices.get(col) {
                            self.live_rack_params.remove(&(effect_index, param_index));
                            self.dirty = true;
                            return SettingsOutcome::Rack(RackEvent::ResetParam {
                                effect_index,
                                param_index,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        SettingsOutcome::Nothing
    }

    /// Mouse wheel / trackpad scroll at `(x, y)`.
    pub fn wheel(&mut self, x: i32, y: i32, dx: f32, dy: f32, _precise: bool) {
        self.ensure_hits();
        // Check if wheel is over a horizontally scrollable fader bank.
        if dx.abs() > dy.abs() {
            if let Some(hit) = self.hit_at(x, y) {
                if let HitMeta::FaderBank {
                    effect_id,
                    bank_idx,
                    param_indices,
                    has_scale,
                    ..
                } = hit.meta
                {
                    let layout = panel_fader::BankLayout::compute(
                        hit.rect.width,
                        param_indices.len(),
                        has_scale,
                    );
                    if layout.max_scroll > 0 {
                        let cur = self.rack_fader_scroll(&effect_id, bank_idx);
                        let next = (cur - (dx * 24.0).round() as i32).clamp(0, layout.max_scroll);
                        if next != cur {
                            self.fader_scrolls.insert((effect_id, bank_idx), next);
                            self.dirty = true;
                        }
                        return;
                    }
                }
            }
        }

        let step = (-dy * 28.0).round() as i32;
        if step == 0 {
            return;
        }
        if self.in_sidebar(x) {
            let next = (self.sidebar_scroll + step).clamp(0, self.max_sidebar_scroll);
            if next != self.sidebar_scroll {
                self.sidebar_scroll = next;
                self.dirty = true;
            }
        } else {
            let next = (self.content_scroll + step).clamp(0, self.max_content_scroll);
            if next != self.content_scroll {
                self.content_scroll = next;
                self.dirty = true;
            }
        }
    }

    /// Hover at `(x, y)` in panel units.
    pub fn hover(&mut self, x: i32, y: i32) {
        let next = self.hit_at(x, y).map(|h| h.spot);
        if next != self.hover {
            self.hover = next;
            self.dirty = true;
        }
    }

    /// Pointer left the window.
    pub fn leave(&mut self) {
        if self.hover.take().is_some() {
            self.dirty = true;
        }
    }

    /// Tooltip help text at `(x, y)`, if any.
    pub fn help_at(&mut self, x: i32, y: i32) -> Option<(String, String)> {
        let hit = self.hit_at(x, y)?;
        if hit.help.is_empty() {
            return None;
        }
        Some((format!("{:?}", hit.spot), hit.help))
    }

    /// True when an inline sign-in text field has keyboard focus.
    pub fn takes_text(&self) -> bool {
        self.focused_field.is_some()
    }

    /// Inserts typed or pasted text into the focused inline field.
    pub fn type_text(&mut self, text: &str) -> bool {
        let Some(key) = self.focused_field.clone() else {
            return false;
        };
        let Some(state) = self.fields.get_mut(&key) else {
            return false;
        };
        state.field.insert(text);
        self.dirty = true;
        true
    }

    /// Selected text in the focused inline field (empty for secret password fields).
    pub fn selected_text(&self) -> String {
        let Some(key) = &self.focused_field else {
            return String::new();
        };
        let Some(state) = self.fields.get(key) else {
            return String::new();
        };
        if state.secret {
            String::new()
        } else {
            state.field.selected().to_string()
        }
    }

    /// Handles a key press when this window is focused.
    pub fn key(&mut self, key: &str) -> Option<SettingsOutcome> {
        if key == "escape" {
            if self.focused_field.take().is_some() {
                self.dirty = true;
                return Some(SettingsOutcome::Nothing);
            }
            return Some(SettingsOutcome::Close);
        }
        if let Some(field_key) = self.focused_field.clone() {
            if key == "return" {
                return Some(self.submit_source_sign_in(&field_key.0));
            }
            if key == "tab" || key == "shift+tab" {
                self.cycle_source_field(&field_key, key == "shift+tab");
                return Some(SettingsOutcome::Nothing);
            }
            if let Some(state) = self.fields.get_mut(&field_key) {
                if state.field.key(key) {
                    self.dirty = true;
                    return Some(SettingsOutcome::Nothing);
                }
            }
        }
        if key == "tab" || key == "shift+tab" {
            self.cycle_focus(key == "shift+tab");
            return Some(SettingsOutcome::Nothing);
        }
        if key == "space" || key == "return" {
            if let Some(spot) = self.focus.clone() {
                self.ensure_hits();
                if let Some(hit) = self.hits.iter().find(|h| h.spot == spot).cloned() {
                    return Some(self.activate_hit(&hit));
                }
            }
        }
        None
    }

    fn cycle_source_field(&mut self, current: &(String, String), back: bool) {
        let PageContent::SourceDetail(src) = &self.model.page else {
            return;
        };
        let ids: Vec<String> = src.sign_in_fields.iter().map(|f| f.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let pos = ids.iter().position(|id| id == &current.1).unwrap_or(0);
        let next = if back {
            (pos + ids.len() - 1) % ids.len()
        } else {
            (pos + 1) % ids.len()
        };
        self.focused_field = Some((src.id.clone(), ids[next].clone()));
        self.dirty = true;
    }

    fn cycle_focus(&mut self, back: bool) {
        self.ensure_hits();
        let focusable: Vec<HitSpot> = self
            .hits
            .iter()
            .filter(|h| {
                !matches!(
                    h.spot,
                    HitSpot::Title | HitSpot::Close | HitSpot::SideScroll | HitSpot::ContentScroll
                )
            })
            .map(|h| h.spot.clone())
            .collect();
        if focusable.is_empty() {
            return;
        }
        let next = match self
            .focus
            .as_ref()
            .and_then(|f| focusable.iter().position(|s| s == f))
        {
            Some(pos) if back => (pos + focusable.len() - 1) % focusable.len(),
            Some(pos) => (pos + 1) % focusable.len(),
            None if back => focusable.len() - 1,
            None => 0,
        };
        self.focus = Some(focusable[next].clone());
        self.dirty = true;
    }
}

fn slider_value_at(r: Rect, min: i32, max: i32, step: i32, x: i32) -> i32 {
    let frac = ((x - r.left) as f32 / r.width.max(1) as f32).clamp(0.0, 1.0);
    let raw = min + (frac * (max - min) as f32).round() as i32;
    let step = step.max(1);
    let snapped = min + ((raw - min + step / 2) / step) * step;
    snapped.clamp(min, max)
}

fn parse_rack_seg_id(id: &str) -> Option<(usize, usize)> {
    let rest = id.strip_prefix("rack.seg.")?;
    let (e, p) = rest.split_once('.')?;
    Some((e.parse().ok()?, p.parse().ok()?))
}

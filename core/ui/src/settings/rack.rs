// SPDX-License-Identifier: GPL-3.0-or-later

//! Unified Signal-Chain Effects & EQ Rack renderer inside [`super::SettingsView`].

use alpaca_prefs::{
    from_normalized, to_normalized, PeakLimiterVm, RackEffectVm, RackLabels, RackModel,
    RackParamKind, RackParamVm, RackUiNode,
};

use crate::icon::Icon;
use crate::panel::{fader as panel_fader, Fader};
use crate::pen::{Cut, Pen};
use crate::tokens;
use crate::Rect;

use super::controls::{draw_card_box, draw_modern_switch, draw_segmented_bar, draw_slider_track};
use super::types::{ActiveDrag, HitBox, HitMeta, HitSpot};
use super::SettingsView;

const CARD_RADIUS: f32 = tokens::radius::CARD;
const CARD_HEAD_H: i32 = 58;
const CARD_PAD_X: i32 = 14;

pub(crate) fn draw_rack(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    rack: &RackModel,
    x: i32,
    mut y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let labels = &rack.labels;
    if !rack.input_effects.is_empty() {
        out.text(
            &labels.input_section,
            (x + 4) as f32,
            (y + 10) as f32,
            12.5,
            true,
            p.dim,
            (w - 8) as f32,
            Cut::End,
        );
        y += 24;
        for eff in &rack.input_effects {
            y = draw_effect_card(view, out, hits, eff, labels, "In", false, x, y, w);
            y += 10;
        }
        y += 8;
    }

    out.text(
        &labels.effects_section,
        (x + 4) as f32,
        (y + 10) as f32,
        12.5,
        true,
        p.accent,
        (w - 8) as f32,
        Cut::End,
    );
    y += 22;
    out.text(
        &labels.order_note,
        (x + 4) as f32,
        (y + 8) as f32,
        12.0,
        false,
        p.dim,
        (w - 8) as f32,
        Cut::End,
    );
    y += 24;

    let reorderable = rack.chain_effects.len() > 1;
    let dragging_id = match &view.drag {
        Some(ActiveDrag::EffectOrder { effect_id, .. }) => Some(effect_id.as_str()),
        _ => None,
    };
    for (pos, eff) in rack.chain_effects.iter().enumerate() {
        let badge = (pos + 1).to_string();
        let card_top = y;
        y = draw_effect_card(view, out, hits, eff, labels, &badge, reorderable, x, y, w);
        if dragging_id == Some(eff.id.as_str()) {
            out.ring(
                x as f32,
                card_top as f32,
                w as f32,
                (y - card_top) as f32,
                CARD_RADIUS,
                p.accent,
            );
        }
        y += 10;
    }

    y += 8;
    out.text(
        &labels.output_section,
        (x + 4) as f32,
        (y + 10) as f32,
        12.5,
        true,
        p.dim,
        (w - 8) as f32,
        Cut::End,
    );
    y += 24;
    y = draw_limiter_card(view, out, hits, &rack.limiter, labels, x, y, w);

    if rack.can_manage_plugins {
        y += 14;
        y = draw_manage_plugins_card(view, out, hits, rack.user_plugins_count, labels, x, y, w);
    }
    y
}

#[expect(
    clippy::too_many_arguments,
    reason = "card geometry, labels, and hit collection"
)]
fn draw_effect_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    labels: &RackLabels,
    badge: &str,
    reorderable: bool,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let expanded = view.is_effect_expanded(&eff.id);
    let mut bank_counter = 0usize;
    let body_h = if expanded {
        effect_body_height(view, eff, w - 2 * CARD_PAD_X)
    } else {
        0
    };
    let total_h = CARD_HEAD_H + body_h;
    let card_r = Rect::new(x, y, w, total_h);

    let bg = if eff.on { p.card } else { p.window };
    let border = if eff.on { p.accent.alpha(120) } else { p.edge };
    out.fill(
        x as f32,
        y as f32,
        w as f32,
        total_h as f32,
        CARD_RADIUS,
        bg,
    );
    out.ring(
        x as f32,
        y as f32,
        w as f32,
        total_h as f32,
        CARD_RADIUS,
        border,
    );

    draw_effect_header(
        view,
        out,
        hits,
        eff,
        badge,
        reorderable,
        Rect::new(x, y, w, CARD_HEAD_H),
    );

    if expanded {
        out.hair(
            (x + CARD_PAD_X) as f32,
            (y + CARD_HEAD_H) as f32,
            (w - 2 * CARD_PAD_X) as f32,
            0.0,
            p.line,
        );
        let body_y = draw_effect_body(
            view,
            out,
            hits,
            eff,
            labels,
            &mut bank_counter,
            x + CARD_PAD_X,
            y + CARD_HEAD_H + 10,
            w - 2 * CARD_PAD_X,
        );
        let _ = body_y;
    }
    card_r.bottom()
}

fn draw_effect_header(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    badge: &str,
    reorderable: bool,
    head_r: Rect,
) {
    let p = view.palette;
    let cy = head_r.top as f32 + head_r.height as f32 * 0.5;
    let badge_x = (head_r.left + CARD_PAD_X) as f32;
    let badge_bg = if eff.on { p.accent } else { p.control };
    let badge_fg = if eff.on { p.on_accent } else { p.dim };
    out.fill(badge_x, cy - 13.0, 26.0, 26.0, 13.0, badge_bg);
    out.text_center(badge, badge_x + 13.0, cy, 11.5, true, badge_fg, 24.0);

    // Trailing controls right-to-left: Switch, Menu, DragHandle
    let sw_w = 42;
    let sw_r = Rect::new(
        head_r.right() - CARD_PAD_X - sw_w,
        head_r.top + (head_r.height - 28) / 2,
        sw_w,
        28,
    );
    let menu_r = Rect::new(
        sw_r.left - 34,
        head_r.top + (head_r.height - 28) / 2,
        28,
        28,
    );
    let drag_r = if reorderable {
        Some(Rect::new(
            menu_r.left - 30,
            head_r.top + (head_r.height - 28) / 2,
            28,
            28,
        ))
    } else {
        None
    };

    let controls_left = drag_r.map_or(menu_r.left, |r| r.left);
    let head_hit = Rect::new(
        head_r.left,
        head_r.top,
        controls_left - head_r.left - 4,
        head_r.height,
    );
    let head_spot = HitSpot::EffectHeader(eff.id.clone());
    if view.is_over(&head_spot) {
        out.fill(
            (head_r.left + 4) as f32,
            (head_r.top + 4) as f32,
            (controls_left - head_r.left - 8) as f32,
            (head_r.height - 8) as f32,
            9.0,
            p.hover,
        );
    }

    let text_x = badge_x + 36.0;
    let text_w = (controls_left as f32 - text_x - 8.0).max(40.0);
    out.text(
        &eff.name,
        text_x,
        head_r.top as f32 + 20.0,
        14.0,
        true,
        p.text,
        text_w,
        Cut::End,
    );
    let sub_col = if eff.error.is_empty() {
        p.dim
    } else {
        p.danger
    };
    out.text(
        &eff.digest,
        text_x,
        head_r.top as f32 + 40.0,
        11.5,
        false,
        sub_col,
        text_w,
        Cut::End,
    );

    if let Some(dr) = drag_r {
        draw_header_icon_btn(
            view,
            out,
            hits,
            HitSpot::EffectDrag(eff.index),
            Icon::DragHandle,
            dr,
        );
    }
    draw_header_icon_btn(
        view,
        out,
        hits,
        HitSpot::EffectMenu(eff.index),
        Icon::MoreVert,
        menu_r,
    );

    let sw_spot = HitSpot::EffectSwitch(eff.index);
    let sw_id = format!("rack.on.{}", eff.id);
    let t = view.switch_progress(&sw_id, eff.on);
    draw_modern_switch(
        out,
        p,
        sw_r.left as f32,
        cy,
        t,
        view.is_over(&sw_spot),
        true,
    );
    hits.push(HitBox {
        rect: sw_r,
        clip: None,
        spot: sw_spot,
        help: String::new(),
        meta: HitMeta::None,
    });

    hits.push(HitBox {
        rect: head_hit,
        clip: None,
        spot: head_spot,
        help: eff.about.clone(),
        meta: HitMeta::None,
    });
}

fn draw_header_icon_btn(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    spot: HitSpot,
    icon: Icon,
    r: Rect,
) {
    let p = view.palette;
    if view.is_over(&spot) {
        out.fill(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            7.0,
            p.hover,
        );
    }
    icon.draw(out, (r.left + 6) as f32, (r.top + 6) as f32, p.dim);
    hits.push(HitBox {
        rect: r,
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });
}

fn effect_body_height(view: &SettingsView, eff: &RackEffectVm, inner_w: i32) -> i32 {
    let mut h = 10;
    if !eff.presets.is_empty() {
        h += preset_chips_height(eff, inner_w) + 8;
    }
    if eff.ui.is_empty() {
        for param in &eff.params {
            h += param_height(param);
        }
    } else {
        h += ui_nodes_height(view, &eff.id, "", &eff.ui, &eff.params, inner_w);
    }
    h += 42; // footer bar (Save / Restore / Reset)
    h + 10
}

#[expect(
    clippy::too_many_arguments,
    reason = "effect body geometry, labels, and hit collection"
)]
fn draw_effect_body(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    labels: &RackLabels,
    bank_counter: &mut usize,
    x: i32,
    mut y: i32,
    w: i32,
) -> i32 {
    if !eff.presets.is_empty() {
        y = draw_preset_chips(view, out, hits, eff, x, y, w);
        y += 8;
    }
    if eff.ui.is_empty() {
        for param in &eff.params {
            let ph = param_height(param);
            draw_rack_param(
                view,
                out,
                hits,
                eff.index,
                param,
                Rect::new(x, y, w, ph),
                true,
            );
            y += ph;
        }
    } else {
        y = draw_ui_nodes(
            view,
            out,
            hits,
            eff,
            "",
            &eff.ui,
            bank_counter,
            x,
            y,
            w,
            true,
        );
    }
    y += 6;
    draw_effect_footer(view, out, hits, eff, labels, x, y, w)
}

fn preset_chips_height(eff: &RackEffectVm, w: i32) -> i32 {
    let mut cx = 0;
    let mut rows = 1;
    for preset in &eff.presets {
        let cw = (preset.name.len() as i32 * 7 + 24).max(52);
        if cx > 0 && cx + cw > w {
            rows += 1;
            cx = 0;
        }
        cx += cw + 6;
    }
    rows * 30 - 4
}

fn draw_preset_chips(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    x: i32,
    mut y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let mut cx = x;
    for preset in &eff.presets {
        let cw = (preset.name.len() as i32 * 7 + 24).max(52);
        if cx > x && cx + cw > x + w {
            cx = x;
            y += 30;
        }
        let chip_r = Rect::new(cx, y, cw, 26);
        let spot = HitSpot::EffectPreset(eff.index, preset.index);
        let active = eff.active_preset == Some(preset.index);
        let bg = if active {
            p.accent_soft
        } else if view.is_over(&spot) {
            p.control_lit
        } else {
            p.control
        };
        let fg = if active { p.accent } else { p.text };
        out.fill(
            chip_r.left as f32,
            chip_r.top as f32,
            chip_r.width as f32,
            chip_r.height as f32,
            13.0,
            bg,
        );
        out.ring(
            chip_r.left as f32,
            chip_r.top as f32,
            chip_r.width as f32,
            chip_r.height as f32,
            13.0,
            if active { p.accent } else { p.edge },
        );
        out.text_center(
            &preset.name,
            chip_r.left as f32 + chip_r.width as f32 * 0.5,
            chip_r.top as f32 + chip_r.height as f32 * 0.5,
            11.5,
            active,
            fg,
            (cw - 12) as f32,
        );
        hits.push(HitBox {
            rect: chip_r,
            clip: None,
            spot,
            help: String::new(),
            meta: HitMeta::None,
        });
        cx += cw + 6;
    }
    y + 26
}

fn param_height(param: &RackParamVm) -> i32 {
    match &param.kind {
        RackParamKind::Toggle => 38,
        RackParamKind::Choice(_) => 40,
        RackParamKind::Number { .. } => 50,
    }
}

fn ui_nodes_height(
    view: &SettingsView,
    effect_id: &str,
    prefix: &str,
    nodes: &[RackUiNode],
    params: &[RackParamVm],
    w: i32,
) -> i32 {
    let mut h = 0;
    for (idx, node) in nodes.iter().enumerate() {
        let key = if prefix.is_empty() {
            idx.to_string()
        } else {
            format!("{prefix}.{idx}")
        };
        match node {
            RackUiNode::Control { param, .. } => {
                if let Some(spec) = params.get(*param) {
                    h += param_height(spec);
                }
            }
            RackUiNode::Fader { .. } => {
                h += panel_fader::bank_height(w, 1, false) + 6;
            }
            RackUiNode::Label { .. } => h += 26,
            RackUiNode::Row { items, .. } => {
                if items.iter().all(|n| matches!(n, RackUiNode::Fader { .. })) {
                    let count = items.len();
                    let has_scale = count >= 4;
                    h += panel_fader::bank_height(w, count, has_scale) + 6;
                } else if items.len() >= 2 && w >= 460 {
                    let col_w = (w - 10) / items.len() as i32;
                    let max_col = items
                        .iter()
                        .enumerate()
                        .map(|(c, item)| {
                            let ck = format!("{key}.{c}");
                            ui_nodes_height(
                                view,
                                effect_id,
                                &ck,
                                std::slice::from_ref(item),
                                params,
                                col_w,
                            )
                        })
                        .max()
                        .unwrap_or(0);
                    h += max_col;
                } else {
                    h += ui_nodes_height(view, effect_id, &key, items, params, w);
                }
            }
            RackUiNode::Group {
                name,
                items,
                enabled_by,
                collapsed,
                ..
            } => {
                let has_head = name.is_some() || enabled_by.is_some();
                let is_collapsed = view.is_group_collapsed(effect_id, &key, *collapsed);
                let head_h = if has_head { 36 } else { 8 };
                let body_h = if is_collapsed {
                    0
                } else {
                    ui_nodes_height(view, effect_id, &key, items, params, w - 20) + 8
                };
                h += head_h + body_h + 8;
            }
        }
    }
    h
}

#[expect(clippy::too_many_arguments, reason = "recursive rack UI tree layout")]
fn draw_ui_nodes(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    prefix: &str,
    nodes: &[RackUiNode],
    bank_counter: &mut usize,
    x: i32,
    mut y: i32,
    w: i32,
    enabled: bool,
) -> i32 {
    for (idx, node) in nodes.iter().enumerate() {
        let key = if prefix.is_empty() {
            idx.to_string()
        } else {
            format!("{prefix}.{idx}")
        };
        match node {
            RackUiNode::Control { param, label, help } => {
                if let Some(spec) = eff.params.get(*param) {
                    let mut cloned = spec.clone();
                    if let Some(l) = label {
                        cloned.name.clone_from(l);
                    }
                    if let Some(h) = help {
                        cloned.help.clone_from(h);
                    }
                    let ph = param_height(&cloned);
                    draw_rack_param(
                        view,
                        out,
                        hits,
                        eff.index,
                        &cloned,
                        Rect::new(x, y, w, ph),
                        enabled,
                    );
                    y += ph;
                }
            }
            RackUiNode::Fader { param, label, help } => {
                let items = [RackUiNode::Fader {
                    param: *param,
                    label: label.clone(),
                    help: help.clone(),
                }];
                y = draw_fader_row(view, out, hits, eff, &items, bank_counter, x, y, w, enabled);
            }
            RackUiNode::Label { text } => {
                out.text(
                    text,
                    x as f32,
                    y as f32 + 13.0,
                    12.0,
                    false,
                    view.palette.dim,
                    w as f32,
                    Cut::End,
                );
                y += 26;
            }
            RackUiNode::Row { items, .. } => {
                if items.iter().all(|n| matches!(n, RackUiNode::Fader { .. })) {
                    y = draw_fader_row(view, out, hits, eff, items, bank_counter, x, y, w, enabled);
                } else if items.len() >= 2 && w >= 460 {
                    let col_w = (w - 10 * (items.len() as i32 - 1)) / items.len() as i32;
                    let mut max_bottom = y;
                    for (c, item) in items.iter().enumerate() {
                        let ck = format!("{key}.{c}");
                        let cx = x + c as i32 * (col_w + 10);
                        let bot = draw_ui_nodes(
                            view,
                            out,
                            hits,
                            eff,
                            &ck,
                            std::slice::from_ref(item),
                            bank_counter,
                            cx,
                            y,
                            col_w,
                            enabled,
                        );
                        max_bottom = max_bottom.max(bot);
                    }
                    y = max_bottom;
                } else {
                    y = draw_ui_nodes(
                        view,
                        out,
                        hits,
                        eff,
                        &key,
                        items,
                        bank_counter,
                        x,
                        y,
                        w,
                        enabled,
                    );
                }
            }
            RackUiNode::Group {
                name,
                items,
                enabled_by,
                help,
                collapsed,
            } => {
                y = draw_ui_group(
                    view,
                    out,
                    hits,
                    eff,
                    &key,
                    name.as_deref(),
                    items,
                    *enabled_by,
                    help.as_deref(),
                    *collapsed,
                    bank_counter,
                    x,
                    y,
                    w,
                    enabled,
                );
            }
        }
    }
    y
}

#[expect(
    clippy::too_many_arguments,
    reason = "collapsible rack group card rendering"
)]
fn draw_ui_group(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    key: &str,
    name: Option<&str>,
    items: &[RackUiNode],
    enabled_by: Option<usize>,
    help: Option<&str>,
    default_collapsed: bool,
    bank_counter: &mut usize,
    x: i32,
    y: i32,
    w: i32,
    parent_enabled: bool,
) -> i32 {
    let p = view.palette;
    let is_collapsed = view.is_group_collapsed(&eff.id, key, default_collapsed);
    let gate_on =
        enabled_by.is_none_or(|idx| eff.params.get(idx).is_some_and(|param| param.value >= 0.5));
    let group_enabled = parent_enabled && gate_on;
    let has_head = name.is_some() || enabled_by.is_some();
    let head_h = if has_head { 36 } else { 8 };
    let body_h = if is_collapsed {
        0
    } else {
        ui_nodes_height(view, &eff.id, key, items, &eff.params, w - 20) + 8
    };
    let total_h = head_h + body_h;
    out.fill(x as f32, y as f32, w as f32, total_h as f32, 10.0, p.window);
    out.ring(x as f32, y as f32, w as f32, total_h as f32, 10.0, p.edge);

    if has_head {
        let head_r = Rect::new(x, y, w, head_h);
        let sw_w = if enabled_by.is_some() { 42 } else { 0 };
        let head_hit = Rect::new(x, y, w - sw_w - 8, head_h);
        let group_spot = HitSpot::EffectGroup(eff.id.clone(), key.to_string());
        let chevron = if is_collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        chevron.draw(out, (x + 10) as f32, (y + 10) as f32, p.dim);
        if let Some(title) = name {
            out.text(
                title,
                (x + 30) as f32,
                y as f32 + head_h as f32 * 0.5,
                12.5,
                true,
                if parent_enabled { p.text } else { p.dim },
                (w - sw_w - 48) as f32,
                Cut::End,
            );
        }
        hits.push(HitBox {
            rect: head_hit,
            clip: None,
            spot: group_spot,
            help: help.unwrap_or_default().to_string(),
            meta: HitMeta::None,
        });
        if let Some(gate_idx) = enabled_by {
            let sw_r = Rect::new(x + w - 52, head_r.top + 4, 42, 28);
            let sw_spot = HitSpot::EffectGroupToggle(eff.index, gate_idx);
            let sw_id = format!("rack.gate.{}.{}", eff.id, gate_idx);
            let t = view.switch_progress(&sw_id, gate_on);
            draw_modern_switch(
                out,
                p,
                sw_r.left as f32,
                y as f32 + head_h as f32 * 0.5,
                t,
                view.is_over(&sw_spot),
                parent_enabled,
            );
            hits.push(HitBox {
                rect: sw_r,
                clip: None,
                spot: sw_spot,
                help: help.unwrap_or_default().to_string(),
                meta: HitMeta::None,
            });
        }
    }

    if !is_collapsed {
        draw_ui_nodes(
            view,
            out,
            hits,
            eff,
            key,
            items,
            bank_counter,
            x + 10,
            y + head_h + 4,
            w - 20,
            group_enabled,
        );
    }
    y + total_h + 8
}

#[expect(clippy::too_many_arguments, reason = "fader bank rendering wrapper")]
fn draw_fader_row(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    items: &[RackUiNode],
    bank_counter: &mut usize,
    x: i32,
    y: i32,
    w: i32,
    enabled: bool,
) -> i32 {
    let bank_idx = *bank_counter;
    *bank_counter += 1;
    let mut faders = Vec::new();
    let mut param_indices = Vec::new();
    let mut first_range: Option<(f32, f32)> = None;
    for node in items {
        if let RackUiNode::Fader { param, label, help } = node {
            if let Some(spec) = eff.params.get(*param) {
                let (min, max, default, unit) = match &spec.kind {
                    RackParamKind::Number {
                        min,
                        max,
                        default,
                        unit,
                        ..
                    } => (*min, *max, *default, unit.as_str()),
                    _ => (0.0, 1.0, 0.0, ""),
                };
                first_range.get_or_insert((min, max));
                let live_val = view
                    .live_rack_param(eff.index, *param)
                    .unwrap_or(spec.value);
                let pos = |v: f32| (to_normalized(&spec.kind, v) * 1000.0).round() as i32;
                let zero = (min < 0.0 && max > 0.0).then(|| pos(0.0));
                let readout = if unit == "db" {
                    if live_val.abs() < 0.05 {
                        "0.0".into()
                    } else {
                        format!("{live_val:+.1}")
                    }
                } else {
                    spec.fader_readout.clone()
                };
                faders.push(Fader {
                    id: format!("f.{}", spec.index),
                    label: label.as_deref().unwrap_or(&spec.name).to_string(),
                    value: pos(live_val),
                    default: pos(default),
                    min: 0,
                    max: 1000,
                    zero,
                    text: readout,
                    help: help.as_deref().unwrap_or(&spec.help).to_string(),
                });
                param_indices.push(*param);
            }
        }
    }
    if faders.is_empty() {
        return y;
    }
    let has_scale = faders.len() >= 4;
    let scale = if let Some((min, max)) = first_range.filter(|_| has_scale) {
        if min < 0.0 && max > 0.0 {
            vec![
                (1000, format!("{max:+.0}")),
                (750, format!("{:+.0}", max * 0.5)),
                (500, "0".into()),
                (250, format!("{:+.0}", min * 0.5)),
                (0, format!("{min:+.0}")),
            ]
        } else {
            vec![
                (1000, format!("{max:.0}")),
                (500, format!("{:.0}", f32::midpoint(min, max))),
                (0, format!("{min:.0}")),
            ]
        }
    } else {
        Vec::new()
    };
    let h = panel_fader::bank_height(w, faders.len(), !scale.is_empty());
    let bank_r = Rect::new(x, y, w, h);
    let scroll_x = view.rack_fader_scroll(&eff.id, bank_idx);
    let sb_over = view.is_over(&HitSpot::EffectFaderScroll(eff.index, bank_idx));
    panel_fader::draw_bank_with(
        view.palette,
        out,
        &faders,
        &scale,
        bank_r,
        scroll_x,
        !enabled,
        sb_over,
        &|idx, fallback| faders.get(idx).map_or(fallback, |f| f.value),
        &|idx| view.is_over(&HitSpot::EffectFader(eff.index, bank_idx, idx)),
    );
    if enabled {
        hits.push(HitBox {
            rect: bank_r,
            clip: None,
            spot: HitSpot::EffectFader(eff.index, bank_idx, 0),
            help: String::new(),
            meta: HitMeta::FaderBank {
                effect_index: eff.index,
                effect_id: eff.id.clone(),
                bank_idx,
                param_indices,
                has_scale: !scale.is_empty(),
            },
        });
    }
    y + h + 6
}

fn draw_rack_param(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    effect_index: usize,
    param: &RackParamVm,
    r: Rect,
    enabled: bool,
) {
    let p = view.palette;
    let cy = r.top as f32 + r.height as f32 * 0.5;
    let live = view
        .live_rack_param(effect_index, param.index)
        .unwrap_or(param.value);
    let fg = if enabled { p.text } else { p.dim };

    match &param.kind {
        RackParamKind::Toggle => {
            let spot = HitSpot::EffectParam(effect_index, param.index);
            let sw_r = Rect::new(r.right() - 42, r.top + (r.height - 28) / 2, 42, 28);
            out.text(
                &param.name,
                r.left as f32,
                cy,
                13.0,
                false,
                fg,
                (r.width - 56) as f32,
                Cut::End,
            );
            let sw_id = format!("rack.p.{effect_index}.{}", param.index);
            let t = view.switch_progress(&sw_id, live >= 0.5);
            draw_modern_switch(
                out,
                p,
                sw_r.left as f32,
                cy,
                t,
                view.is_over(&spot),
                enabled,
            );
            if enabled {
                hits.push(HitBox {
                    rect: r,
                    clip: None,
                    spot,
                    help: param.help.clone(),
                    meta: HitMeta::RackParam {
                        kind: param.kind.clone(),
                        value: live,
                    },
                });
            }
        }
        RackParamKind::Choice(opts) => {
            draw_rack_choice_param(view, out, hits, effect_index, param, opts, live, r, enabled);
        }
        RackParamKind::Number { .. } => {
            draw_rack_number_param(view, out, hits, effect_index, param, live, r, enabled);
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "parameter choice control drawing"
)]
fn draw_rack_choice_param(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    effect_index: usize,
    param: &RackParamVm,
    opts: &[alpaca_prefs::rack::RackChoiceVm],
    live: f32,
    r: Rect,
    enabled: bool,
) {
    let p = view.palette;
    let cy = r.top as f32 + r.height as f32 * 0.5;
    let fg = if enabled { p.text } else { p.dim };
    let picked = opts
        .iter()
        .min_by(|a, b| (a.value - live).abs().total_cmp(&(b.value - live).abs()))
        .map_or(String::new(), |c| c.value.to_string());
    if opts.len() <= 3 && r.width >= 240 {
        let seg_w = (opts.len() as i32 * 64).min(r.width / 2).max(120);
        let seg_r = Rect::new(r.right() - seg_w, r.top + (r.height - 26) / 2, seg_w, 26);
        out.text(
            &param.name,
            r.left as f32,
            cy,
            13.0,
            false,
            fg,
            (seg_r.left - r.left - 8) as f32,
            Cut::End,
        );
        let pairs: Vec<(String, String)> = opts
            .iter()
            .map(|c| (c.label.clone(), c.value.to_string()))
            .collect();
        let seg_id = format!("rack.seg.{effect_index}.{}", param.index);
        draw_segmented_bar(
            view,
            out,
            hits,
            &seg_id,
            &picked,
            &pairs,
            seg_r,
            &param.help,
        );
        return;
    }
    let cw = 150.min((r.width / 2).max(90));
    let cr = Rect::new(r.right() - cw, r.top + (r.height - 28) / 2, cw, 28);
    out.text(
        &param.name,
        r.left as f32,
        cy,
        13.0,
        false,
        fg,
        (cr.left - r.left - 8) as f32,
        Cut::End,
    );
    let spot = HitSpot::EffectParamChoice(effect_index, param.index);
    let lit = enabled && view.is_over(&spot);
    out.fill(
        cr.left as f32,
        cr.top as f32,
        cr.width as f32,
        cr.height as f32,
        8.0,
        if lit { p.control_lit } else { p.control },
    );
    out.ring(
        cr.left as f32,
        cr.top as f32,
        cr.width as f32,
        cr.height as f32,
        8.0,
        p.edge,
    );
    let label = opts
        .iter()
        .find(|c| c.value.to_string() == picked)
        .map_or("", |c| c.label.as_str());
    out.text(
        label,
        (cr.left + 10) as f32,
        cy,
        12.0,
        false,
        fg,
        (cw - 26) as f32,
        Cut::End,
    );
    Icon::ChevronDown.draw(out, (cr.right() - 20) as f32, (cr.top + 6) as f32, p.dim);
    if enabled {
        let options = opts
            .iter()
            .map(|c| (c.label.clone(), c.value.to_string()))
            .collect();
        hits.push(HitBox {
            rect: cr,
            clip: None,
            spot,
            help: param.help.clone(),
            meta: HitMeta::Choice {
                value: picked,
                options,
            },
        });
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "parameter slider control drawing"
)]
fn draw_rack_number_param(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    effect_index: usize,
    param: &RackParamVm,
    live: f32,
    r: Rect,
    enabled: bool,
) {
    let p = view.palette;
    let fg = if enabled { p.text } else { p.dim };
    out.text(
        &param.name,
        r.left as f32,
        r.top as f32 + 16.0,
        13.0,
        false,
        fg,
        (r.width - 80) as f32,
        Cut::End,
    );
    let readout = if (live - param.value).abs() < 1e-4 {
        param.readout.clone()
    } else {
        format!("{live:.1}")
    };
    out.text_right(
        &readout,
        r.right() as f32,
        r.top as f32 + 16.0,
        12.0,
        if enabled { p.accent } else { p.dim },
        76.0,
    );
    let track_r = Rect::new(r.left, r.bottom() - 20, r.width, 14);
    let spot = HitSpot::EffectParam(effect_index, param.index);
    let frac = to_normalized(&param.kind, live);
    draw_slider_track(out, p, track_r, frac, enabled && view.is_over(&spot));
    if enabled {
        hits.push(HitBox {
            rect: track_r,
            clip: None,
            spot,
            help: param.help.clone(),
            meta: HitMeta::RackParam {
                kind: param.kind.clone(),
                value: live,
            },
        });
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "footer buttons and localized labels"
)]
fn draw_effect_footer(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    eff: &RackEffectVm,
    labels: &RackLabels,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let mut cx = x;
    let save_r = Rect::new(cx, y, 72, 28);
    draw_rack_footer_btn(
        view,
        out,
        hits,
        save_r,
        &labels.save,
        HitSpot::EffectSave(eff.index),
    );
    cx += 80;

    if eff.has_remembered {
        let restore_r = Rect::new(cx, y, 88, 28);
        draw_rack_footer_btn(
            view,
            out,
            hits,
            restore_r,
            &labels.restore,
            HitSpot::EffectRestore(eff.index),
        );
        cx += 96;
    }

    let reset_r = Rect::new(cx, y, 76, 28);
    draw_rack_footer_btn(
        view,
        out,
        hits,
        reset_r,
        &labels.reset,
        HitSpot::EffectReset(eff.index),
    );

    let meta = [eff.author.as_str(), eff.version.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !meta.is_empty() {
        let room = (x + w - reset_r.right() - 10).max(0) as f32;
        if room > 30.0 {
            out.text_right(
                &meta,
                (x + w) as f32,
                y as f32 + 14.0,
                11.0,
                view.palette.dim,
                room,
            );
        }
    }
    y + 38
}

fn draw_rack_footer_btn(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    r: Rect,
    label: &str,
    spot: HitSpot,
) {
    let p = view.palette;
    let over = view.is_over(&spot);
    out.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        8.0,
        if over { p.control_lit } else { p.control },
    );
    out.ring(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        8.0,
        p.edge,
    );
    out.text_center(
        label,
        r.left as f32 + r.width as f32 * 0.5,
        r.top as f32 + r.height as f32 * 0.5,
        12.0,
        false,
        p.text,
        (r.width - 10) as f32,
    );
    hits.push(HitBox {
        rect: r,
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });
}

#[expect(
    clippy::too_many_arguments,
    reason = "limiter card rendering parameters"
)]
fn draw_limiter_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    limiter: &PeakLimiterVm,
    labels: &RackLabels,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let h = 76;
    let r = Rect::new(x, y, w, h);
    draw_card_box(out, p, r);

    let spot = HitSpot::LimiterSwitch;
    let sw_r = Rect::new(r.right() - CARD_PAD_X - 42, r.top + 12, 42, 28);
    out.text(
        &labels.limiter_title,
        (x + CARD_PAD_X) as f32,
        (y + 22) as f32,
        13.5,
        true,
        p.text,
        (w - 90) as f32,
        Cut::End,
    );
    let status_col = if limiter.clipped_recently && !limiter.on {
        p.danger
    } else if limiter.on && limiter.holding_db < -0.1 {
        p.accent
    } else {
        p.dim
    };
    out.text(
        &limiter.status_text,
        (x + CARD_PAD_X) as f32,
        (y + 42) as f32,
        12.0,
        false,
        status_col,
        (w - 90) as f32,
        Cut::End,
    );

    let t = view.switch_progress("rack.limiter", limiter.on);
    draw_modern_switch(
        out,
        p,
        sw_r.left as f32,
        (y + 26) as f32,
        t,
        view.is_over(&spot),
        true,
    );
    hits.push(HitBox {
        rect: sw_r,
        clip: None,
        spot,
        help: labels.limiter_help.clone(),
        meta: HitMeta::None,
    });

    // Live horizontal gain reduction bar
    let bar_x = (x + CARD_PAD_X) as f32;
    let bar_w = (w - 2 * CARD_PAD_X) as f32;
    let bar_y = (y + 58) as f32;
    out.fill(bar_x, bar_y, bar_w, 5.0, 2.5, p.track);
    let gr = if limiter.on {
        ((-limiter.holding_db) / 18.0).clamp(0.0, 1.0)
    } else if limiter.clipped_recently {
        1.0
    } else {
        0.0
    };
    if gr > 0.01 {
        let fill_w = (bar_w * gr).max(4.0);
        let fill_col = if limiter.clipped_recently && !limiter.on {
            p.danger
        } else {
            p.accent
        };
        out.fill(bar_x + bar_w - fill_w, bar_y, fill_w, 5.0, 2.5, fill_col);
    }
    y + h
}

#[expect(
    clippy::too_many_arguments,
    reason = "manage plugins nav card parameters"
)]
fn draw_manage_plugins_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    count: usize,
    labels: &RackLabels,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let h = 54;
    let r = Rect::new(x, y, w, h);
    draw_card_box(out, p, r);
    let spot = HitSpot::ManagePlugins;
    if view.is_over(&spot) {
        out.fill(
            (x + 3) as f32,
            (y + 3) as f32,
            (w - 6) as f32,
            (h - 6) as f32,
            CARD_RADIUS - 3.0,
            p.hover,
        );
    }
    Icon::Plugin.draw(out, (x + CARD_PAD_X) as f32, (y + 19) as f32, p.accent);
    let sub = if count == 0 {
        labels.manage_plugins_summary.clone()
    } else {
        format!("{count} custom plug-in(s) installed")
    };
    out.text(
        &labels.manage_plugins,
        (x + CARD_PAD_X + 26) as f32,
        (y + 19) as f32,
        13.5,
        true,
        p.text,
        (w - 80) as f32,
        Cut::End,
    );
    out.text(
        &sub,
        (x + CARD_PAD_X + 26) as f32,
        (y + 37) as f32,
        11.5,
        false,
        p.dim,
        (w - 80) as f32,
        Cut::End,
    );
    Icon::ChevronRight.draw(
        out,
        (x + w - CARD_PAD_X - 16) as f32,
        (y + 19) as f32,
        p.dim,
    );
    hits.push(HitBox {
        rect: r,
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });
    y + h
}

pub(crate) fn rack_param_from_norm(kind: &RackParamKind, norm: f32) -> f32 {
    from_normalized(kind, norm)
}

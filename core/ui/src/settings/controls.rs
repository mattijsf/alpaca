// SPDX-License-Identifier: GPL-3.0-or-later

//! Modern card and control rendering for standard [`CardSection`] items.

use alpaca_prefs::{ButtonStyle, CardSection, ItemKind, SettingItem};

use crate::icon::Icon;
use crate::paint::Color;
use crate::panel::Palette;
use crate::pen::{Cut, Pen};
use crate::tokens;
use crate::Rect;

use super::types::{HitBox, HitMeta, HitSpot};
use super::SettingsView;

const CARD_RADIUS: f32 = tokens::radius::CARD;
const ROW_PAD_X: i32 = 16;
const SWITCH_W: f32 = 42.0;
const SWITCH_H: f32 = 24.0;
const KNOB_D: f32 = 18.0;

pub(crate) fn item_height(item: &SettingItem, width: i32) -> i32 {
    match &item.kind {
        ItemKind::Toggle { .. }
        | ItemKind::Nav { .. }
        | ItemKind::Radio { .. }
        | ItemKind::FolderRow { .. } => {
            if item.summary.is_empty() {
                44
            } else {
                56
            }
        }
        ItemKind::PluginRow { about, .. } => {
            if about.is_empty() {
                56
            } else {
                72
            }
        }
        ItemKind::Segmented { options, .. } => {
            if width < 420 || options.len() > 3 {
                70
            } else {
                46
            }
        }
        ItemKind::Choice { .. } => 46,
        ItemKind::Slider { .. } => 56,
        ItemKind::Action { style } => match style {
            ButtonStyle::Primary | ButtonStyle::Secondary | ButtonStyle::Destructive => 46,
            ButtonStyle::Link => 36,
        },
        ItemKind::Stat { .. } => 42,
        ItemKind::Note { text, .. } => {
            let lines = ((text.len() as i32 * 7) / (width - 32).max(120)).max(0) + 1;
            20 + lines * 16
        }
    }
}

pub(crate) fn draw_sections(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    sections: &[CardSection],
    x: i32,
    mut y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    for (idx, sec) in sections.iter().enumerate() {
        if idx > 0 {
            y += 14;
        }
        if sec.collapsible {
            y = draw_disclosure_card(view, out, hits, sec, x, y, w);
            continue;
        }
        if let Some(title) = &sec.title {
            out.text(
                title,
                (x + 4) as f32,
                (y + 10) as f32,
                12.5,
                true,
                p.accent,
                (w - 8) as f32,
                Cut::End,
            );
            y += 24;
        }
        if let Some(note) = &sec.note {
            out.text(
                note,
                (x + 4) as f32,
                (y + 8) as f32,
                12.5,
                false,
                p.dim,
                (w - 8) as f32,
                Cut::End,
            );
            y += 22;
        }
        y = draw_card_items(view, out, hits, &sec.items, x, y, w);
    }
    y
}

fn draw_disclosure_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    sec: &CardSection,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let head_h = 42;
    let body_h: i32 = if sec.collapsed {
        0
    } else {
        sec.items.iter().map(|it| item_height(it, w)).sum()
    };
    let total_h = head_h + body_h;
    draw_card_box(out, p, Rect::new(x, y, w, total_h));

    let head_r = Rect::new(x, y, w, head_h);
    let disc_id = sec.collapsed_id.clone().unwrap_or_default();
    let spot = HitSpot::Disclosure(disc_id.clone());
    if view.is_over(&spot) {
        out.fill(
            (x + 2) as f32,
            (y + 2) as f32,
            (w - 4) as f32,
            (head_h - 4) as f32,
            CARD_RADIUS - 2.0,
            p.hover,
        );
    }
    let title = sec.title.as_deref().unwrap_or("Advanced");
    out.text(
        title,
        (x + ROW_PAD_X) as f32,
        y as f32 + head_h as f32 * 0.5,
        13.5,
        true,
        p.text,
        (w - 60) as f32,
        Cut::End,
    );
    let chevron = if sec.collapsed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    chevron.draw(out, (x + w - 30) as f32, (y + 13) as f32, p.dim);
    hits.push(HitBox {
        rect: head_r,
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });

    if !sec.collapsed && !sec.items.is_empty() {
        out.hair(
            (x + ROW_PAD_X) as f32,
            (y + head_h) as f32,
            (w - 2 * ROW_PAD_X) as f32,
            0.0,
            p.line,
        );
        let mut cy = y + head_h;
        for (i, item) in sec.items.iter().enumerate() {
            let ih = item_height(item, w);
            if i > 0 {
                out.hair(
                    (x + ROW_PAD_X) as f32,
                    cy as f32,
                    (w - 2 * ROW_PAD_X) as f32,
                    0.0,
                    p.line,
                );
            }
            draw_setting_item(view, out, hits, item, Rect::new(x, cy, w, ih));
            cy += ih;
        }
    }
    y + total_h
}

fn draw_card_items(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    items: &[SettingItem],
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    if items.is_empty() {
        return y;
    }
    let total_h: i32 = items.iter().map(|it| item_height(it, w)).sum();
    draw_card_box(out, view.palette, Rect::new(x, y, w, total_h));
    let mut cy = y;
    for (idx, item) in items.iter().enumerate() {
        let ih = item_height(item, w);
        if idx > 0 {
            out.hair(
                (x + ROW_PAD_X) as f32,
                cy as f32,
                (w - 2 * ROW_PAD_X) as f32,
                0.0,
                view.palette.line,
            );
        }
        draw_setting_item(view, out, hits, item, Rect::new(x, cy, w, ih));
        cy += ih;
    }
    y + total_h
}

pub(crate) fn draw_card_box(out: &mut Pen<'_>, p: Palette, r: Rect) {
    out.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        CARD_RADIUS,
        p.card,
    );
    out.ring(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        CARD_RADIUS,
        p.edge,
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "dispatches all setting item kinds cleanly in one match"
)]
pub(crate) fn draw_setting_item(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    item: &SettingItem,
    r: Rect,
) {
    let p = view.palette;
    let left_x = (r.left + ROW_PAD_X) as f32;
    let right_x = (r.right() - ROW_PAD_X) as f32;
    let cy = r.top as f32 + r.height as f32 * 0.5;
    let title_col = if item.disabled { p.dim } else { p.text };

    match &item.kind {
        ItemKind::Toggle { on } => {
            let spot = HitSpot::Item(item.id.clone());
            draw_hover_row(view, out, &spot, r, item.disabled);
            let text_w = (r.width - 2 * ROW_PAD_X - 54) as f32;
            draw_title_and_summary(
                out,
                p,
                left_x,
                r,
                &item.title,
                &item.summary,
                text_w,
                title_col,
            );
            let t = view.switch_progress(&item.id, *on);
            draw_modern_switch(
                out,
                p,
                right_x - SWITCH_W,
                cy,
                t,
                view.is_over(&spot),
                !item.disabled,
            );
            if !item.disabled && !item.id.is_empty() {
                hits.push(HitBox {
                    rect: r,
                    clip: None,
                    spot,
                    help: item.help.clone(),
                    meta: HitMeta::None,
                });
            }
        }
        ItemKind::Segmented { value, options } => {
            draw_segmented_row(view, out, hits, item, value, options, r);
        }
        ItemKind::Choice { value, options } => {
            let spot = HitSpot::ItemChoice(item.id.clone());
            let choice_w = 180.min((r.width - 140).max(110));
            let choice_r = Rect::new(
                r.right() - ROW_PAD_X - choice_w,
                r.top + (r.height - 28) / 2,
                choice_w,
                28,
            );
            let text_w = (choice_r.left - r.left - ROW_PAD_X - 10) as f32;
            draw_title_and_summary(
                out,
                p,
                left_x,
                r,
                &item.title,
                &item.summary,
                text_w,
                title_col,
            );
            let lit = view.is_over(&spot) && !item.disabled;
            out.fill(
                choice_r.left as f32,
                choice_r.top as f32,
                choice_r.width as f32,
                choice_r.height as f32,
                8.0,
                if lit { p.control_lit } else { p.control },
            );
            out.ring(
                choice_r.left as f32,
                choice_r.top as f32,
                choice_r.width as f32,
                choice_r.height as f32,
                8.0,
                p.edge,
            );
            let label = options
                .iter()
                .find(|(_, v)| v == value)
                .map_or(value.as_str(), |(l, _)| l.as_str());
            out.text(
                label,
                (choice_r.left + 10) as f32,
                cy,
                12.5,
                false,
                title_col,
                (choice_w - 28) as f32,
                Cut::End,
            );
            Icon::ChevronDown.draw(
                out,
                (choice_r.right() - 22) as f32,
                (choice_r.top + 6) as f32,
                p.dim,
            );
            if !item.disabled && !item.id.is_empty() {
                hits.push(HitBox {
                    rect: choice_r,
                    clip: None,
                    spot,
                    help: item.help.clone(),
                    meta: HitMeta::Choice {
                        value: value.clone(),
                        options: options.clone(),
                    },
                });
            }
        }
        ItemKind::Radio {
            selected,
            action_button,
        } => {
            draw_radio_row(view, out, hits, item, *selected, action_button.as_ref(), r);
        }
        ItemKind::Slider {
            value,
            min,
            max,
            step,
            unit,
            readout,
        } => {
            draw_slider_row(
                view, out, hits, item, *value, *min, *max, *step, unit, readout, r,
            );
        }
        ItemKind::Nav { target, badge } => {
            let spot = HitSpot::Item(item.id.clone());
            draw_hover_row(view, out, &spot, r, item.disabled);
            let badge_w = badge
                .as_ref()
                .map_or(0, |b| (b.len() as i32 * 7 + 24).max(48));
            let text_w = (r.width - 2 * ROW_PAD_X - 24 - badge_w) as f32;
            draw_title_and_summary(
                out,
                p,
                left_x,
                r,
                &item.title,
                &item.summary,
                text_w,
                title_col,
            );
            if let Some(b) = badge {
                let br = Rect::new(
                    r.right() - ROW_PAD_X - 18 - badge_w,
                    r.top + (r.height - 24) / 2,
                    badge_w,
                    24,
                );
                out.fill(
                    br.left as f32,
                    br.top as f32,
                    br.width as f32,
                    br.height as f32,
                    12.0,
                    p.accent_soft,
                );
                out.text_center(
                    b,
                    br.left as f32 + br.width as f32 * 0.5,
                    br.top as f32 + br.height as f32 * 0.5,
                    12.0,
                    true,
                    p.accent,
                    (badge_w - 10) as f32,
                );
            }
            Icon::ChevronRight.draw(out, right_x - 16.0, cy - 8.0, p.dim);
            if !item.disabled {
                hits.push(HitBox {
                    rect: r,
                    clip: None,
                    spot,
                    help: item.help.clone(),
                    meta: HitMeta::SidebarRoute(target.clone()),
                });
            }
        }
        ItemKind::Action { style } => {
            draw_action_row(view, out, hits, item, *style, r);
        }
        ItemKind::Stat { value } => {
            let lw = out.width(&item.title, 13.0, false);
            let room = (r.width - 2 * ROW_PAD_X) as f32;
            out.text(&item.title, left_x, cy, 13.0, false, p.text, room, Cut::End);
            out.text_right(
                value,
                right_x,
                cy,
                13.0,
                p.dim,
                (room - lw - 16.0).max(40.0),
            );
        }
        ItemKind::FolderRow {
            name,
            path_hint,
            remove_id,
        } => {
            let btn_w = 72;
            let btn_r = Rect::new(
                r.right() - ROW_PAD_X - btn_w,
                r.top + (r.height - 28) / 2,
                btn_w,
                28,
            );
            let text_w = (btn_r.left - r.left - ROW_PAD_X - 10) as f32;
            draw_title_and_summary(out, p, left_x, r, name, path_hint, text_w, p.text);
            draw_pill_button(
                view,
                out,
                hits,
                remove_id,
                "Remove",
                ButtonStyle::Secondary,
                btn_r,
                false,
            );
        }
        ItemKind::PluginRow {
            name,
            meta,
            about,
            remove_id,
        } => {
            let btn_w = 72;
            let btn_r = Rect::new(
                r.right() - ROW_PAD_X - btn_w,
                r.top + (r.height - 28) / 2,
                btn_w,
                28,
            );
            let text_w = (btn_r.left - r.left - ROW_PAD_X - 10) as f32;
            let sub = if about.is_empty() {
                meta.clone()
            } else if meta.is_empty() {
                about.clone()
            } else {
                format!("{meta} · {about}")
            };
            draw_title_and_summary(out, p, left_x, r, name, &sub, text_w, p.text);
            draw_pill_button(
                view,
                out,
                hits,
                remove_id,
                "Remove",
                ButtonStyle::Secondary,
                btn_r,
                false,
            );
        }
        ItemKind::Note { text, error } => {
            let col = if *error { p.danger } else { p.dim };
            out.text(
                text,
                left_x,
                cy,
                12.5,
                false,
                col,
                (r.width - 2 * ROW_PAD_X) as f32,
                Cut::End,
            );
        }
    }
}

fn draw_hover_row(view: &SettingsView, out: &mut Pen<'_>, spot: &HitSpot, r: Rect, disabled: bool) {
    if !disabled && view.is_over(spot) {
        out.fill(
            (r.left + 4) as f32,
            (r.top + 3) as f32,
            (r.width - 8) as f32,
            (r.height - 6) as f32,
            8.0,
            view.palette.hover,
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "layout parameters for two-line row text"
)]
pub(crate) fn draw_title_and_summary(
    out: &mut Pen<'_>,
    p: Palette,
    x: f32,
    r: Rect,
    title: &str,
    summary: &str,
    max_w: f32,
    title_col: Color,
) {
    let w = max_w.max(20.0);
    if summary.is_empty() {
        out.text(
            title,
            x,
            r.top as f32 + r.height as f32 * 0.5,
            13.5,
            false,
            title_col,
            w,
            Cut::End,
        );
    } else {
        out.text(
            title,
            x,
            r.top as f32 + r.height as f32 * 0.34,
            13.5,
            false,
            title_col,
            w,
            Cut::End,
        );
        out.text(
            summary,
            x,
            r.top as f32 + r.height as f32 * 0.69,
            11.5,
            false,
            p.dim,
            w,
            Cut::End,
        );
    }
}

pub(crate) fn draw_modern_switch(
    out: &mut Pen<'_>,
    p: Palette,
    x: f32,
    cy: f32,
    t: f32,
    hovered: bool,
    enabled: bool,
) {
    let y = cy - SWITCH_H * 0.5;
    let on = t >= 0.5;
    let track_col = match (on, enabled, hovered) {
        (true, true, _) => p.accent,
        (true, false, _) => p.accent.alpha(120),
        (false, _, true) => p.control_lit,
        (false, _, false) => p.track,
    };
    out.fill(x, y, SWITCH_W, SWITCH_H, SWITCH_H * 0.5, track_col);
    if !on {
        out.ring(x, y, SWITCH_W, SWITCH_H, SWITCH_H * 0.5, p.edge);
    }
    let kx = x + 3.0 + (SWITCH_W - KNOB_D - 6.0) * t.clamp(0.0, 1.0);
    let ky = cy - KNOB_D * 0.5;
    let knob_col = if enabled { p.knob } else { p.dim };
    out.fill(kx, ky, KNOB_D, KNOB_D, KNOB_D * 0.5, knob_col);
}

fn draw_segmented_row(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    item: &SettingItem,
    value: &str,
    options: &[(String, String)],
    r: Rect,
) {
    let p = view.palette;
    let stacked = r.width < 420 || options.len() > 3;
    let seg_w = if stacked {
        r.width - 2 * ROW_PAD_X
    } else {
        (options.len() as i32 * 76).min(r.width / 2).max(150)
    };
    let seg_r = if stacked {
        Rect::new(r.left + ROW_PAD_X, r.bottom() - 34, seg_w, 28)
    } else {
        Rect::new(
            r.right() - ROW_PAD_X - seg_w,
            r.top + (r.height - 28) / 2,
            seg_w,
            28,
        )
    };
    let title_y = if stacked {
        r.top as f32 + 18.0
    } else {
        r.top as f32 + r.height as f32 * 0.5
    };
    let title_room = if stacked {
        (r.width - 2 * ROW_PAD_X) as f32
    } else {
        (seg_r.left - r.left - ROW_PAD_X - 10) as f32
    };
    out.text(
        &item.title,
        (r.left + ROW_PAD_X) as f32,
        title_y,
        13.5,
        false,
        p.text,
        title_room,
        Cut::End,
    );
    draw_segmented_bar(view, out, hits, &item.id, value, options, seg_r, &item.help);
}

#[expect(
    clippy::too_many_arguments,
    reason = "segmented control bar layout parameters"
)]
pub(crate) fn draw_segmented_bar(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    id: &str,
    value: &str,
    options: &[(String, String)],
    seg_r: Rect,
    help: &str,
) {
    let p = view.palette;
    out.fill(
        seg_r.left as f32,
        seg_r.top as f32,
        seg_r.width as f32,
        seg_r.height as f32,
        9.0,
        p.control,
    );
    out.ring(
        seg_r.left as f32,
        seg_r.top as f32,
        seg_r.width as f32,
        seg_r.height as f32,
        9.0,
        p.edge,
    );
    let n = options.len().max(1) as i32;
    let inner_w = (seg_r.width - 4).max(n);
    let cell_w = inner_w / n;
    for (idx, (label, val)) in options.iter().enumerate() {
        let cx = seg_r.left + 2 + idx as i32 * cell_w;
        let cw = if idx + 1 == options.len() {
            seg_r.right() - 2 - cx
        } else {
            cell_w
        };
        let cell_r = Rect::new(cx, seg_r.top + 2, cw, seg_r.height - 4);
        let spot = HitSpot::ItemSegmented(id.to_string(), idx);
        let selected = val == value;
        if selected {
            out.fill(
                cell_r.left as f32,
                cell_r.top as f32,
                cell_r.width as f32,
                cell_r.height as f32,
                7.0,
                p.accent,
            );
        } else if view.is_over(&spot) {
            out.fill(
                cell_r.left as f32,
                cell_r.top as f32,
                cell_r.width as f32,
                cell_r.height as f32,
                7.0,
                p.hover,
            );
        }
        out.text_center(
            label,
            cell_r.left as f32 + cell_r.width as f32 * 0.5,
            cell_r.top as f32 + cell_r.height as f32 * 0.5,
            12.0,
            selected,
            if selected { p.on_accent } else { p.text },
            (cw - 8) as f32,
        );
        hits.push(HitBox {
            rect: cell_r,
            clip: None,
            spot,
            help: help.to_string(),
            meta: HitMeta::Choice {
                value: val.clone(),
                options: Vec::new(),
            },
        });
    }
}

fn draw_radio_row(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    item: &SettingItem,
    selected: bool,
    action_button: Option<&(String, String)>,
    r: Rect,
) {
    let p = view.palette;
    let spot = HitSpot::Item(item.id.clone());
    draw_hover_row(view, out, &spot, r, item.disabled);
    let cy = r.top as f32 + r.height as f32 * 0.5;
    let rx = (r.left + ROW_PAD_X) as f32;
    let ring_col = if selected { p.accent } else { p.dim };
    out.ring(rx, cy - 8.5, 17.0, 17.0, 8.5, ring_col);
    if selected {
        out.fill(rx + 4.0, cy - 4.5, 9.0, 9.0, 4.5, p.accent);
    }
    let btn_w = if action_button.is_some() { 78 } else { 0 };
    let text_x = rx + 28.0;
    let text_w = (r.right() - ROW_PAD_X - btn_w - 8) as f32 - text_x;
    draw_title_and_summary(
        out,
        p,
        text_x,
        r,
        &item.title,
        &item.summary,
        text_w,
        if item.disabled { p.dim } else { p.text },
    );
    if let Some((btn_id, btn_label)) = action_button {
        let btn_r = Rect::new(
            r.right() - ROW_PAD_X - 72,
            r.top + (r.height - 28) / 2,
            72,
            28,
        );
        draw_pill_button(
            view,
            out,
            hits,
            btn_id,
            btn_label,
            ButtonStyle::Secondary,
            btn_r,
            item.disabled,
        );
    }
    if !item.disabled && !item.id.is_empty() {
        let row_hit = Rect::new(r.left, r.top, r.width - btn_w, r.height);
        hits.push(HitBox {
            rect: row_hit,
            clip: None,
            spot,
            help: item.help.clone(),
            meta: HitMeta::None,
        });
    }
}

#[expect(clippy::too_many_arguments, reason = "slider row rendering parameters")]
fn draw_slider_row(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    item: &SettingItem,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
    unit: &str,
    readout: &str,
    r: Rect,
) {
    let p = view.palette;
    let left_x = (r.left + ROW_PAD_X) as f32;
    let right_x = (r.right() - ROW_PAD_X) as f32;
    let live = view.live_slider_value(&item.id).unwrap_or(value);
    let shown_val = if readout.is_empty() {
        format!("{live}{unit}")
    } else if live == value {
        readout.to_string()
    } else {
        format!("{live}{unit}")
    };
    out.text(
        &item.title,
        left_x,
        r.top as f32 + 18.0,
        13.0,
        false,
        p.text,
        (r.width - 100) as f32,
        Cut::End,
    );
    out.text_right(
        &shown_val,
        right_x,
        r.top as f32 + 18.0,
        12.5,
        p.accent,
        80.0,
    );

    let track_r = Rect::new(
        r.left + ROW_PAD_X,
        r.bottom() - 22,
        r.width - 2 * ROW_PAD_X,
        14,
    );
    let spot = HitSpot::ItemSlider(item.id.clone());
    let span = (max - min).max(1) as f32;
    let frac = ((live - min) as f32 / span).clamp(0.0, 1.0);
    draw_slider_track(out, p, track_r, frac, view.is_over(&spot));
    if !item.disabled && !item.id.is_empty() {
        hits.push(HitBox {
            rect: track_r,
            clip: None,
            spot,
            help: item.help.clone(),
            meta: HitMeta::Slider { min, max, step },
        });
    }
}

pub(crate) fn draw_slider_track(
    out: &mut Pen<'_>,
    p: Palette,
    track_r: Rect,
    frac: f32,
    active: bool,
) {
    let ty = track_r.top as f32 + track_r.height as f32 * 0.5 - 2.0;
    let tw = track_r.width as f32;
    out.fill(track_r.left as f32, ty, tw, 4.0, 2.0, p.track);
    let fill_w = (tw * frac.clamp(0.0, 1.0)).max(2.0);
    out.fill(track_r.left as f32, ty, fill_w, 4.0, 2.0, p.accent);
    let kx = track_r.left as f32 + (tw - 14.0).max(0.0) * frac.clamp(0.0, 1.0);
    let ky = track_r.top as f32 + track_r.height as f32 * 0.5 - 7.0;
    out.fill(kx, ky, 14.0, 14.0, 7.0, p.knob);
    out.ring(
        kx,
        ky,
        14.0,
        14.0,
        7.0,
        if active { p.accent } else { p.edge },
    );
}

fn draw_action_row(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    item: &SettingItem,
    style: ButtonStyle,
    r: Rect,
) {
    let p = view.palette;
    let spot = HitSpot::Item(item.id.clone());
    if style == ButtonStyle::Link {
        draw_hover_row(view, out, &spot, r, item.disabled);
        out.text(
            &item.title,
            (r.left + ROW_PAD_X) as f32,
            r.top as f32 + r.height as f32 * 0.5,
            13.0,
            false,
            if item.disabled { p.dim } else { p.accent },
            (r.width - 2 * ROW_PAD_X) as f32,
            Cut::End,
        );
        if !item.disabled && !item.id.is_empty() {
            hits.push(HitBox {
                rect: r,
                clip: None,
                spot,
                help: item.help.clone(),
                meta: HitMeta::None,
            });
        }
        return;
    }

    let btn_r = Rect::new(
        r.left + ROW_PAD_X,
        r.top + (r.height - 32) / 2,
        r.width - 2 * ROW_PAD_X,
        32,
    );
    draw_pill_button(
        view,
        out,
        hits,
        &item.id,
        &item.title,
        style,
        btn_r,
        item.disabled,
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "pill button styling and hit registration"
)]
pub(crate) fn draw_pill_button(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    id: &str,
    label: &str,
    style: ButtonStyle,
    r: Rect,
    disabled: bool,
) {
    if id.is_empty() {
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::ItemAction(String::new()),
            label,
            style,
            r,
            true,
        );
        return;
    }
    draw_pill_button_spot(
        view,
        out,
        hits,
        HitSpot::ItemAction(id.to_string()),
        label,
        style,
        r,
        disabled,
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "pill button styling and explicit hit spot"
)]
pub(crate) fn draw_pill_button_spot(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    spot: HitSpot,
    label: &str,
    style: ButtonStyle,
    r: Rect,
    disabled: bool,
) {
    let p = view.palette;
    let over = !disabled && view.is_over(&spot);
    let (bg, ring, fg) = match style {
        ButtonStyle::Primary => (
            if disabled {
                p.control
            } else if over {
                p.accent.alpha(225)
            } else {
                p.accent
            },
            Color(0),
            if disabled { p.dim } else { p.on_accent },
        ),
        ButtonStyle::Secondary => (
            if over { p.control_lit } else { p.control },
            p.edge,
            if disabled { p.dim } else { p.text },
        ),
        ButtonStyle::Destructive => (
            if over {
                p.danger.alpha(42)
            } else {
                p.danger.alpha(24)
            },
            p.danger.alpha(120),
            if disabled { p.dim } else { p.danger },
        ),
        ButtonStyle::Link => (Color(0), Color(0), if disabled { p.dim } else { p.accent }),
    };
    out.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        9.0,
        bg,
    );
    if ring.0 != 0 {
        out.ring(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            9.0,
            ring,
        );
    }
    out.text_center(
        label,
        r.left as f32 + r.width as f32 * 0.5,
        r.top as f32 + r.height as f32 * 0.5,
        13.0,
        true,
        fg,
        (r.width - 16) as f32,
    );
    if !disabled {
        hits.push(HitBox {
            rect: r,
            clip: None,
            spot,
            help: String::new(),
            meta: HitMeta::None,
        });
    }
}

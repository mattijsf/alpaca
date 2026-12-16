// SPDX-License-Identifier: GPL-3.0-or-later

//! A studio console bank of vertical faders inside a panel: layout, hit testing, value
//! mapping and shape drawing.

use super::{Fader, Palette, Panel, Spot};
use crate::paint::Color;
use crate::pen::Pen;
use crate::Rect;

/// Vertical layout constants for a fader bank, in panel units.
const BANK_PAD_X: i32 = 8;
const BANK_PAD_Y: i32 = 8;
const TOP_H: i32 = 16;
const TRACK_H: i32 = 128;
const TRACK_INSET: i32 = 6;
const BOT_H: i32 = 18;
const SCALE_W: i32 = 28;
const SCALE_GAP: i32 = 4;
const COL_GAP: i32 = 2;
const MIN_COL_W: i32 = 26;
const MAX_COL_W: i32 = 48;
const SCROLL_H: i32 = 12;
const SCROLL_GAP: i32 = 4;
const READOUT_SIZE: f32 = 9.5;
const LABEL_SIZE: f32 = 10.0;
const SCALE_SIZE: f32 = 9.0;

/// Computed geometry for a [`super::Kind::FaderBank`] row at a given width.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BankLayout {
    pub(crate) strip_x: i32,
    pub(crate) strip_w: i32,
    pub(crate) col_w: i32,
    pub(crate) total_w: i32,
    pub(crate) max_scroll: i32,
    pub(crate) height: i32,
}

impl BankLayout {
    pub(crate) fn compute(row_w: i32, count: usize, has_scale: bool) -> BankLayout {
        let count_i = count.max(1) as i32;
        let gutter_w = if has_scale { SCALE_W + SCALE_GAP } else { 0 };
        let strip_x = BANK_PAD_X + gutter_w;
        let strip_w = (row_w - 2 * BANK_PAD_X - gutter_w).max(MIN_COL_W);
        let gaps = (count_i - 1) * COL_GAP;
        let col_w = ((strip_w - gaps) / count_i).clamp(MIN_COL_W, MAX_COL_W);
        let total_w = count_i * col_w + gaps;
        let max_scroll = (total_w - strip_w).max(0);
        let body_h = TOP_H + TRACK_H + BOT_H;
        let scroll_extra = if max_scroll > 0 {
            SCROLL_GAP + SCROLL_H
        } else {
            0
        };
        BankLayout {
            strip_x,
            strip_w,
            col_w,
            total_w,
            max_scroll,
            height: body_h + 2 * BANK_PAD_Y + scroll_extra,
        }
    }

    /// The vertical `(top, bottom)` endpoints of a fader's active track travel, relative to the
    /// bank's top.
    pub(crate) fn track_y(bank_top: i32) -> (i32, i32) {
        let top = bank_top + BANK_PAD_Y + TOP_H + TRACK_INSET;
        let bottom = bank_top + BANK_PAD_Y + TOP_H + TRACK_H - TRACK_INSET;
        (top, bottom)
    }

    /// Bounding rectangle of the horizontal scrollbar track, when `max_scroll > 0`.
    pub(crate) fn scroll_track(&self, bank: Rect) -> Option<Rect> {
        if self.max_scroll <= 0 {
            return None;
        }
        let y = bank.top + BANK_PAD_Y + TOP_H + TRACK_H + BOT_H + SCROLL_GAP;
        Some(Rect::new(
            bank.left + self.strip_x,
            y,
            self.strip_w,
            SCROLL_H,
        ))
    }

    /// Bounding rectangle of fader `index` in panel coordinates (before clipping).
    pub(crate) fn fader_rect(&self, bank: Rect, scroll_x: i32, index: usize) -> Rect {
        let x = bank.left + self.strip_x + index as i32 * (self.col_w + COL_GAP) - scroll_x;
        Rect::new(
            x,
            bank.top + BANK_PAD_Y,
            self.col_w,
            TOP_H + TRACK_H + BOT_H,
        )
    }

    /// Clipped visible strip rectangle in panel coordinates.
    pub(crate) fn clip_rect(&self, bank: Rect) -> Rect {
        Rect::new(
            bank.left + self.strip_x,
            bank.top + BANK_PAD_Y,
            self.strip_w,
            TOP_H + TRACK_H + BOT_H,
        )
    }
}

/// Desired row height for a fader bank of `count` faders at `row_w`.
pub(crate) fn bank_height(row_w: i32, count: usize, has_scale: bool) -> i32 {
    BankLayout::compute(row_w, count, has_scale).height
}

/// Desired content width needed so a fader bank fits cleanly without crowding.
pub(super) fn desired_content_width(count: usize, has_scale: bool, pad: i32) -> i32 {
    if count < 4 {
        return 480;
    }
    let gutter = if has_scale { SCALE_W + SCALE_GAP } else { 0 };
    let cols = count as i32 * (MIN_COL_W + 1) + (count as i32 - 1) * COL_GAP;
    (2 * pad + 2 * BANK_PAD_X + gutter + cols).clamp(480, 810)
}

/// Hit-test inside a fader bank row: returns `Some(Ok(fader_idx))` or `Some(Err(()))` for scrollbar.
pub(crate) fn hit_test_local(
    bank: Rect,
    count: usize,
    has_scale: bool,
    scroll_x: i32,
    x: i32,
    y: i32,
) -> Option<Result<usize, ()>> {
    let layout = BankLayout::compute(bank.width, count, has_scale);
    if let Some(sb) = layout.scroll_track(bank) {
        if x >= sb.left && x < sb.right() && y >= sb.top && y < sb.bottom() {
            return Some(Err(()));
        }
    }
    let clip = layout.clip_rect(bank);
    if x < clip.left || x >= clip.right() || y < clip.top || y >= clip.bottom() {
        return None;
    }
    let rel_x = x - clip.left + scroll_x;
    if rel_x < 0 {
        return None;
    }
    let pitch = layout.col_w + COL_GAP;
    let idx = (rel_x / pitch) as usize;
    let within = rel_x % pitch;
    if idx < count && within < layout.col_w {
        return Some(Ok(idx));
    }
    None
}

/// Hit-test inside a fader bank row.
pub(super) fn hit_test(
    bank: Rect,
    faders: &[Fader],
    has_scale: bool,
    scroll_x: i32,
    row_index: usize,
    x: i32,
    y: i32,
) -> Option<Spot> {
    match hit_test_local(bank, faders.len(), has_scale, scroll_x, x, y)? {
        Ok(idx) => Some(Spot::Fader(row_index, idx)),
        Err(()) => Some(Spot::FaderScroll(row_index)),
    }
}

/// Maps a vertical pointer position `y` to a fader integer value, with center-zero detent when
/// `snap_zero` is true.
pub(crate) fn value_at_y(fader: &Fader, bank_top: i32, y: i32, snap_zero: bool) -> i32 {
    let (track_top, track_bottom) = BankLayout::track_y(bank_top);
    let span_px = (track_bottom - track_top).max(1) as f32;
    let norm = ((track_bottom - y) as f32 / span_px).clamp(0.0, 1.0);
    let span = (fader.max - fader.min).max(1) as f32;
    let mut val = fader.min + (norm * span).round() as i32;
    if snap_zero {
        if let Some(zero) = fader.zero {
            let detent = (span * 0.015).round() as i32;
            if (val - zero).abs() <= detent.max(1) {
                val = zero;
            }
        }
    }
    val.clamp(fader.min, fader.max)
}

/// Maps a relative vertical pixel delta `dy` (downward positive) to a fine-adjusted fader value.
pub(crate) fn value_by_fine_delta(fader: &Fader, current: i32, dy: i32) -> i32 {
    let span_px = (TRACK_H - 2 * TRACK_INSET).max(1) as f32;
    let span = (fader.max - fader.min).max(1) as f32;
    let delta_val = (-dy as f32 / span_px) * 0.2 * span;
    let step = if delta_val.abs() < 1.0 && dy != 0 {
        -dy.signum()
    } else {
        delta_val.round() as i32
    };
    (current + step).clamp(fader.min, fader.max)
}

/// Computes a new horizontal scroll offset from a pointer x position on the bank scrollbar.
pub(crate) fn scroll_from_bar(bank: Rect, count: usize, has_scale: bool, x: i32) -> i32 {
    let layout = BankLayout::compute(bank.width, count, has_scale);
    let Some(sb) = layout.scroll_track(bank) else {
        return 0;
    };
    let thumb_w = ((layout.strip_w as f32 / layout.total_w.max(1) as f32) * sb.width as f32)
        .clamp(24.0, sb.width as f32);
    let travel = (sb.width as f32 - thumb_w).max(1.0);
    let frac = ((x as f32 - sb.left as f32 - thumb_w * 0.5) / travel).clamp(0.0, 1.0);
    (frac * layout.max_scroll as f32).round() as i32
}

/// Draws a complete studio console fader bank into `out`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_bank(
    panel: &Panel,
    out: &mut Pen<'_>,
    row_index: usize,
    faders: &[Fader],
    scale: &[(i32, String)],
    bank: Rect,
    scroll_x: i32,
    off: bool,
) {
    draw_bank_with(
        panel.palette,
        out,
        faders,
        scale,
        bank,
        scroll_x,
        off,
        panel.over(Spot::FaderScroll(row_index)),
        &|idx, fallback| panel.fader_value(row_index, idx, fallback),
        &|idx| {
            let spot = Spot::Fader(row_index, idx);
            panel.over(spot)
                || panel.is_fader_dragged(row_index, idx)
                || panel.focus() == Some(spot)
        },
    );
}

/// Draws a complete studio console fader bank into `out` using caller-supplied value/active lookups.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_bank_with(
    p: Palette,
    out: &mut Pen<'_>,
    faders: &[Fader],
    scale: &[(i32, String)],
    bank: Rect,
    scroll_x: i32,
    off: bool,
    sb_active: bool,
    fader_value: &dyn Fn(usize, i32) -> i32,
    fader_active: &dyn Fn(usize) -> bool,
) {
    let light = (p.window.0 & 0xff) > 0x80;
    let layout = BankLayout::compute(bank.width, faders.len(), !scale.is_empty());
    let (track_top, track_bottom) = BankLayout::track_y(bank.top);
    let (track_top_f, track_bot_f) = (track_top as f32, track_bottom as f32);

    // Subtle recessed studio console tray.
    let tray_bg = if light {
        Color::rgb(0x00ef_eff3)
    } else {
        Color::rgb(0x001a_1c21)
    };
    out.fill(
        bank.left as f32 + 4.0,
        bank.top as f32 + 4.0,
        (bank.width - 8).max(0) as f32,
        (bank.height - 8).max(0) as f32,
        7.0,
        tray_bg,
    );
    out.ring(
        bank.left as f32 + 4.0,
        bank.top as f32 + 4.0,
        (bank.width - 8).max(0) as f32,
        (bank.height - 8).max(0) as f32,
        7.0,
        p.line,
    );

    // Fixed left scale gutter (never scrolls horizontally).
    if !scale.is_empty() {
        let (min_v, max_v) = faders.first().map_or((0, 1000), |f| (f.min, f.max));
        let span = (max_v - min_v).max(1) as f32;
        let gx = (bank.left + BANK_PAD_X + SCALE_W - 2) as f32;
        for (pos, label) in scale {
            let norm = ((*pos - min_v) as f32 / span).clamp(0.0, 1.0);
            let y = track_bot_f + (track_top_f - track_bot_f) * norm;
            out.text_right(label, gx, y, SCALE_SIZE, p.dim, SCALE_W as f32);
        }
    }

    // Clip fader columns to the visible strip area.
    let clip = layout.clip_rect(bank);
    out.clip(Some((
        clip.left as f32,
        clip.top as f32,
        clip.width as f32,
        clip.height as f32,
    )));

    let cut_color = if light {
        Color::rgb(0x0017_8a80)
    } else {
        Color::rgb(0x0038_c4b0)
    };
    let slot_bg = if light {
        Color::rgb(0x00d4_d6dd)
    } else {
        Color::rgb(0x000e_1014)
    };
    let grid_minor = if light {
        Color::rgb(0).alpha(16)
    } else {
        Color::rgb(0x00ff_ffff).alpha(14)
    };
    let grid_zero = if light {
        Color::rgb(0).alpha(44)
    } else {
        Color::rgb(0x00ff_ffff).alpha(42)
    };

    for (idx, fader) in faders.iter().enumerate() {
        let col = layout.fader_rect(bank, scroll_x, idx);
        let value = fader_value(idx, fader.value);
        let active = !off && fader_active(idx);
        draw_fader_column(
            out,
            &p,
            light,
            col,
            track_top_f,
            track_bot_f,
            fader,
            value,
            active,
            cut_color,
            slot_bg,
            grid_minor,
            grid_zero,
        );
    }

    out.clip(None);

    // Optional horizontal scrollbar when faders overflow the strip width.
    if let Some(sb) = layout.scroll_track(bank) {
        let track_y = sb.top as f32 + (sb.height as f32 - 5.0) * 0.5;
        out.fill(sb.left as f32, track_y, sb.width as f32, 5.0, 2.5, p.track);
        let ratio = (layout.strip_w as f32 / layout.total_w.max(1) as f32).clamp(0.08, 1.0);
        let thumb_w = (sb.width as f32 * ratio).clamp(24.0, sb.width as f32);
        let frac = if layout.max_scroll > 0 {
            scroll_x as f32 / layout.max_scroll as f32
        } else {
            0.0
        };
        let thumb_x = sb.left as f32 + (sb.width as f32 - thumb_w) * frac.clamp(0.0, 1.0);
        let thumb_color = if sb_active {
            p.accent
        } else {
            p.dim.alpha(160)
        };
        out.fill(thumb_x, track_y, thumb_w, 5.0, 2.5, thumb_color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_fader_column(
    out: &mut Pen<'_>,
    p: &Palette,
    light: bool,
    col: Rect,
    track_top: f32,
    track_bottom: f32,
    fader: &Fader,
    value: i32,
    active: bool,
    cut_color: Color,
    slot_bg: Color,
    grid_minor: Color,
    grid_zero: Color,
) {
    let cx = col.left as f32 + col.width as f32 * 0.5;
    let span = (fader.max - fader.min).max(1) as f32;
    let modified = (value - fader.default).abs() > 0;
    let bipolar = fader.zero.is_some();

    // Horizontal gridlines across the column (5 ticks for bipolar, 3 for unipolar).
    let ticks: &[f32] = if bipolar {
        &[0.0, 0.25, 0.5, 0.75, 1.0]
    } else {
        &[0.0, 0.5, 1.0]
    };
    for &tn in ticks {
        let ty = track_bottom + (track_top - track_bottom) * tn;
        let is_zero = bipolar && (tn - 0.5).abs() < 1e-3;
        out.hair(
            col.left as f32,
            ty,
            col.width as f32,
            0.0,
            if is_zero { grid_zero } else { grid_minor },
        );
    }

    // Recessed vertical fader slot.
    out.fill(
        cx - 2.5,
        track_top,
        5.0,
        track_bottom - track_top,
        2.5,
        slot_bg,
    );
    out.ring(
        cx - 2.5,
        track_top,
        5.0,
        track_bottom - track_top,
        2.5,
        p.line,
    );

    // Value fill bar (always emitted to keep shape count constant for damage()).
    let val_norm = ((value - fader.min) as f32 / span).clamp(0.0, 1.0);
    let val_y = track_bottom + (track_top - track_bottom) * val_norm;
    let origin_y = match fader.zero {
        Some(zero) => {
            let zn = ((zero - fader.min) as f32 / span).clamp(0.0, 1.0);
            track_bottom + (track_top - track_bottom) * zn
        }
        None => track_bottom,
    };
    let fill_top = val_y.min(origin_y);
    let fill_h = (val_y - origin_y).abs();
    let is_cut = fader.zero.is_some_and(|zero| value < zero);
    let fill_color = if fill_h > 0.5 {
        if is_cut {
            cut_color
        } else {
            p.accent
        }
    } else {
        Color(0)
    };
    out.fill(cx - 2.0, fill_top, 4.0, fill_h.max(0.5), 1.5, fill_color);

    // Hardware fader cap with center notch.
    let cap_w = (col.width as f32 - 6.0).clamp(14.0, 22.0);
    let cap_h = 10.0;
    let cap_x = cx - cap_w * 0.5;
    let cap_y = val_y - cap_h * 0.5;
    let cap_fill = if active {
        p.control_lit
    } else if light {
        p.card
    } else if modified {
        Color::rgb(0x003c_4654)
    } else {
        p.control
    };
    let cap_ring = if active {
        p.accent
    } else if modified {
        if is_cut {
            cut_color
        } else {
            p.accent
        }
    } else if light {
        Color::rgb(0).alpha(56)
    } else {
        Color::rgb(0x00ff_ffff).alpha(52)
    };
    out.fill(cap_x, cap_y, cap_w, cap_h, 2.5, cap_fill);
    out.ring(cap_x, cap_y, cap_w, cap_h, 2.5, cap_ring);
    out.line(
        &[(cap_x + 3.0, val_y), (cap_x + cap_w - 3.0, val_y)],
        1.2,
        cap_ring,
    );

    // Top compact readout.
    let readout_color = if active || modified {
        if is_cut {
            cut_color
        } else {
            p.accent
        }
    } else {
        p.dim
    };
    out.text_center(
        &fader.text,
        cx,
        col.top as f32 + TOP_H as f32 * 0.5,
        READOUT_SIZE,
        false,
        readout_color,
        col.width as f32,
    );

    // Bottom frequency / band label.
    let label_color = if active || modified { p.text } else { p.dim };
    out.text_center(
        &fader.label,
        cx,
        col.bottom() as f32 - BOT_H as f32 * 0.5,
        LABEL_SIZE,
        false,
        label_color,
        col.width as f32,
    );
}

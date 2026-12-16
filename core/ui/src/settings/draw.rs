// SPDX-License-Identifier: GPL-3.0-or-later

//! Frame layout and drawing for [`super::SettingsView`].

use alpaca_prefs::{NavIcon, PageContent, Route, SidebarItem, ToastVm};

use crate::icon::Icon;
use crate::paint::{Color, Shape};
use crate::parts;
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;
use crate::tokens;
use crate::Rect;

use super::controls::draw_sections;
use super::rack::draw_rack;
use super::source::draw_source_detail;
use super::types::{HitBox, HitMeta, HitSpot, COMPACT_NAV_H, HEADER_H, PAD, SIDEBAR_W};
use super::SettingsView;

const RADIUS: f32 = tokens::radius::CARD;
const SIDE_ITEM_H: i32 = 48;
const SIDE_PAD: i32 = 12;

fn nav_icon(icon: NavIcon) -> Icon {
    match icon {
        NavIcon::Computer => Icon::Computer,
        NavIcon::Phone => Icon::Phone,
        NavIcon::Source => Icon::Source,
        NavIcon::Add => Icon::Add,
        NavIcon::Effects => Icon::Effects,
        NavIcon::Playback => Icon::Playback,
        NavIcon::Skins => Icon::Skins,
        NavIcon::Visualizer => Icon::Visualizer,
        NavIcon::Language => Icon::Language,
        NavIcon::Info => Icon::Info,
        NavIcon::Plugin => Icon::Plugin,
        NavIcon::Folder => Icon::Folder,
    }
}

pub(crate) fn render_frame(
    view: &mut SettingsView,
    fonts: &mut UiFonts,
    active: bool,
    scale: f32,
) -> Vec<Shape> {
    let p = view.palette;
    let (w, h) = view.size();
    let compact = view.is_compact();
    let mut hits = Vec::with_capacity(64);
    let shapes;

    {
        let mut out = Pen {
            shapes: Vec::with_capacity(180),
            fonts,
            scale,
        };
        out.fill(0.0, 0.0, w as f32, h as f32, RADIUS, p.window);
        if compact {
            draw_compact_frame(view, &mut out, &mut hits, active, w, h);
        } else {
            draw_wide_frame(view, &mut out, &mut hits, active, w, h);
        }
        if let Some(toast) = &view.model.toast {
            draw_toast(view, &mut out, &mut hits, toast, w, h, compact);
        }
        draw_focus_ring(view, &mut out, active, &hits);
        out.ring(0.0, 0.0, w as f32, h as f32, RADIUS, p.edge);
        shapes = out.shapes;
    }

    view.hits = hits;
    shapes
}

fn draw_wide_frame(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    active: bool,
    w: i32,
    h: i32,
) {
    let p = view.palette;
    let side = SIDEBAR_W as f32;
    out.fill(0.0, 0.0, side + RADIUS, h as f32, RADIUS, p.side);
    out.fill(side, 0.0, RADIUS, h as f32, 0.0, p.window);
    out.hair(side, 0.0, 0.0, h as f32, p.line);

    hits.push(HitBox {
        rect: Rect::new(0, 0, w, HEADER_H),
        clip: None,
        spot: HitSpot::Title,
        help: String::new(),
        meta: HitMeta::None,
    });

    let close_r = view.close_rect();
    parts::close(
        out,
        close_r,
        view.close_left,
        view.is_over(&HitSpot::Close),
        active,
        &p,
    );
    hits.push(HitBox {
        rect: close_r,
        clip: None,
        spot: HitSpot::Close,
        help: String::new(),
        meta: HitMeta::None,
    });

    let title_x = if view.close_left { 42.0 } else { 18.0 };
    let title_col = if active { p.text } else { p.dim };
    out.text(
        &view.model.title,
        title_x,
        HEADER_H as f32 * 0.5,
        13.5,
        true,
        title_col,
        side - title_x - 10.0,
        Cut::End,
    );

    draw_sidebar(view, out, hits, SIDEBAR_W, h, HEADER_H);
    draw_detail_header(view, out, hits, SIDEBAR_W, w - SIDEBAR_W);
    draw_detail_body(
        view,
        out,
        hits,
        SIDEBAR_W,
        HEADER_H,
        w - SIDEBAR_W,
        h - HEADER_H,
    );
}

fn draw_compact_frame(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    active: bool,
    w: i32,
    h: i32,
) {
    let p = view.palette;
    let showing_root = view.compact_root;
    let (title, _, back) = page_header_info(&view.model.page);
    let nav_title = if showing_root {
        view.model.title.as_str()
    } else {
        title
    };
    let deeper = !showing_root || back.is_some();

    if deeper {
        let br = Rect::new(14, (COMPACT_NAV_H - 34) / 2, 34, 34);
        let spot = HitSpot::Back;
        out.fill(
            br.left as f32,
            br.top as f32,
            br.width as f32,
            br.height as f32,
            17.0,
            if view.is_over(&spot) {
                p.control_lit
            } else {
                p.control
            },
        );
        Icon::ChevronLeft.draw(out, (br.left + 9) as f32, (br.top + 9) as f32, p.text);
        hits.push(HitBox {
            rect: br,
            clip: None,
            spot,
            help: String::new(),
            meta: HitMeta::None,
        });
        out.text(
            nav_title,
            58.0,
            COMPACT_NAV_H as f32 * 0.5,
            16.5,
            true,
            if active { p.text } else { p.dim },
            (w - 110) as f32,
            Cut::End,
        );
    } else {
        out.text(
            nav_title,
            18.0,
            COMPACT_NAV_H as f32 * 0.5,
            19.0,
            true,
            if active { p.text } else { p.dim },
            (w - 80) as f32,
            Cut::End,
        );
    }

    let close_r = Rect::new(w - 46, (COMPACT_NAV_H - 32) / 2, 32, 32);
    parts::close(
        out,
        close_r,
        false,
        view.is_over(&HitSpot::Close),
        active,
        &p,
    );
    hits.push(HitBox {
        rect: close_r,
        clip: None,
        spot: HitSpot::Close,
        help: String::new(),
        meta: HitMeta::None,
    });
    out.hair(0.0, COMPACT_NAV_H as f32, w as f32, 0.0, p.line);

    if showing_root {
        draw_sidebar(view, out, hits, w, h, COMPACT_NAV_H);
    } else {
        draw_detail_body(view, out, hits, 0, COMPACT_NAV_H, w, h - COMPACT_NAV_H);
    }
}

fn draw_sidebar(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    side_w: i32,
    h: i32,
    top_y: i32,
) {
    let p = view.palette;
    let active_side = view.model.active_route.sidebar_route();
    let clip = Rect::new(0, top_y, side_w, h - top_y);
    out.clip(Some((
        clip.left as f32,
        clip.top as f32,
        clip.width as f32,
        clip.height as f32,
    )));
    let hit_start = hits.len();

    let mut y = top_y + 6 - view.sidebar_scroll;
    for (s_idx, sec) in view.model.sidebar.iter().enumerate() {
        if s_idx > 0 {
            y += 10;
        }
        if let Some(title) = &sec.title {
            out.text(
                title,
                (SIDE_PAD + 8) as f32,
                (y + 11) as f32,
                11.5,
                true,
                p.accent,
                (side_w - 2 * SIDE_PAD - 12) as f32,
                Cut::End,
            );
            y += 22;
        }
        for (i_idx, item) in sec.items.iter().enumerate() {
            let r = Rect::new(SIDE_PAD, y, side_w - 2 * SIDE_PAD, SIDE_ITEM_H);
            let selected = !view.is_compact() && item.route == active_side;
            let spot = HitSpot::SidebarItem(s_idx, i_idx);
            draw_sidebar_item(view, out, item, r, selected, view.is_over(&spot));
            hits.push(HitBox {
                rect: r,
                clip: None,
                spot,
                help: String::new(),
                meta: HitMeta::SidebarRoute(item.route.clone()),
            });
            y += SIDE_ITEM_H + 2;
        }
    }

    for hit in &mut hits[hit_start..] {
        hit.clip = Some(clip);
    }

    let content_end = y + view.sidebar_scroll + 16;
    view.max_sidebar_scroll = (content_end - h).max(0);
    if view.sidebar_scroll > view.max_sidebar_scroll {
        view.sidebar_scroll = view.max_sidebar_scroll;
    }

    out.clip(None);
    if view.max_sidebar_scroll > 0 {
        let track = Rect::new(side_w - 8, top_y + 6, 4, h - top_y - 12);
        draw_scrollbar(
            out,
            p.track,
            p.dim.alpha(140),
            track,
            view.sidebar_scroll,
            view.max_sidebar_scroll,
            h - top_y,
            hits,
            HitSpot::SideScroll,
            view.is_over(&HitSpot::SideScroll),
            p.accent,
        );
    }
}

fn draw_sidebar_item(
    view: &SettingsView,
    out: &mut Pen<'_>,
    item: &SidebarItem,
    r: Rect,
    selected: bool,
    hovered: bool,
) {
    let p = view.palette;
    let bg = if selected {
        p.accent_soft
    } else if hovered {
        p.hover
    } else {
        Color(0)
    };
    out.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        10.0,
        bg,
    );

    let icon_r = Rect::new(r.left + 8, r.top + (r.height - 30) / 2, 30, 30);
    let icon_bg = if selected { p.accent } else { p.control };
    let icon_fg = if selected { p.on_accent } else { p.text };
    out.fill(
        icon_r.left as f32,
        icon_r.top as f32,
        icon_r.width as f32,
        icon_r.height as f32,
        8.0,
        icon_bg,
    );
    nav_icon(item.icon).draw(
        out,
        (icon_r.left + 7) as f32,
        (icon_r.top + 7) as f32,
        icon_fg,
    );

    let badge_w = item
        .badge
        .as_ref()
        .map_or(0, |b| (b.len() as i32 * 7 + 14).max(34));
    let dot_w = if item.lit { 14 } else { 0 };
    let text_x = (icon_r.right() + 10) as f32;
    let text_w = (r.right() - 10 - badge_w - dot_w) as f32 - text_x;
    let title_col = p.text;
    let sub_col = if selected { p.accent } else { p.dim };

    if item.summary.is_empty() {
        out.text(
            &item.title,
            text_x,
            r.top as f32 + r.height as f32 * 0.5,
            13.0,
            selected,
            title_col,
            text_w.max(20.0),
            Cut::End,
        );
    } else {
        out.text(
            &item.title,
            text_x,
            r.top as f32 + 16.0,
            13.0,
            true,
            title_col,
            text_w.max(20.0),
            Cut::End,
        );
        out.text(
            &item.summary,
            text_x,
            r.top as f32 + 33.0,
            11.0,
            false,
            sub_col,
            text_w.max(20.0),
            Cut::End,
        );
    }

    if let Some(badge) = &item.badge {
        let br = Rect::new(
            r.right() - 8 - badge_w,
            r.top + (r.height - 20) / 2,
            badge_w,
            20,
        );
        out.fill(
            br.left as f32,
            br.top as f32,
            br.width as f32,
            br.height as f32,
            10.0,
            p.accent,
        );
        out.text_center(
            badge,
            br.left as f32 + br.width as f32 * 0.5,
            br.top as f32 + br.height as f32 * 0.5,
            10.5,
            true,
            p.on_accent,
            (badge_w - 6) as f32,
        );
    } else if item.lit {
        out.fill(
            (r.right() - 14) as f32,
            r.top as f32 + r.height as f32 * 0.5 - 3.0,
            6.0,
            6.0,
            3.0,
            p.accent,
        );
    }
}

fn page_header_info(page: &PageContent) -> (&str, &str, Option<&Route>) {
    match page {
        PageContent::Items {
            title,
            subtitle,
            back,
            ..
        } => (title.as_str(), subtitle.as_str(), back.as_ref()),
        PageContent::Effects(rack) => (rack.title.as_str(), "", None),
        PageContent::SourceDetail(src) => (src.name.as_str(), "", None),
    }
}

fn draw_detail_header(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    left: i32,
    pane_w: i32,
) {
    let p = view.palette;
    let (title, subtitle, back) = page_header_info(&view.model.page);
    let mut title_x = (left + PAD) as f32;
    if back.is_some() {
        let br = Rect::new(left + PAD, (HEADER_H - 28) / 2, 28, 28);
        let spot = HitSpot::Back;
        out.fill(
            br.left as f32,
            br.top as f32,
            br.width as f32,
            br.height as f32,
            14.0,
            if view.is_over(&spot) {
                p.control_lit
            } else {
                p.control
            },
        );
        Icon::ChevronLeft.draw(out, (br.left + 6) as f32, (br.top + 6) as f32, p.text);
        hits.push(HitBox {
            rect: br,
            clip: None,
            spot,
            help: String::new(),
            meta: HitMeta::None,
        });
        title_x = (br.right() + 10) as f32;
    }
    let close_reserve = if view.close_left { 0.0 } else { 44.0 };
    let room = (left + pane_w - PAD) as f32 - title_x - close_reserve;
    let ty = if subtitle.is_empty() {
        HEADER_H as f32 * 0.5
    } else {
        HEADER_H as f32 * 0.38
    };
    out.text(
        title,
        title_x,
        ty,
        17.5,
        true,
        p.text,
        room.max(40.0),
        Cut::End,
    );
    if !subtitle.is_empty() {
        out.text(
            subtitle,
            title_x,
            HEADER_H as f32 * 0.72,
            11.5,
            false,
            p.dim,
            room.max(40.0),
            Cut::End,
        );
    }
    out.hair(left as f32, HEADER_H as f32, pane_w as f32, 0.0, p.line);
}

fn draw_detail_body(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    left: i32,
    top: i32,
    pane_w: i32,
    pane_h: i32,
) {
    let p = view.palette;
    let body_w = (pane_w - 2 * PAD).max(200);
    let body_x = left + PAD;
    let start_y = top + 16 - view.content_scroll;
    let clip = Rect::new(left, top, pane_w, pane_h);
    out.clip(Some((
        clip.left as f32,
        clip.top as f32,
        clip.width as f32,
        clip.height as f32,
    )));
    let hit_start = hits.len();

    let page = view.model.page.clone();
    let end_y = match &page {
        PageContent::Items { sections, .. } => {
            draw_sections(view, out, hits, sections, body_x, start_y, body_w)
        }
        PageContent::Effects(rack) => draw_rack(view, out, hits, rack, body_x, start_y, body_w),
        PageContent::SourceDetail(src) => {
            draw_source_detail(view, out, hits, src, body_x, start_y, body_w)
        }
    };
    for hit in &mut hits[hit_start..] {
        hit.clip = Some(clip);
    }
    let toast_pad = if view.model.toast.is_some() { 64 } else { 24 };
    let total_h = (end_y - start_y) + 16 + toast_pad;
    view.max_content_scroll = (total_h - pane_h).max(0);
    if view.content_scroll > view.max_content_scroll {
        view.content_scroll = view.max_content_scroll;
    }
    out.clip(None);

    if view.max_content_scroll > 0 {
        let track = Rect::new(left + pane_w - 11, top + 8, 5, pane_h - 16);
        draw_scrollbar(
            out,
            p.track.alpha(120),
            p.dim.alpha(160),
            track,
            view.content_scroll,
            view.max_content_scroll,
            pane_h,
            hits,
            HitSpot::ContentScroll,
            view.is_over(&HitSpot::ContentScroll),
            p.accent,
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "scrollbar geometry and color parameters"
)]
fn draw_scrollbar(
    out: &mut Pen<'_>,
    track_col: Color,
    thumb_col: Color,
    track: Rect,
    scroll: i32,
    max_scroll: i32,
    view_h: i32,
    hits: &mut Vec<HitBox>,
    spot: HitSpot,
    hovered: bool,
    accent: Color,
) {
    out.fill(
        track.left as f32,
        track.top as f32,
        track.width as f32,
        track.height as f32,
        track.width as f32 * 0.5,
        track_col,
    );
    let total = (view_h + max_scroll).max(1) as f32;
    let thumb_h = ((view_h as f32 / total) * track.height as f32).clamp(28.0, track.height as f32);
    let frac = (scroll as f32 / max_scroll.max(1) as f32).clamp(0.0, 1.0);
    let thumb_y = track.top as f32 + (track.height as f32 - thumb_h) * frac;
    out.fill(
        track.left as f32,
        thumb_y,
        track.width as f32,
        thumb_h,
        track.width as f32 * 0.5,
        if hovered { accent } else { thumb_col },
    );
    hits.push(HitBox {
        rect: Rect::new(track.left - 4, track.top, track.width + 8, track.height),
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });
}

fn draw_toast(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    toast: &ToastVm,
    w: i32,
    h: i32,
    compact: bool,
) {
    let p = view.palette;
    let area_left = if compact { 16 } else { SIDEBAR_W + PAD };
    let area_w = if compact {
        w - 32
    } else {
        w - SIDEBAR_W - 2 * PAD
    };
    let tw = area_w.min(420);
    let tx = area_left + (area_w - tw) / 2;
    let tr = Rect::new(tx, h - 54, tw, 40);

    out.fill(
        tr.left as f32,
        tr.top as f32,
        tr.width as f32,
        tr.height as f32,
        12.0,
        p.card,
    );
    out.ring(
        tr.left as f32,
        tr.top as f32,
        tr.width as f32,
        tr.height as f32,
        12.0,
        p.edge,
    );

    let undo_w = if toast.action_label.is_some() { 64 } else { 0 };
    let close_r = Rect::new(tr.right() - 32, tr.top + 8, 24, 24);
    out.text(
        &toast.message,
        (tr.left + 14) as f32,
        tr.top as f32 + 20.0,
        12.5,
        false,
        p.text,
        (tw - 56 - undo_w) as f32,
        Cut::End,
    );

    if let Some(action) = &toast.action_label {
        let ur = Rect::new(close_r.left - undo_w - 6, tr.top + 6, undo_w, 28);
        let spot = HitSpot::ToastUndo;
        if view.is_over(&spot) {
            out.fill(
                ur.left as f32,
                ur.top as f32,
                ur.width as f32,
                ur.height as f32,
                7.0,
                p.accent_soft,
            );
        }
        out.text_center(
            action,
            ur.left as f32 + ur.width as f32 * 0.5,
            ur.top as f32 + 14.0,
            12.5,
            true,
            p.accent,
            (undo_w - 8) as f32,
        );
        hits.push(HitBox {
            rect: ur,
            clip: None,
            spot,
            help: String::new(),
            meta: HitMeta::None,
        });
    }

    let spot = HitSpot::ToastClose;
    if view.is_over(&spot) {
        out.fill(
            close_r.left as f32,
            close_r.top as f32,
            close_r.width as f32,
            close_r.height as f32,
            12.0,
            p.hover,
        );
    }
    let cx = close_r.left as f32 + 12.0;
    let cy = close_r.top as f32 + 12.0;
    out.line(&[(cx - 4.0, cy - 4.0), (cx + 4.0, cy + 4.0)], 1.3, p.dim);
    out.line(&[(cx + 4.0, cy - 4.0), (cx - 4.0, cy + 4.0)], 1.3, p.dim);
    hits.push(HitBox {
        rect: close_r,
        clip: None,
        spot,
        help: String::new(),
        meta: HitMeta::None,
    });
}

fn draw_focus_ring(view: &SettingsView, out: &mut Pen<'_>, active: bool, hits: &[HitBox]) {
    if !active {
        return;
    }
    let Some(focus) = &view.focus else {
        return;
    };
    if let Some(hit) = hits.iter().find(|h| &h.spot == focus) {
        if let Some(c) = hit.clip {
            out.clip(Some((
                c.left as f32,
                c.top as f32,
                c.width as f32,
                c.height as f32,
            )));
        }
        out.ring(
            hit.rect.left as f32,
            hit.rect.top as f32,
            hit.rect.width as f32,
            hit.rect.height as f32,
            9.0,
            view.palette.accent,
        );
        if hit.clip.is_some() {
            out.clip(None);
        }
    }
}

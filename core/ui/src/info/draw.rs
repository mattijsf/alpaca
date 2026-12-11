// SPDX-License-Identifier: GPL-3.0-or-later

//! Shape-based rendering for [`super::InfoWindow`]: chrome, hero header, adaptive tab strip,
//! Tags tab (view & inline edit), shared cards, scrollbar, and status footer.

use crate::paint::{Color, Shape};
use crate::parts::{self, Shown};
use crate::pen::{Cut, Pen};
use crate::text::UiFonts;
use crate::Rect;

use super::draw_tabs;
use super::model::InfoTab;
use super::{
    HitBox, InfoWindow, Spot, EDIT_ROW_H, FOOTER_H, HERO_ART, HERO_H, KV_ROW_H, PAD, RADIUS, TAB_H,
    TOP_H, WIN_W,
};

pub(super) fn draw_window(
    win: &mut InfoWindow,
    fonts: &mut UiFonts,
    active: bool,
    scale: f32,
) -> Vec<Shape> {
    win.hits.clear();
    win.copy_values.clear();
    let p = win.palette;
    let mut pen = Pen {
        shapes: Vec::with_capacity(160),
        fonts,
        scale,
    };

    pen.fill(0.0, 0.0, WIN_W as f32, win.height as f32, RADIUS, p.window);
    pen.ring(0.0, 0.0, WIN_W as f32, win.height as f32, RADIUS, p.edge);

    draw_title_bar(win, &mut pen, active);
    draw_hero(win, &mut pen);
    draw_tab_bar(win, &mut pen);

    let vp = win.content_rect();
    pen.clip(Some((
        vp.left as f32,
        vp.top as f32,
        vp.width as f32,
        vp.height as f32,
    )));

    let start_y = vp.top + 10 - win.scroll;
    let end_y = match win.tab {
        InfoTab::Tags if win.editing => draw_tags_edit(win, &mut pen, start_y),
        InfoTab::Tags => draw_tags_view(win, &mut pen, start_y),
        InfoTab::Artwork => draw_tabs::draw_artwork_tab(win, &mut pen, start_y),
        InfoTab::Lyrics => draw_tabs::draw_lyrics_tab(win, &mut pen, start_y),
        InfoTab::Technical => draw_tabs::draw_technical_tab(win, &mut pen, start_y),
    };
    let content_h = (end_y - start_y) + 18;
    win.max_scroll = (content_h - vp.height).max(0);
    if win.scroll > win.max_scroll {
        win.scroll = win.max_scroll;
    }

    pen.clip(None);

    if win.max_scroll > 0 {
        draw_scrollbar(win, &mut pen, vp, content_h);
    }
    if win.has_footer() {
        draw_footer(win, &mut pen);
    }
    pen.shapes
}

fn draw_title_bar(win: &mut InfoWindow, pen: &mut Pen<'_>, active: bool) {
    let p = win.palette;
    let close = win.close_rect();
    parts::close(
        pen,
        close,
        win.close_left,
        win.hover == Some(Spot::Close),
        active,
        &p,
    );
    win.hits.push(HitBox {
        rect: close,
        spot: Spot::Close,
    });

    let title = if win.editing {
        if win.is_dirty() {
            format!("{} · Unsaved", win.doc.window_title)
        } else {
            format!("{} · Editing", win.doc.window_title)
        }
    } else {
        win.doc.window_title.clone()
    };
    let title_x = if win.close_left { 36.0 } else { PAD as f32 };
    let title_col = if active { p.text } else { p.dim };
    pen.text(
        &title,
        title_x,
        TOP_H as f32 / 2.0,
        13.5,
        true,
        title_col,
        240.0,
        Cut::End,
    );

    if !win.doc.nav_label.is_empty() || win.doc.can_prev || win.doc.can_next {
        let right_edge = if win.close_left {
            WIN_W - PAD
        } else {
            WIN_W - 44
        };
        let btn_y = (TOP_H - 22) / 2;
        let next_r = Rect::new(right_edge - 24, btn_y, 24, 22);
        let prev_r = Rect::new(next_r.left - 28, btn_y, 24, 22);
        let prev_on = win.doc.can_prev && !win.editing;
        let next_on = win.doc.can_next && !win.editing;
        draw_small_btn(
            pen,
            prev_r,
            "<",
            prev_on,
            win.hover == Some(Spot::PrevTrack),
            &p,
        );
        draw_small_btn(
            pen,
            next_r,
            ">",
            next_on,
            win.hover == Some(Spot::NextTrack),
            &p,
        );
        if prev_on {
            win.hits.push(HitBox {
                rect: prev_r,
                spot: Spot::PrevTrack,
            });
        }
        if next_on {
            win.hits.push(HitBox {
                rect: next_r,
                spot: Spot::NextTrack,
            });
        }
        if !win.doc.nav_label.is_empty() {
            let lw = pen.width(&win.doc.nav_label, 11.5, false);
            pen.text(
                &win.doc.nav_label,
                prev_r.left as f32 - lw - 8.0,
                TOP_H as f32 / 2.0,
                11.5,
                false,
                p.dim,
                90.0,
                Cut::End,
            );
        }
    }
    pen.hair(0.0, TOP_H as f32 - 1.0, WIN_W as f32, 0.0, p.edge);
}

fn draw_hero(win: &mut InfoWindow, pen: &mut Pen<'_>) {
    let p = win.palette;
    let y0 = TOP_H as f32;
    pen.fill(0.0, y0, WIN_W as f32, HERO_H as f32, 0.0, p.card);

    let art_r = Rect::new(PAD, TOP_H + (HERO_H - HERO_ART) / 2, HERO_ART, HERO_ART);
    draw_hero_cover(win, pen, art_r);

    let tx = (art_r.right() + 14) as f32;
    let avail = (WIN_W - PAD) as f32 - tx;
    let hero_title = if win.doc.title.is_empty() {
        "Untitled Track"
    } else {
        &win.doc.title
    };
    pen.text(
        hero_title,
        tx,
        y0 + 22.0,
        15.0,
        true,
        p.text,
        avail,
        Cut::End,
    );

    let (sub, sub_cut) = if win.doc.loading {
        ("Loading track details…", Cut::End)
    } else if win.doc.subtitle.is_empty() {
        (win.doc.location.as_str(), Cut::Start)
    } else {
        (win.doc.subtitle.as_str(), Cut::End)
    };
    pen.text(sub, tx, y0 + 42.0, 12.0, false, p.dim, avail, sub_cut);

    let mut px = tx;
    let py = y0 + 57.0;
    let max_x = (WIN_W - PAD) as f32;
    if !win.doc.source_badge.is_empty() {
        px = draw_pill(
            pen,
            px,
            py,
            &win.doc.source_badge,
            p.accent.alpha(34),
            p.accent,
            max_x,
        );
    }
    for pill in &win.doc.quality_pills {
        if px + 36.0 > max_x {
            break;
        }
        px = draw_pill(pen, px, py, pill, p.control, p.dim, max_x);
    }
    pen.hair(0.0, y0 + HERO_H as f32 - 1.0, WIN_W as f32, 0.0, p.edge);
}

fn draw_hero_cover(win: &mut InfoWindow, pen: &mut Pen<'_>, art_r: Rect) {
    let p = win.palette;
    let hero_pic = win
        .doc
        .artworks
        .get(win.selected_art)
        .and_then(|a| a.picture.clone())
        .or_else(|| win.doc.artworks.iter().find_map(|a| a.picture.clone()));
    let (x, y, w, h) = (
        art_r.left as f32,
        art_r.top as f32,
        art_r.width as f32,
        art_r.height as f32,
    );
    if hero_pic.is_some() {
        pen.image(x, y, w, h, 7.0, hero_pic, p.control);
        pen.ring(x, y, w, h, 7.0, p.edge);
    } else {
        pen.fill(x, y, w, h, 7.0, p.control);
        pen.ring(x + 12.0, y + 12.0, w - 24.0, h - 24.0, 26.0, p.edge);
        pen.fill(x + 31.0, y + 31.0, 14.0, 14.0, 7.0, p.window);
    }
    if win.doc.artworks.len() > 1 {
        let badge = format!("1/{}", win.doc.artworks.len());
        let bw = (pen.width(&badge, 10.0, true) + 10.0).ceil();
        let bx = art_r.right() as f32 - bw - 4.0;
        let by = art_r.bottom() as f32 - 18.0;
        pen.fill(bx, by, bw, 15.0, 4.0, Color::rgb(0).alpha(180));
        pen.text(
            &badge,
            bx + 5.0,
            by + 7.5,
            10.0,
            true,
            Color::rgb(0x00ff_ffff),
            bw,
            Cut::End,
        );
    }
    win.hits.push(HitBox {
        rect: art_r,
        spot: Spot::HeroArt,
    });
}

fn draw_tab_bar(win: &mut InfoWindow, pen: &mut Pen<'_>) {
    let p = win.palette;
    let y0 = TOP_H + HERO_H;
    pen.fill(0.0, y0 as f32, WIN_W as f32, TAB_H as f32, 0.0, p.window);

    let tabs = win.visible_tabs();
    let mut x = PAD;
    let ty = y0 + 6;
    let th = 24;
    for tab in tabs {
        let label = match tab {
            InfoTab::Tags => "Tags".to_string(),
            InfoTab::Artwork if win.doc.artworks.is_empty() => "Artwork".to_string(),
            InfoTab::Artwork => format!("Artwork ({})", win.doc.artworks.len()),
            InfoTab::Lyrics => "Lyrics".to_string(),
            InfoTab::Technical => "Technical".to_string(),
        };
        let active = tab == win.tab;
        let tw = (pen.width(&label, 12.0, active) + 20.0).ceil() as i32;
        let r = Rect::new(x, ty, tw, th);
        let bg = if active {
            p.accent.alpha(38)
        } else if win.hover == Some(Spot::Tab(tab)) {
            p.control
        } else {
            Color(0)
        };
        if bg.0 != 0 {
            pen.fill(
                r.left as f32,
                r.top as f32,
                r.width as f32,
                r.height as f32,
                6.0,
                bg,
            );
        }
        if active {
            pen.ring(
                r.left as f32,
                r.top as f32,
                r.width as f32,
                r.height as f32,
                6.0,
                p.accent.alpha(120),
            );
        }
        pen.text(
            &label,
            r.left as f32 + 10.0,
            r.top as f32 + r.height as f32 / 2.0,
            12.0,
            active,
            if active { p.accent } else { p.dim },
            tw as f32,
            Cut::End,
        );
        win.hits.push(HitBox {
            rect: r,
            spot: Spot::Tab(tab),
        });
        x += tw + 6;
    }

    if win.editing {
        let save_r = Rect::new(WIN_W - PAD - 56, ty, 56, th);
        let cancel_r = Rect::new(save_r.left - 66, ty, 60, th);
        draw_button(
            pen,
            cancel_r,
            "Cancel",
            false,
            true,
            win.hover == Some(Spot::CancelEdit),
            &p,
        );
        draw_button(
            pen,
            save_r,
            "Save",
            true,
            win.is_dirty(),
            win.hover == Some(Spot::Save),
            &p,
        );
        win.hits.push(HitBox {
            rect: cancel_r,
            spot: Spot::CancelEdit,
        });
        win.hits.push(HitBox {
            rect: save_r,
            spot: Spot::Save,
        });
    } else if win.doc.can_edit_anything() {
        let edit_r = Rect::new(WIN_W - PAD - 56, ty, 56, th);
        draw_button(
            pen,
            edit_r,
            "Edit",
            false,
            true,
            win.hover == Some(Spot::Edit),
            &p,
        );
        win.hits.push(HitBox {
            rect: edit_r,
            spot: Spot::Edit,
        });
    }
    pen.hair(0.0, (y0 + TAB_H - 1) as f32, WIN_W as f32, 0.0, p.edge);
}

fn draw_tags_view(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;

    let core: Vec<(String, String)> = win
        .doc
        .fields
        .iter()
        .filter(|f| !f.extended && !f.value.is_empty())
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect();
    let extended: Vec<(String, String)> = win
        .doc
        .fields
        .iter()
        .filter(|f| f.extended && !f.value.is_empty())
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect();

    if core.is_empty() && extended.is_empty() {
        let box_h = 74;
        pen.fill(
            PAD as f32,
            y as f32,
            card_w as f32,
            box_h as f32,
            8.0,
            p.card,
        );
        pen.ring(
            PAD as f32,
            y as f32,
            card_w as f32,
            box_h as f32,
            8.0,
            p.edge,
        );
        pen.text(
            "No metadata tags found in this file.",
            (PAD + 14) as f32,
            y as f32 + 24.0,
            12.5,
            false,
            p.dim,
            (card_w - 28) as f32,
            Cut::End,
        );
        if win.doc.can_guess_filename {
            let btn = Rect::new(PAD + 14, y + 40, 148, 24);
            draw_button(
                pen,
                btn,
                "Guess from Filename",
                false,
                true,
                win.hover == Some(Spot::GuessFilename),
                &p,
            );
            win.hits.push(HitBox {
                rect: btn,
                spot: Spot::GuessFilename,
            });
        }
        y += box_h + 10;
    } else {
        if !core.is_empty() {
            y = draw_kv_card(win, pen, y, None, &core);
        }
        if !extended.is_empty() {
            y = draw_kv_card(win, pen, y, Some("Extended"), &extended);
        }
    }

    if win.doc.play_count > 0
        || win.doc.rating > 0
        || win.doc.favorite.is_some()
        || win.doc.can_rate
        || win.doc.can_favorite
    {
        y = draw_stats_bar(win, pen, y);
    }
    y
}

fn draw_stats_bar(win: &mut InfoWindow, pen: &mut Pen<'_>, y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    let h = 36;
    pen.fill(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.card);
    pen.ring(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.edge);

    let mut x = PAD + 12;
    let cy = y as f32 + h as f32 / 2.0;
    if win.doc.play_count > 0 {
        let label = format!("Plays: {}", win.doc.play_count);
        let w = pen.width(&label, 12.0, false);
        pen.text(&label, x as f32, cy, 12.0, false, p.dim, w + 4.0, Cut::End);
        x += w.ceil() as i32 + 16;
    }
    if win.doc.can_rate || win.doc.rating > 0 {
        let filled = ((u16::from(win.doc.rating) + 10) / 20).min(5) as u8;
        for star in 1..=5u8 {
            let sr = Rect::new(x, y + 7, 20, 22);
            let lit = star <= filled;
            pen.text(
                if lit { "★" } else { "☆" },
                sr.left as f32 + 3.0,
                cy,
                14.0,
                false,
                if lit { p.accent } else { p.dim },
                18.0,
                Cut::End,
            );
            if win.doc.can_rate {
                win.hits.push(HitBox {
                    rect: sr,
                    spot: Spot::Star(star),
                });
            }
            x += 20;
        }
        x += 12;
    }
    if win.doc.can_favorite || win.doc.favorite.is_some() {
        let fav = win.doc.favorite.unwrap_or(false);
        let fr = Rect::new(x, y + 6, 84, 24);
        draw_button(
            pen,
            fr,
            if fav { "♥ Favorited" } else { "♡ Favorite" },
            fav,
            win.doc.can_favorite,
            win.hover == Some(Spot::Favorite),
            &p,
        );
        if win.doc.can_favorite {
            win.hits.push(HitBox {
                rect: fr,
                spot: Spot::Favorite,
            });
        }
    }
    y + h + 10
}

fn draw_tags_edit(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;

    if win.doc.can_guess_filename {
        let btn = Rect::new(PAD, y, 148, 24);
        draw_button(
            pen,
            btn,
            "Guess from Filename",
            false,
            true,
            win.hover == Some(Spot::GuessFilename),
            &p,
        );
        win.hits.push(HitBox {
            rect: btn,
            spot: Spot::GuessFilename,
        });
        pen.text(
            "Tab moves between fields · Ctrl+S saves",
            (btn.right() + 12) as f32,
            y as f32 + 12.0,
            11.0,
            false,
            p.dim,
            (WIN_W - PAD - btn.right() - 12) as f32,
            Cut::End,
        );
        y += 32;
    }

    let half_w = (card_w - 10) / 2;
    let slot_count = win.edit_slots.len();
    let mut i = 0usize;
    while i < slot_count {
        let paired =
            win.edit_slots[i].compact && i + 1 < slot_count && win.edit_slots[i + 1].compact;
        if paired {
            draw_edit_slot(win, pen, i, PAD, y, half_w);
            draw_edit_slot(win, pen, i + 1, PAD + half_w + 10, y, half_w);
            i += 2;
        } else {
            draw_edit_slot(win, pen, i, PAD, y, card_w);
            i += 1;
        }
        y += EDIT_ROW_H;
    }

    let remaining = win.remaining_addable();
    if !remaining.is_empty() {
        y = draw_add_field_chips(win, pen, y + 4, &remaining);
    }
    y
}

fn draw_add_field_chips(
    win: &mut InfoWindow,
    pen: &mut Pen<'_>,
    mut y: i32,
    remaining: &[(String, String)],
) -> i32 {
    let p = win.palette;
    pen.text(
        "Add field",
        PAD as f32,
        y as f32 + 8.0,
        11.0,
        true,
        p.dim,
        120.0,
        Cut::End,
    );
    y += 18;
    let mut cx = PAD;
    let max_x = WIN_W - PAD;
    for (idx, (_, label)) in remaining.iter().enumerate() {
        let chip_text = format!("+ {label}");
        let cw = (pen.width(&chip_text, 11.5, false) + 16.0).ceil() as i32;
        if cx + cw > max_x && cx > PAD {
            cx = PAD;
            y += 28;
        }
        let r = Rect::new(cx, y, cw, 22);
        let over = win.hover == Some(Spot::AddField(idx));
        pen.fill(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            11.0,
            if over { p.control_lit } else { p.control },
        );
        pen.ring(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            11.0,
            p.edge,
        );
        pen.text(
            &chip_text,
            r.left as f32 + 8.0,
            r.top as f32 + 11.0,
            11.5,
            false,
            p.text,
            cw as f32,
            Cut::End,
        );
        win.hits.push(HitBox {
            rect: r,
            spot: Spot::AddField(idx),
        });
        cx += cw + 6;
    }
    y + 28
}

fn draw_edit_slot(win: &mut InfoWindow, pen: &mut Pen<'_>, idx: usize, x: i32, y: i32, w: i32) {
    let p = win.palette;
    let active = win.focused_slot == Some(idx);
    let label = win.edit_slots[idx].label.clone();
    let editable = win.edit_slots[idx].editable;
    pen.text(
        &label,
        x as f32 + 2.0,
        y as f32 + 8.0,
        11.0,
        false,
        if active { p.accent } else { p.dim },
        w as f32,
        Cut::End,
    );
    let field_r = Rect::new(x, y + 16, w, 26);
    if editable {
        let mut scroll = win.edit_slots[idx].scroll;
        let shown = Shown {
            field: &win.edit_slots[idx].field,
            placeholder: "",
            active,
            masked: false,
        };
        parts::field(pen, field_r, &shown, &mut scroll, &p);
        win.edit_slots[idx].scroll = scroll;
        win.hits.push(HitBox {
            rect: field_r,
            spot: Spot::EditField(idx),
        });
    } else {
        pen.fill(
            field_r.left as f32,
            field_r.top as f32,
            field_r.width as f32,
            field_r.height as f32,
            6.0,
            p.control,
        );
        pen.text(
            win.edit_slots[idx].field.text(),
            field_r.left as f32 + 9.0,
            field_r.top as f32 + 13.0,
            12.5,
            false,
            p.dim,
            (field_r.width - 18) as f32,
            Cut::End,
        );
    }
}

pub(super) fn draw_kv_card(
    win: &mut InfoWindow,
    pen: &mut Pen<'_>,
    mut y: i32,
    heading: Option<&str>,
    rows: &[(String, String)],
) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    if let Some(title) = heading {
        pen.text(
            title,
            (PAD + 2) as f32,
            y as f32 + 8.0,
            11.0,
            true,
            p.dim,
            160.0,
            Cut::End,
        );
        y += 18;
    }
    let h = rows.len() as i32 * KV_ROW_H + 6;
    pen.fill(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.card);
    pen.ring(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.edge);

    for (idx, (label, val)) in rows.iter().enumerate() {
        let ry = y + 3 + idx as i32 * KV_ROW_H;
        let row_r = Rect::new(PAD + 2, ry, card_w - 4, KV_ROW_H);
        let copy_idx = win.copy_values.len();
        win.copy_values.push(val.clone());
        if win.hover == Some(Spot::CopyValue(copy_idx)) {
            pen.fill(
                row_r.left as f32,
                row_r.top as f32,
                row_r.width as f32,
                row_r.height as f32,
                5.0,
                p.control,
            );
        }
        let cy = ry as f32 + KV_ROW_H as f32 / 2.0;
        pen.text(
            label,
            (PAD + 12) as f32,
            cy,
            12.0,
            false,
            p.dim,
            112.0,
            Cut::End,
        );
        pen.text(
            val,
            (PAD + 130) as f32,
            cy,
            12.5,
            false,
            p.text,
            (card_w - 142) as f32,
            Cut::End,
        );
        if idx + 1 < rows.len() {
            pen.hair(
                (PAD + 12) as f32,
                (ry + KV_ROW_H - 1) as f32,
                (card_w - 24) as f32,
                0.0,
                p.edge.alpha(90),
            );
        }
        win.hits.push(HitBox {
            rect: row_r,
            spot: Spot::CopyValue(copy_idx),
        });
    }
    y + h + 10
}

fn draw_scrollbar(win: &mut InfoWindow, pen: &mut Pen<'_>, vp: Rect, content_h: i32) {
    let p = win.palette;
    let track_h = (vp.height - 16).max(20);
    let thumb_h = ((vp.height as f32 / content_h.max(1) as f32) * track_h as f32)
        .round()
        .clamp(24.0, track_h as f32) as i32;
    let frac = if win.max_scroll > 0 {
        win.scroll as f32 / win.max_scroll as f32
    } else {
        0.0
    };
    let thumb_y = vp.top + 8 + ((track_h - thumb_h) as f32 * frac).round() as i32;
    let active = win.hover == Some(Spot::Scroll) || win.scroll_drag.is_some();
    pen.fill(
        (WIN_W - 9) as f32,
        thumb_y as f32,
        5.0,
        thumb_h as f32,
        2.5,
        if active { p.dim } else { p.edge },
    );
    win.hits.push(HitBox {
        rect: Rect::new(WIN_W - 14, vp.top, 14, vp.height),
        spot: Spot::Scroll,
    });
}

fn draw_footer(win: &InfoWindow, pen: &mut Pen<'_>) {
    let p = win.palette;
    let y0 = win.height - FOOTER_H;
    pen.hair(0.0, y0 as f32, WIN_W as f32, 0.0, p.edge);
    let (msg, col) = if win.status.is_empty() {
        (win.doc.read_only_reason.as_str(), p.dim)
    } else {
        (
            win.status.as_str(),
            if win.status_error {
                Color::rgb(0x00ef_4444)
            } else {
                p.accent
            },
        )
    };
    pen.text(
        msg,
        PAD as f32,
        y0 as f32 + FOOTER_H as f32 / 2.0,
        11.5,
        false,
        col,
        (WIN_W - 2 * PAD) as f32,
        Cut::End,
    );
}

pub(super) fn draw_pill(
    pen: &mut Pen<'_>,
    x: f32,
    y: f32,
    label: &str,
    bg: Color,
    fg: Color,
    max_x: f32,
) -> f32 {
    let w = (pen.width(label, 10.5, true) + 12.0).ceil();
    if x + w > max_x {
        return max_x + 1.0;
    }
    pen.fill(x, y, w, 19.0, 5.0, bg);
    pen.text(label, x + 6.0, y + 9.5, 10.5, true, fg, w, Cut::End);
    x + w + 5.0
}

pub(super) fn draw_button(
    pen: &mut Pen<'_>,
    r: Rect,
    label: &str,
    primary: bool,
    enabled: bool,
    over: bool,
    p: &crate::panel::Palette,
) {
    let (bg, fg) = if primary && enabled {
        (
            if over { p.accent } else { p.accent.alpha(225) },
            Color::rgb(0x00ff_ffff),
        )
    } else if !enabled {
        (p.control, p.dim.alpha(140))
    } else {
        (if over { p.control_lit } else { p.control }, p.text)
    };
    pen.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        6.0,
        bg,
    );
    if !primary {
        pen.ring(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            6.0,
            p.edge,
        );
    }
    let lw = pen.width(label, 11.5, primary);
    pen.text(
        label,
        r.left as f32 + ((r.width as f32 - lw) / 2.0).max(4.0),
        r.top as f32 + r.height as f32 / 2.0,
        11.5,
        primary,
        fg,
        (r.width - 8) as f32,
        Cut::End,
    );
}

fn draw_small_btn(
    pen: &mut Pen<'_>,
    r: Rect,
    label: &str,
    enabled: bool,
    over: bool,
    p: &crate::panel::Palette,
) {
    let bg = if enabled && over {
        p.control_lit
    } else {
        p.control
    };
    let fg = if enabled { p.text } else { p.dim.alpha(110) };
    pen.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        5.0,
        bg,
    );
    let lw = pen.width(label, 12.0, true);
    pen.text(
        label,
        r.left as f32 + (r.width as f32 - lw) / 2.0,
        r.top as f32 + r.height as f32 / 2.0,
        12.0,
        true,
        fg,
        r.width as f32,
        Cut::End,
    );
}

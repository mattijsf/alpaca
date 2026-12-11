// SPDX-License-Identifier: GPL-3.0-or-later

//! Rendering for the Artwork gallery, Lyrics viewer/editor, and Technical & Raw Tags tabs
//! of [`super::InfoWindow`].

use crate::pen::{Cut, Pen};
use crate::Rect;

use super::draw::{draw_button, draw_kv_card, draw_pill};
use super::model::InfoArt;
use super::{HitBox, InfoWindow, Spot, ART_PREVIEW, ART_THUMB, KV_ROW_H, LYRIC_LINE_H, PAD, WIN_W};

pub(super) fn draw_artwork_tab(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;

    if win.doc.artworks.is_empty() {
        let h = 110;
        pen.fill(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.card);
        pen.ring(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.edge);
        pen.text(
            "No embedded or folder artwork found.",
            (PAD + 16) as f32,
            y as f32 + 34.0,
            13.0,
            false,
            p.dim,
            (card_w - 32) as f32,
            Cut::End,
        );
        if win.doc.can_edit_artwork {
            let add_r = Rect::new(PAD + 16, y + 60, 128, 26);
            draw_button(
                pen,
                add_r,
                "+ Add Artwork…",
                true,
                true,
                win.hover == Some(Spot::ArtAdd),
                &p,
            );
            win.hits.push(HitBox {
                rect: add_r,
                spot: Spot::ArtAdd,
            });
        }
        return y + h + 12;
    }

    let sel = win.selected_art.min(win.doc.artworks.len() - 1);
    let art = win.doc.artworks[sel].clone();
    y = draw_art_preview(win, pen, y, &art);
    if win.doc.artworks.len() > 1 {
        y = draw_art_strip(win, pen, y, sel);
    }
    draw_art_actions(win, pen, y, &art)
}

fn draw_art_preview(win: &InfoWindow, pen: &mut Pen<'_>, mut y: i32, art: &InfoArt) -> i32 {
    let p = win.palette;
    let preview_x = (WIN_W - ART_PREVIEW) / 2;
    let r = Rect::new(preview_x, y, ART_PREVIEW, ART_PREVIEW);
    pen.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        10.0,
        p.card,
    );
    if let Some(pic) = art.picture.clone() {
        pen.image(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            10.0,
            Some(pic),
            p.card,
        );
    } else {
        pen.text(
            "Loading image…",
            r.left as f32 + 58.0,
            r.top as f32 + ART_PREVIEW as f32 / 2.0,
            12.0,
            false,
            p.dim,
            120.0,
            Cut::End,
        );
    }
    pen.ring(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        10.0,
        p.edge,
    );
    y += ART_PREVIEW + 10;

    let mut mx = PAD as f32;
    let max_x = (WIN_W - PAD) as f32;
    mx = draw_pill(
        pen,
        mx,
        y as f32,
        &art.role_label,
        p.accent.alpha(34),
        p.accent,
        max_x,
    );
    mx = draw_pill(
        pen,
        mx,
        y as f32,
        &art.origin_label,
        p.control,
        p.dim,
        max_x,
    );
    if !art.details.is_empty() {
        pen.text(
            &art.details,
            mx + 4.0,
            y as f32 + 10.0,
            11.5,
            false,
            p.dim,
            (max_x - mx - 4.0).max(40.0),
            Cut::End,
        );
    }
    y + 28
}

fn draw_art_strip(win: &mut InfoWindow, pen: &mut Pen<'_>, y: i32, sel: usize) -> i32 {
    let p = win.palette;
    let mut tx = PAD;
    for idx in 0..win.doc.artworks.len() {
        if tx + ART_THUMB > WIN_W - PAD {
            break;
        }
        let r = Rect::new(tx, y, ART_THUMB, ART_THUMB);
        pen.image(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            6.0,
            win.doc.artworks[idx].picture.clone(),
            p.control,
        );
        pen.ring(
            r.left as f32,
            r.top as f32,
            r.width as f32,
            r.height as f32,
            6.0,
            if idx == sel { p.accent } else { p.edge },
        );
        win.hits.push(HitBox {
            rect: r,
            spot: Spot::ArtThumb(idx),
        });
        tx += ART_THUMB + 8;
    }
    y + ART_THUMB + 12
}

fn draw_art_actions(win: &mut InfoWindow, pen: &mut Pen<'_>, y: i32, art: &InfoArt) -> i32 {
    let p = win.palette;
    let mut bx = PAD;
    if win.doc.can_edit_artwork {
        let add_r = Rect::new(bx, y, 72, 24);
        draw_button(
            pen,
            add_r,
            "+ Add…",
            false,
            true,
            win.hover == Some(Spot::ArtAdd),
            &p,
        );
        win.hits.push(HitBox {
            rect: add_r,
            spot: Spot::ArtAdd,
        });
        bx = add_r.right() + 6;

        if art.embedded {
            let rep_r = Rect::new(bx, y, 78, 24);
            draw_button(
                pen,
                rep_r,
                "Replace…",
                false,
                true,
                win.hover == Some(Spot::ArtReplace),
                &p,
            );
            win.hits.push(HitBox {
                rect: rep_r,
                spot: Spot::ArtReplace,
            });
            bx = rep_r.right() + 6;

            let role_r = Rect::new(bx, y, 82, 24);
            draw_button(
                pen,
                role_r,
                "Type ▾",
                false,
                true,
                win.hover == Some(Spot::ArtRole),
                &p,
            );
            win.hits.push(HitBox {
                rect: role_r,
                spot: Spot::ArtRole,
            });
            bx = role_r.right() + 6;

            let rem_r = Rect::new(bx, y, 68, 24);
            draw_button(
                pen,
                rem_r,
                "Remove",
                false,
                true,
                win.hover == Some(Spot::ArtRemove),
                &p,
            );
            win.hits.push(HitBox {
                rect: rem_r,
                spot: Spot::ArtRemove,
            });
            bx = rem_r.right() + 6;
        }
    }
    let exp_r = Rect::new(bx, y, 74, 24);
    let has_pic = art.picture.is_some();
    draw_button(
        pen,
        exp_r,
        "Export…",
        false,
        has_pic,
        win.hover == Some(Spot::ArtExport),
        &p,
    );
    if has_pic {
        win.hits.push(HitBox {
            rect: exp_r,
            spot: Spot::ArtExport,
        });
    }
    y + 34
}

pub(super) fn draw_lyrics_tab(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let has_synced = win
        .doc
        .lyrics
        .as_ref()
        .is_some_and(|l| !l.synced_lines.is_empty());
    y = draw_lyrics_header(win, pen, y, has_synced);
    if win.editing && win.doc.can_edit_lyrics {
        draw_lyrics_editor(win, pen, y)
    } else {
        draw_lyrics_viewer(win, pen, y, has_synced)
    }
}

fn draw_lyrics_header(win: &mut InfoWindow, pen: &mut Pen<'_>, y: i32, has_synced: bool) -> i32 {
    let p = win.palette;
    let mut hx = PAD as f32;
    let max_x = (WIN_W - PAD) as f32;
    if let Some(lyrics) = &win.doc.lyrics {
        if !lyrics.origin.is_empty() {
            hx = draw_pill(pen, hx, y as f32, &lyrics.origin, p.control, p.dim, max_x);
        }
        if has_synced {
            hx = draw_pill(
                pen,
                hx,
                y as f32,
                "Synced LRC",
                p.accent.alpha(34),
                p.accent,
                max_x,
            );
        }
        if !lyrics.language.is_empty() {
            let _ = draw_pill(pen, hx, y as f32, &lyrics.language, p.control, p.dim, max_x);
        }
    }
    if !win.editing {
        let copy_r = Rect::new(WIN_W - PAD - 60, y - 2, 60, 22);
        let has_any = win.doc.lyrics.as_ref().is_some_and(|l| !l.is_empty());
        draw_button(
            pen,
            copy_r,
            "Copy",
            false,
            has_any,
            win.hover == Some(Spot::LyricsCopy),
            &p,
        );
        win.hits.push(HitBox {
            rect: copy_r,
            spot: Spot::LyricsCopy,
        });
        if has_synced {
            let ts_r = Rect::new(copy_r.left - 96, y - 2, 90, 22);
            let lbl = if win.show_timestamps {
                "Timestamps ✓"
            } else {
                "Timestamps"
            };
            draw_button(
                pen,
                ts_r,
                lbl,
                false,
                true,
                win.hover == Some(Spot::LyricsTimestamps),
                &p,
            );
            win.hits.push(HitBox {
                rect: ts_r,
                spot: Spot::LyricsTimestamps,
            });
        }
    }
    y + 28
}

fn draw_lyrics_editor(win: &mut InfoWindow, pen: &mut Pen<'_>, y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    let lines: Vec<&str> = win.lyrics_draft.split('\n').collect();
    let box_h = ((lines.len().max(10) as i32) * LYRIC_LINE_H + 20).max(200);
    let r = Rect::new(PAD, y, card_w, box_h);
    pen.fill(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        8.0,
        p.card,
    );
    pen.ring(
        r.left as f32,
        r.top as f32,
        r.width as f32,
        r.height as f32,
        8.0,
        if win.lyrics_focused { p.accent } else { p.edge },
    );
    win.hits.push(HitBox {
        rect: r,
        spot: Spot::LyricsEditor,
    });
    if win.lyrics_draft.is_empty() {
        pen.text(
            "Type or paste lyrics (plain text or [mm:ss.xx] LRC timestamps)…",
            (r.left + 12) as f32,
            (r.top + 18) as f32,
            12.5,
            false,
            p.dim,
            (card_w - 24) as f32,
            Cut::End,
        );
    } else {
        let mut offset = 0usize;
        for (idx, line) in lines.iter().enumerate() {
            let ly = r.top + 16 + idx as i32 * LYRIC_LINE_H;
            pen.text(
                line,
                (r.left + 12) as f32,
                ly as f32,
                12.5,
                false,
                p.text,
                (card_w - 24) as f32,
                Cut::End,
            );
            let line_end = offset + line.len();
            if win.lyrics_focused && win.lyrics_caret >= offset && win.lyrics_caret <= line_end {
                let before = &line[..(win.lyrics_caret - offset)];
                let cx = (r.left + 12) as f32 + pen.width(before, 12.5, false);
                pen.fill(cx, (ly - 7) as f32, 1.5, 14.0, 0.0, p.text);
            }
            offset = line_end + 1;
        }
    }
    y + box_h + 10
}

fn draw_lyrics_viewer(win: &InfoWindow, pen: &mut Pen<'_>, y: i32, has_synced: bool) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    let Some(lyrics) = win.doc.lyrics.as_ref().filter(|l| !l.is_empty()) else {
        pen.text(
            "No lyrics available for this track.",
            (PAD + 4) as f32,
            y as f32 + 16.0,
            12.5,
            false,
            p.dim,
            card_w as f32,
            Cut::End,
        );
        return y + 40;
    };
    let row_count = if has_synced {
        lyrics.synced_lines.len()
    } else {
        lyrics.plain_lines.len()
    };
    let box_h = (row_count as i32 * LYRIC_LINE_H + 20).max(60);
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

    if has_synced {
        for (i, line) in lyrics.synced_lines.iter().enumerate() {
            let ly = y + 16 + i as i32 * LYRIC_LINE_H;
            let text_x = if win.show_timestamps {
                pen.text(
                    &line.stamp,
                    (PAD + 12) as f32,
                    ly as f32,
                    11.5,
                    false,
                    p.accent,
                    58.0,
                    Cut::End,
                );
                PAD + 74
            } else {
                PAD + 14
            };
            pen.text(
                &line.text,
                text_x as f32,
                ly as f32,
                12.5,
                false,
                p.text,
                (WIN_W - PAD - text_x - 10) as f32,
                Cut::End,
            );
        }
    } else {
        for (i, line) in lyrics.plain_lines.iter().enumerate() {
            let ly = y + 16 + i as i32 * LYRIC_LINE_H;
            pen.text(
                line,
                (PAD + 14) as f32,
                ly as f32,
                12.5,
                false,
                p.text,
                (card_w - 28) as f32,
                Cut::End,
            );
        }
    }
    y + box_h + 10
}

pub(super) fn draw_technical_tab(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    if !win.doc.tech_specs.is_empty() {
        let specs = win.doc.tech_specs.clone();
        y = draw_two_col_card(win, pen, y, "Audio & Container", &specs);
    }
    if !win.doc.loudness_specs.is_empty() {
        let loud = win.doc.loudness_specs.clone();
        y = draw_two_col_card(win, pen, y, "Loudness / ReplayGain", &loud);
    }
    if !win.doc.tag_formats.is_empty() {
        pen.text(
            "Tag Formats",
            (PAD + 2) as f32,
            y as f32 + 8.0,
            11.0,
            true,
            p.dim,
            140.0,
            Cut::End,
        );
        y += 18;
        let mut px = PAD as f32;
        let max_x = (WIN_W - PAD) as f32;
        for fmt in &win.doc.tag_formats {
            px = draw_pill(pen, px, y as f32, fmt, p.card, p.text, max_x);
        }
        y += 28;
    }
    if !win.doc.location.is_empty() {
        y = draw_location_card(win, pen, y);
    }
    if !win.doc.raw_tags.is_empty() {
        y = draw_raw_tags_drawer(win, pen, y);
    }
    y
}

fn draw_location_card(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    pen.text(
        "Location",
        (PAD + 2) as f32,
        y as f32 + 8.0,
        11.0,
        true,
        p.dim,
        140.0,
        Cut::End,
    );
    y += 18;
    let box_h = 60;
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
        &win.doc.location,
        (PAD + 12) as f32,
        y as f32 + 18.0,
        11.5,
        false,
        p.text,
        (card_w - 24) as f32,
        Cut::Start,
    );
    let copy_r = Rect::new(PAD + 12, y + 31, 82, 22);
    draw_button(
        pen,
        copy_r,
        "Copy Path",
        false,
        true,
        win.hover == Some(Spot::CopyLocation),
        &p,
    );
    win.hits.push(HitBox {
        rect: copy_r,
        spot: Spot::CopyLocation,
    });
    if win.doc.can_reveal {
        let rev_r = Rect::new(copy_r.right() + 8, y + 31, 114, 22);
        draw_button(
            pen,
            rev_r,
            "Reveal in Folder",
            false,
            true,
            win.hover == Some(Spot::RevealFile),
            &p,
        );
        win.hits.push(HitBox {
            rect: rev_r,
            spot: Spot::RevealFile,
        });
    }
    y + box_h + 12
}

fn draw_raw_tags_drawer(win: &mut InfoWindow, pen: &mut Pen<'_>, mut y: i32) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    let hdr = Rect::new(PAD, y, card_w, 28);
    pen.fill(
        hdr.left as f32,
        hdr.top as f32,
        hdr.width as f32,
        hdr.height as f32,
        7.0,
        if win.hover == Some(Spot::RawTagsToggle) {
            p.control
        } else {
            p.card
        },
    );
    pen.ring(
        hdr.left as f32,
        hdr.top as f32,
        hdr.width as f32,
        hdr.height as f32,
        7.0,
        p.edge,
    );
    let arrow = if win.raw_expanded { "▾" } else { "▸" };
    let label = format!("{arrow} Raw Tags ({})", win.doc.raw_tags.len());
    pen.text(
        &label,
        (hdr.left + 10) as f32,
        hdr.top as f32 + 14.0,
        12.0,
        true,
        p.text,
        (card_w - 20) as f32,
        Cut::End,
    );
    win.hits.push(HitBox {
        rect: hdr,
        spot: Spot::RawTagsToggle,
    });
    y += 32;
    if win.raw_expanded {
        let raw = win.doc.raw_tags.clone();
        y = draw_kv_card(win, pen, y, None, &raw);
    }
    y
}

fn draw_two_col_card(
    win: &mut InfoWindow,
    pen: &mut Pen<'_>,
    mut y: i32,
    heading: &str,
    specs: &[(String, String)],
) -> i32 {
    let p = win.palette;
    let card_w = WIN_W - 2 * PAD;
    pen.text(
        heading,
        (PAD + 2) as f32,
        y as f32 + 8.0,
        11.0,
        true,
        p.dim,
        200.0,
        Cut::End,
    );
    y += 18;
    let rows = specs.len().div_ceil(2) as i32;
    let h = rows * KV_ROW_H + 8;
    pen.fill(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.card);
    pen.ring(PAD as f32, y as f32, card_w as f32, h as f32, 8.0, p.edge);

    let col_w = card_w / 2;
    for (idx, (label, val)) in specs.iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let cx = PAD + col * col_w + 12;
        let ry = y + 4 + row * KV_ROW_H;
        let cy = ry as f32 + KV_ROW_H as f32 / 2.0;
        let copy_idx = win.copy_values.len();
        win.copy_values.push(val.clone());
        let cell_r = Rect::new(PAD + col * col_w + 2, ry, col_w - 4, KV_ROW_H);
        if win.hover == Some(Spot::CopyValue(copy_idx)) {
            pen.fill(
                cell_r.left as f32,
                cell_r.top as f32,
                cell_r.width as f32,
                cell_r.height as f32,
                5.0,
                p.control,
            );
        }
        pen.text(label, cx as f32, cy, 11.5, false, p.dim, 88.0, Cut::End);
        pen.text(
            val,
            (cx + 92) as f32,
            cy,
            12.0,
            false,
            p.text,
            (col_w - 108) as f32,
            Cut::End,
        );
        win.hits.push(HitBox {
            rect: cell_r,
            spot: Spot::CopyValue(copy_idx),
        });
    }
    y + h + 10
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! Dedicated Source Detail view renderer inside [`super::SettingsView`].

use alpaca_prefs::{
    ButtonStyle, ItemKind, SettingItem, SourceAccountState, SourceDetailModel, SourceSettingValue,
};

use crate::parts::{self, Shown};
use crate::pen::{Cut, Pen};
use crate::Rect;

use super::controls::{draw_card_box, draw_pill_button_spot, draw_setting_item, item_height};
use super::types::{HitBox, HitMeta, HitSpot};
use super::SettingsView;

const ROW_PAD_X: i32 = 16;

pub(crate) fn draw_source_detail(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    mut y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    if src.account != SourceAccountState::NoAccount {
        out.text(
            &src.labels.account_section,
            (x + 4) as f32,
            (y + 10) as f32,
            12.5,
            true,
            p.accent,
            (w - 8) as f32,
            Cut::End,
        );
        y += 24;
        y = draw_account_card(view, out, hits, src, x, y, w);
        y += 16;
    }

    if !src.settings.is_empty() || src.refused_note.is_some() {
        out.text(
            &src.labels.settings_section,
            (x + 4) as f32,
            (y + 10) as f32,
            12.5,
            true,
            p.accent,
            (w - 8) as f32,
            Cut::End,
        );
        y += 24;
        y = draw_source_settings_card(view, out, hits, src, x, y, w);
        y += 16;
    }

    y = draw_manage_source_card(view, out, hits, src, x, y, w);
    y
}

fn draw_account_card(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    match &src.account {
        SourceAccountState::NoAccount => y,
        SourceAccountState::SignedIn { name } => {
            draw_signed_in_card(view, out, hits, src, name, x, y, w)
        }
        SourceAccountState::SignedOut if !src.sign_in_fields.is_empty() => {
            draw_form_sign_in_card(view, out, hits, src, x, y, w)
        }
        SourceAccountState::SignedOut => draw_flow_sign_in_card(view, out, hits, src, x, y, w),
    }
}

#[expect(clippy::too_many_arguments, reason = "account card geometry")]
fn draw_signed_in_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    name: &str,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let h = 88;
    draw_card_box(out, p, Rect::new(x, y, w, h));
    let status = if name.is_empty() {
        src.labels.signed_in.clone()
    } else {
        format!("{} · {name}", src.labels.signed_in)
    };
    out.text(
        &status,
        (x + ROW_PAD_X) as f32,
        (y + 22) as f32,
        13.5,
        true,
        p.text,
        (w - 32) as f32,
        Cut::End,
    );
    let btn_r = Rect::new(x + ROW_PAD_X, y + 42, w - 2 * ROW_PAD_X, 32);
    draw_pill_button_spot(
        view,
        out,
        hits,
        HitSpot::SourceSignOut(src.id.clone()),
        &src.labels.sign_out,
        ButtonStyle::Secondary,
        btn_r,
        src.signing_in,
    );
    y + h
}

fn draw_form_sign_in_card(
    view: &mut SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let err_h = if src.error.is_some() { 24 } else { 0 };
    let h = 16 + src.sign_in_fields.len() as i32 * 60 + err_h + 44;
    draw_card_box(out, p, Rect::new(x, y, w, h));
    let mut cy = y + 14;
    for field in &src.sign_in_fields {
        out.text(
            &field.label,
            (x + ROW_PAD_X) as f32,
            (cy + 8) as f32,
            12.0,
            true,
            p.dim,
            (w - 32) as f32,
            Cut::End,
        );
        let fr = Rect::new(x + ROW_PAD_X, cy + 20, w - 2 * ROW_PAD_X, 32);
        let key = (src.id.clone(), field.id.clone());
        let active = view.focused_field.as_ref() == Some(&key);
        if let Some(state) = view.fields.get(&key) {
            let mut scroll = state.scroll;
            parts::field(
                out,
                fr,
                &Shown {
                    field: &state.field,
                    placeholder: &field.placeholder,
                    active,
                    masked: field.secret,
                },
                &mut scroll,
                &p,
            );
            if let Some(mut_state) = view.fields.get_mut(&key) {
                mut_state.scroll = scroll;
            }
        }
        hits.push(HitBox {
            rect: fr,
            clip: None,
            spot: HitSpot::SourceField(src.id.clone(), field.id.clone()),
            help: String::new(),
            meta: HitMeta::None,
        });
        cy += 60;
    }
    if let Some(err) = &src.error {
        out.text(
            err,
            (x + ROW_PAD_X) as f32,
            (cy + 8) as f32,
            12.0,
            false,
            p.danger,
            (w - 32) as f32,
            Cut::End,
        );
        cy += 24;
    }
    let btn_r = Rect::new(x + ROW_PAD_X, cy + 4, w - 2 * ROW_PAD_X, 32);
    let label = if src.signing_in {
        &src.labels.signing_in
    } else {
        &src.labels.sign_in
    };
    draw_pill_button_spot(
        view,
        out,
        hits,
        HitSpot::SourceSignIn(src.id.clone()),
        label,
        ButtonStyle::Primary,
        btn_r,
        src.signing_in,
    );
    y + h
}

fn draw_flow_sign_in_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let p = view.palette;
    let note_h = if src.status_note.is_some() { 26 } else { 0 };
    let err_h = if src.error.is_some() { 24 } else { 0 };
    let h = 24 + note_h + err_h + 40;
    draw_card_box(out, p, Rect::new(x, y, w, h));
    let mut cy = y + 16;
    if let Some(note) = &src.status_note {
        out.text(
            note,
            (x + ROW_PAD_X) as f32,
            (cy + 8) as f32,
            12.5,
            false,
            p.text,
            (w - 32) as f32,
            Cut::End,
        );
        cy += 26;
    }
    if let Some(err) = &src.error {
        out.text(
            err,
            (x + ROW_PAD_X) as f32,
            (cy + 8) as f32,
            12.0,
            false,
            p.danger,
            (w - 32) as f32,
            Cut::End,
        );
        cy += 24;
    }
    if src.signing_in {
        let half = (w - 2 * ROW_PAD_X - 10) / 2;
        let b1 = Rect::new(x + ROW_PAD_X, cy, half, 32);
        let b2 = Rect::new(x + ROW_PAD_X + half + 10, cy, half, 32);
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::SourceSignIn(src.id.clone()),
            &src.labels.signing_in,
            ButtonStyle::Primary,
            b1,
            true,
        );
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::SourceSignInCancel(src.id.clone()),
            &src.labels.cancel,
            ButtonStyle::Secondary,
            b2,
            false,
        );
    } else {
        let btn_r = Rect::new(x + ROW_PAD_X, cy, w - 2 * ROW_PAD_X, 32);
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::SourceSignIn(src.id.clone()),
            &src.labels.sign_in,
            ButtonStyle::Primary,
            btn_r,
            false,
        );
    }
    y + h
}

fn draw_source_settings_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let mut items: Vec<SettingItem> = src
        .settings
        .iter()
        .map(|s| {
            let id = format!("source.set.{}/{}", src.id, s.id);
            let kind = match &s.value {
                SourceSettingValue::Toggle { on } => ItemKind::Toggle { on: *on },
                SourceSettingValue::Choice { picked, options } => ItemKind::Choice {
                    value: picked.clone(),
                    options: options
                        .iter()
                        .map(|(v, l)| (l.clone(), v.clone()))
                        .collect(),
                },
                SourceSettingValue::Text { text } => ItemKind::Stat {
                    value: text.clone(),
                },
            };
            SettingItem {
                id,
                title: s.label.clone(),
                summary: String::new(),
                kind,
                disabled: false,
                help: String::new(),
            }
        })
        .collect();
    if let Some(refused) = &src.refused_note {
        items.push(SettingItem {
            id: String::new(),
            title: String::new(),
            summary: String::new(),
            kind: ItemKind::Note {
                text: refused.clone(),
                error: true,
            },
            disabled: false,
            help: String::new(),
        });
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

fn draw_manage_source_card(
    view: &SettingsView,
    out: &mut Pen<'_>,
    hits: &mut Vec<HitBox>,
    src: &SourceDetailModel,
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let rows_count = 1 + i32::from(src.can_check_update) + i32::from(src.can_remove);
    let h = rows_count * 44;
    let r = Rect::new(x, y, w, h);
    draw_card_box(out, view.palette, r);
    let p = view.palette;
    let mut cy = y;

    out.text(
        &src.labels.in_library,
        (x + ROW_PAD_X) as f32,
        (cy + 22) as f32,
        13.0,
        false,
        p.text,
        160.0,
        Cut::End,
    );
    out.text_right(
        &format!("{} tracks", src.tracks_count),
        (x + w - ROW_PAD_X) as f32,
        (cy + 22) as f32,
        13.0,
        p.dim,
        160.0,
    );
    cy += 44;

    if src.can_check_update {
        out.hair(
            (x + ROW_PAD_X) as f32,
            cy as f32,
            (w - 2 * ROW_PAD_X) as f32,
            0.0,
            p.line,
        );
        let br = Rect::new(x + ROW_PAD_X, cy + 6, w - 2 * ROW_PAD_X, 32);
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::SourceCheckUpdate(src.id.clone()),
            &src.labels.check_update,
            ButtonStyle::Secondary,
            br,
            false,
        );
        cy += 44;
    }
    if src.can_remove {
        out.hair(
            (x + ROW_PAD_X) as f32,
            cy as f32,
            (w - 2 * ROW_PAD_X) as f32,
            0.0,
            p.line,
        );
        let br = Rect::new(x + ROW_PAD_X, cy + 6, w - 2 * ROW_PAD_X, 32);
        draw_pill_button_spot(
            view,
            out,
            hits,
            HitSpot::SourceRemove(src.id.clone()),
            &src.labels.remove_source,
            ButtonStyle::Destructive,
            br,
            false,
        );
    }
    y + h
}

// SPDX-License-Identifier: GPL-3.0-or-later

//! What holds for any panel and any place of the mouse, tried with random ones.

use alpaca_ui::panel::{Kind, Outcome, Page, Palette, Panel, Row, Spot};
use proptest::prelude::*;

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::Heading),
        any::<bool>().prop_map(Kind::Toggle),
        Just(Kind::Action),
        "[a-z ]{0,12}".prop_map(Kind::Text),
        (0..3usize).prop_map(|picked| Kind::Choice {
            value: picked.to_string(),
            options: (0..3)
                .map(|n| (format!("Option {n}"), n.to_string()))
                .collect(),
        }),
        (0..=10i32, 1..5i32).prop_map(|(at, step)| Kind::Slider {
            value: at * 10,
            min: 0,
            max: 100,
            step,
            unit: "%".into(),
            text: String::new(),
        }),
    ]
}

fn pages() -> impl Strategy<Value = Vec<Page>> {
    let rows = prop::collection::vec(kind(), 0..12).prop_map(|kinds| {
        kinds
            .into_iter()
            .enumerate()
            .map(|(n, kind)| Row {
                id: format!("row{n}"),
                label: format!("Row {n}"),
                kind,
                off: false,
                help: String::new(),
            })
            .collect::<Vec<Row>>()
    });
    prop::collection::vec(rows, 1..5).prop_map(|pages| {
        pages
            .into_iter()
            .enumerate()
            .map(|(n, rows)| Page {
                title: format!("Page {n}"),
                lit: n % 2 == 0,
                rows,
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn only_a_place_inside_the_panel_answers(pages in pages(), x in -40..900i32, y in -40..1200i32) {
        let panel = Panel::new("Any", pages, Palette::dark());
        let (w, h) = panel.size();
        if x < 0 || y < 0 || x >= w || y >= h {
            prop_assert_eq!(panel.spot(x, y), None);
        }
    }

    #[test]
    fn the_rows_lie_inside_the_panel_and_under_each_other(pages in pages()) {
        let mut panel = Panel::new("Any", pages.clone(), Palette::dark());
        let (w, h) = panel.size();
        for (at, page) in pages.iter().enumerate() {
            panel.show_page(at);
            let mut bottom = 0;
            for row in 0..page.rows.len() {
                let rect = panel.row_rect(row);
                prop_assert!(rect.left >= 0 && rect.right() <= w, "{rect:?} in {w}");
                prop_assert!(rect.top >= bottom && rect.bottom() <= h, "{rect:?} under {bottom} in {h}");
                bottom = rect.bottom();
            }
        }
    }

    #[test]
    fn a_press_and_a_release_name_a_row_that_is_there(
        pages in pages(),
        down in (0..700i32, 0..900i32),
        up in (0..700i32, 0..900i32),
    ) {
        let mut panel = Panel::new("Any", pages, Palette::dark());
        panel.press(down.0, down.1);
        let dragged = panel.drag(up.0, up.1);
        let asked = panel.release(up.0, up.1);
        let ids: Vec<String> = panel.pages()[panel.page()].rows.iter().map(|r| r.id.clone()).collect();
        if let Some(change) = dragged {
            prop_assert!(ids.contains(&change.id));
            let value: i32 = change.value.parse().unwrap();
            prop_assert!((0..=100).contains(&value));
        }
        match asked {
            Outcome::Changed(change) => prop_assert!(ids.contains(&change.id)),
            Outcome::Choose(row) | Outcome::ChooseCell(row, _, _) => prop_assert!(row < ids.len()),
            Outcome::Nothing | Outcome::Close => {}
        }
        // what the mouse is on after the release is a part of the panel
        if let Some(Spot::Row(row)) = panel.spot(up.0, up.1) {
            prop_assert!(row < ids.len());
        }
    }
}

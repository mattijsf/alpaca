// SPDX-License-Identifier: GPL-3.0-or-later

//! A tooltip: as wide as its text, sharper on a sharper screen, solid in the middle.

use alpaca_ui::paint::draw;
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;
use alpaca_ui::tip::tip;
use alpaca_ui::Canvas;

fn fonts() -> UiFonts {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../resources/fonts/LiberationSans.ttf"
    );
    UiFonts::new(std::fs::read(file).ok(), None)
}

#[test]
fn a_tip_is_as_wide_as_its_text() {
    let mut fonts = fonts();
    let palette = Palette::dark();
    let (short, h, _) = tip(&mut fonts, "Play", &palette, 1.0);
    let (long, same_h, _) = tip(&mut fonts, "Toggle Playlist Editor", &palette, 1.0);
    assert!(long > short && short > 16, "{short} and {long} pixels wide");
    assert_eq!(h, same_h);
    // on a screen twice as sharp it has twice the pixels, a pixel or two for rounding
    let (sharp, sharp_h, _) = tip(&mut fonts, "Play", &palette, 2.0);
    assert!((sharp - 2 * short).abs() <= 2, "{sharp} against {short}");
    assert!((sharp_h - 2 * h).abs() <= 1, "{sharp_h} against {h}");
}

#[test]
fn a_tip_is_solid_but_for_its_round_corners() {
    let mut fonts = fonts();
    let (w, h, shapes) = tip(&mut fonts, "Stop", &Palette::light(), 2.0);
    let mut canvas = Canvas::new(w, h);
    draw(&mut canvas, &mut fonts, &shapes, None);
    let alpha = |x: i32, y: i32| canvas.pixels[(y * w + x) as usize] >> 24;
    assert_eq!(alpha(w / 2, h / 2), 0xff);
    assert_eq!(alpha(w / 2, 0), 0xff);
    assert_eq!(alpha(0, 0), 0, "the corner is clear");
}

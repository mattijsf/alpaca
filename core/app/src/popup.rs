// SPDX-License-Identifier: GPL-3.0-or-later

//! A menu the app draws itself, for a shell on a system that has no menus to show: laid out
//! from a menu's items, drawn to pixels in the look of the app's own windows, and answering
//! which item a point or a key means. The shell shows the pixels and follows the mouse.

use std::path::Path;
use std::rc::Rc;

use alpaca_skin::fonts::Fonts;
use alpaca_ui::menu::{Row, Sheet};
use alpaca_ui::paint::draw;
use alpaca_ui::panel::Palette;
use alpaca_ui::text::UiFonts;
use alpaca_ui::Canvas;

use super::{ui_fonts, Area, MenuItem};

/// What draws menus: the fonts, the colors and how sharp the screen is.
pub struct MenuPainter {
    fonts: UiFonts,
    palette: Palette,
    scale: f32,
}

/// A menu laid out for the screen.
#[derive(Debug, Clone)]
pub struct DrawnMenu {
    sheet: Sheet,
    items: Vec<MenuItem>,
}

/// What a row of a menu is, when it is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPick<'a> {
    /// A command, by its number.
    Command(i32),
    /// Another menu, to open beside the row.
    Sub(&'a [MenuItem]),
}

impl MenuPainter {
    /// A painter with the fonts of the app's own windows, read with `resources` as what
    /// comes with the app, dark or light, at `scale` pixels a unit.
    pub fn new(resources: &Path, dark: bool, scale: f32) -> MenuPainter {
        let fonts = Rc::new(Fonts::new(&resources.join("fonts")));
        MenuPainter {
            fonts: ui_fonts::read(&fonts),
            palette: if dark {
                Palette::dark()
            } else {
                Palette::light()
            },
            scale: scale.clamp(0.5, 8.0),
        }
    }

    /// Lays `items` out as a menu. `key_label` words an item's key as the system shows keys.
    pub fn lay_out(&mut self, items: &[MenuItem], key_label: impl Fn(&str) -> String) -> DrawnMenu {
        let rows = items
            .iter()
            .map(|item| match item {
                MenuItem::Command {
                    text,
                    key,
                    checked,
                    enabled,
                    ..
                } => Row::Command {
                    text: text.clone(),
                    key: if key.is_empty() {
                        String::new()
                    } else {
                        key_label(key)
                    },
                    checked: *checked,
                    enabled: *enabled,
                    opens: false,
                },
                MenuItem::Separator => Row::Line,
                MenuItem::Sub { text, items } => Row::Command {
                    text: text.clone(),
                    key: String::new(),
                    checked: false,
                    enabled: !items.is_empty(),
                    opens: true,
                },
            })
            .collect();
        DrawnMenu {
            sheet: Sheet::new(&mut self.fonts, rows, self.scale),
            items: items.to_vec(),
        }
    }

    /// The pixels of `menu`, a row after the other, `0xAARRGGBB` with the color multiplied
    /// by the alpha, clear outside its round corners; the row `lit` shows as the one a pick
    /// would take.
    pub fn pixels(&mut self, menu: &DrawnMenu, lit: Option<usize>) -> Vec<u32> {
        let (w, h) = menu.sheet.size();
        let mut canvas = Canvas::new(w, h);
        let shapes = menu.sheet.draw(&mut self.fonts, &self.palette, lit);
        draw(&mut canvas, &mut self.fonts, &shapes, None);
        canvas.pixels
    }
}

impl DrawnMenu {
    /// Its width and height in pixels.
    pub fn size(&self) -> (i32, i32) {
        self.sheet.size()
    }

    /// The row the point `x`, `y` of the menu is on that can be picked, counted from 0.
    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.sheet.row_at(x, y)
    }

    /// Where row `row` is in the menu, in pixels from its corner.
    pub fn row_frame(&self, row: usize) -> Area {
        let at = self.sheet.row_rect(row);
        Area::new(at.left, at.top, at.width, at.height)
    }

    /// The row a key goes to after `from`, or before it when `back`; see
    /// [`Sheet::next`](alpaca_ui::menu::Sheet::next).
    pub fn next(&self, from: Option<usize>, back: bool) -> Option<usize> {
        self.sheet.next(from, back)
    }

    /// What row `row` is: a command or another menu. `None` for a line, a gray row and a
    /// row that is not there.
    pub fn pick(&self, row: usize) -> Option<MenuPick<'_>> {
        if !self.sheet.picks(row) {
            return None;
        }
        match self.items.get(row)? {
            MenuItem::Command { id, .. } => Some(MenuPick::Command(*id)),
            MenuItem::Sub { items, .. } => Some(MenuPick::Sub(items)),
            MenuItem::Separator => None,
        }
    }
}

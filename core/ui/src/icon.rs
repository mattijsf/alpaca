// SPDX-License-Identifier: GPL-3.0-or-later

//! Small pictures made of lines, rings and dots: what a row of a list starts with to say
//! what it is. Each is drawn in a box of [`SIDE`] by [`SIDE`] units, in one color, and is
//! always as many shapes, so that a window with another icon in a row is drawn again only
//! there ([`crate::paint::damage`]).

use crate::paint::{Bounds, Color, Shape};
use crate::pen::Pen;

/// The side of the box an icon is drawn in, in units.
pub const SIDE: f32 = 16.0;
/// How wide an icon's lines are.
const LINE: f32 = 1.3;
/// How many shapes every icon is.
const SHAPES: usize = 5;

/// What an icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// A note: music.
    Music,
    /// A record: albums.
    Album,
    /// A head and shoulders: artists.
    Artist,
    /// A label on a string: genres.
    Genre,
    /// A folder.
    Folder,
    /// A plus in a circle: what was added.
    Added,
    /// A clock: what was played lately.
    Recent,
    /// Bars that rise: what was played most.
    Most,
    /// An empty circle with a line through it: what was never played.
    Never,
    /// Lines under each other with a note: a playlist.
    Playlist,
    /// A disk: the listener's files.
    Files,
    /// A globe: music from somewhere else.
    Source,
}

/// A part of an icon, in the units of its box.
enum Part {
    /// A line from point to point.
    Line(&'static [(f32, f32)]),
    /// A line along the inside of a box's edge: left, top, width, height, how round.
    Ring(f32, f32, f32, f32, f32),
    /// A filled box, likewise.
    Dot(f32, f32, f32, f32, f32),
}

use Part::{Dot, Line, Ring};

impl Icon {
    fn parts(self) -> &'static [Part] {
        match self {
            Icon::Music => &[
                Dot(3.0, 10.0, 4.6, 3.6, 1.8),
                Line(&[
                    (7.0, 11.5),
                    (7.0, 3.0),
                    (12.5, 2.0),
                    (12.5, 4.6),
                    (7.0, 5.6),
                ]),
            ],
            Icon::Album => &[
                Ring(1.5, 1.5, 13.0, 13.0, 6.5),
                Ring(6.0, 6.0, 4.0, 4.0, 2.0),
            ],
            Icon::Artist => &[
                Ring(5.2, 1.8, 5.6, 5.6, 2.8),
                Line(&[
                    (2.6, 14.0),
                    (2.6, 12.6),
                    (5.2, 10.0),
                    (10.8, 10.0),
                    (13.4, 12.6),
                    (13.4, 14.0),
                ]),
            ],
            Icon::Genre => &[
                Line(&[
                    (2.0, 8.6),
                    (8.4, 2.2),
                    (13.8, 2.2),
                    (13.8, 7.6),
                    (7.4, 14.0),
                    (2.0, 8.6),
                ]),
                Dot(10.2, 4.2, 1.8, 1.8, 0.9),
            ],
            Icon::Folder => &[Line(&[
                (2.0, 4.0),
                (6.2, 4.0),
                (7.8, 5.8),
                (14.0, 5.8),
                (14.0, 12.6),
                (2.0, 12.6),
                (2.0, 4.0),
            ])],
            Icon::Added => &[
                Ring(1.5, 1.5, 13.0, 13.0, 6.5),
                Line(&[(8.0, 5.0), (8.0, 11.0)]),
                Line(&[(5.0, 8.0), (11.0, 8.0)]),
            ],
            Icon::Recent => &[
                Ring(1.5, 1.5, 13.0, 13.0, 6.5),
                Line(&[(8.0, 4.6), (8.0, 8.0), (10.6, 9.6)]),
            ],
            Icon::Most => &[
                Line(&[(3.5, 13.0), (3.5, 9.5)]),
                Line(&[(8.0, 13.0), (8.0, 6.0)]),
                Line(&[(12.5, 13.0), (12.5, 2.8)]),
            ],
            Icon::Never => &[
                Ring(1.5, 1.5, 13.0, 13.0, 6.5),
                Line(&[(4.0, 12.0), (12.0, 4.0)]),
            ],
            Icon::Playlist => &[
                Line(&[(2.0, 4.0), (10.0, 4.0)]),
                Line(&[(2.0, 8.0), (8.0, 8.0)]),
                Line(&[(2.0, 12.0), (6.0, 12.0)]),
                Dot(9.4, 10.6, 3.6, 3.0, 1.5),
                Line(&[(12.6, 12.0), (12.6, 6.4), (14.4, 7.4)]),
            ],
            Icon::Files => &[
                Ring(1.5, 3.0, 13.0, 10.0, 2.4),
                Line(&[(1.8, 9.2), (14.2, 9.2)]),
                Dot(10.8, 10.4, 1.6, 1.6, 0.8),
            ],
            Icon::Source => &[
                Ring(1.5, 1.5, 13.0, 13.0, 6.5),
                Ring(5.2, 1.5, 5.6, 13.0, 2.8),
                Line(&[(1.8, 8.0), (14.2, 8.0)]),
            ],
        }
    }

    /// The icon as shapes, its box's top left corner at `x`, `y` in units, in `color`.
    pub(crate) fn draw(self, out: &mut Pen, x: f32, y: f32, color: Color) {
        self.draw_sized(out, (x, y), SIDE, color);
    }

    /// The icon in a box of `side` by `side` units with its top left corner at `at`:
    /// larger than it is in a row, its lines as much wider.
    pub(crate) fn draw_sized(self, out: &mut Pen, (x, y): (f32, f32), side: f32, color: Color) {
        // the parts are given for a box of SIDE: a unit of theirs is this many pixels
        let s = out.scale * side / SIDE;
        let (x, y) = (x * SIDE / side, y * SIDE / side);
        let parts = self.parts();
        for part in parts {
            out.shapes.push(match part {
                Line(points) => Shape::Line {
                    points: points
                        .iter()
                        .map(|(px, py)| ((x + px) * s, (y + py) * s))
                        .collect(),
                    width: LINE * s,
                    color,
                },
                Ring(left, top, w, h, radius) => Shape::Ring {
                    at: Bounds::new((x + left) * s, (y + top) * s, w * s, h * s),
                    radius: radius * s,
                    width: LINE * s,
                    color,
                },
                Dot(left, top, w, h, radius) => Shape::Box {
                    at: Bounds::new((x + left) * s, (y + top) * s, w * s, h * s),
                    radius: radius * s,
                    color,
                },
            });
        }
        Icon::none(out, SHAPES - parts.len());
    }

    /// As many shapes as an icon is that show nothing: the place of one in a row
    /// without.
    pub(crate) fn blank(out: &mut Pen) {
        Icon::none(out, SHAPES);
    }

    fn none(out: &mut Pen, shapes: usize) {
        for _ in 0..shapes {
            out.shapes.push(Shape::Box {
                at: Bounds::new(0.0, 0.0, 0.0, 0.0),
                radius: 0.0,
                color: Color(0),
            });
        }
    }
}

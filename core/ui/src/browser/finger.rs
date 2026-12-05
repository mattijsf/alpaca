// SPDX-License-Identifier: GPL-3.0-or-later

//! A finger on the lists of the compact layout. A tap picks a row; a drag takes the rows
//! along with the finger, by part of a row too; and a drag let go of while it moves throws
//! the list on, slower and slower until it stops, as a phone's lists go
//! ([`Browser::animate`]). Times are handed in, so a test says when each thing happened.

use std::time::{Duration, Instant};

use super::{changed, Browser, Outcome, Pane};
use crate::text::UiFonts;

/// How far a finger goes on a list, in units, before it scrolls the list and is no tap.
const SLOP: f32 = 8.0;
/// How long before it lifts the finger's way counts for how fast it went.
const TRAIL: Duration = Duration::from_millis(100);
/// How many of the finger's last places are kept for that.
const KEPT: usize = 8;
/// How fast a thrown list slows down: its speed falls to a little over a third each
/// second divided by this.
const FRICTION: f32 = 2.0;
/// The least speed a list is thrown at, in units a second: slower, it stays where the
/// finger left it.
const LEAST: f32 = 60.0;
/// The speed a thrown list stops at.
const STOP: f32 = 12.0;
/// The most speed a list is thrown at.
const MOST: f32 = 6000.0;
/// How long a pane slide transition lasts in the compact layout.
const TRANSITION: Duration = Duration::from_millis(180);
/// Fraction of the screen width a pane slides in across.
const SLIDE_PART: f32 = 0.28;
/// Half-period of the compact search caret blink, in milliseconds.
const BLINK_HALF_MS: u128 = 530;
/// How long the compact Back button must be held to jump straight to root.
const LONG_PRESS: Duration = Duration::from_millis(450);

/// A horizontal slide transition when moving forward or back between lists in the compact layout.
#[derive(Debug, Clone, Copy)]
pub(super) struct Transition {
    direction: f32,
    width: f32,
    started: Instant,
    offset_x: f32,
}

impl Transition {
    fn new(direction: f32, width: f32, at: Instant) -> Self {
        let travel = width * SLIDE_PART;
        Self {
            direction,
            width,
            started: at,
            offset_x: direction * travel,
        }
    }

    fn advance(&mut self, now: Instant) -> bool {
        let t =
            now.saturating_duration_since(self.started).as_secs_f32() / TRANSITION.as_secs_f32();
        if t >= 1.0 {
            self.offset_x = 0.0;
            return false;
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        self.offset_x = self.direction * self.width * SLIDE_PART * (1.0 - eased);
        true
    }
}

/// A finger on a list: where it went down, and how far the list had gone up then. It is
/// a tap until it moved further than [`SLOP`], and scrolls the list after.
#[derive(Debug, Clone)]
pub(super) struct Touch {
    pub(super) pane: Pane,
    y: f32,
    offset: f32,
    pub(super) scrolled: bool,
    /// The finger's last places, with when it was there, the newest last.
    trail: Vec<(Instant, f32)>,
}

impl Touch {
    /// A finger at the height `y` on `pane`, whose rows had gone up by `offset`.
    pub(super) fn new(pane: Pane, y: f32, offset: f32, at: Instant) -> Touch {
        Touch {
            pane,
            y,
            offset,
            scrolled: false,
            trail: vec![(at, y)],
        }
    }

    /// How fast the finger went up as it lifted at the height `y` at `at`, in units a
    /// second: over its way in the last [`TRAIL`], so a finger that stopped before it
    /// lifted went nowhere.
    fn speed(&self, (at, y): (Instant, f32)) -> f32 {
        let since = at.checked_sub(TRAIL).unwrap_or(at);
        let Some((then, from)) = self.trail.iter().find(|(when, _)| *when >= since) else {
            return 0.0;
        };
        let took = at.saturating_duration_since(*then).as_secs_f32();
        if took < 0.001 {
            return 0.0;
        }
        (from - y) / took
    }
}

/// A list thrown by a finger: which, how fast it goes up, in units a second, and when it
/// was last taken on.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fling {
    pane: Pane,
    speed: f32,
    at: Instant,
}

impl Browser {
    /// A finger went down at `x`, `y` in units, at `at`. On a list it picks nothing yet: it
    /// may go on to scroll the list. On a list that was thrown it stops it, and is no tap.
    /// Elsewhere it is a press ([`Browser::press`]).
    pub fn touch_down(
        &mut self,
        fonts: &mut UiFonts,
        (x, y): (f32, f32),
        scale: f32,
        at: Instant,
    ) -> Outcome {
        let thrown = self.fling.take().is_some();
        let outcome = self.press(fonts, x as i32, y as i32, scale);
        if self.compact && self.pressed == Some(super::Spot::Back) {
            self.back_held = Some(at);
        }
        if self.chips_visible() && super::inside(self.chips_rect(), x as i32, y as i32) {
            self.chip_touch = Some((x, self.chip_scroll, false));
        }
        if let Some(pane) = self.touch.as_ref().map(|touch| touch.pane) {
            let mut touch = Touch::new(pane, y, self.list(pane).offset(), at);
            touch.scrolled = thrown;
            self.touch = Some(touch);
        }
        if thrown {
            Outcome::Changed
        } else {
            outcome
        }
    }

    /// The finger moved to `x`, `y`, at `at`: once it went further than a few units, the
    /// rows under it go along.
    pub fn touch_move(
        &mut self,
        fonts: &mut UiFonts,
        (x, y): (f32, f32),
        scale: f32,
        at: Instant,
    ) -> Outcome {
        if let Some((start_x, start_scroll, dragged)) = self.chip_touch.as_mut() {
            let dx = *start_x - x;
            if !*dragged && dx.abs() >= SLOP {
                *dragged = true;
            }
            if *dragged {
                let next = (*start_scroll + dx).clamp(0.0, self.chip_reach());
                let moved = (next - self.chip_scroll).abs() > 0.1;
                self.chip_scroll = next;
                return changed(moved);
            }
            return Outcome::Nothing;
        }
        let Some(touch) = self.touch.as_mut() else {
            return self.drag(fonts, x as i32, y as i32, scale);
        };
        if touch.trail.len() == KEPT {
            touch.trail.remove(0);
        }
        touch.trail.push((at, y));
        if !touch.scrolled {
            if (touch.y - y).abs() < SLOP {
                return Outcome::Nothing;
            }
            // the rows go from where the finger passed the slop, not with a jump
            touch.scrolled = true;
            touch.y += SLOP.copysign(y - touch.y);
        }
        let (pane, offset) = (touch.pane, touch.offset + touch.y - y);
        let height = self.rect(pane).height;
        changed(self.list_mut(pane).scroll_by_offset(offset, height))
    }

    /// The finger came up at `x`, `y`, at `at`: see [`Browser::release`]. A finger that
    /// scrolled and still moved throws the list on.
    pub fn touch_up(&mut self, (x, y): (f32, f32), at: Instant) -> Outcome {
        if let Some(touch) = self.touch.as_ref().filter(|touch| touch.scrolled) {
            let speed = touch.speed((at, y));
            if speed.abs() >= LEAST {
                let speed = speed.clamp(-MOST, MOST);
                let pane = touch.pane;
                self.fling = Some(Fling { pane, speed, at });
            }
        }
        self.release(x as i32, y as i32, false)
    }

    /// Starts a horizontal slide transition (`direction`: +1 forward, -1 back) in compact mode.
    pub(super) fn start_transition(&mut self, direction: f32) {
        if self.compact {
            self.fling = None;
            self.transition = Some(Transition::new(
                direction,
                self.size.0 as f32,
                Instant::now(),
            ));
        }
    }

    /// Current horizontal pixel-unit offset for an active pane slide transition.
    pub(super) fn transition_offset(&self) -> i32 {
        self.transition.map_or(0, |t| t.offset_x.round() as i32)
    }

    /// Takes a thrown list or a pane slide transition on to where it is at `now`. True when
    /// something moved.
    pub fn animate(&mut self, now: Instant) -> bool {
        let mut moved = false;
        if self.compact && self.searching {
            let since = *self.caret_since.get_or_insert(now);
            let shown = (now.saturating_duration_since(since).as_millis() / BLINK_HALF_MS)
                .is_multiple_of(2);
            if shown != self.caret_shown {
                self.caret_shown = shown;
                moved = true;
            }
        }
        if self.compact
            && self.pressed == Some(super::Spot::Back)
            && self
                .back_held
                .is_some_and(|t| now.saturating_duration_since(t) >= LONG_PRESS)
        {
            self.pressed = None;
            self.back_held = None;
            self.to_root();
            moved = true;
        }
        if self.compact
            && self.playing_active
            && self.front == Pane::Tracks
            && self.tracks.has_marked()
        {
            let since = *self.viz_since.get_or_insert(now);
            let elapsed = now.saturating_duration_since(since).as_secs_f32();
            self.tracks.set_viz_phase(elapsed + 0.01);
            moved = true;
        }
        if let Some(transition) = self.transition.as_mut() {
            if !transition.advance(now) {
                self.transition = None;
            }
            moved = true;
        }
        let Some(fling) = self.fling.as_mut() else {
            return moved;
        };
        let took = now.saturating_duration_since(fling.at).as_secs_f32();
        let left = (-FRICTION * took).exp();
        // how far a speed that falls so goes in that time
        let gone = fling.speed * (1.0 - left) / FRICTION;
        (fling.speed, fling.at) = (fling.speed * left, now);
        let (pane, slow) = (fling.pane, fling.speed.abs() < STOP);
        if pane != self.front {
            self.fling = None;
            return moved;
        }
        let height = self.rect(pane).height;
        let list = self.list_mut(pane);
        let to = list.offset() + gone;
        let scrolled = list.scroll_by_offset(to, height);
        let end = to <= 0.0 || to >= list.reach(height);
        if slow || end {
            self.fling = None;
        }
        moved || scrolled
    }

    /// Whether a thrown list, pane slide transition, long-press Back, or playing equalizer
    /// animation still moves: [`Browser::animate`] is to be asked again soon.
    pub fn moving(&self) -> bool {
        let viz = self.compact
            && self.playing_active
            && self.front == Pane::Tracks
            && self.tracks.has_marked();
        self.fling.is_some() || self.transition.is_some() || self.back_held.is_some() || viz
    }
}

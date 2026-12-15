// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux, and any other system winit and softbuffer know: the pixels through softbuffer.
//! On X a window has the shape of what the skin draws: where the skin is clear, what is
//! behind the window shows and takes the mouse. A pixel that is partly clear lets what is
//! behind it through where the desktop composes its windows, and shows over black where
//! it does not. [`x11`] asks the X server for that and for the order of the windows; [`menu`]
//! shows popup menus, which the app draws; [`ask`] has the boxes that pick files; [`copy`]
//! keeps the text put on the clipboard; [`reveal`] shows a file in its folder.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use alpaca_app::{Area, Picker};
use winit::dpi::Position;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::{position, scale, solid_boxes, solid_runs, Part};

mod ask;
// a window inside another is made from the other's raw handle
#[allow(unsafe_code)]
mod child;
mod copy;
mod ipc;
mod menu;
mod reveal;
mod x11;

pub(crate) use menu::{look, popup};
pub(crate) use reveal::reveal;

/// If another Alpaca instance is already running for this user, forwards `args` over a local
/// Unix socket and returns `true` so this process exits immediately.
pub(crate) fn handoff(args: &[String]) -> bool {
    ipc::handoff(args)
}

/// Starts listening on the single-instance Unix socket so file manager launches reach the running
/// Alpaca instance.
pub(crate) fn accept_files(opened: Box<dyn Fn() + Send>) {
    ipc::accept_files(opened);
}

/// The files forwarded from another Alpaca instance since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    ipc::take_opened()
}

/// A window, as the calls here take it: the number X has for it, and 0 for a window that
/// is not an X window.
pub(crate) type Handle = usize;

/// The number X has for `window`; 0 under Wayland.
pub(crate) fn handle(window: &Window) -> Handle {
    let number = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as usize,
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as usize,
        _ => 0,
    };
    if number != 0 {
        x11::windows_are_x();
    }
    number
}

/// The pixels of one window.
pub(crate) struct Surface {
    window: Rc<Window>,
    buffer: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// The pixels as last shown, `zoom` times as large.
    pixels: Vec<u32>,
    size: (i32, i32),
    /// The stretches of each row of the skin's picture that are not clear, as last seen.
    solid: Vec<Vec<(i32, i32)>>,
    /// The shape the window was last given; `None` for the box it starts as.
    shape: Option<Vec<Part>>,
    /// The percent of the window last asked to show.
    opacity: i32,
    /// Last position asked of the window manager (or reconciled after WM clamping/movement).
    placed: Option<(i32, i32)>,
    /// Last `_GTK_FRAME_EXTENTS` `(left, right, top, bottom)` set on X11 so Mutter allows
    /// dragging windows past `_NET_WORKAREA` edges without clamping.
    extents: [u32; 4],
}

impl Surface {
    /// The pixels of `window`, to be shown with [`Surface::show`].
    pub(crate) fn new(window: &Rc<Window>) -> Surface {
        let buffer = softbuffer::Context::new(window.clone())
            .and_then(|context| softbuffer::Surface::new(&context, window.clone()))
            .map_err(|error| eprintln!("alpaca: a window cannot show pixels: {error}"))
            .ok();
        Surface {
            window: window.clone(),
            buffer,
            pixels: Vec::new(),
            size: (0, 0),
            solid: Vec::new(),
            shape: None,
            opacity: 100,
            placed: None,
            extents: [0; 4],
        }
    }

    /// Gives the window the shape of what is not clear in `pixels`, `w` a row, when the
    /// rows of `part` changed that. A picture with no clear pixel leaves the window the
    /// box it is, unless the window just shrunk on X11 (where clipping immediately prevents
    /// stale pixels outside the new bounds from flashing before the async resize completes).
    fn reshape(&mut self, pixels: &[u32], w: i32, zoom: i32, part: Part, shrunk: bool) {
        let Some(server) = x11::server() else {
            return;
        };
        let width = w.max(1) as usize;
        let rows = pixels.len() / width;
        self.solid.resize(rows, Vec::new());
        let mut changed = false;
        let last = ((part.y + part.h).max(0) as usize).min(rows);
        for y in (part.y.max(0) as usize)..last {
            let runs = solid_runs(&pixels[y * width..(y + 1) * width]);
            if runs != self.solid[y] {
                self.solid[y] = runs;
                changed = true;
            }
        }
        if !changed && !shrunk {
            return;
        }
        let boxes = solid_boxes(&self.solid, zoom);
        let whole = [Part {
            x: 0,
            y: 0,
            w: w * zoom,
            h: rows as i32 * zoom,
        }];
        let plain = !shrunk && self.shape.is_none() && boxes == whole;
        if !plain && self.shape.as_ref() != Some(&boxes) {
            server.shape(handle(&self.window) as u32, &boxes);
            self.shape = Some(boxes);
        }
    }

    /// Shows `pixels`, `w` by `h`, `zoom` times as large at `frame` on the desktop. Only
    /// `changed` is copied again when the size is the same as before, and `opacity`
    /// percent of it shows where the desktop composes its windows.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        pixels: &[u32],
        w: i32,
        h: i32,
        zoom: i32,
        changed: Option<Part>,
        frame: Area,
        opacity: i32,
    ) {
        let size = (w * zoom, h * zoom);
        let whole = Part { x: 0, y: 0, w, h };
        let first_show = self.size == (0, 0);
        let resized = size != self.size;
        let shrunk = !first_show && (size.0 < self.size.0 || size.1 < self.size.1);
        let part = if resized {
            if !first_show && self.extents != [0; 4] {
                let safe = clamp_extents_for_size(
                    self.extents,
                    self.size.0.min(size.0),
                    self.size.1.min(size.1),
                );
                if safe != self.extents {
                    self.extents = safe;
                    if let Some(server) = x11::server() {
                        server.set_frame_extents(handle(&self.window) as u32, safe);
                    }
                }
            }
            self.size = size;
            self.pixels = vec![0; (size.0 * size.1).max(0) as usize];
            self.solid.clear();
            let _ = self.window.request_inner_size(super::size(size.0, size.1));
            whole
        } else {
            changed.unwrap_or(whole)
        };
        self.reshape(pixels, w, zoom, part, shrunk);
        scale(pixels, w, &mut self.pixels, zoom, part);
        if self.placed != Some((frame.x, frame.y)) {
            if resized && !first_show {
                self.placed = Some((frame.x, frame.y));
                self.window.set_outer_position(position(frame.x, frame.y));
            } else {
                self.place(frame);
            }
        }
        let damage = (!resized)
            .then_some(changed)
            .flatten()
            .and_then(|dirty| damage_rect(dirty, zoom, size));
        self.present(opacity, damage);
    }

    /// Gives the system the pixels as they are, to show `opacity` percent of.
    pub(crate) fn update(&mut self, _frame: Area, opacity: i32) {
        self.present(opacity, None);
    }

    /// Creates a surface for CPU-rendered visualizers (AVS).
    pub(crate) fn new_vis(window: &Rc<Window>) -> Surface {
        Surface::new(window)
    }

    /// Presents `pixels` (`w` by `h`, `0xAARRGGBB`) into the window without moving or resizing it.
    pub(crate) fn present_vis(&mut self, pixels: &[u32], w: i32, h: i32) {
        if w <= 0 || h <= 0 || pixels.len() < (w * h) as usize {
            return;
        }
        let size = (w, h);
        if size != self.size {
            self.size = size;
            self.pixels = vec![0; (w * h) as usize];
        }
        self.pixels.copy_from_slice(&pixels[..(w * h) as usize]);
        self.present_pixels(None);
    }

    /// Sets `_NET_WM_WINDOW_OPACITY` to 0 before mapping a new X11 window so the compositor
    /// never shows an uninitialized black buffer before the first `Expose` paints pixels.
    pub(crate) fn hide_until_painted(&mut self) {
        self.apply_opacity(0);
    }

    /// Paints the buffered pixels into the now-mapped X11 window, waits for X11 SHM
    /// completion, and then restores `opacity` so the window appears already painted.
    pub(crate) fn reveal_painted(&mut self, opacity: i32) {
        if self.present_pixels(None) {
            if let Some(surface) = self.buffer.as_mut() {
                // softbuffer's `buffer_mut()` synchronously waits for the previous ShmPutImage
                let _ = surface.buffer_mut();
            }
        }
        self.apply_opacity(opacity);
    }

    /// Copies the buffer into softbuffer and presents either `damage` or the whole surface,
    /// applying any opacity change only after the pixels are submitted.
    fn present(&mut self, opacity: i32, damage: Option<softbuffer::Rect>) {
        self.present_pixels(damage);
        self.apply_opacity(opacity);
    }

    /// Copies `self.pixels` into softbuffer and submits `damage` (or the whole surface).
    /// Returns `true` when the surface was resized and pixels were presented.
    fn present_pixels(&mut self, damage: Option<softbuffer::Rect>) -> bool {
        let (Some(surface), Some(w), Some(h)) = (
            self.buffer.as_mut(),
            u32::try_from(self.size.0).ok().and_then(NonZeroU32::new),
            u32::try_from(self.size.1).ok().and_then(NonZeroU32::new),
        ) else {
            return false;
        };
        if surface.resize(w, h).is_err() {
            return false;
        }
        if let Ok(mut buffer) = surface.buffer_mut() {
            let n = buffer.len().min(self.pixels.len());
            buffer[..n].copy_from_slice(&self.pixels[..n]);
            let _ = match damage {
                Some(rect) => buffer.present_with_damage(&[rect]),
                None => buffer.present(),
            };
            return true;
        }
        false
    }

    fn apply_opacity(&mut self, opacity: i32) {
        if opacity != self.opacity {
            self.opacity = opacity;
            if let Some(server) = x11::server() {
                server.opacity(handle(&self.window) as u32, opacity);
            }
        }
    }

    /// Re-applies the window's `XShape` and re-presents after an async X11/`XWayland` resize
    /// completes, synchronously waiting for `ShmPutImage` completion so any retiring absorbed
    /// window underneath/above can be dropped without a blank frame.
    pub(crate) fn resized(&mut self, frame: Area, opacity: i32) {
        let on_x = if let Some(server) = x11::server() {
            let target = self.target_frame(frame);
            let ext = server.with_screens(|screens| overflow_extents_on(target, screens));
            if ext != self.extents {
                self.apply_place(frame);
            }
            if let Some(boxes) = &self.shape {
                server.shape(handle(&self.window) as u32, boxes);
            }
            true
        } else {
            false
        };
        let presented = self.present_pixels(None);
        self.apply_opacity(opacity);
        if on_x && presented {
            if let Some(surface) = self.buffer.as_mut() {
                let _ = surface.buffer_mut();
            }
        }
    }

    /// Moves the window to `frame`'s corner.
    pub(crate) fn place(&mut self, frame: Area) {
        if self.placed == Some((frame.x, frame.y)) {
            return;
        }
        self.apply_place(frame);
    }

    /// Re-sends placement unconditionally (used on X11 after an async resize completes in case
    /// the WM clamped the earlier move against the old dimensions).
    pub(crate) fn re_place(&mut self, frame: Area) {
        self.apply_place(frame);
    }

    fn target_frame(&self, frame: Area) -> Area {
        if self.size == (0, 0) {
            frame
        } else {
            Area::new(frame.x, frame.y, self.size.0, self.size.1)
        }
    }

    /// Places the window at `frame`. When the window crosses the usable desktop bounds on X11
    /// (or returns from crossing them), atomically updates `_GTK_FRAME_EXTENTS` and sends
    /// `ConfigureWindow` on the same X11 connection so Mutter and `KWin` do not clamp it back.
    fn apply_place(&mut self, frame: Area) {
        self.placed = Some((frame.x, frame.y));
        let target = self.target_frame(frame);
        if let Some(server) = x11::server() {
            let ext = server.with_screens(|screens| overflow_extents_on(target, screens));
            if ext != [0; 4] || self.extents != [0; 4] {
                let update = (ext != self.extents).then_some(ext);
                self.extents = ext;
                server.place_with_extents(handle(&self.window) as u32, target, update);
                return;
            }
        }
        self.window.set_outer_position(position(frame.x, frame.y));
    }

    /// Notes that the window manager clamped or moved the window to `(x, y)` externally, so
    /// subsequent pixel updates do not re-send a stale `ConfigureWindow`.
    pub(crate) fn note_moved(&mut self, x: i32, y: i32) {
        self.placed = Some((x, y));
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(server) = x11::server() {
            server.gone(handle(&self.window) as u32);
        }
    }
}

/// Minimum strip of a window kept inside `_NET_WORKAREA` when computing `_GTK_FRAME_EXTENTS`
/// so the window remains reachable and `_GTK_FRAME_EXTENTS` never meets or exceeds its size.
const MIN_EXTENT_REMAINING: i32 = 20;

/// Computes `_GTK_FRAME_EXTENTS` `(left, right, top, bottom)` equal to the amount `frame`
/// extends past `work` on the left, right, and bottom edges. `top` stays 0 so title bars
/// never get stranded behind a top panel.
fn overflow_extents(frame: Area, work: Area) -> [u32; 4] {
    let min_w = frame.w.clamp(1, MIN_EXTENT_REMAINING);
    let min_h = frame.h.clamp(1, MIN_EXTENT_REMAINING);
    let left = (work.x - frame.x).clamp(0, (frame.w - min_w).max(0));
    let right = ((frame.x + frame.w) - (work.x + work.w)).clamp(0, (frame.w - min_w - left).max(0));
    let bottom = ((frame.y + frame.h) - (work.y + work.h)).clamp(0, (frame.h - min_h).max(0));
    [left as u32, right as u32, 0, bottom as u32]
}

/// Computes `_GTK_FRAME_EXTENTS` `(left, right, top, bottom)` for `frame` across `screens`.
/// Uses the monitor holding the largest portion of `frame` (or nearest monitor when off all
/// monitors), and clears any side whose overflow lies inside an adjacent monitor so straddling
/// a shared seam sets no extents while crossing an outer edge (including a shorter monitor's
/// bottom in a staggered layout) gets the exact off-screen margin.
fn overflow_extents_on(frame: Area, screens: &[Area]) -> [u32; 4] {
    let Some(&mon) = screen_for(frame, screens) else {
        return [0; 4];
    };
    let mut ext = overflow_extents(frame, mon);
    if ext[0] > 0 {
        let strip = Area::new(frame.x, frame.y, mon.x - frame.x, frame.h);
        if covered_by_any(strip, screens) {
            ext[0] = 0;
        }
    }
    if ext[1] > 0 {
        let right = mon.x + mon.w;
        let strip = Area::new(right, frame.y, (frame.x + frame.w) - right, frame.h);
        if covered_by_any(strip, screens) {
            ext[1] = 0;
        }
    }
    if ext[3] > 0 {
        let bottom = mon.y + mon.h;
        let strip = Area::new(frame.x, bottom, frame.w, (frame.y + frame.h) - bottom);
        if covered_by_any(strip, screens) {
            ext[3] = 0;
        }
    }
    ext
}

/// The monitor in `screens` overlapping `frame` the most, or the nearest one if none overlaps.
fn screen_for(frame: Area, screens: &[Area]) -> Option<&Area> {
    screens.iter().max_by_key(|s| {
        let ox = ((frame.x + frame.w).min(s.x + s.w) - frame.x.max(s.x)).max(0);
        let oy = ((frame.y + frame.h).min(s.y + s.h) - frame.y.max(s.y)).max(0);
        let area = i64::from(ox) * i64::from(oy);
        let cx = frame.x + frame.w / 2;
        let cy = frame.y + frame.h / 2;
        let dx = i64::from((s.x - cx).max(0).max(cx - (s.x + s.w)));
        let dy = i64::from((s.y - cy).max(0).max(cy - (s.y + s.h)));
        (area, -(dx * dx + dy * dy))
    })
}

/// Whether `strip` lies completely inside at least one monitor in `screens`.
fn covered_by_any(strip: Area, screens: &[Area]) -> bool {
    screens.iter().any(|s| {
        strip.x >= s.x
            && strip.y >= s.y
            && strip.x + strip.w <= s.x + s.w
            && strip.y + strip.h <= s.y + s.h
    })
}

/// Clamps existing `_GTK_FRAME_EXTENTS` to stay strictly smaller than `(w, h)` before an X11
/// resize so Mutter never inflates a shrinking window to accommodate stale extents.
fn clamp_extents_for_size(extents: [u32; 4], w: i32, h: i32) -> [u32; 4] {
    let max_x = (w - w.clamp(1, MIN_EXTENT_REMAINING)).max(0) as u32;
    let max_y = (h - h.clamp(1, MIN_EXTENT_REMAINING)).max(0) as u32;
    let left = extents[0].min(max_x);
    let right = extents[1].min(max_x - left);
    let top = extents[2].min(max_y);
    let bottom = extents[3].min(max_y - top);
    [left, right, top, bottom]
}

/// Converts a dirty layout `Part` scaled by `zoom` into a clamped `softbuffer::Rect`.
fn damage_rect(part: Part, zoom: i32, size: (i32, i32)) -> Option<softbuffer::Rect> {
    let z = zoom.max(1);
    let x0 = (part.x * z).clamp(0, size.0);
    let y0 = (part.y * z).clamp(0, size.1);
    let x1 = ((part.x + part.w) * z).clamp(x0, size.0);
    let y1 = ((part.y + part.h) * z).clamp(y0, size.1);
    Some(softbuffer::Rect {
        x: x0 as u32,
        y: y0 as u32,
        width: NonZeroU32::new((x1 - x0) as u32)?,
        height: NonZeroU32::new((y1 - y0) as u32)?,
    })
}

/// Puts the windows in this order, the first at the bottom.
pub(crate) fn order(bottom_to_top: &[Handle]) {
    if let Some(server) = x11::server() {
        let windows: Vec<u32> = bottom_to_top.iter().map(|window| *window as u32).collect();
        server.order(&windows);
    }
}

/// The screens, as winit knows them: the main one first. On X, each is clipped to
/// `_NET_WORKAREA` so docks and top bars are left out.
pub(crate) fn screens(event_loop: &ActiveEventLoop) -> Vec<Area> {
    use winit::platform::x11::ActiveEventLoopExtX11;
    if event_loop.is_x11() {
        x11::windows_are_x();
    }
    let work = x11::server().and_then(|server| {
        let work = server.work_area();
        if work.is_none() {
            // refresh cached root-window bounds for WMs (like KWin) that omit _NET_WORKAREA
            let _ = server.bounds();
        }
        work
    });
    let main = event_loop.primary_monitor();
    let mut screens: Vec<(bool, Area)> = event_loop
        .available_monitors()
        .filter_map(|monitor| {
            let (at, size) = (monitor.position(), monitor.size());
            if size.width == 0 || size.height == 0 {
                return None;
            }
            let area = Area::new(at.x, at.y, size.width as i32, size.height as i32);
            let area = work.map_or(area, |work| clip_to_work_area(area, work));
            Some((main.as_ref() == Some(&monitor), area))
        })
        .collect();
    screens.sort_by_key(|(main, _)| !*main);
    let screens: Vec<Area> = screens.into_iter().map(|(_, area)| area).collect();
    if let Some(server) = x11::server() {
        server.set_screens(&screens);
    }
    screens
}

/// The part of `monitor` inside `work`, or `monitor` itself when `work` does not touch it.
fn clip_to_work_area(monitor: Area, work: Area) -> Area {
    let left = monitor.x.max(work.x);
    let top = monitor.y.max(work.y);
    let right = (monitor.x + monitor.w).min(work.x + work.w);
    let bottom = (monitor.y + monitor.h).min(work.y + work.h);
    if right > left && bottom > top {
        Area::new(left, top, right - left, bottom - top)
    } else {
        monitor
    }
}

/// Whether the app is running on an X11/`XWayland` server.
pub(crate) fn x11() -> bool {
    x11::server().is_some()
}

/// Where the mouse is on the desktop: where the X server has it, which stays right while a
/// window moves under it.
pub(crate) fn cursor() -> Option<(i32, i32)> {
    x11::server()?.pointer()
}

/// How soon and how near a second press is to make a double click.
pub(crate) fn double_click() -> (Duration, i32) {
    (Duration::from_millis(500), 4)
}

/// Tells the listener something: `title`, and `text` under it.
pub(crate) fn info(title: &str, text: &str) {
    ask::info(title, text);
}

/// Lets the listener pick what `picker` asks for, and gives `done` what they picked once the
/// panel is gone: paths; nothing when they picked nothing. The panel here waits for its
/// answer before this returns.
pub(crate) fn ask(picker: &Picker, owner: Handle, done: Box<dyn FnOnce(Vec<String>)>) {
    done(ask::ask(picker, owner));
}

/// The program that opens a file or URL with what the system opens it with.
pub(crate) const OPEN: (&str, &[&str]) = ("xdg-open", &[]);

/// Takes the window `other` into the group around `main`: a window manager keeps it above
/// `main` and lists the two as one.
pub(crate) fn hold(main: Handle, other: Handle) {
    if let (Some(server), true) = (x11::server(), main != 0 && other != 0) {
        server.goes_with(other as u32, main as u32);
    }
}

/// Shows `opacity` percent of a window OpenGL draws in over what is behind it, where the
/// desktop composes its windows on X11.
pub(crate) fn fade(window: &Window, opacity: i32) {
    if let Some(server) = x11::server() {
        let id = handle(window);
        if id != 0 {
            server.opacity(id as u32, opacity);
        }
    }
}

/// What a window that shows the app's pixels is made with: on X a visual with a clear
/// channel, so a desktop that composes its windows shows what is behind a pixel that is
/// partly clear. The pixels are as the app has them, each color already times how solid
/// the pixel is.
pub(crate) fn clear(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_transparent(true)
}

/// What a window that only shows, as a tooltip does, is made with: on X it is a window the
/// window manager leaves alone, which would otherwise hand it the keys when it shows.
pub(crate) fn passive(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    attributes
        .with_override_redirect(true)
        .with_x11_window_type(vec![WindowType::Tooltip])
}

/// What a detached secondary skin window (Playlist, Equalizer, etc.) is made with: on X
/// `WindowType::Utility` keeps GNOME Shell from playing its open/close scale-and-fade
/// animation when windows split apart or snap back together.
pub(crate) fn utility(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    attributes.with_x11_window_type(vec![WindowType::Utility])
}

/// What a window OpenGL draws in over a part of `host` is made with. On X it is a window
/// inside `host`, at `inside` from its corner: it moves with `host`, has its shape and is
/// none of the window manager's. Elsewhere it is a window at `frame` on the desktop.
pub(crate) fn over(
    attributes: WindowAttributes,
    host: &Window,
    frame: Area,
    inside: (i32, i32),
) -> WindowAttributes {
    let attributes = attributes.with_position(over_place(frame, inside));
    match host.window_handle() {
        Ok(inside_of) if handle(host) != 0 => child::of(attributes, inside_of.as_raw()),
        _ => attributes,
    }
}

/// Where such a window goes: `inside` its host on X, `frame` on the desktop elsewhere.
pub(crate) fn over_place(frame: Area, inside: (i32, i32)) -> Position {
    if x11::server().is_some() {
        position(inside.0, inside.1)
    } else {
        position(frame.x, frame.y)
    }
}

/// Gives the keys to `window`.
pub(crate) fn give_keys(window: &Window) {
    if let Some(server) = x11::server() {
        let id = handle(window);
        if id != 0 {
            server.focus(id as u32);
            return;
        }
    }
    window.focus_window();
}

/// The text on the clipboard, when it holds text and the windows are X windows.
pub(crate) fn clipboard() -> Option<String> {
    x11::server()?.clipboard()
}

/// Puts `text` on the clipboard, when the windows are X windows.
pub(crate) fn set_clipboard(text: &str) {
    if x11::server().is_some() {
        copy::copy(text);
    }
}

/// Linux relies on `LC_ALL`, `LC_MESSAGES`, and `LANG`, checked by [`super::system_locale`].
pub(crate) fn platform_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::{clamp_extents_for_size, clip_to_work_area, overflow_extents, overflow_extents_on};
    use alpaca_app::Area;

    #[test]
    fn a_screen_is_clipped_to_the_work_area() {
        let screen = Area::new(0, 0, 977, 593);
        let work = Area::new(66, 32, 911, 561);
        assert_eq!(clip_to_work_area(screen, work), work);
        // a second monitor outside the work area is left whole
        let side = Area::new(1920, 0, 1920, 1080);
        assert_eq!(clip_to_work_area(side, work), side);
    }

    #[test]
    fn overflow_extents_match_offscreen_margins_and_stay_within_window_size() {
        let work = Area::new(66, 32, 1036, 713);
        // inside work area: all zero
        assert_eq!(
            overflow_extents(Area::new(200, 200, 275, 116), work),
            [0, 0, 0, 0]
        );
        // crossing right edge by 150px
        assert_eq!(
            overflow_extents(Area::new(977, 200, 275, 116), work),
            [0, 150, 0, 0]
        );
        // crossing left edge (under dock and past x=0) by 200px
        assert_eq!(
            overflow_extents(Area::new(-134, 200, 275, 116), work),
            [200, 0, 0, 0]
        );
        // crossing bottom edge by 250px on a 348px-tall docked stack
        assert_eq!(
            overflow_extents(Area::new(300, 647, 275, 348), work),
            [0, 0, 0, 250]
        );
        // top edge never grants an extent so title bars stay below the top bar
        assert_eq!(
            overflow_extents(Area::new(300, 0, 275, 116), work),
            [0, 0, 0, 0]
        );
        // extreme push clamps extents to leave at least MIN_EXTENT_REMAINING pixels
        assert_eq!(
            overflow_extents(Area::new(1095, 200, 275, 116), work),
            [0, 255, 0, 0]
        );
        // shaded 14px-tall window cannot receive non-zero vertical extents
        assert_eq!(
            overflow_extents(Area::new(300, 740, 275, 14), work),
            [0, 0, 0, 0]
        );
        // shrinking a 348px stack with 250px bottom extent down to 116px clamps cleanly
        assert_eq!(
            clamp_extents_for_size([0, 0, 0, 250], 275, 116),
            [0, 0, 0, 96]
        );
        assert_eq!(
            clamp_extents_for_size([0, 0, 0, 250], 275, 14),
            [0, 0, 0, 0]
        );
    }

    #[test]
    fn multi_monitor_extents_ignore_shared_seams_but_allow_staggered_outer_edges() {
        // Staggered dual-head: shorter left monitor (1000x700+0+0), taller right (1000x750+1000+150)
        let left = Area::new(0, 0, 1000, 700);
        let right = Area::new(1000, 150, 1000, 750);
        let screens = [left, right];

        // Straddling the shared seam inside the overlapping y range (200..548): no extents needed
        assert_eq!(
            overflow_extents_on(Area::new(860, 200, 275, 348), &screens),
            [0, 0, 0, 0]
        );
        // Crossing the shorter left monitor's bottom (700) into empty space: bottom extent applies
        assert_eq!(
            overflow_extents_on(Area::new(300, 500, 275, 348), &screens),
            [0, 0, 0, 148]
        );
        // Crossing the right monitor's outer right edge (2000): right extent applies
        assert_eq!(
            overflow_extents_on(Area::new(1860, 200, 275, 348), &screens),
            [0, 135, 0, 0]
        );
        // Crossing the right monitor's bottom (900): bottom extent applies
        assert_eq!(
            overflow_extents_on(Area::new(1300, 700, 275, 348), &screens),
            [0, 0, 0, 148]
        );
        // Stacked vertical monitors: straddling vertical seam sets no extents
        let top = Area::new(0, 0, 1000, 600);
        let bot = Area::new(0, 600, 1000, 600);
        assert_eq!(
            overflow_extents_on(Area::new(300, 450, 275, 348), &[top, bot]),
            [0, 0, 0, 0]
        );
        // Crossing bottom monitor's outer bottom (1200): bottom extent applies
        assert_eq!(
            overflow_extents_on(Area::new(300, 1000, 275, 348), &[top, bot]),
            [0, 0, 0, 148]
        );
    }
}

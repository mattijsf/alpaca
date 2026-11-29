// SPDX-License-Identifier: GPL-3.0-or-later

//! macOS: a window's pixels go into an `IOSurface` on a layer of the window's view. The
//! window server scales the layer by whole numbers with nearest pixels and converts its
//! colors, so every layout pixel is copied once, whatever the zoom and the screen. Menus are
//! the system's. Places are in points from the main screen's top left corner, y down, where
//! the system counts up from its bottom.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use alpaca_app::{Area, MenuItem, Picker};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationWillFinishLaunchingNotification,
    NSColor, NSControl, NSEvent, NSEventMask, NSEventModifierFlags, NSMenu, NSMenuItem,
    NSModalResponseOK, NSOpenPanel, NSResponder, NSSavePanel, NSScreen, NSTextField, NSView,
    NSWindow, NSWindowAnimationBehavior, NSWindowOrderingMode,
};
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSArray, NSNotification, NSNotificationCenter,
    NSPoint, NSString, NSUserDefaults, NSURL,
};
use objc2_io_surface::{
    kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth, IOSurfaceLockOptions, IOSurfaceRef,
};
use objc2_quartz_core::{kCAFilterNearest, kCAGravityResize, CALayer, CATransaction};
use winit::dpi::{LogicalPosition, LogicalSize, Position, Size};
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::Part;

/// A window, as the calls here take it: its view.
pub(crate) type Handle = usize;

/// BGRA, 8 bits each: `kCVPixelFormatType_32BGRA`.
const BGRA: i32 = i32::from_be_bytes(*b"BGRA");

/// A place on the desktop as winit takes it: in points here.
pub(crate) fn position(x: i32, y: i32) -> Position {
    LogicalPosition::new(x, y).into()
}

/// The pixels a point of the desktop is, on a screen that shows everything `scale` times as
/// large: a point here is the system's, of that many pixels.
pub(crate) fn density(scale: f64) -> f64 {
    scale
}

/// A size on the desktop as winit takes it: in points here.
pub(crate) fn size(w: i32, h: i32) -> Size {
    LogicalSize::new(w.max(1), h.max(1)).into()
}

/// The view of `window`, as a number.
pub(crate) fn handle(window: &Window) -> Handle {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::AppKit(h)) => h.ns_view.as_ptr() as usize,
        _ => 0,
    }
}

/// The view behind `handle`, which lives as long as its winit window.
fn view(handle: Handle) -> Option<Retained<NSView>> {
    // a handle is a live view's address or 0
    unsafe { Retained::retain(handle as *mut NSView) }
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("the shell runs on the main thread")
}

/// The top of the main screen, from its bottom: the desktop here counts down from it.
fn desktop_top(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm)
        .firstObject()
        .map_or(900.0, |screen| screen.frame().size.height)
}

/// The pixels of one window: two surfaces taken in turn, since the window server may still
/// read the one shown.
pub(crate) struct Surface {
    window: Rc<Window>,
    ns_window: Option<Retained<NSWindow>>,
    layer: Retained<CALayer>,
    surfaces: Vec<CFRetained<IOSurfaceRef>>,
    /// For each surface, the part of the picture it does not have yet: what changed while
    /// the other one was shown.
    behind: [Option<Part>; 2],
    shown: usize,
    /// The picture's size in layout pixels.
    size: (i32, i32),
    /// The window's size in points.
    points: (i32, i32),
    /// Whether the window has the system's shadow under it.
    shadow: bool,
}

impl Surface {
    /// Makes `window` clear where the skin draws nothing, with no shadow, never moved by the
    /// system, and gives its view a layer for the pixels.
    pub(crate) fn new(window: &Rc<Window>) -> Surface {
        let layer = CALayer::new();
        layer.setOpaque(false);
        // statics of the system's, always there
        unsafe {
            layer.setContentsGravity(kCAGravityResize);
            layer.setMagnificationFilter(kCAFilterNearest);
            layer.setMinificationFilter(kCAFilterNearest);
        }
        let view = view(handle(window));
        let ns_window = view.as_ref().and_then(|view| view.window());
        if let Some(view) = &view {
            view.setWantsLayer(true);
            if let Some(backing) = view.layer() {
                backing.addSublayer(&layer);
            }
        }
        if let Some(ns_window) = &ns_window {
            ns_window.setOpaque(false);
            ns_window.setBackgroundColor(Some(&NSColor::clearColor()));
            ns_window.setHasShadow(false);
            ns_window.setMovable(false);
            ns_window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        }
        Surface {
            window: window.clone(),
            ns_window,
            layer,
            surfaces: Vec::new(),
            behind: [None, None],
            shown: 0,
            size: (0, 0),
            points: (0, 0),
            shadow: false,
        }
    }

    /// Says whether the window has the system's shadow under it, around what it shows. Said
    /// before the window is first shown.
    pub(crate) fn set_shadow(&mut self, shadow: bool) {
        self.shadow = shadow;
        if let Some(ns_window) = &self.ns_window {
            ns_window.setHasShadow(shadow);
        }
    }

    /// Shows `pixels`, `w` by `h`, over all of `frame` on the desktop, `opacity` percent of it
    /// over what is behind: the window server makes them as large as the frame. Only
    /// `changed` is copied again when the size is the same as before; all of it with `None`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        pixels: &[u32],
        w: i32,
        h: i32,
        _zoom: i32,
        changed: Option<Part>,
        frame: Area,
        opacity: i32,
    ) {
        if w <= 0 || h <= 0 || pixels.len() < (w * h) as usize {
            return;
        }
        let whole = Part { x: 0, y: 0, w, h };
        let mut changed = changed.unwrap_or(whole);
        let sized = self.size != (w, h);
        if self.size != (w, h) || self.surfaces.len() < 2 {
            self.size = (w, h);
            self.surfaces = (0..2).filter_map(|_| surface(w, h)).collect();
            self.behind = [None, None];
            self.shown = 0;
            changed = whole;
        }
        if self.surfaces.len() < 2 {
            return;
        }
        // both surfaces fall behind by what changed; the one written now catches up
        for behind in &mut self.behind {
            *behind = Some(behind.map_or(changed, |b| b.union(changed)));
        }
        let next = 1 - self.shown;
        let part = self.behind[next].take().unwrap_or(whole).within(w, h);
        let surface = &self.surfaces[next];
        copy(surface, pixels, w, part);
        let points = (frame.w, frame.h);
        if points != self.points {
            self.points = points;
            let _ = self.window.request_inner_size(size(points.0, points.1));
        }
        CATransaction::begin();
        // a change of pixels shows at once, with no fade
        CATransaction::setDisableActions(true);
        self.layer.setFrame(CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(f64::from(points.0), f64::from(points.1)),
        ));
        // the layer shows the surface as it is
        unsafe {
            let contents: &AnyObject = &*std::ptr::from_ref::<IOSurfaceRef>(surface).cast();
            self.layer.setContents(Some(contents));
        }
        CATransaction::commit();
        self.shown = next;
        // the shadow goes round what the window shows now
        if let (true, true, Some(ns_window)) = (self.shadow, sized, &self.ns_window) {
            ns_window.invalidateShadow();
        }
        self.update(frame, opacity);
    }

    /// Puts the window at `frame`'s corner, `opacity` percent of it over what is behind.
    pub(crate) fn update(&self, frame: Area, opacity: i32) {
        self.place(frame);
        if let Some(ns_window) = &self.ns_window {
            ns_window.setAlphaValue(f64::from(opacity.clamp(0, 100)) / 100.0);
        }
    }

    /// Moves the window to `frame`'s corner; its size comes with its pixels.
    pub(crate) fn place(&self, frame: Area) {
        self.window.set_outer_position(position(frame.x, frame.y));
    }
}

impl Drop for Surface {
    /// A window that goes takes none of the others with it.
    fn drop(&mut self) {
        let Some(window) = &self.ns_window else {
            return;
        };
        if let Some(children) = window.childWindows() {
            for child in children {
                window.removeChildWindow(&child);
            }
        }
        if let Some(parent) = window.parentWindow() {
            parent.removeChildWindow(window);
        }
    }
}

/// A surface of `w` by `h` pixels, BGRA, tagged sRGB: the skin's colors are sRGB, and said
/// once, the window server converts them for the screen.
fn surface(w: i32, h: i32) -> Option<CFRetained<IOSurfaceRef>> {
    let numbers = [w, h, 4, BGRA].map(CFNumber::new_i32);
    // statics of the system's, always there
    let keys: [&CFString; 4] = unsafe {
        [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ]
    };
    let values: Vec<&CFNumber> = numbers.iter().map(|n| &**n).collect();
    let properties = CFDictionary::<CFString, CFNumber>::from_slices(&keys, &values);
    let surface = unsafe { IOSurfaceRef::new(properties.as_opaque()) }?;
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
    if let Some(list) = space.and_then(|space| space.property_list()) {
        let value: &CFType = &list;
        unsafe { surface.set_value(kIOSurfaceColorSpace, value) };
    }
    Some(surface)
}

/// Copies the part `part` of `pixels`, `w` a row, into `surface`.
fn copy(surface: &IOSurfaceRef, pixels: &[u32], w: i32, part: Part) {
    if part.w <= 0 || part.h <= 0 {
        return;
    }
    let (w, left, columns) = (w as usize, part.x as usize, part.w as usize);
    unsafe {
        surface.lock(IOSurfaceLockOptions(0), std::ptr::null_mut());
        let row_bytes = surface.bytes_per_row();
        let base = surface.base_address().as_ptr().cast::<u8>();
        for row in part.y as usize..(part.y + part.h) as usize {
            let from = pixels.as_ptr().add(row * w + left).cast::<u8>();
            // the part lies within both: `Part::within` cut it to the picture
            std::ptr::copy_nonoverlapping(from, base.add(row * row_bytes + left * 4), columns * 4);
        }
        surface.unlock(IOSurfaceLockOptions(0), std::ptr::null_mut());
    }
}

/// Puts the windows in this order, the first at the bottom. While the app has the keys they
/// go to the one on top.
pub(crate) fn order(bottom_to_top: &[Handle]) {
    let windows = bottom_to_top
        .iter()
        .filter_map(|handle| view(*handle).and_then(|view| view.window()));
    let mut top = None;
    for window in windows {
        window.orderFront(None);
        top = Some(window);
    }
    if let Some(top) = top {
        if NSApplication::sharedApplication(main_thread()).isActive() {
            top.makeKeyWindow();
        }
    }
}

/// Shows a window that only shows, as a tooltip does: in front, with the keys left where
/// they are, and the mouse going to what is under it.
pub(crate) fn show_passive(window: &Window) {
    let _ = window.set_cursor_hittest(false);
    if let Some(ns_window) = view(handle(window)).and_then(|view| view.window()) {
        ns_window.orderFront(None);
    }
}

/// Takes the window `other` into the group around `main`: the system then shows the player
/// as one in Mission Control, brings its windows forward together, and moves the others
/// along when the main one moves. `other` must be in sight: joining shows it.
pub(crate) fn hold(main: Handle, other: Handle) {
    let window = |handle| view(handle).and_then(|view| view.window());
    let (Some(main), Some(other)) = (window(main), window(other)) else {
        return;
    };
    if other.parentWindow().as_deref() != Some(&*main) {
        // both are live windows of this app
        unsafe { main.addChildWindow_ordered(&other, NSWindowOrderingMode::Above) };
    }
}

/// Lets `other` go from the group around `main`, so it stays where it is when `main` moves.
pub(crate) fn let_go(main: Handle, other: Handle) {
    let window = |handle| view(handle).and_then(|view| view.window());
    if let (Some(main), Some(other)) = (window(main), window(other)) {
        if other.parentWindow().as_deref() == Some(&*main) {
            main.removeChildWindow(&other);
        }
    }
}

/// Makes a window OpenGL draws in a pixel for each point, which is what a Milkdrop preset
/// costs least at: it fills every pixel many times over.
pub(crate) fn plain_pixels(window: &Window) {
    if let Some(view) = view(handle(window)) {
        #[expect(deprecated, reason = "OpenGL on the Mac is deprecated as a whole")]
        view.setWantsBestResolutionOpenGLSurface(false);
    }
}

/// The size OpenGL draws at in `window`, in pixels: its points, see [`plain_pixels`].
pub(crate) fn gl_size(window: &Window) -> (u32, u32) {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    (size.width.round() as u32, size.height.round() as u32)
}

/// Shows `opacity` percent of a window OpenGL draws in over what is behind it, as the
/// skin's window under it does.
pub(crate) fn fade(window: &Window, opacity: i32) {
    if let Some(ns_window) = view(handle(window)).and_then(|view| view.window()) {
        ns_window.setAlphaValue(f64::from(opacity.clamp(0, 100)) / 100.0);
    }
}

/// Shows a window OpenGL draws in over one of the skin's: without the keys, and the mouse
/// goes to the skin's window under it.
pub(crate) fn show_over(window: &Window) {
    show_passive(window);
}

/// What a window that only shows, as a tooltip does, is made with: nothing more here.
pub(crate) fn passive(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// What a window OpenGL draws in over a part of `host` is made with: its place on the
/// desktop. It joins `host` once it shows ([`hold`]).
pub(crate) fn over(
    attributes: WindowAttributes,
    _host: &Window,
    frame: Area,
    inside: (i32, i32),
) -> WindowAttributes {
    attributes.with_position(over_place(frame, inside))
}

/// Where such a window goes: `frame` on the desktop.
pub(crate) fn over_place(frame: Area, _inside: (i32, i32)) -> Position {
    position(frame.x, frame.y)
}

/// Says what the app's own menus look like: nothing here, where the system draws the
/// menus.
pub(crate) fn look(_resources: &std::path::Path, _scale: f64, _dark: bool) {}

/// Gives the keys to `window` and leaves the windows in their order.
pub(crate) fn give_keys(window: &Window) {
    if let Some(ns_window) = view(handle(window)).and_then(|view| view.window()) {
        ns_window.makeKeyWindow();
    }
}

thread_local! {
    /// What watches for the system's key for the next window, kept for as long as the app runs.
    static CYCLE_MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Takes Command and backtick, the system's key for an app's next window, and with Shift
/// its way back: `pressed` is called with whether it goes back. The system's cycling leaves
/// out a window that belongs to another's group, and the skin's windows are one group, so
/// the app goes through them itself.
pub(crate) fn take_cycle_key(pressed: Box<dyn Fn(bool)>) {
    /// The key left of 1 on a keyboard laid out as in the United States.
    const GRAVE: u16 = 50;
    let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| {
        // SAFETY: the system hands a live event for the length of the call
        let key = unsafe { event.as_ref() };
        let held = key.modifierFlags()
            & (NSEventModifierFlags::Command
                | NSEventModifierFlags::Control
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Shift);
        let back = NSEventModifierFlags::Command | NSEventModifierFlags::Shift;
        if key.keyCode() == GRAVE && (held == NSEventModifierFlags::Command || held == back) {
            pressed(held == back);
            return std::ptr::null_mut();
        }
        event.as_ptr()
    });
    // SAFETY: the handler gives back the event it was handed or none, and is called on the
    // main thread, where it was made
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
    CYCLE_MONITOR.with(|kept| *kept.borrow_mut() = monitor);
}

/// Takes the app's windows out of sight, as the system's Hide does.
pub(crate) fn hide(_main: &Window) {
    NSApplication::sharedApplication(main_thread()).hide(None);
}

/// Shows who made the app.
pub(crate) fn about() {
    NSApplication::sharedApplication(main_thread()).orderFrontStandardAboutPanel(None);
}

/// The program that opens a file with what the system opens it with, and the one that shows
/// a file in its folder, each with what goes before the file.
pub(crate) const OPEN: (&str, &[&str]) = ("open", &[]);
/// See [`OPEN`].
pub(crate) const REVEAL: (&str, &[&str]) = ("open", &["-R"]);

/// The part of each screen the windows move on, less the menu bar and the Dock, in whole
/// points inside it: the main screen first, the one with the menu bar.
pub(crate) fn screens(_event_loop: &ActiveEventLoop) -> Vec<Area> {
    let mtm = main_thread();
    let top = desktop_top(mtm);
    NSScreen::screens(mtm)
        .iter()
        .map(|screen| {
            let f = screen.visibleFrame();
            let (left, upper) = (f.origin.x.ceil(), (top - f.origin.y - f.size.height).ceil());
            let (right, lower) = (
                (f.origin.x + f.size.width).floor(),
                (top - f.origin.y).floor(),
            );
            Area::new(
                left as i32,
                upper as i32,
                (right - left) as i32,
                (lower - upper) as i32,
            )
        })
        .collect()
}

/// Where the mouse is on the desktop.
// an Option as on the systems that cannot always say
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn cursor() -> Option<(i32, i32)> {
    let at = NSEvent::mouseLocation();
    let top = desktop_top(main_thread());
    Some((at.x.floor() as i32, (top - at.y).floor() as i32))
}

/// How soon and how near a second press is to make a double click.
pub(crate) fn double_click() -> (Duration, i32) {
    (Duration::from_secs_f64(NSEvent::doubleClickInterval()), 4)
}

/// Told the number of an item picked from the menu bar.
type Picked = Box<dyn Fn(i32)>;

thread_local! {
    /// What the item picked from a popup menu carries, while one is open.
    static PICKED: Cell<Option<i32>> = const { Cell::new(None) };
    /// Set while a popup menu is open: a pick is its answer, not the menu bar's.
    static IN_POPUP: Cell<bool> = const { Cell::new(false) };
    /// Told the number of an item picked from the menu bar.
    static BAR: RefCell<Option<Picked>> = const { RefCell::new(None) };
    /// The one object every menu item sends its pick to.
    static TARGET: Retained<MenuTarget> = MenuTarget::new(main_thread());
}

define_class!(
    // every menu item sends its pick here
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AlpacaMenuTarget"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(pick:))]
        fn pick(&self, item: &NSMenuItem) {
            let id = item.tag() as i32;
            if IN_POPUP.get() {
                PICKED.set(Some(id));
            } else {
                BAR.with_borrow(|bar| {
                    if let Some(tell) = bar {
                        tell(id);
                    }
                });
            }
        }
    }
);

define_class!(
    // a field to type in whose editing keys are its own. The menu bar has Command-X, C, V, A
    // and Z for the player, as Winamp has those letters, and no Edit menu: without this a
    // paste into the field would stop the song
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AlpacaEditField"]
    struct EditField;

    impl EditField {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let held = event
                .modifierFlags()
                .intersection(NSEventModifierFlags::DeviceIndependentFlagsMask);
            let key = event
                .charactersIgnoringModifiers()
                .map(|key| key.to_string().to_lowercase());
            let edit = match (held == NSEventModifierFlags::Command, key.as_deref()) {
                (true, Some("x")) => Some(sel!(cut:)),
                (true, Some("c")) => Some(sel!(copy:)),
                (true, Some("v")) => Some(sel!(paste:)),
                (true, Some("a")) => Some(sel!(selectAll:)),
                (true, Some("z")) => Some(sel!(undo:)),
                _ => None,
            };
            match edit {
                // to whatever edits the text now: the window's editor for this field
                Some(edit) => {
                    let app = NSApplication::sharedApplication(self.mtm());
                    unsafe { app.sendAction_to_from(edit, None, Some(self)) }
                }
                None => unsafe { msg_send![super(self), performKeyEquivalent: event] },
            }
        }
    }
);

impl EditField {
    fn new(mtm: MainThreadMarker, frame: CGRect) -> Retained<Self> {
        unsafe { msg_send![mtm.alloc::<EditField>(), initWithFrame: frame] }
    }
}

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>();
        unsafe { msg_send![this, init] }
    }
}

/// The key of a menu item as the system takes it: the key, and what is held with it. In the
/// menu bar a key goes with the command key, and with Shift when it says `shift+`. In a
/// popup it is spelled out whole, as Winamp has it, and only shown beside its item.
fn key_equivalent(key: &str, bar: bool) -> (String, NSEventModifierFlags) {
    let mut held = NSEventModifierFlags::empty();
    let Some(last) = key.rsplit('+').next().filter(|last| !last.is_empty()) else {
        return (String::new(), held);
    };
    if bar {
        held |= NSEventModifierFlags::Command;
        if key.starts_with("shift+") {
            held |= NSEventModifierFlags::Shift;
        }
        return (last.to_string(), held);
    }
    for part in key.split('+') {
        held |= match part {
            "ctrl" => NSEventModifierFlags::Control,
            "alt" => NSEventModifierFlags::Option,
            "shift" => NSEventModifierFlags::Shift,
            _ => NSEventModifierFlags::empty(),
        };
    }
    // the keys with no letter, as the system numbers them
    let function = |n: u32| char::from_u32(0xF703 + n).map(String::from);
    let shown = match last {
        "up" => Some("\u{F700}".to_string()),
        "down" => Some("\u{F701}".into()),
        "left" => Some("\u{F702}".into()),
        "right" => Some("\u{F703}".into()),
        "delete" => Some("\u{8}".into()),
        "return" => Some("\r".into()),
        one if one.chars().count() == 1 => Some(one.to_string()),
        pad if pad.len() == 4 && pad.starts_with("num") => Some(pad[3..].to_string()),
        f if f.starts_with('f') => f[1..].parse().ok().and_then(function),
        _ => None,
    };
    (shown.unwrap_or_default(), held)
}

/// A menu of the system's from `items`, for the menu bar or as a popup. An item carries its
/// number as its tag.
fn menu(mtm: MainThreadMarker, title: &str, items: &[MenuItem], bar: bool) -> Retained<NSMenu> {
    let made = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(title));
    made.setAutoenablesItems(false);
    for item in items {
        match item {
            MenuItem::Command {
                id,
                text,
                key,
                checked,
                enabled,
            } => {
                let (letter, held) = key_equivalent(key, bar);
                let entry = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        mtm.alloc(),
                        &NSString::from_str(text),
                        Some(sel!(pick:)),
                        &NSString::from_str(&letter),
                    )
                };
                entry.setKeyEquivalentModifierMask(held);
                entry.setTag(*id as isize);
                entry.setState(isize::from(*checked));
                entry.setEnabled(*enabled);
                TARGET.with(|target| unsafe { entry.setTarget(Some(target)) });
                made.addItem(&entry);
            }
            MenuItem::Separator => made.addItem(&NSMenuItem::separatorItem(mtm)),
            MenuItem::Sub { text, items } => {
                let entry = NSMenuItem::new(mtm);
                entry.setTitle(&NSString::from_str(text));
                entry.setSubmenu(Some(&menu(mtm, text, items, bar)));
                made.addItem(&entry);
            }
        }
    }
    made
}

/// Shows `items` as a popup menu at `at` on the desktop, or at the mouse, and gives the
/// number picked: 0 for none. It returns when the menu is gone.
pub(crate) fn popup(items: &[MenuItem], at: Option<(i32, i32)>, _owner: Handle) -> i32 {
    let mtm = main_thread();
    if items.is_empty() {
        return 0;
    }
    let made = menu(mtm, "", items, false);
    let at = match at {
        Some((x, y)) => NSPoint::new(f64::from(x), desktop_top(mtm) - f64::from(y)),
        None => NSEvent::mouseLocation(),
    };
    PICKED.set(None);
    IN_POPUP.set(true);
    made.popUpMenuPositioningItem_atLocation_inView(None, at, None);
    IN_POPUP.set(false);
    PICKED.take().unwrap_or(0)
}

/// What is set before the app starts. The system puts "Enter Full Screen" into a menu called
/// View unless told not to before then: a skin's windows have no full screen.
pub(crate) fn prepare() {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(false, &NSString::from_str("NSFullScreenMenuItemEverywhere"));
}

thread_local! {
    /// What the system asked the app to open and the shell has not taken yet.
    static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Told when something joins [`OPENED`].
    static ON_OPENED: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    /// The object the system's event is sent to, kept for as long as the app runs.
    static OPEN_TARGET: RefCell<Option<Retained<OpenTarget>>> = const { RefCell::new(None) };
}

define_class!(
    // the system's "open documents" event comes here: files from Finder, the Dock or
    // `open -a`, at the start and later. winit's app delegate takes none
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AlpacaOpenTarget"]
    struct OpenTarget;

    impl OpenTarget {
        // the app is about to finish its start: from now the event is this object's. The
        // app takes the event for itself earlier in its start, and hands it out right after
        #[unsafe(method(launching:))]
        fn launching(&self, _note: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            unsafe {
                let _: () = msg_send![
                    &*manager,
                    setEventHandler: self,
                    andSelector: sel!(open:reply:),
                    forEventClass: CORE_EVENTS,
                    andEventID: OPEN_DOCUMENTS,
                ];
            }
        }

        #[unsafe(method(open:reply:))]
        fn open(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            // asked by name: the typed calls need the system's whole event framework
            let list: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
            let Some(list) = list else {
                return;
            };
            let count: isize = unsafe { msg_send![&*list, numberOfItems] };
            // the event's items count from one
            let files: Vec<String> = (1..=count)
                .filter_map(|at| {
                    let item: Option<Retained<NSAppleEventDescriptor>> =
                        unsafe { msg_send![&*list, descriptorAtIndex: at] };
                    let url: Option<Retained<NSURL>> =
                        unsafe { msg_send![&*item?, fileURLValue] };
                    url?.path()
                })
                .map(|path| path.to_string())
                .collect();
            OPENED.with_borrow_mut(|opened| opened.extend(files));
            ON_OPENED.with_borrow(|tell| {
                if let Some(tell) = tell {
                    tell();
                }
            });
        }
    }
);

/// The four letters of the "open documents" event, its class and its list of files, as the
/// system numbers them: `aevt`, `odoc` and `----`.
const CORE_EVENTS: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

/// Has the system hand over the files it asks the app to open, at the start and later, and
/// calls `opened` each time some came ([`take_opened`] gives them). To be called before the
/// event loop runs, so that a start with files is not missed.
pub(crate) fn accept_files(opened: Box<dyn Fn()>) {
    ON_OPENED.set(Some(opened));
    let target: Retained<OpenTarget> =
        unsafe { msg_send![main_thread().alloc::<OpenTarget>(), init] };
    unsafe {
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &target,
            sel!(launching:),
            Some(NSApplicationWillFinishLaunchingNotification),
            None,
        );
    }
    // the manager does not keep its target alive
    OPEN_TARGET.set(Some(target));
}

/// The files the system asked the app to open since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    OPENED.take()
}

/// Makes `items` the menu bar: its top level is the bar's menus. `picked` is told the number
/// of an item when the listener picks one, by the mouse or by its key.
pub(crate) fn menu_bar(items: &[MenuItem], picked: Picked) {
    let mtm = main_thread();
    BAR.set(Some(picked));
    let bar = menu(mtm, "", items, true);
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
}

/// Tells the listener something: `title`, and `text` under it.
pub(crate) fn info(title: &str, text: &str) {
    let alert = NSAlert::new(main_thread());
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    alert.runModal();
}

/// Lets the listener pick what `picker` asks for, with the system's panel for it, and gives
/// what they picked: paths, or the text typed; nothing when they picked nothing.
pub(crate) fn ask(picker: &Picker, _owner: Handle) -> Vec<String> {
    let mtm = main_thread();
    let text = NSString::from_str;
    let endings = |endings: &[&str]| {
        let all: Vec<Retained<NSString>> = endings.iter().map(|e| text(e)).collect();
        NSArray::from_retained_slice(&all)
    };
    let path = |url: Retained<NSURL>| url.path().map(|p| p.to_string());
    match *picker {
        Picker::Open {
            files,
            folders,
            many,
            endings: allowed,
            title,
        } => {
            let panel = NSOpenPanel::openPanel(mtm);
            panel.setCanChooseFiles(files);
            panel.setCanChooseDirectories(folders);
            panel.setAllowsMultipleSelection(many);
            panel.setMessage(Some(&text(title)));
            if files && !allowed.is_empty() {
                // by endings, as the app knows its files, not by the system's types
                #[allow(deprecated)]
                panel.setAllowedFileTypes(Some(&endings(allowed)));
            }
            if panel.runModal() != NSModalResponseOK {
                return Vec::new();
            }
            panel.URLs().into_iter().filter_map(path).collect()
        }
        Picker::Save {
            ending,
            name,
            title,
        } => {
            let panel = NSSavePanel::savePanel(mtm);
            panel.setMessage(Some(&text(title)));
            panel.setNameFieldStringValue(&text(name));
            #[allow(deprecated)]
            panel.setAllowedFileTypes(Some(&endings(&[ending])));
            if panel.runModal() != NSModalResponseOK {
                return Vec::new();
            }
            panel.URL().and_then(path).into_iter().collect()
        }
        Picker::Text {
            title,
            hint,
            placeholder,
            done,
        } => {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&text(title));
            alert.setInformativeText(&text(hint));
            let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(360.0, 24.0));
            let field = EditField::new(mtm, frame);
            field.setPlaceholderString(Some(&text(placeholder)));
            alert.setAccessoryView(Some(&field));
            alert.addButtonWithTitle(&text(done));
            alert.addButtonWithTitle(&text("Cancel"));
            alert.window().setInitialFirstResponder(Some(&field));
            if alert.runModal() != NSAlertFirstButtonReturn {
                return Vec::new();
            }
            let typed = field.stringValue().to_string();
            if typed.trim().is_empty() {
                Vec::new()
            } else {
                vec![typed]
            }
        }
    }
}

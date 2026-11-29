// SPDX-License-Identifier: GPL-3.0-or-later

//! The Mac's menus: the menu bar and the popups, built from the app's items as `NSMenu`s.

use std::cell::{Cell, RefCell};

use alpaca_app::MenuItem;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{NSPoint, NSString};

use super::{desktop_top, main_thread, Handle};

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

/// Makes `items` the menu bar: its top level is the bar's menus. `picked` is told the number
/// of an item when the listener picks one, by the mouse or by its key.
pub(crate) fn menu_bar(items: &[MenuItem], picked: Picked) {
    let mtm = main_thread();
    BAR.set(Some(picked));
    let bar = menu(mtm, "", items, true);
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
}

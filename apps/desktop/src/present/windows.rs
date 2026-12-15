// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows: each of the skin's windows is a layered window (`WS_EX_LAYERED`) whose pixels go
//! to the system with `UpdateLayeredWindow`. It takes the core's pixels as they are, BGRA in
//! memory with the color multiplied by the alpha, shows what is behind through the clear
//! parts, and sends a click on a clear pixel to the window under it.

use std::ffi::c_void;
use std::time::Duration;

use alpaca_app::{Area, MenuItem, Picker};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors,
    GetDC, GetMonitorInfoW, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HMONITOR, MONITORINFO,
    SRCCOPY,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW,
    MessageBoxW, PostMessageW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, TrackPopupMenu, UpdateLayeredWindow, GWL_EXSTYLE, HMENU, HWND_TOP, LWA_ALPHA,
    MB_OK, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MONITORINFOF_PRIMARY,
    SM_CXDOUBLECLK, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, ULW_ALPHA, WM_NULL, WS_EX_LAYERED,
};
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::{key_label, over_place, scale, Part};

/// `CF_UNICODETEXT`: text on the clipboard, as the system's own letters.
const UNICODE_TEXT: u32 = 13;

/// If another Alpaca instance is already running for this user, forwards `args` over a local
/// named pipe and returns `true` so this process exits immediately.
pub(crate) fn handoff(args: &[String]) -> bool {
    super::windows_ipc::handoff(args)
}

/// Starts listening on the single-instance named pipe so Explorer file opens reach the running
/// Alpaca instance.
pub(crate) fn accept_files(opened: Box<dyn Fn() + Send>) {
    super::windows_ipc::accept_files(opened);
}

/// The files forwarded from another Alpaca instance since the last call.
pub(crate) fn take_opened() -> Vec<String> {
    super::windows_ipc::take_opened()
}
/// A window's handle, as the system's calls take it.
pub(crate) type Handle = isize;

/// The system's handle of `window`.
pub(crate) fn handle(window: &Window) -> Handle {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn hwnd(handle: Handle) -> HWND {
    handle as HWND
}

/// The pixels of one window and the bitmap the system takes them from.
pub(crate) struct Surface {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    /// The bitmap's size in pixels: the window's, `zoom` times as large.
    size: (i32, i32),
}

impl Surface {
    /// Makes `window` a layered window, to be shown with [`Surface::show`]. It stays out of
    /// sight until then.
    pub(crate) fn new(window: &Window) -> Surface {
        let hwnd = hwnd(handle(window));
        layered(hwnd);
        Surface {
            hwnd,
            dc: unsafe { CreateCompatibleDC(std::ptr::null_mut()) },
            bitmap: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            size: (0, 0),
        }
    }

    /// Creates a non-layered GDI surface for CPU-rendered visualizers (AVS).
    pub(crate) fn new_vis(window: &Window) -> Surface {
        let hwnd = hwnd(handle(window));
        Surface {
            hwnd,
            dc: unsafe { CreateCompatibleDC(std::ptr::null_mut()) },
            bitmap: std::ptr::null_mut(),
            bits: std::ptr::null_mut(),
            size: (0, 0),
        }
    }

    /// Blits `pixels` (`w` by `h`, `0xAARRGGBB`) into the window client area without moving or
    /// resizing the window.
    pub(crate) fn present_vis(&mut self, pixels: &[u32], w: i32, h: i32) {
        if w <= 0 || h <= 0 || pixels.len() < (w * h) as usize {
            return;
        }
        let size = (w, h);
        if size != self.size || self.bits.is_null() {
            self.resize(size);
        }
        if self.bits.is_null() {
            return;
        }
        let dst =
            unsafe { std::slice::from_raw_parts_mut(self.bits, (size.0 * size.1).max(0) as usize) };
        dst.copy_from_slice(&pixels[..(size.0 * size.1) as usize]);
        unsafe {
            let screen = GetDC(self.hwnd);
            if !screen.is_null() {
                BitBlt(screen, 0, 0, w, h, self.dc, 0, 0, SRCCOPY);
                ReleaseDC(self.hwnd, screen);
            }
        }
    }

    /// Shows `pixels`, `w` by `h`, `zoom` times as large at `frame` on the desktop, `opacity`
    /// percent of it over what is behind. Only `changed` is copied again when the size is
    /// the same as before; all of it with `None`.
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
        let part = if size == self.size && !self.bits.is_null() {
            changed.unwrap_or(whole)
        } else {
            self.resize(size);
            whole
        };
        if self.bits.is_null() {
            return;
        }
        // the bitmap is the DIB section's memory, which lives until the bitmap is deleted
        let dst =
            unsafe { std::slice::from_raw_parts_mut(self.bits, (size.0 * size.1).max(0) as usize) };
        scale(pixels, w, dst, zoom, part);
        self.update(frame, opacity);
    }

    /// Gives the system the bitmap as it is, at `frame` and `opacity` percent.
    pub(crate) fn update(&self, frame: Area, opacity: i32) {
        if self.bits.is_null() {
            return;
        }
        layered(self.hwnd);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0, 100) * 255 / 100) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let at = POINT {
            x: frame.x,
            y: frame.y,
        };
        let size = SIZE {
            cx: self.size.0,
            cy: self.size.1,
        };
        let from = POINT { x: 0, y: 0 };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                std::ptr::null_mut(),
                &raw const at,
                &raw const size,
                self.dc,
                &raw const from,
                0,
                &raw const blend,
                ULW_ALPHA,
            );
        }
    }

    /// Moves the window to `frame`'s corner; its size comes with its pixels.
    pub(crate) fn place(&self, frame: Area) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                frame.x,
                frame.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn resize(&mut self, size: (i32, i32)) {
        self.free_bitmap();
        self.size = size;
        if size.0 <= 0 || size.1 <= 0 {
            return;
        }
        // the window takes its new size through the system's usual path first: a layered
        // window grown by UpdateLayeredWindow alone kept showing only its first size
        unsafe {
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                0,
                0,
                size.0,
                size.1,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // rows top first, as the core has them
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [unsafe { std::mem::zeroed() }],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(
                self.dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                return;
            }
            SelectObject(self.dc, bitmap);
            self.bitmap = bitmap;
            self.bits = bits.cast();
        }
    }

    fn free_bitmap(&mut self) {
        if !self.bitmap.is_null() {
            unsafe { DeleteObject(self.bitmap) };
        }
        self.bitmap = std::ptr::null_mut();
        self.bits = std::ptr::null_mut();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.free_bitmap();
        unsafe { DeleteDC(self.dc) };
    }
}

/// Makes `hwnd` a layered window, again when it was one before. winit writes a window's
/// extended style anew whenever it changes one of its own flags (shown, on top, minimized),
/// which takes the layered style away and with it what the window showed.
fn layered(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & WS_EX_LAYERED as isize == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
        }
    }
}

/// Puts the windows in this order, the first at the bottom, without taking the focus.
pub(crate) fn order(bottom_to_top: &[Handle]) {
    for handle in bottom_to_top {
        unsafe {
            SetWindowPos(
                hwnd(*handle),
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

/// The part of each screen the windows move on, less the taskbar, on the desktop: the main
/// screen first. Windows counts the desktop from the main screen's top left, y down, which
/// is the core's space as it is.
pub(crate) fn screens(_event_loop: &ActiveEventLoop) -> Vec<Area> {
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let found = unsafe { &mut *(data as *mut Vec<(bool, Area)>) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &raw mut info) } != 0 {
            let r = info.rcWork;
            let main = info.dwFlags & MONITORINFOF_PRIMARY != 0;
            found.push((
                main,
                Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
            ));
        }
        1
    }
    let mut found: Vec<(bool, Area)> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(each),
            &raw mut found as LPARAM,
        );
    }
    // the main screen first
    found.sort_by_key(|(main, _)| !*main);
    found.into_iter().map(|(_, area)| area).collect()
}

/// Where the mouse is on the desktop.
pub(crate) fn cursor() -> Option<(i32, i32)> {
    let mut at = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&raw mut at) } != 0).then_some((at.x, at.y))
}

/// How soon and how near a second press is to make a double click.
pub(crate) fn double_click() -> (Duration, i32) {
    let ms = unsafe { GetDoubleClickTime() };
    let reach = unsafe { GetSystemMetrics(SM_CXDOUBLECLK) } / 2;
    (Duration::from_millis(u64::from(ms)), reach.max(1))
}

/// Shows `items` as a popup menu at `at` on the desktop, or at the mouse, for the window
/// `owner`, and gives the number picked: 0 for none. It returns when the menu is gone.
pub(crate) fn popup(items: &[MenuItem], at: Option<(i32, i32)>, owner: Handle) -> i32 {
    fn fill(menu: HMENU, items: &[MenuItem]) {
        for item in items {
            match item {
                MenuItem::Command {
                    id,
                    text,
                    key,
                    checked,
                    enabled,
                } => {
                    let mut flags = MF_STRING;
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    if !*enabled {
                        flags |= MF_GRAYED;
                    }
                    // a & in the text would mark the next letter as the item's key; what
                    // follows a tab shows at the right, as a key does
                    let mut text = text.replace('&', "&&");
                    if !key.is_empty() {
                        text = format!("{text}\t{}", key_label(key));
                    }
                    let text = wide(&text);
                    unsafe { AppendMenuW(menu, flags, *id as usize, text.as_ptr()) };
                }
                MenuItem::Separator => unsafe {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                },
                MenuItem::Sub { text, items } => {
                    let sub = unsafe { CreatePopupMenu() };
                    fill(sub, items);
                    let text = wide(&text.replace('&', "&&"));
                    unsafe { AppendMenuW(menu, MF_STRING | MF_POPUP, sub as usize, text.as_ptr()) };
                }
            }
        }
    }
    let Some((x, y)) = at.or_else(cursor) else {
        return 0;
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        fill(menu, items);
        let owner = hwnd(owner);
        // a popup menu closes as it should only when its window is the one in front
        SetForegroundWindow(owner);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            owner,
            std::ptr::null(),
        );
        PostMessageW(owner, WM_NULL, 0, 0);
        // the submenus go with it
        DestroyMenu(menu);
        picked
    }
}

/// Tells the listener something: `title`, and `text` under it.
pub(crate) fn info(title: &str, text: &str) {
    // a box with no text of its own says its title as the text
    let (title, text) = if text.is_empty() {
        ("Alpaca", title)
    } else {
        (title, text)
    };
    let (title, text) = (wide(title), wide(text));
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK);
    }
}

/// `text` as the system takes it: UTF-16 with a zero after it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The text in `buffer` up to its first zero.
fn narrow(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Lets the listener pick what `picker` asks for, with the system's panel for it, and gives
/// `done` what they picked once the panel is gone: paths; nothing when they picked nothing.
/// The panel here waits for its answer before this returns.
pub(crate) fn ask(picker: &Picker, owner: Handle, done: Box<dyn FnOnce(Vec<String>)>) {
    done(pick(picker, owner));
}

/// What the listener picks in the system's panel for `picker`. A panel for files here cannot
/// also pick folders, so songs are picked as files.
fn pick(picker: &Picker, owner: Handle) -> Vec<String> {
    match *picker {
        Picker::Open {
            files: true,
            many,
            endings,
            title,
            ..
        } => files(owner, title, endings, many, None),
        Picker::Open { title, .. } => folder(owner, title).into_iter().collect(),
        Picker::Save {
            ending,
            name,
            title,
        } => files(owner, title, &[ending], false, Some(name)),
    }
}

/// The system's panel for files to open, or with `save` a file to write, which starts with
/// that name. The files have one of `endings`; with none, any file.
fn files(
    owner: Handle,
    title: &str,
    endings: &[&str],
    many: bool,
    save: Option<&str>,
) -> Vec<String> {
    // the filter: a name and its patterns, each with a zero after it, and one more at the end
    let patterns: Vec<String> = endings.iter().map(|e| format!("*.{e}")).collect();
    let mut filter: Vec<u16> = Vec::new();
    if !patterns.is_empty() {
        filter.extend(wide(&patterns.join(", ")));
        filter.extend(wide(&patterns.join(";")));
    }
    filter.extend(wide("All files"));
    filter.extend(wide("*.*"));
    filter.push(0);
    let title = wide(title);
    let ending = wide(endings.first().copied().unwrap_or(""));
    // room for many paths: the folder, then each name
    let mut buffer = vec![0u16; 64 * 1024];
    if let Some(name) = save {
        for (to, from) in buffer.iter_mut().zip(name.encode_utf16()) {
            *to = from;
        }
    }
    let mut asked: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    asked.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    asked.hwndOwner = hwnd(owner);
    asked.lpstrFilter = filter.as_ptr();
    asked.lpstrFile = buffer.as_mut_ptr();
    asked.nMaxFile = buffer.len() as u32;
    asked.lpstrTitle = title.as_ptr();
    asked.lpstrDefExt = ending.as_ptr();
    asked.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    let picked = if save.is_some() {
        asked.Flags |= OFN_OVERWRITEPROMPT;
        unsafe { GetSaveFileNameW(&raw mut asked) }
    } else {
        asked.Flags |= OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
        if many {
            asked.Flags |= OFN_ALLOWMULTISELECT;
        }
        unsafe { GetOpenFileNameW(&raw mut asked) }
    };
    if picked == 0 {
        return Vec::new();
    }
    // one file is its whole path; several are their folder and then each name
    let parts: Vec<String> = buffer
        .split(|c| *c == 0)
        .take_while(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect();
    match parts.as_slice() {
        [] => Vec::new(),
        [one] => vec![one.clone()],
        [folder, names @ ..] => names
            .iter()
            .map(|name| format!("{}\\{name}", folder.trim_end_matches('\\')))
            .collect(),
    }
}

/// The system's panel for a folder.
fn folder(owner: Handle, title: &str) -> Option<String> {
    let title = wide(title);
    let mut asked: BROWSEINFOW = unsafe { std::mem::zeroed() };
    asked.hwndOwner = hwnd(owner);
    asked.lpszTitle = title.as_ptr();
    asked.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let picked = unsafe { SHBrowseForFolderW(&raw const asked) };
    if picked.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let found = unsafe { SHGetPathFromIDListW(picked, path.as_mut_ptr()) };
    unsafe { CoTaskMemFree(picked.cast()) };
    (found != 0).then(|| narrow(&path))
}

/// The program that opens a file with what the system opens it with, and the one that shows
/// a file in its folder, each with what goes before the file.
pub(crate) const OPEN: (&str, &[&str]) = ("explorer", &[]);
/// See [`OPEN`].
pub(crate) const REVEAL: (&str, &[&str]) = ("explorer", &["/select,"]);

/// Takes the window `other` into the group around `main`: nothing to do here, where a window
/// is owned by the main one from the start, or not grouped at all.
pub(crate) fn hold(_main: Handle, _other: Handle) {}

/// Links a new window to `owner` so it has no taskbar button and minimizes with `owner`.
pub(crate) fn owned_by(attributes: WindowAttributes, owner: Option<Handle>) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    match owner {
        Some(owner) => attributes.with_owner_window(owner),
        None => attributes,
    }
}

/// Shows `opacity` percent of a window OpenGL draws in over what is behind it. The window
/// is a layered one only while it is faded: with one opacity for the whole window the
/// system still composes what OpenGL draws, which it does not for a layered window that
/// is given its pixels.
pub(crate) fn fade(window: &Window, opacity: i32) {
    let hwnd = hwnd(handle(window));
    let layered = WS_EX_LAYERED as isize;
    // SAFETY: the window is alive, since the caller holds it; the calls read and set its
    // extended style and its opacity
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if opacity >= 100 {
            if style & layered != 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !layered);
            }
        } else {
            if style & layered == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | layered);
            }
            let part = (opacity.clamp(0, 100) * 255 / 100) as u8;
            SetLayeredWindowAttributes(hwnd, 0, part, LWA_ALPHA);
        }
    }
}

/// Shows a window OpenGL draws in over one of the skin's, without the keys. Its mouse is
/// not let through: that takes a layered window here, which shows nothing OpenGL draws. The
/// shell hands what it gets to the skin's window instead.
pub(crate) fn show_over(window: &Window) {
    window.set_visible(true);
}

/// What a window OpenGL draws in over a part of `host` is made with: its place on the
/// desktop, and `host` as the window that owns it, which keeps it above `host`.
pub(crate) fn over(
    attributes: WindowAttributes,
    host: &Window,
    frame: Area,
    inside: (i32, i32),
) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    attributes
        .with_owner_window(handle(host))
        .with_position(over_place(frame, inside))
}

/// Gives the keys to `window`.
pub(crate) fn give_keys(window: &Window) {
    window.focus_window();
}

/// The text on the clipboard, when it holds text.
pub(crate) fn clipboard() -> Option<String> {
    // the clipboard is open between the two calls, and its text, which ends in a zero,
    // is read while its memory is locked
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let held = GetClipboardData(UNICODE_TEXT);
        let letters = GlobalLock(held).cast::<u16>();
        let text = (!letters.is_null()).then(|| {
            // no further than the memory reaches, should the zero be missing
            let most = GlobalSize(held) / 2;
            let length = (0..most).take_while(|at| *letters.add(*at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(letters, length))
        });
        if !letters.is_null() {
            GlobalUnlock(held);
        }
        CloseClipboard();
        text
    }
}

/// Puts `text` on the clipboard.
pub(crate) fn set_clipboard(text: &str) {
    let letters = wide(text);
    // the memory is the clipboard's once it is handed over; until then it is ours to fill
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let held = GlobalAlloc(GMEM_MOVEABLE, letters.len() * 2);
        let to = GlobalLock(held).cast::<u16>();
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(letters.as_ptr(), to, letters.len());
            GlobalUnlock(held);
            SetClipboardData(UNICODE_TEXT, held);
        }
        CloseClipboard();
    }
}
/// The listener's preferred Windows UI language tag (e.g. `"nl-NL"`, `"de-DE"`).
pub(crate) fn platform_locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 1 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
    (!text.is_empty()).then_some(text)
}

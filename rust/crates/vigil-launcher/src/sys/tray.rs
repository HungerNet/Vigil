//! The icon beside the clock: a hidden window, the icon, its menu, notifications, and a timer. The menu has a window of its
//! own (`tray_menu`), or is Windows' own where that serves better.

use super::{DefWindowProcW, DestroyWindow, PostQuitMessage, SetForegroundWindow};
use super::{Handle, Msg, Point, WndClassW, exe_module, tray_menu, wide};
pub use crate::menu::Item;
use std::cell::RefCell;
use std::ffi::c_void;

const WM_DESTROY: u32 = 0x0002;
const WM_TIMER: u32 = 0x0113;
const WM_CONTEXTMENU: u32 = 0x007B;
/// What the icon sends to its window.
const WM_ICON: u32 = 0x8001;
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIM_SETVERSION: u32 = 4;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_INFO: u32 = 0x10;
const NIF_SHOWTIP: u32 = 0x80;
const NOTIFYICON_VERSION_4: u32 = 4;
/// Uses the program's own icon.
const NIIF_USER: u32 = 0x4;
const MF_GRAYED: u32 = 0x1;
const MF_CHECKED: u32 = 0x8;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_RETURNCMD: u32 = 0x100;

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: Handle,
    id: u32,
    flags: u32,
    callback: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: Handle,
}

// SAFETY: the documented user32.dll and shell32.dll exports with their C signatures; the `safe` ones take only values.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(wc: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        inst: Handle,
        param: *mut c_void,
    ) -> Handle;
    fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn LoadIconW(inst: Handle, name: *const u16) -> Handle;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, zero: i32, hwnd: Handle, rect: *const c_void) -> i32;
    safe fn CreatePopupMenu() -> Handle;
    safe fn DestroyMenu(menu: Handle) -> i32;
    safe fn SetTimer(hwnd: Handle, id: usize, ms: u32, callback: usize) -> usize;
    safe fn PostMessageW(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

/// What the icon asks its program. Called on the thread that runs it, never two at once.
pub trait Owner {
    /// Every `run`'s interval.
    fn tick(&mut self, icon: &TrayIcon);
    fn menu(&mut self) -> Vec<Item>;
    fn chosen(&mut self, id: u32, icon: &TrayIcon);
    /// The icon itself was clicked, or a notification.
    fn clicked(&mut self, notification: bool);
}

/// The icon of the running program.
#[derive(Clone, Copy, Debug)]
pub struct TrayIcon {
    hwnd: Handle,
    icon: Handle,
}

fn put(out: &mut [u16], text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let n = units.len().min(out.len() - 1);
    out[..n].copy_from_slice(&units[..n]);
    out[n] = 0;
}

impl TrayIcon {
    fn send(&self, message: u32, flags: u32, fill: impl FnOnce(&mut NotifyIconDataW)) -> bool {
        let mut d = NotifyIconDataW {
            cb_size: size_of::<NotifyIconDataW>() as u32,
            hwnd: self.hwnd,
            id: 1,
            flags,
            callback: WM_ICON,
            icon: self.icon,
            tip: [0; 128],
            state: 0,
            state_mask: 0,
            info: [0; 256],
            version: 0,
            info_title: [0; 64],
            info_flags: 0,
            guid: [0; 4],
            balloon_icon: 0,
        };
        fill(&mut d);
        // SAFETY: a complete structure that names its size.
        unsafe { Shell_NotifyIconW(message, &d) != 0 }
    }

    fn add(&self) {
        self.send(NIM_ADD, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, |d| put(&mut d.tip, "Vigil"));
        self.send(NIM_SETVERSION, 0, |d| d.version = NOTIFYICON_VERSION_4);
    }

    /// The text beside the mouse.
    pub fn set_tip(&self, text: &str) {
        self.send(NIM_MODIFY, NIF_TIP | NIF_SHOWTIP, |d| put(&mut d.tip, text));
    }

    /// Windows' own notification; it decides whether to show it (focus assist, full screen).
    pub fn notify(&self, title: &str, text: &str) {
        self.send(NIM_MODIFY, NIF_INFO, |d| {
            put(&mut d.info_title, title);
            put(&mut d.info, text);
            d.info_flags = NIIF_USER;
        });
    }

    /// Ends `run`.
    pub fn close(&self) {
        PostQuitMessage(0);
    }
}

struct Running {
    owner: Box<dyn Owner>,
    icon: TrayIcon,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: RefCell<u32> = const { RefCell::new(0) };
}

/// Calls the owner, unless it is being called: the menu has a message loop of its own, in which timers go on.
fn with<R>(f: impl FnOnce(&mut Running) -> R) -> Option<R> {
    RUNNING.with(|r| r.try_borrow_mut().ok().and_then(|mut r| r.as_mut().map(f)))
}

fn lines() -> Vec<Item> {
    with(|r| r.owner.menu()).unwrap_or_default()
}

/// What a line of the menu does, and the lines after it.
fn choose(id: u32) -> Vec<Item> {
    with(|r| r.owner.chosen(id, &r.icon.clone()));
    lines()
}

fn show_menu(hwnd: Handle, at: (i32, i32)) {
    let items = lines();
    if items.is_empty() || (!tray_menu::windows_own_is_better() && tray_menu::show(items.clone(), at, choose, None)) {
        return;
    }
    let menu = CreatePopupMenu();
    for i in &items {
        let text = wide(&i.text);
        let flags = if i.text.is_empty() { MF_SEPARATOR } else { 0 }
            | if i.id == 0 { MF_GRAYED } else { 0 }
            | if i.is_on() { MF_CHECKED } else { 0 };
        // SAFETY: a menu made above and a NUL-terminated text, which is copied.
        unsafe { AppendMenuW(menu, flags, i.id as usize, text.as_ptr()) };
    }
    let mut at = Point::default();
    // SAFETY: `at` receives a point.
    unsafe { GetCursorPos(&mut at) };
    // As documented for menus of an icon: else the menu stays open when something else is clicked.
    SetForegroundWindow(hwnd);
    // SAFETY: a menu and a window of this thread; no rectangle.
    let id = unsafe { TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD, at.x, at.y, 0, hwnd, std::ptr::null()) };
    PostMessageW(hwnd, 0, 0, 0);
    DestroyMenu(menu);
    if id > 0 {
        choose(id as u32);
    }
}

extern "system" fn tray_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    // A panic must not unwind into user32. The owner logs its own.
    let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match msg {
        WM_TIMER => {
            with(|r| r.owner.tick(&r.icon.clone()));
            if tray_menu::is_open() {
                tray_menu::update(lines());
            }
            true
        }
        WM_ICON => {
            match (lp as u32) & 0xFFFF {
                // Where the icon is, or the mouse on it.
                WM_CONTEXTMENU => show_menu(hwnd, (i32::from(wp as u16 as i16), i32::from((wp >> 16) as u16 as i16))),
                NIN_SELECT | NIN_KEYSELECT => drop(with(|r| r.owner.clicked(false))),
                NIN_BALLOONUSERCLICK => drop(with(|r| r.owner.clicked(true))),
                _ => {}
            }
            true
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            true
        }
        // The taskbar was started again: its icons are gone.
        _ if msg != 0 && msg == TASKBAR_CREATED.with(|m| *m.borrow()) => {
            with(|r| r.icon.add());
            true
        }
        _ => false,
    }));
    match handled {
        Ok(false) => DefWindowProcW(hwnd, msg, wp, lp),
        _ => 0,
    }
}

/// Shows the icon and runs until `TrayIcon::close`. `tick` is called every `interval` milliseconds, first at once.
pub fn run(owner: Box<dyn Owner>, interval: u32) {
    let inst = exe_module();
    let class = wide("VigilTray");
    // SAFETY: MAKEINTRESOURCE id of this module's icon.
    let icon = unsafe { LoadIconW(inst, crate::res::APP_ICON as usize as *const u16) };
    let wc = WndClassW {
        style: 0,
        wnd_proc: tray_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance: inst,
        icon,
        cursor: 0,
        background: 0,
        menu_name: std::ptr::null(),
        class_name: class.as_ptr(),
    };
    let null = std::ptr::null_mut();
    // SAFETY: `wc` and the name outlive the calls; the window is never shown.
    let hwnd = unsafe {
        RegisterClassW(&wc);
        CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, 0, 0, inst, null)
    };
    if hwnd == 0 {
        return;
    }
    let name = wide("TaskbarCreated");
    // SAFETY: a NUL-terminated name.
    TASKBAR_CREATED.with(|m| *m.borrow_mut() = unsafe { RegisterWindowMessageW(name.as_ptr()) });
    let icon = TrayIcon { hwnd, icon };
    icon.add();
    RUNNING.with(|r| *r.borrow_mut() = Some(Running { owner, icon }));
    with(|r| r.owner.tick(&icon));
    SetTimer(hwnd, 1, interval, 0);
    // SAFETY: an all-zero MSG is valid.
    let mut msg: Msg = unsafe { std::mem::zeroed() };
    // SAFETY: `msg` is valid for both calls; -1 is an error and ends the loop too.
    while unsafe { GetMessageW(&mut msg, 0, 0, 0) } > 0 {
        // SAFETY: as above.
        unsafe { DispatchMessageW(&msg) };
    }
    tray_menu::close();
    icon.send(NIM_DELETE, 0, |_| {});
    RUNNING.with(|r| r.borrow_mut().take());
    DestroyWindow(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structure_has_the_size_that_windows_expects() {
        assert_eq!(size_of::<NotifyIconDataW>(), 976);
    }

    #[test]
    fn texts_are_cut_with_their_end() {
        let mut out = [7u16; 5];
        put(&mut out, "abcdefg");
        assert_eq!(out, [97, 98, 99, 100, 0]);
        put(&mut out, "x");
        assert_eq!(out[..2], [120, 0]);
    }
}

//! The probe's Win32 calls, the only module of the crate with `unsafe` code.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

use std::ptr::null;

type Procedure = extern "system" fn(isize, u32, usize, isize) -> isize;
/// A buffer larger than `MSG`.
type Msg = [u64; 8];

const WS_EX_TOOLWINDOW_NOACTIVATE: u32 = 0x0800_0080;
const WS_POPUP: u32 = 0x8000_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const PM_REMOVE: u32 = 1;
const QS_ALLINPUT: u32 = 0x04FF;

#[repr(C)]
struct WndClassW {
    style: u32,
    procedure: Procedure,
    extra: [i32; 2],
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu: *const u16,
    name: *const u16,
}

// SAFETY: the documented user32.dll exports with their C signatures.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *const u8,
    ) -> isize;
    safe fn ShowWindow(w: isize, how: i32) -> i32;
    fn PeekMessageW(m: *mut Msg, w: isize, from: u32, to: u32, how: u32) -> i32;
    fn TranslateMessage(m: *const Msg) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn DefWindowProcW(w: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn MsgWaitForMultipleObjects(n: u32, handles: *const isize, all: i32, ms: u32, mask: u32) -> u32;
}

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetLastError() -> u32;
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn LoadLibraryW(path: *const u16) -> isize;
    fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

extern "system" fn procedure(w: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the message Windows gave, unchanged.
    unsafe { DefWindowProcW(w, msg, wparam, lparam) }
}

pub fn set_env(name: &str, value: &str) {
    // SAFETY: NUL-terminated strings; Windows guards its own environment.
    unsafe { SetEnvironmentVariableW(wide(name).as_ptr(), wide(value).as_ptr()) };
}

pub fn load_library(path: &str) -> Result<(), u32> {
    // SAFETY: a NUL-terminated path; the DLLs are the instruments' own.
    if unsafe { LoadLibraryW(wide(path).as_ptr()) } == 0 { Err(GetLastError()) } else { Ok(()) }
}

pub fn is_loaded(module: &str) -> bool {
    // SAFETY: a NUL-terminated name; the handle is not used.
    unsafe { GetModuleHandleW(wide(module).as_ptr()) != 0 }
}

/// A window that lives as long as the process.
pub fn make_window(class: &str, title: &str, visible: bool) -> Result<(), u32> {
    let (class, title) = (wide(class), wide(title));
    // SAFETY: strings that outlive the calls, and a window procedure of this program.
    let w = unsafe {
        let instance = GetModuleHandleW(null());
        let c = WndClassW {
            style: 0,
            procedure,
            extra: [0; 2],
            instance,
            icon: 0,
            cursor: 0,
            background: 0,
            menu: null(),
            name: class.as_ptr(),
        };
        RegisterClassW(&c);
        let (ex, at) = (WS_EX_TOOLWINDOW_NOACTIVATE, -32000);
        CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), WS_POPUP, at, at, 64, 64, 0, 0, instance, null())
    };
    if w == 0 {
        return Err(GetLastError());
    }
    if visible {
        ShowWindow(w, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

/// Handles what is queued, then waits for the next message, at most `ms`.
pub fn pump_messages(ms: u32) {
    let mut m: Msg = [0; 8];
    // SAFETY: `m` is larger than a MSG; no handles are waited for.
    unsafe {
        while PeekMessageW(&mut m, 0, 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        MsgWaitForMultipleObjects(0, null(), 0, ms, QS_ALLINPUT);
    }
}

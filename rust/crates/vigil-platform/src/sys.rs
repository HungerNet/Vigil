//! Win32 for the platform — hand-written bindings, the only module of `vigil-platform` with `unsafe` code. What
//! crosses out of it is plain data, or a type that only holds what Windows gave.
#![allow(unsafe_code)]
#![allow(non_snake_case)]

use crate::imports::Image;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

pub type Hwnd = isize;
pub type Hdc = isize;
type Handle = isize;

/// `ERROR_NO_MORE_ITEMS`: Vigil has no procedure left for another hook.
pub const ERROR_TOO_MANY: u32 = 259;
const ERROR_INVALID_FUNCTION: u32 = 1;
const GWLP_WNDPROC: i32 = -4;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const MB_ICONERROR: u32 = 0x10;
const MB_TOPMOST: u32 = 0x0004_0000;
const TH32CS_SNAPMODULE: u32 = 0x0008;
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x4;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const INVALID_HANDLE_VALUE: Handle = -1;

pub type WindowProcedure = extern "system" fn(Hwnd, u32, usize, isize) -> isize;
pub type SwapProcedure = extern "system" fn(Hdc) -> i32;

#[repr(C)]
struct ModuleEntry32W {
    size: u32,
    module_id: u32,
    process_id: u32,
    usage: [u32; 2],
    base: usize,
    base_size: u32,
    module: Handle,
    name: [u16; 256],
    path: [u16; 260],
}

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentProcessId() -> u32;
    safe fn GetTickCount64() -> u64;
    safe fn Sleep(ms: u32);
    safe fn GetLastError() -> u32;
    safe fn SetLastError(error: u32);
    safe fn CloseHandle(h: Handle) -> i32;
    safe fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Module32FirstW(snapshot: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn Module32NextW(snapshot: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut Handle) -> i32;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: Handle) -> i32;
    fn VirtualProtect(address: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
}

// SAFETY: the documented user32.dll exports with their C signatures.
#[link(name = "user32")]
unsafe extern "system" {
    safe fn IsWindow(w: Hwnd) -> i32;
    safe fn IsWindowVisible(w: Hwnd) -> i32;
    safe fn GetWindowLongPtrW(w: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(w: Hwnd, index: i32, value: isize) -> isize;
    fn CallWindowProcW(procedure: isize, w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DefWindowProcW(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn SendMessageTimeoutW(w: Hwnd, msg: u32, wp: usize, lp: isize, flags: u32, ms: u32, result: *mut usize) -> isize;
    fn EnumWindows(callback: extern "system" fn(Hwnd, isize) -> i32, param: isize) -> i32;
    fn GetWindowThreadProcessId(w: Hwnd, pid: *mut u32) -> u32;
    fn GetClassNameW(w: Hwnd, out: *mut u16, n: i32) -> i32;
    fn GetWindowTextW(w: Hwnd, out: *mut u16, n: i32) -> i32;
    fn GetClientRect(w: Hwnd, rect: *mut [i32; 4]) -> i32;
    fn MessageBoxW(owner: Hwnd, text: *const u16, title: *const u16, kind: u32) -> i32;
}

// SAFETY: the documented opengl32.dll export with its C signature.
#[link(name = "opengl32")]
unsafe extern "system" {
    safe fn wglGetCurrentContext() -> Handle;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The first `n` characters of `buf`, as UTF-8 bytes.
fn utf8(buf: &[u16], n: i32) -> Vec<u8> {
    String::from_utf16_lossy(&buf[..(n.max(0) as usize).min(buf.len())]).into_bytes()
}

// ── The process ──────────────────────────────────────────────────────────────────────────────

pub fn process_id() -> u32 {
    GetCurrentProcessId()
}

/// Milliseconds since Windows started.
pub fn tick_count() -> u64 {
    GetTickCount64()
}

/// Win32 `Sleep`, not `std::thread::sleep`: that one uses a high-resolution timer and would run the loop faster.
pub fn sleep(ms: u32) {
    Sleep(ms);
}

pub fn message_box(text: &str) {
    let (text, title) = (wide(text), wide("Vigil"));
    // SAFETY: two NUL-terminated strings that outlive the call.
    unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_TOPMOST) };
}

// ── Windows ──────────────────────────────────────────────────────────────────────────────────

extern "system" fn collect(w: Hwnd, out: isize) -> i32 {
    // SAFETY: the vector `own_visible_windows` passed, alive for the whole enumeration.
    unsafe { &mut *(out as *mut Vec<Hwnd>) }.push(w);
    1
}

/// The visible top-level windows of this process, in the system's order.
pub fn own_visible_windows() -> Vec<Hwnd> {
    let mut all: Vec<Hwnd> = Vec::new();
    // SAFETY: `all` outlives the synchronous enumeration; `collect` reads it as what it is.
    unsafe { EnumWindows(collect, (&raw mut all) as isize) };
    all.retain(|&w| window_process(w) == process_id() && IsWindowVisible(w) != 0);
    all
}

pub fn is_window(w: Hwnd) -> bool {
    IsWindow(w) != 0
}

pub fn window_process(w: Hwnd) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` is valid for the call.
    unsafe { GetWindowThreadProcessId(w, &mut pid) };
    pid
}

/// The class, up to 63 characters.
pub fn class_name(w: Hwnd) -> Vec<u8> {
    let mut buf = [0u16; 64];
    // SAFETY: at most 64 characters are written.
    let n = unsafe { GetClassNameW(w, buf.as_mut_ptr(), 64) };
    utf8(&buf, n)
}

/// The title, up to 255 characters. Windows asks the window's thread, and waits until it answers.
pub fn window_text(w: Hwnd) -> Vec<u8> {
    let mut buf = [0u16; 256];
    // SAFETY: at most 256 characters are written.
    let n = unsafe { GetWindowTextW(w, buf.as_mut_ptr(), 256) };
    utf8(&buf, n)
}

/// Width and height of the client area.
pub fn client_size(w: Hwnd) -> (i32, i32) {
    let mut r = [0; 4];
    // SAFETY: `r` is a RECT, valid for the call.
    unsafe { GetClientRect(w, &mut r) };
    (r[2] - r[0], r[3] - r[1])
}

pub fn register_message(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: a NUL-terminated string that outlives the call.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

/// Sends a message without content; whether the window handled it within `ms`.
pub fn send_and_wait(w: Hwnd, msg: u32, ms: u32) -> bool {
    let mut ignored = 0;
    // SAFETY: a message without pointers; `ignored` is valid for the call.
    unsafe { SendMessageTimeoutW(w, msg, 0, 0, SMTO_ABORTIFHUNG, ms, &mut ignored) != 0 }
}

// ── Window procedures ────────────────────────────────────────────────────────────────────────

/// A window's procedure as Windows gave it: an address, or Windows' own handle for one that expects the other kind
/// of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Procedure(isize);

impl Procedure {
    pub fn is(self, p: WindowProcedure) -> bool {
        self.0 == p as *const () as isize
    }
}

/// Where a hook keeps the procedure it was put in front of.
#[derive(Debug)]
pub struct ProcedureCell(AtomicUsize);

impl ProcedureCell {
    pub const fn new() -> Self {
        ProcedureCell(AtomicUsize::new(0))
    }
    pub fn set(&self, p: Procedure) {
        self.0.store(p.0 as usize, Ordering::SeqCst);
    }
    pub fn get(&self) -> Option<Procedure> {
        Some(self.0.load(Ordering::SeqCst)).filter(|&p| p != 0).map(|p| Procedure(p as isize))
    }
}

impl Default for ProcedureCell {
    fn default() -> Self {
        Self::new()
    }
}

/// The window's first procedure, or the Windows error.
pub fn procedure_of(w: Hwnd) -> Result<Procedure, u32> {
    SetLastError(0);
    match GetWindowLongPtrW(w, GWLP_WNDPROC) {
        0 => Err(GetLastError().max(ERROR_INVALID_FUNCTION)),
        p => Ok(Procedure(p)),
    }
}

/// Puts `p` in front, and gives what was there.
pub fn set_procedure(w: Hwnd, p: WindowProcedure) -> Result<Procedure, u32> {
    SetLastError(0);
    // SAFETY: a window procedure of this DLL, which stays loaded while a hook is installed (`bootstrap::End`).
    match unsafe { SetWindowLongPtrW(w, GWLP_WNDPROC, p as *const () as isize) } {
        0 => Err(GetLastError().max(ERROR_INVALID_FUNCTION)),
        before => Ok(Procedure(before)),
    }
}

pub fn call_procedure(p: Procedure, w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: a procedure Windows gave for a window, with the message Windows gave this hook, unchanged.
    unsafe { CallWindowProcW(p.0, w, msg, wparam, lparam) }
}

pub fn default_procedure(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the message Windows gave this hook, unchanged.
    unsafe { DefWindowProcW(w, msg, wparam, lparam) }
}

// ── SwapBuffers and the modules that import it ───────────────────────────────────────────────

pub fn has_gl_context() -> bool {
    wglGetCurrentContext() != 0
}

/// A `SwapBuffers`: gdi32's, or what stood in an import slot before Vigil.
#[derive(Clone, Copy, Debug)]
pub struct Swap(*mut c_void);

impl Swap {
    pub fn address(self) -> u64 {
        self.0 as u64
    }
}

#[derive(Debug)]
pub struct SwapCell(AtomicPtr<c_void>);

impl SwapCell {
    pub const fn new() -> Self {
        SwapCell(AtomicPtr::new(std::ptr::null_mut()))
    }
    pub fn set(&self, s: Swap) {
        self.0.store(s.0, Ordering::SeqCst);
    }
    pub fn get(&self) -> Option<Swap> {
        Some(self.0.load(Ordering::SeqCst)).filter(|p| !p.is_null()).map(Swap)
    }
}

impl Default for SwapCell {
    fn default() -> Self {
        Self::new()
    }
}

pub fn gdi_swap_buffers() -> Option<Swap> {
    let gdi = wide("gdi32.dll");
    // SAFETY: a NUL-terminated name; no reference is taken (this DLL imports gdi32, so it stays loaded).
    let module = unsafe { GetModuleHandleW(gdi.as_ptr()) };
    if module == 0 {
        return None;
    }
    // SAFETY: a loaded module and a NUL-terminated name.
    let p = unsafe { GetProcAddress(module, c"SwapBuffers".as_ptr().cast()) };
    (!p.is_null()).then_some(Swap(p))
}

pub fn call_swap(s: Swap, hdc: Hdc) -> i32 {
    // SAFETY: a function of SwapBuffers' type: gdi32's, or what an import slot of that name held.
    let f = unsafe { std::mem::transmute::<*mut c_void, SwapProcedure>(s.0) };
    f(hdc)
}

/// A module of this process, as the snapshot names it. It may be gone by now.
#[derive(Clone, Debug)]
pub struct ModuleName {
    pub name: String,
    base: usize,
    size: usize,
}

pub fn own_modules() -> Vec<ModuleName> {
    let mut all = Vec::new();
    let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    if snapshot == INVALID_HANDLE_VALUE {
        return all;
    }
    // SAFETY: a plain structure of integers.
    let mut e: ModuleEntry32W = unsafe { std::mem::zeroed() };
    e.size = size_of::<ModuleEntry32W>() as u32;
    // SAFETY: a snapshot of modules and an entry with its size set.
    let mut more = unsafe { Module32FirstW(snapshot, &mut e) } != 0;
    while more {
        let n = e.name.iter().position(|&c| c == 0).unwrap_or(e.name.len());
        all.push(ModuleName { name: String::from_utf16_lossy(&e.name[..n]), base: e.base, size: e.base_size as usize });
        // SAFETY: as above.
        more = unsafe { Module32NextW(snapshot, &mut e) } != 0;
    }
    CloseHandle(snapshot);
    all
}

/// A module that cannot be unloaded while this lives.
#[derive(Debug)]
pub struct HeldModule {
    module: Handle,
    size: usize,
}

impl HeldModule {
    pub fn new(m: &ModuleName) -> Option<HeldModule> {
        let mut module = 0;
        // SAFETY: an address, not read as a string because of the flag; `module` is valid for the call.
        let held =
            unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, m.base as *const u16, &mut module) };
        let this = (held != 0).then_some(HeldModule { module, size: m.size })?;
        (this.module as usize == m.base).then_some(this)
    }

    /// Puts `hook` into the import slot at `at` and keeps what was there in `original`, if that is empty. False when
    /// the slot is Vigil's already or cannot be written.
    pub fn replace_swap(&self, at: usize, hook: SwapProcedure, original: &SwapCell) -> bool {
        if at % 8 != 0 || at.checked_add(8).is_none_or(|end| end > self.size) {
            return false;
        }
        let address = (self.module as usize + at) as *mut c_void;
        // SAFETY: eight aligned bytes inside the held module, only ever read and written whole.
        let slot = unsafe { AtomicPtr::from_ptr(address.cast::<*mut c_void>()) };
        let hook = hook as *mut c_void;
        let before = slot.load(Ordering::SeqCst);
        if before == hook || before.is_null() {
            return false;
        }
        let mut old = 0;
        // SAFETY: the slot's page, inside the held module.
        if unsafe { VirtualProtect(address, 8, PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            return false;
        }
        if original.get().is_none() {
            original.set(Swap(before)); // first: another thread may swap at once
        }
        slot.store(hook, Ordering::SeqCst);
        let mut ignored = 0;
        // SAFETY: as above; the protection it had.
        unsafe { VirtualProtect(address, 8, old, &mut ignored) };
        true
    }
}

impl Image for HeldModule {
    fn read<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        if at.checked_add(N)? > self.size {
            return None;
        }
        // SAFETY: inside the held module, which Windows maps whole; bytes need no alignment.
        Some(unsafe { std::ptr::read_volatile((self.module as usize + at) as *const [u8; N]) })
    }
}

impl Drop for HeldModule {
    fn drop(&mut self) {
        // SAFETY: the reference `new` took.
        unsafe { FreeLibrary(self.module) };
    }
}

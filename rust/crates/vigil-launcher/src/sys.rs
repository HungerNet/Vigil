//! The platform the launcher works on — hand-written bindings, the only module of `vigil-launcher` with
//! `unsafe` code (P8_PLAN.md §3.1): kernel32 (processes, remote memory and threads, events, shared memory,
//! module snapshots, resources, files), version.dll (version resources), user32 (windows, messages,
//! DPI), gdi32/opengl32 (the window's GL context), dwmapi, shell32 (known folders, ShellExecute,
//! SHChangeNotify) and ole32 with the two COM interfaces of a shell shortcut (`IShellLinkW`,
//! `IPersistFile`, called through their vtables).
//!
//! Functions that take only values are declared `safe`; those that take pointers are wrapped here with
//! slices, owned buffers and `OwnedHandle`. What crosses out of this module is plain Rust data.
#![allow(unsafe_code)]
#![allow(non_snake_case, clippy::upper_case_acronyms, missing_debug_implementations)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

pub mod crypto;
pub mod http;
pub mod registry;
pub mod tray;

/// A Win32 handle or pointer-sized value (`HANDLE`, `HWND`, `HMODULE`, …); 0 = none.
pub type Handle = isize;
pub const INVALID_HANDLE_VALUE: Handle = -1;

/// UTF-16, NUL-terminated.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A path as UTF-16, NUL-terminated.
pub fn wide_path(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide_buf(buf: &[u16]) -> Vec<u16> {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    buf[..len].to_vec()
}

/// A path from UTF-16 (no terminator).
pub fn path_of_wide(w: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_wide(w))
}

/// `WideCharToMultiByte(CP_UTF8)` of a UTF-16 string (lossy, as the C++ `narrow`).
pub fn narrow(w: &[u16]) -> String {
    String::from_utf16_lossy(&from_wide_buf(w))
}

/// As long as this lives, Windows shows no message boxes about programs that Vigil starts: neither that one is damaged (the start would
/// wait for a click) nor that it crashed. Programs started meanwhile inherit it.
#[derive(Debug)]
pub struct NoErrorBoxes(u32);

impl NoErrorBoxes {
    pub fn new() -> NoErrorBoxes {
        // SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX
        NoErrorBoxes(SetErrorMode(0x8003))
    }
}

impl Default for NoErrorBoxes {
    fn default() -> NoErrorBoxes {
        NoErrorBoxes::new()
    }
}

impl Drop for NoErrorBoxes {
    fn drop(&mut self) {
        SetErrorMode(self.0);
    }
}

// ── kernel32 ─────────────────────────────────────────────────────────────────────────────────

pub const PROCESS_CREATE_THREAD: u32 = 0x0002;
pub const PROCESS_VM_OPERATION: u32 = 0x0008;
pub const PROCESS_VM_READ: u32 = 0x0010;
pub const PROCESS_VM_WRITE: u32 = 0x0020;
pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
pub const SYNCHRONIZE: u32 = 0x0010_0000;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_RELEASE: u32 = 0x8000;
const PAGE_READWRITE: u32 = 0x04;
const TH32CS_SNAPMODULE: u32 = 0x0008;
const TH32CS_SNAPMODULE32: u32 = 0x0010;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
const CSTR_EQUAL: i32 = 2;
const RT_RCDATA: usize = 10;

#[repr(C)]
struct ModuleEntry32W {
    dw_size: u32,
    th32_module_id: u32,
    th32_process_id: u32,
    glblcnt_usage: u32,
    proccnt_usage: u32,
    mod_base_addr: *mut u8,
    mod_base_size: u32,
    h_module: Handle,
    sz_module: [u16; 256],
    sz_exe_path: [u16; 260],
}

type ThreadStart = unsafe extern "system" fn(*mut c_void) -> u32;

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetModuleFileNameW(module: Handle, out: *mut u16, n: u32) -> u32;
    fn FindResourceW(module: Handle, name: *const u16, kind: *const u16) -> Handle;
    fn LoadResource(module: Handle, res: Handle) -> Handle;
    pub safe fn SizeofResource(module: Handle, res: Handle) -> u32;
    fn LockResource(data: Handle) -> *const c_void;
    pub safe fn GetCurrentProcessId() -> u32;
    pub safe fn GetLastError() -> u32;
    safe fn SetErrorMode(mode: u32) -> u32;
    pub safe fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub safe fn CloseHandle(h: Handle) -> i32;
    fn VirtualAllocEx(proc_: Handle, addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    fn VirtualFreeEx(proc_: Handle, addr: *mut c_void, size: usize, kind: u32) -> i32;
    fn WriteProcessMemory(proc_: Handle, addr: *mut c_void, data: *const c_void, n: usize, written: *mut usize) -> i32;
    fn GetProcAddress(module: Handle, name: *const u8) -> Option<ThreadStart>;
    fn CreateRemoteThread(
        proc_: Handle,
        attrs: *mut c_void,
        stack: usize,
        start: ThreadStart,
        param: *mut c_void,
        flags: u32,
        tid: *mut u32,
    ) -> Handle;
    pub safe fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    pub safe fn ReleaseMutex(h: Handle) -> i32;
    fn WaitForMultipleObjects(n: u32, handles: *const Handle, all: i32, ms: u32) -> u32;
    fn GetExitCodeThread(thread: Handle, code: *mut u32) -> i32;
    pub safe fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Module32FirstW(snap: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn Module32NextW(snap: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn CompareStringOrdinal(a: *const u16, na: i32, b: *const u16, nb: i32, ignore_case: i32) -> i32;
    fn QueryFullProcessImageNameW(proc_: Handle, flags: u32, out: *mut u16, n: *mut u32) -> i32;
}

// SAFETY: ntdll.dll's export with its C signature (winternl.h).
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(proc_: Handle, class: u32, out: *mut c_void, n: u32, needed: *mut u32) -> i32;
}

/// Gives `look` the command line of a process, if its program is Java's; None for every other one, and where Windows says no. The line is
/// erased afterwards: a game's has the player's sign-in.
pub fn with_the_start_of_a_java_program<T>(pid: u32, look: impl FnOnce(&str) -> T) -> Option<T> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
    let process = OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
    if !process.is_valid() {
        return None;
    }
    let (mut path, mut n) = ([0u16; 1024], 1024u32);
    // SAFETY: at most `n` characters are written, and `n` becomes their number.
    if unsafe { QueryFullProcessImageNameW(process.get(), 0, path.as_mut_ptr(), &mut n) } == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..n as usize]).to_lowercase();
    if !path.ends_with("\\javaw.exe") && !path.ends_with("\\java.exe") {
        return None;
    }
    // A UNICODE_STRING (bytes used, bytes there, address), and behind it what it points to: 64 KB at most, and the 16 bytes before.
    let mut answer = vec![0u64; (16 + 0x1_0000) / 8 + 1];
    let (size, mut needed) = ((answer.len() * 8) as u32, 0u32);
    let kind = PROCESS_COMMAND_LINE_INFORMATION;
    // SAFETY: at most `size` bytes are written into `answer`.
    let status =
        unsafe { NtQueryInformationProcess(process.get(), kind, answer.as_mut_ptr().cast(), size, &mut needed) };
    let mut units: Vec<u16> = Vec::new();
    let there = status >= 0 && answer[1] as usize == answer.as_ptr() as usize + 16;
    if there {
        let used = (answer[0] & 0xFFFF) as usize / 2;
        units = answer[2..].iter().flat_map(|w| [0, 16, 32, 48].map(|shift| (w >> shift) as u16)).take(used).collect();
    }
    let mut line = String::from_utf16_lossy(&units).into_bytes();
    let found = there.then(|| look(std::str::from_utf8(&line).unwrap_or_default()));
    answer.fill(0);
    units.fill(0);
    line.fill(0);
    std::hint::black_box((&answer, &units, &line)); // or the compiler leaves the erasing out
    found
}

pub use vigil_handshake::sys::OwnedHandle;

/// The module handle of this executable.
pub fn exe_module() -> Handle {
    // SAFETY: null asks for the executable's module.
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

/// `GetModuleFileNameW(nullptr)` into `MAX_PATH` characters, as the C++ launcher calls it: the length
/// it returned (0 on failure, `MAX_PATH` when truncated) and the path.
pub fn exe_path() -> (u32, PathBuf) {
    let mut buf = [0u16; 260];
    // SAFETY: at most 260 characters are written to `buf`.
    let n = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), 260) };
    let len = (n as usize).min(260);
    (n, path_of_wide(&from_wide_buf(&buf[..len])))
}

/// This program's own file.
pub fn own_program() -> PathBuf {
    exe_path().1
}

/// The bytes of an `RT_RCDATA` resource of this executable (`FindResourceW` … `LockResource`).
pub fn rcdata(id: u16) -> Option<&'static [u8]> {
    rcdata_in(exe_module(), id)
}

/// Maps another executable's resources (`LoadLibraryExW` as a data file and image resource: nothing
/// of it runs). The module is never freed, so its resources stay valid for the life of the process.
pub fn load_resources_of(path: &Path) -> Handle {
    const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x2;
    const LOAD_LIBRARY_AS_IMAGE_RESOURCE: u32 = 0x20;
    let w = wide_path(path);
    // SAFETY: `w` is NUL-terminated; a data-file mapping executes no code of the file.
    unsafe { LoadLibraryExW(w.as_ptr(), 0, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE) }
}

/// The bytes of an `RT_RCDATA` resource of a module that stays loaded for the life of the process
/// (this executable, or one mapped by `load_resources_of`).
pub fn rcdata_in(module: Handle, id: u16) -> Option<&'static [u8]> {
    if module == 0 {
        return None;
    }
    // SAFETY: MAKEINTRESOURCE ids are passed as integer pointers, as the API defines them.
    let res = unsafe { FindResourceW(module, id as usize as *const u16, RT_RCDATA as *const u16) };
    if res == 0 {
        return None;
    }
    // SAFETY: `res` was found in `module`.
    let data = unsafe { LoadResource(module, res) };
    let size = SizeofResource(module, res);
    if data == 0 {
        return None;
    }
    // SAFETY: a resource of a loaded module stays mapped for the life of the process.
    let ptr = unsafe { LockResource(data) };
    if ptr.is_null() || size == 0 {
        return None;
    }
    // SAFETY: `ptr` points to `size` bytes of the module image, read-only and never unmapped.
    Some(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size as usize) })
}

/// One module of another process: its name and full path.
#[derive(Clone, Debug)]
pub struct ModuleInfo {
    pub name: Vec<u16>,
    pub path: Vec<u16>,
}

/// The modules of `pid` (`CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32)`); None
/// when the snapshot cannot be taken. Stops early when `stop` returns true for a module.
pub fn modules_of(pid: u32, mut stop: impl FnMut(&ModuleInfo) -> bool) -> Option<()> {
    let snap = OwnedHandle(CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid));
    if !snap.is_valid() {
        return None;
    }
    // SAFETY: an all-zero MODULEENTRY32W is valid (integers, a null pointer, empty strings).
    let mut me: ModuleEntry32W = unsafe { std::mem::zeroed() };
    me.dw_size = std::mem::size_of::<ModuleEntry32W>() as u32;
    // SAFETY: `me` is a valid MODULEENTRY32W with its size set.
    let mut ok = unsafe { Module32FirstW(snap.get(), &mut me) };
    while ok != 0 {
        let info = ModuleInfo { name: from_wide_buf(&me.sz_module), path: from_wide_buf(&me.sz_exe_path) };
        if stop(&info) {
            break;
        }
        // SAFETY: as above.
        ok = unsafe { Module32NextW(snap.get(), &mut me) };
    }
    Some(())
}

/// `MoveFileExW(from, to, MOVEFILE_REPLACE_EXISTING)`.
pub fn move_file_replace(from: &Path, to: &Path) -> bool {
    let (a, b) = (wide_path(from), wide_path(to));
    // SAFETY: both strings are NUL-terminated.
    unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_REPLACE_EXISTING) != 0 }
}

/// `MoveFileExW(from, to, MOVEFILE_WRITE_THROUGH)`.
pub fn move_file_write_through(from: &Path, to: &Path) -> bool {
    let (a, b) = (wide_path(from), wide_path(to));
    // SAFETY: both strings are NUL-terminated.
    unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_WRITE_THROUGH) != 0 }
}

/// `CompareStringOrdinal(a, -1, b, -1, TRUE) == CSTR_EQUAL`.
pub fn equal_ordinal_ignore_case(a: &[u16], b: &[u16]) -> bool {
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    a.push(0);
    b.push(0);
    // SAFETY: both are NUL-terminated (length -1).
    unsafe { CompareStringOrdinal(a.as_ptr(), -1, b.as_ptr(), -1, 1) == CSTR_EQUAL }
}

/// The result of loading a DLL into another process (`CreateRemoteThread(LoadLibraryW)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteLoad {
    /// `VirtualAllocEx` or `WriteProcessMemory` failed.
    NotPrepared,
    /// `LoadLibraryW` could not be found, or `CreateRemoteThread` failed.
    NoThread,
    /// The thread finished or the wait ended: the wait result and the thread's exit code.
    Waited { wait: u32, exit_code: u32 },
}

/// Writes `path` (UTF-16, NUL-terminated) into `process` and runs `LoadLibraryW` on it in a remote
/// thread, waiting `timeout_ms`; the remote buffer is freed in every case, as in the C++ launcher.
pub fn remote_load_library(process: Handle, path: &[u16], timeout_ms: u32) -> RemoteLoad {
    let bytes = path.len() * 2;
    // SAFETY: a new private allocation in another process; nothing is dereferenced here.
    let remote =
        unsafe { VirtualAllocEx(process, std::ptr::null_mut(), bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
    let free = |r: *mut c_void| {
        // SAFETY: `r` was returned by VirtualAllocEx in `process`.
        unsafe { VirtualFreeEx(process, r, 0, MEM_RELEASE) };
    };
    if remote.is_null() {
        return RemoteLoad::NotPrepared;
    }
    // SAFETY: `path` holds `bytes` bytes; the destination was allocated with that size.
    let written =
        unsafe { WriteProcessMemory(process, remote, path.as_ptr().cast::<c_void>(), bytes, std::ptr::null_mut()) };
    if written == 0 {
        free(remote);
        return RemoteLoad::NotPrepared;
    }
    let k32 = wide("kernel32.dll");
    // SAFETY: kernel32 is loaded in every process; the name is NUL-terminated ASCII.
    let load_library = unsafe { GetProcAddress(GetModuleHandleW(k32.as_ptr()), c"LoadLibraryW".as_ptr().cast()) };
    let thread = match load_library {
        // SAFETY: kernel32 is mapped at the same address in every process of a session, so
        // LoadLibraryW's address is valid in `process`; `remote` holds a NUL-terminated path there.
        Some(start) => unsafe {
            CreateRemoteThread(process, std::ptr::null_mut(), 0, start, remote, 0, std::ptr::null_mut())
        },
        None => 0,
    };
    if thread == 0 {
        free(remote);
        return RemoteLoad::NoThread;
    }
    let thread = OwnedHandle(thread);
    let wait = WaitForSingleObject(thread.get(), timeout_ms);
    let mut exit_code = 0u32;
    // SAFETY: `exit_code` is valid for the call.
    unsafe { GetExitCodeThread(thread.get(), &mut exit_code) };
    drop(thread);
    free(remote);
    RemoteLoad::Waited { wait, exit_code }
}

/// `WaitForMultipleObjects(handles, FALSE, timeout_ms)`.
pub fn wait_any(handles: &[Handle], timeout_ms: u32) -> u32 {
    // SAFETY: `handles` is a valid array of `handles.len()` handles.
    unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, timeout_ms) }
}

// ── version.dll ──────────────────────────────────────────────────────────────────────────────

// SAFETY: the documented version.dll exports with their C signatures.
#[link(name = "version")]
unsafe extern "system" {
    fn GetFileVersionInfoSizeW(path: *const u16, ignored: *mut u32) -> u32;
    fn GetFileVersionInfoW(path: *const u16, ignored: u32, n: u32, data: *mut c_void) -> i32;
    fn VerQueryValueW(block: *const c_void, sub: *const u16, out: *mut *mut c_void, len: *mut u32) -> i32;
}

/// The version-information block of a PE file (`GetFileVersionInfoSizeW` + `GetFileVersionInfoW`).
pub fn file_version_info(path: &Path) -> Option<Vec<u8>> {
    let w = wide_path(path);
    let mut ignored = 0u32;
    // SAFETY: `w` is NUL-terminated; `ignored` is valid.
    let size = unsafe { GetFileVersionInfoSizeW(w.as_ptr(), &mut ignored) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes.
    if unsafe { GetFileVersionInfoW(w.as_ptr(), 0, size, data.as_mut_ptr().cast::<c_void>()) } == 0 {
        return None;
    }
    Some(data)
}

/// `VerQueryValueW(block, sub)` as a string: the value up to its first NUL; None when absent or empty.
pub fn version_string(block: &[u8], sub: &str) -> Option<Vec<u16>> {
    let w = wide(sub);
    let mut value: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `block` is a version-information block returned by GetFileVersionInfoW; `w` is
    // NUL-terminated; the outputs are valid.
    let ok = unsafe { VerQueryValueW(block.as_ptr().cast::<c_void>(), w.as_ptr(), &mut value, &mut len) };
    if ok == 0 || value.is_null() || len == 0 {
        return None;
    }
    let base = block.as_ptr() as usize;
    let at = value as usize;
    if at < base || at >= base + block.len() {
        return None;
    }
    // The value is inside `block`; read at most to its end.
    let max = (base + block.len() - at) / 2;
    let n = (len as usize).min(max);
    // SAFETY: `value` points inside `block` with at least `n` UTF-16 units before its end.
    let units = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), n) };
    Some(from_wide_buf(units))
}

// ── user32, gdi32, opengl32, dwmapi: the window ─────────────────────────────────────────────

pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const HTCLIENT: isize = 1;
pub const HTCAPTION: isize = 2;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_RETURN: usize = 0x0D;
pub const IDC_ARROW: usize = 32512;
pub const IDC_HAND: usize = 32649;
const PM_REMOVE: u32 = 0x0001;
const CS_OWNDC: u32 = 0x0020;
const WS_POPUP: u32 = 0x8000_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const SPI_GETWORKAREA: u32 = 0x0030;
const SW_SHOW: i32 = 5;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_SHOWNORMAL: i32 = 1;
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: Handle = -4;
const PFD_DRAW_TO_WINDOW: u32 = 0x4;
const PFD_SUPPORT_OPENGL: u32 = 0x20;
const PFD_DOUBLEBUFFER: u32 = 0x1;

pub type WndProc = extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: WndProc,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    private: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PixelFormatDescriptor {
    n_size: u16,
    n_version: u16,
    dw_flags: u32,
    i_pixel_type: u8,
    c_color_bits: u8,
    rest: [u8; 18],
    dw_layer_mask: u32,
    dw_visible_mask: u32,
    dw_damage_mask: u32,
}

// SAFETY: the documented user32.dll exports with their C signatures.
#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(callback: extern "system" fn(Handle, isize) -> i32, param: isize) -> i32;
    pub safe fn IsWindowVisible(hwnd: Handle) -> i32;
    fn GetClassNameA(hwnd: Handle, out: *mut u8, n: i32) -> i32;
    fn GetWindowTextA(hwnd: Handle, out: *mut u8, n: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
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
    pub safe fn DefWindowProcW(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    pub safe fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
    pub safe fn SetForegroundWindow(hwnd: Handle) -> i32;
    pub safe fn AllowSetForegroundWindow(pid: u32) -> i32;
    safe fn SetWindowPos(hwnd: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    pub safe fn PostQuitMessage(code: i32);
    fn ScreenToClient(hwnd: Handle, p: *mut Point) -> i32;
    pub safe fn SetCursor(cursor: Handle) -> Handle;
    fn LoadCursorW(inst: Handle, name: *const u16) -> Handle;
    fn LoadIconW(inst: Handle, name: *const u16) -> Handle;
    fn SystemParametersInfoW(action: u32, param: u32, out: *mut c_void, win_ini: u32) -> i32;
    pub safe fn GetDpiForSystem() -> u32;
    pub safe fn SetProcessDpiAwarenessContext(ctx: Handle) -> i32;
    pub safe fn GetDC(hwnd: Handle) -> Handle;
    pub safe fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    pub safe fn DestroyWindow(hwnd: Handle) -> i32;
}

// SAFETY: the documented gdi32.dll / opengl32.dll / dwmapi.dll exports with their C signatures.
#[link(name = "gdi32")]
unsafe extern "system" {
    fn ChoosePixelFormat(dc: Handle, pfd: *const PixelFormatDescriptor) -> i32;
    fn SetPixelFormat(dc: Handle, fmt: i32, pfd: *const PixelFormatDescriptor) -> i32;
    pub safe fn SwapBuffers(dc: Handle) -> i32;
}

#[link(name = "opengl32")]
unsafe extern "system" {
    pub safe fn wglCreateContext(dc: Handle) -> Handle;
    pub safe fn wglMakeCurrent(dc: Handle, rc: Handle) -> i32;
    pub safe fn wglDeleteContext(rc: Handle) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Handle, attr: u32, value: *const c_void, size: u32) -> i32;
}

struct EnumCtx<'a> {
    visit: &'a mut dyn FnMut(Handle),
}

extern "system" fn enum_proc(hwnd: Handle, param: isize) -> i32 {
    // SAFETY: `param` is the `EnumCtx` `enum_windows` passed, alive for the whole enumeration.
    let ctx = unsafe { &mut *(param as *mut EnumCtx) };
    // A panic must not unwind into user32: stop visiting instead.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (ctx.visit)(hwnd))) {
        Ok(()) => 1,
        Err(_) => 0,
    }
}

/// `EnumWindows`: every top-level window, in the system's order.
pub fn enum_windows(mut visit: impl FnMut(Handle)) {
    let mut ctx = EnumCtx { visit: &mut visit };
    // SAFETY: `ctx` outlives the synchronous enumeration; `enum_proc` reads it as an EnumCtx.
    unsafe { EnumWindows(enum_proc, &mut ctx as *mut EnumCtx as isize) };
}

/// `GetClassNameA` into 64 bytes, as the C++ launcher reads it.
pub fn class_name_a(hwnd: Handle) -> Vec<u8> {
    let mut buf = [0u8; 64];
    // SAFETY: at most 64 bytes written.
    unsafe { GetClassNameA(hwnd, buf.as_mut_ptr(), 64) };
    buf[..buf.iter().position(|&c| c == 0).unwrap_or(64)].to_vec()
}

/// `GetWindowTextA` into 256 bytes, as the C++ launcher reads it.
pub fn window_text_a(hwnd: Handle) -> Vec<u8> {
    let mut buf = [0u8; 256];
    // SAFETY: at most 256 bytes written.
    unsafe { GetWindowTextA(hwnd, buf.as_mut_ptr(), 256) };
    buf[..buf.iter().position(|&c| c == 0).unwrap_or(256)].to_vec()
}

/// The process that owns a window (0 if unknown).
pub fn window_pid(hwnd: Handle) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is valid for the call.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

/// `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`.
pub fn set_per_monitor_v2() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
}

/// `LoadCursorW(nullptr, id)` (a system cursor).
pub fn system_cursor(id: usize) -> Handle {
    // SAFETY: MAKEINTRESOURCE ids of system cursors; no module.
    unsafe { LoadCursorW(0, id as *const u16) }
}

/// The work area of the primary monitor (left, top, right, bottom).
pub fn work_area() -> (i32, i32, i32, i32) {
    let mut r = WinRect::default();
    // SAFETY: `r` receives a RECT.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut WinRect).cast::<c_void>(), 0) };
    (r.left, r.top, r.right, r.bottom)
}

/// `ScreenToClient` of a point.
pub fn screen_to_client(hwnd: Handle, x: i32, y: i32) -> (i32, i32) {
    let mut p = Point { x, y };
    // SAFETY: `p` is valid for the call.
    unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

/// The launcher's window: class `VigilLauncher` (CS_OWNDC, `icon` resource of this executable, the arrow
/// cursor), `WS_EX_APPWINDOW`, `WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX` at (x, y, w, h).
pub fn create_launcher_window(proc_: WndProc, icon: u16, title: &str, x: i32, y: i32, w: i32, h: i32) -> Handle {
    let inst = exe_module();
    let class = wide("VigilLauncher");
    let title = wide(title);
    let wc = WndClassW {
        style: CS_OWNDC,
        wnd_proc: proc_,
        cls_extra: 0,
        wnd_extra: 0,
        instance: inst,
        // SAFETY: MAKEINTRESOURCE id of this module's icon.
        icon: unsafe { LoadIconW(inst, icon as usize as *const u16) },
        cursor: system_cursor(IDC_ARROW),
        background: 0,
        menu_name: std::ptr::null(),
        class_name: class.as_ptr(),
    };
    // SAFETY: `wc` and the strings outlive both calls; the class is registered before use.
    unsafe {
        RegisterClassW(&wc);
        CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        )
    }
}

/// `DwmSetWindowAttribute` with a 4-byte value (corner preference 33, dark mode 20).
pub fn dwm_set_u32(hwnd: Handle, attr: u32, value: u32) {
    // SAFETY: `value` is a 4-byte value valid for the call.
    unsafe { DwmSetWindowAttribute(hwnd, attr, (&value as *const u32).cast::<c_void>(), 4) };
}

pub fn show(hwnd: Handle) {
    ShowWindow(hwnd, SW_SHOW);
}

/// Shows the window without giving it the keyboard.
pub fn show_quietly(hwnd: Handle) {
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

/// Lets the window of this process come to the front by itself, which Windows allows only to whom the player has just clicked.
pub fn let_come_to_front(pid: u32) {
    AllowSetForegroundWindow(pid);
}

/// Puts the window above the others, a borderless fullscreen game too, and leaves the keyboard where it is. Windows
/// refuses `SetForegroundWindow` once the user has clicked elsewhere; this it does not. With `stays` the window
/// remains above; without, the next window clicked covers it.
pub fn raise(hwnd: Handle, stays: bool) {
    const HWND_TOPMOST: Handle = -1;
    const HWND_NOTOPMOST: Handle = -2;
    const SWP_NOSIZE_NOMOVE_NOACTIVATE: u32 = 0x0001 | 0x0002 | 0x0010;
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE_NOMOVE_NOACTIVATE);
    if !stays {
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOSIZE_NOMOVE_NOACTIVATE);
    }
}

/// Sets a 32-bit RGBA, double-buffered pixel format without depth (the C++ launcher's request) and
/// creates a current OpenGL context. 0 on failure.
pub fn gl_context(dc: Handle) -> Handle {
    let pfd = PixelFormatDescriptor {
        n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
        n_version: 1,
        dw_flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
        i_pixel_type: 0,
        c_color_bits: 32,
        ..PixelFormatDescriptor::default()
    };
    // SAFETY: `pfd` is a valid descriptor for both calls.
    unsafe {
        let fmt = ChoosePixelFormat(dc, &pfd);
        SetPixelFormat(dc, fmt, &pfd);
    }
    let rc = wglCreateContext(dc);
    if rc != 0 {
        wglMakeCurrent(dc, rc);
    }
    rc
}

/// Pumps every pending message (`PeekMessageW(PM_REMOVE)`, translate, dispatch); false once WM_QUIT
/// was among them (it is still dispatched, as the C++ loop does).
pub fn pump_messages() -> bool {
    let mut running = true;
    // SAFETY: an all-zero MSG is valid.
    let mut msg: Msg = unsafe { std::mem::zeroed() };
    // SAFETY: `msg` is valid for every call; messages are dispatched on the thread that owns the window.
    unsafe {
        while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                running = false;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    running
}

// ── shell32, ole32: folders, ShellExecute, shortcuts ─────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Guid(u32, u16, u16, [u8; 8]);

const FOLDERID_LOCAL_APP_DATA: Guid =
    Guid(0xF1B3_2785, 0x6FBA, 0x4FCF, [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91]);
const CLSID_SHELL_LINK: Guid = Guid(0x0002_1401, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_ISHELL_LINK_W: Guid = Guid(0x0002_14F9, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPERSIST_FILE: Guid = Guid(0x0000_010B, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const CSIDL_APPDATA: i32 = 0x001A;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;
pub const STGM_READ: u32 = 0x0;
pub const STGM_READWRITE: u32 = 0x2;
const SLGP_RAWPATH: u32 = 0x4;
const SHCNE_RENAMEITEM: i32 = 0x0000_0001;
const SHCNE_UPDATEITEM: i32 = 0x0000_2000;
const SHCNF_PATHW: u32 = 0x0005;

// SAFETY: the documented shell32.dll / ole32.dll exports with their C signatures.
#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: Handle, out: *mut *mut u16) -> i32;
    fn SHGetFolderPathW(hwnd: Handle, csidl: i32, token: Handle, flags: u32, out: *mut u16) -> i32;
    fn ShellExecuteW(
        hwnd: Handle,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> Handle;
    fn SHChangeNotify(event: i32, flags: u32, a: *const c_void, b: *const c_void);
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub safe fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    pub safe fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: *mut c_void,
        ctx: u32,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
    fn CoTaskMemFree(p: *mut c_void);
}

/// `SHGetKnownFolderPath(FOLDERID_LocalAppData)`; None on failure.
pub fn local_app_data() -> Option<PathBuf> {
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: `p` receives a CoTaskMem string (freed below, also on failure, as the C++ code does).
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_LOCAL_APP_DATA, 0, 0, &mut p) };
    let mut out = None;
    if hr >= 0 && !p.is_null() {
        // SAFETY: on success `p` is a NUL-terminated string.
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        // SAFETY: `len` units precede the terminator.
        out = Some(path_of_wide(unsafe { std::slice::from_raw_parts(p, len) }));
    }
    if !p.is_null() {
        // SAFETY: `p` was allocated by the shell with CoTaskMemAlloc.
        unsafe { CoTaskMemFree(p.cast::<c_void>()) };
    }
    out
}

/// `SHGetFolderPathW(CSIDL_APPDATA, SHGFP_TYPE_CURRENT)`: the HRESULT and the path.
pub fn roaming_app_data() -> (i32, PathBuf) {
    let mut buf = [0u16; 260];
    // SAFETY: the API writes at most MAX_PATH characters.
    let hr = unsafe { SHGetFolderPathW(0, CSIDL_APPDATA, 0, 0, buf.as_mut_ptr()) };
    (hr, path_of_wide(&from_wide_buf(&buf)))
}

/// `ShellExecuteW(nullptr, L"open", path, …, SW_SHOWNORMAL)`.
pub fn shell_open(path: &Path) {
    let (op, file) = (wide("open"), wide_path(path));
    // SAFETY: NUL-terminated strings; null parameters and directory.
    unsafe { ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// `SHChangeNotify(SHCNE_RENAMEITEM, SHCNF_PATHW, from, to)`.
pub fn notify_renamed(from: &Path, to: &Path) {
    let (a, b) = (wide_path(from), wide_path(to));
    // SAFETY: NUL-terminated paths, as SHCNF_PATHW requires.
    unsafe { SHChangeNotify(SHCNE_RENAMEITEM, SHCNF_PATHW, a.as_ptr().cast(), b.as_ptr().cast()) };
}

/// `SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, path, nullptr)`.
pub fn notify_updated(path: &Path) {
    let a = wide_path(path);
    // SAFETY: a NUL-terminated path, as SHCNF_PATHW requires.
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, a.as_ptr().cast(), std::ptr::null()) };
}

/// `CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED)`.
pub fn co_initialize() -> i32 {
    CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED)
}

#[repr(C)]
struct WinFindDataW([u32; 148]);

type QueryInterfaceFn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
type GetPathFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut WinFindDataW, u32) -> i32;
type GetDescriptionFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32;
type SetStringFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type LoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
type SaveFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;

/// A COM interface pointer, released when dropped.
struct ComPtr(*mut c_void);

impl ComPtr {
    /// The `index`th entry of the interface's vtable.
    fn slot(&self, index: usize) -> *const c_void {
        // SAFETY: a COM pointer points to a pointer to its vtable; `index` is within the interface's
        // documented vtable (IShellLinkW: 21 entries, IPersistFile: 9).
        unsafe { *(*(self.0 as *const *const *const c_void)).add(index) }
    }
    fn query(&self, iid: &Guid) -> Result<ComPtr, i32> {
        let mut out: *mut c_void = std::ptr::null_mut();
        // SAFETY: slot 0 of every COM interface is QueryInterface.
        let hr = unsafe { std::mem::transmute::<*const c_void, QueryInterfaceFn>(self.slot(0))(self.0, iid, &mut out) };
        if hr < 0 || out.is_null() { Err(hr) } else { Ok(ComPtr(out)) }
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: slot 2 of every COM interface is Release; the pointer is released once.
            unsafe { std::mem::transmute::<*const c_void, ReleaseFn>(self.slot(2))(self.0) };
        }
    }
}

/// A shell shortcut (`CLSID_ShellLink` with its `IShellLinkW` and, once queried, `IPersistFile`).
pub struct ShellLink {
    link: ComPtr,
    file: Option<ComPtr>,
}

/// An HRESULT failure.
pub type HResult = i32;

impl ShellLink {
    /// `CoCreateInstance(CLSID_ShellLink, IID_IShellLinkW)`.
    pub fn new() -> Result<ShellLink, HResult> {
        let mut out: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid GUIDs and output pointer; COM is initialized by the caller.
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_SHELL_LINK,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ISHELL_LINK_W,
                &mut out,
            )
        };
        if hr < 0 || out.is_null() {
            return Err(hr);
        }
        Ok(ShellLink { link: ComPtr(out), file: None })
    }

    fn persist(&mut self) -> Result<&ComPtr, HResult> {
        if self.file.is_none() {
            self.file = Some(self.link.query(&IID_IPERSIST_FILE)?);
        }
        Ok(self.file.as_ref().expect("queried"))
    }

    /// `QueryInterface(IPersistFile)` then `Load(path, mode)`.
    pub fn load(&mut self, path: &Path, mode: u32) -> Result<(), HResult> {
        let w = wide_path(path);
        let file = self.persist()?;
        // SAFETY: IPersistFile slot 5 is Load(LPCOLESTR, DWORD); `w` is NUL-terminated.
        let hr = unsafe { std::mem::transmute::<*const c_void, LoadFn>(file.slot(5))(file.0, w.as_ptr(), mode) };
        if hr < 0 { Err(hr) } else { Ok(()) }
    }

    /// `IPersistFile::Save(path, TRUE)`.
    pub fn save(&mut self, path: &Path) -> Result<(), HResult> {
        let w = wide_path(path);
        let file = self.persist()?;
        // SAFETY: IPersistFile slot 6 is Save(LPCOLESTR, BOOL); `w` is NUL-terminated.
        let hr = unsafe { std::mem::transmute::<*const c_void, SaveFn>(file.slot(6))(file.0, w.as_ptr(), 1) };
        if hr < 0 { Err(hr) } else { Ok(()) }
    }

    /// `GetPath(MAX_PATH, SLGP_RAWPATH)`.
    pub fn path(&self) -> Result<Vec<u16>, HResult> {
        let mut buf = [0u16; 260];
        let mut fd = WinFindDataW([0; 148]);
        // SAFETY: IShellLinkW slot 3 is GetPath(LPWSTR, int, WIN32_FIND_DATAW*, DWORD); the buffers
        // hold MAX_PATH characters and a WIN32_FIND_DATAW (592 bytes).
        let hr = unsafe {
            std::mem::transmute::<*const c_void, GetPathFn>(self.link.slot(3))(
                self.link.0,
                buf.as_mut_ptr(),
                260,
                &mut fd,
                SLGP_RAWPATH,
            )
        };
        if hr < 0 { Err(hr) } else { Ok(from_wide_buf(&buf)) }
    }

    /// `GetDescription(1024)`.
    pub fn description(&self) -> Result<Vec<u16>, HResult> {
        let mut buf = [0u16; 1024];
        // SAFETY: IShellLinkW slot 6 is GetDescription(LPWSTR, int); the buffer holds 1024 characters.
        let hr = unsafe {
            std::mem::transmute::<*const c_void, GetDescriptionFn>(self.link.slot(6))(
                self.link.0,
                buf.as_mut_ptr(),
                1024,
            )
        };
        if hr < 0 { Err(hr) } else { Ok(from_wide_buf(&buf)) }
    }

    /// `SetDescription(text)`.
    pub fn set_description(&self, text: &[u16]) -> Result<(), HResult> {
        let mut w = text.to_vec();
        w.push(0);
        // SAFETY: IShellLinkW slot 7 is SetDescription(LPCWSTR); `w` is NUL-terminated.
        let hr =
            unsafe { std::mem::transmute::<*const c_void, SetStringFn>(self.link.slot(7))(self.link.0, w.as_ptr()) };
        if hr < 0 { Err(hr) } else { Ok(()) }
    }

    /// `SetPath(path)`.
    pub fn set_path(&self, path: &Path) -> Result<(), HResult> {
        let w = wide_path(path);
        // SAFETY: IShellLinkW slot 20 is SetPath(LPCWSTR); `w` is NUL-terminated.
        let hr =
            unsafe { std::mem::transmute::<*const c_void, SetStringFn>(self.link.slot(20))(self.link.0, w.as_ptr()) };
        if hr < 0 { Err(hr) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "system" fn procedure(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    /// The first of the two in the system's order, which is front to back.
    fn front(a: Handle, b: Handle) -> Handle {
        let mut first = 0;
        enum_windows(|w| {
            if first == 0 && (w == a || w == b) {
                first = w;
            }
        });
        first
    }

    #[test]
    fn a_raised_window_is_above_a_game_that_has_the_keyboard() {
        // Never shown: the order of windows is kept for hidden ones too.
        let window = |title| create_launcher_window(procedure, 0, title, -4000, -4000, 32, 32);
        let (message, game) = (window("message"), window("game"));
        assert!(message != 0 && game != 0);
        raise(game, false);
        assert_eq!(front(message, game), game);
        raise(message, false);
        assert_eq!(front(message, game), message);
        raise(game, false);
        assert_eq!(front(message, game), game, "a click on the game covers a message that does not stay");
        raise(message, true);
        raise(game, false);
        assert_eq!(front(message, game), message, "and not one that stays");
        DestroyWindow(message);
        DestroyWindow(game);
    }
}

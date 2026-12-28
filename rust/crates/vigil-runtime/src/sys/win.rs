//! The window calls the runtime makes.

use std::ffi::c_void;

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

// SAFETY: the documented user32/opengl32/shell32 exports with their C signatures; the `safe` ones take values.
#[link(name = "user32")]
unsafe extern "system" {
    safe fn WindowFromDC(hdc: usize) -> usize;
    fn GetClientRect(hwnd: usize, rect: *mut Rect) -> i32;
    safe fn MapVirtualKeyA(code: u32, map_type: u32) -> u32;
    safe fn GetKeyState(vk: i32) -> i16;
    safe fn LoadCursorA(instance: usize, id: usize) -> usize;
    safe fn SetCursor(cursor: usize) -> usize;
}

#[link(name = "opengl32")]
unsafe extern "system" {
    safe fn wglGetCurrentContext() -> usize;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteA(
        hwnd: usize,
        op: *const u8,
        file: *const u8,
        params: *const u8,
        dir: *const u8,
        show: i32,
    ) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn PeekNamedPipe(pipe: usize, to: *mut u8, size: u32, read: *mut u32, holds: *mut u32, left: *mut u32) -> i32;
}

/// How many bytes wait in this end of a named pipe.
pub fn pipe_holds(pipe: &std::fs::File) -> std::io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    let (mut holds, none) = (0, std::ptr::null_mut());
    // SAFETY: the file's own open handle; nothing is read, and `holds` outlives the call.
    let ok = unsafe { PeekNamedPipe(pipe.as_raw_handle() as usize, std::ptr::null_mut(), 0, none, &mut holds, none) };
    if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(holds) }
}

/// Whether this thread draws with OpenGL.
pub fn has_gl_context() -> bool {
    wglGetCurrentContext() != 0
}

pub fn window_from_dc(hdc: usize) -> usize {
    WindowFromDC(hdc)
}

/// `GetClientRect`: whether it succeeded, and left, top, right, bottom (zero when it failed).
pub fn client_rect(hwnd: usize) -> (bool, [i32; 4]) {
    let mut r = Rect::default();
    // SAFETY: a writable RECT.
    let ok = unsafe { GetClientRect(hwnd, &mut r) } != 0;
    (ok, [r.left, r.top, r.right, r.bottom])
}

pub fn map_virtual_key(code: u32, map_type: u32) -> u32 {
    MapVirtualKeyA(code, map_type)
}

pub fn key_state(vk: i32) -> i16 {
    GetKeyState(vk)
}

/// `SetCursor(LoadCursorA(nullptr, id))` for a system cursor id (IDC_*).
pub fn set_system_cursor(id: usize) {
    SetCursor(LoadCursorA(0, id));
}

/// `ShellExecuteA(nullptr, "open", path, …, SW_SHOWNORMAL)`: its result.
pub fn shell_open(path: &[u8]) -> usize {
    let mut p = path.to_vec();
    p.push(0);
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe { ShellExecuteA(0, c"open".as_ptr().cast(), p.as_ptr(), std::ptr::null(), std::ptr::null(), 1) as usize }
}

//! The platform the toolkit draws on: OpenGL (`sys/opengl.rs`, `sys/modern.rs`), WGL, GDI (fonts and
//! glyph outlines), user32 (the preview's window, key names) and winmm (interface sounds) — hand-written
//! bindings, with its parts in `sys/` the only module of `vigil-ui` with `unsafe` code.
//!
//! Functions that take only values are declared `safe` in their `unsafe extern` blocks: calling them
//! cannot violate memory safety (without a current GL context a GL call is a no-op that sets an error).
//! Functions that take pointers are declared unsafe and wrapped here with slices and owned buffers.
#![allow(unsafe_code)]
#![allow(non_snake_case, clippy::too_many_arguments, missing_debug_implementations)]

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};

pub mod modern;
pub mod opengl;
mod wave;

pub use opengl::*;
pub use wave::play_wav;

/// A Win32 handle (`HWND`, `HDC`, `HGLRC`, `HFONT`, `HANDLE`, `HMODULE`); 0 = none.
pub type Handle = isize;

// ── WGL ──────────────────────────────────────────────────────────────────────────────────────

// SAFETY: these are the documented opengl32.dll exports with their C signatures; they take only values.
#[link(name = "opengl32")]
unsafe extern "system" {
    pub safe fn wglGetCurrentContext() -> Handle;
    pub safe fn wglCreateContext(dc: Handle) -> Handle;
    pub safe fn wglMakeCurrent(dc: Handle, rc: Handle) -> i32;
    pub safe fn wglDeleteContext(rc: Handle) -> i32;
}

// ── GDI ──────────────────────────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TextMetricW {
    pub tmHeight: i32,
    pub tmAscent: i32,
    pub tmDescent: i32,
    pub tmInternalLeading: i32,
    pub tmExternalLeading: i32,
    pub tmAveCharWidth: i32,
    pub tmMaxCharWidth: i32,
    pub tmWeight: i32,
    pub tmOverhang: i32,
    pub tmDigitizedAspectX: i32,
    pub tmDigitizedAspectY: i32,
    pub tmFirstChar: u16,
    pub tmLastChar: u16,
    pub tmDefaultChar: u16,
    pub tmBreakChar: u16,
    pub tmItalic: u8,
    pub tmUnderlined: u8,
    pub tmStruckOut: u8,
    pub tmPitchAndFamily: u8,
    pub tmCharSet: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KerningPair {
    pub first: u16,
    pub second: u16,
    pub amount: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GlyphMetrics {
    pub black_box_x: u32,
    pub black_box_y: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub cell_inc_x: i16,
    pub cell_inc_y: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Fixed {
    fract: u16,
    value: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Mat2 {
    m11: Fixed,
    m12: Fixed,
    m21: Fixed,
    m22: Fixed,
}

pub const FW_DONTCARE: i32 = 0;
pub const FW_NORMAL: i32 = 400;
pub const FW_MEDIUM: i32 = 500;
pub const FW_SEMIBOLD: i32 = 600;
pub const DEFAULT_CHARSET: u32 = 1;
pub const OUT_DEFAULT_PRECIS: u32 = 0;
pub const OUT_TT_ONLY_PRECIS: u32 = 7;
pub const CLIP_DEFAULT_PRECIS: u32 = 0;
pub const ANTIALIASED_QUALITY: u32 = 4;
pub const DEFAULT_PITCH: u32 = 0;
const GGO_GRAY8_BITMAP: u32 = 6;
const GDI_ERROR: u32 = 0xFFFF_FFFF;

// SAFETY: the documented gdi32.dll exports with their C signatures.
#[link(name = "gdi32")]
unsafe extern "system" {
    pub safe fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub safe fn DeleteDC(dc: Handle) -> i32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        outprec: u32,
        clipprec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    pub safe fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    pub safe fn DeleteObject(obj: Handle) -> i32;
    fn GetTextFaceW(dc: Handle, n: i32, out: *mut u16) -> i32;
    fn GetTextMetricsW(dc: Handle, out: *mut TextMetricW) -> i32;
    fn GetKerningPairsW(dc: Handle, n: u32, out: *mut KerningPair) -> u32;
    fn GetGlyphOutlineW(
        dc: Handle,
        ch: u32,
        fmt: u32,
        gm: *mut GlyphMetrics,
        cb: u32,
        buf: *mut c_void,
        mat: *const Mat2,
    ) -> u32;
    fn AddFontMemResourceEx(data: *const c_void, size: u32, reserved: *mut c_void, count: *mut u32) -> Handle;
    pub safe fn RemoveFontMemResourceEx(h: Handle) -> i32;
    fn ChoosePixelFormat(dc: Handle, pfd: *const PixelFormatDescriptor) -> i32;
    safe fn SwapBuffers(dc: Handle) -> i32;
    fn SetPixelFormat(dc: Handle, fmt: i32, pfd: *const PixelFormatDescriptor) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn create_font(px: i32, weight: i32, out_precision: u32, face: &str) -> Handle {
    let w = wide(face);
    // SAFETY: `w` is a NUL-terminated UTF-16 face name that outlives the call.
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            out_precision,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH,
            w.as_ptr(),
        )
    }
}

/// The face name selected into `dc`.
pub fn text_face(dc: Handle) -> Vec<u16> {
    let mut buf = [0u16; 64];
    // SAFETY: at most 64 UTF-16 units written to `buf`.
    unsafe { GetTextFaceW(dc, 64, buf.as_mut_ptr()) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(64);
    buf[..n].to_vec()
}

pub fn text_metrics(dc: Handle) -> TextMetricW {
    let mut tm = TextMetricW::default();
    // SAFETY: one TEXTMETRICW written to `tm`.
    unsafe { GetTextMetricsW(dc, &mut tm) };
    tm
}

/// The font's kerning pairs, read as `Fonts::Impl::atlas` reads them (0 or ≥ 100 000: none).
pub fn kerning_pairs(dc: Handle) -> Vec<KerningPair> {
    // SAFETY: a null buffer with count 0 asks for the number of pairs.
    let n = unsafe { GetKerningPairsW(dc, 0, std::ptr::null_mut()) };
    if n == 0 || n >= 100_000 {
        return Vec::new();
    }
    let mut v = vec![KerningPair::default(); n as usize];
    // SAFETY: room for `n` pairs.
    unsafe { GetKerningPairsW(dc, n, v.as_mut_ptr()) };
    v
}

/// `GetGlyphOutlineW(GGO_GRAY8_BITMAP)` with the identity matrix: the metrics and, when the glyph has
/// a bitmap, its bytes (rows padded to 4 bytes, values 0..64).
pub fn glyph_gray8(dc: Handle, cp: u32) -> (GlyphMetrics, Option<Vec<u8>>) {
    let one = Fixed { fract: 0, value: 1 };
    let zero = Fixed { fract: 0, value: 0 };
    let identity = Mat2 { m11: one, m12: zero, m21: zero, m22: one };
    let mut gm = GlyphMetrics::default();
    // SAFETY: a size query (no buffer); `gm` and `identity` are valid for the call.
    let size = unsafe { GetGlyphOutlineW(dc, cp, GGO_GRAY8_BITMAP, &mut gm, 0, std::ptr::null_mut(), &identity) };
    if size == GDI_ERROR || size == 0 {
        return (gm, None);
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` holds the `size` bytes the query asked for.
    unsafe { GetGlyphOutlineW(dc, cp, GGO_GRAY8_BITMAP, &mut gm, size, buf.as_mut_ptr().cast::<c_void>(), &identity) };
    (gm, Some(buf))
}

/// Registers a font from memory for this process; 0 on failure.
pub fn add_font_mem(data: &'static [u8]) -> Handle {
    let mut count = 0u32;
    // SAFETY: GDI copies the font data during the call; `count` receives the number of faces.
    unsafe { AddFontMemResourceEx(data.as_ptr().cast::<c_void>(), data.len() as u32, std::ptr::null_mut(), &mut count) }
}

// ── user32, kernel32: the preview's window ───────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PixelFormatDescriptor {
    pub n_size: u16,
    pub n_version: u16,
    pub dw_flags: u32,
    pub i_pixel_type: u8,
    pub c_color_bits: u8,
    pub rest: [u8; 18],
    pub dw_layer_mask: u32,
    pub dw_visible_mask: u32,
    pub dw_damage_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

type WndProc = extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassA {
    style: u32,
    wnd_proc: WndProc,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u8,
    class_name: *const u8,
}

const CS_OWNDC: u32 = 0x0020;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000_u32 as i32;
const PFD_DRAW_TO_WINDOW: u32 = 0x4;
const PFD_SUPPORT_OPENGL: u32 = 0x20;
const PFD_DOUBLEBUFFER: u32 = 0x1;
const MAPVK_VK_TO_VSC: u32 = 0;
const SW_SHOW: i32 = 5;
const PM_REMOVE: u32 = 1;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const WM_CLOSE: u32 = 0x0010;
const WM_SETCURSOR: u32 = 0x0020;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const HTCLIENT: usize = 1;

/// `MSG`.
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: [i32; 2],
}

// SAFETY: the documented user32.dll / kernel32.dll exports with their C signatures.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassA(wc: *const WndClassA) -> u16;
    fn CreateWindowExA(
        ex: u32,
        class: *const u8,
        title: *const u8,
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
    pub safe fn DefWindowProcA(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    pub safe fn GetDC(hwnd: Handle) -> Handle;
    pub safe fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    pub safe fn DestroyWindow(hwnd: Handle) -> i32;
    fn AdjustWindowRect(r: *mut Rect, style: u32, menu: i32) -> i32;
    pub safe fn MapVirtualKeyA(code: u32, map: u32) -> u32;
    fn GetKeyNameTextA(lparam: i32, out: *mut u8, n: i32) -> i32;
    safe fn ShowWindow(hwnd: Handle, show: i32) -> i32;
    fn PeekMessageA(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageA(msg: *const Msg) -> isize;
    fn GetClientRect(hwnd: Handle, r: *mut Rect) -> i32;
    safe fn GetKeyState(vk: i32) -> i16;
    safe fn LoadCursorA(inst: Handle, id: usize) -> Handle;
    safe fn SetCursor(cursor: Handle) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleA(name: *const u8) -> Handle;
}

/// What a shown window received (`GlWindow::events`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowEvent {
    Close,
    MouseMove(i32, i32),
    /// The left button: pressed, x, y.
    Button(bool, i32, i32),
    /// Wheel notches, up is positive.
    Wheel(f32),
    Char(u32),
    KeyDown {
        vk: i32,
        ctrl: bool,
        shift: bool,
    },
}

thread_local! {
    /// The events of this thread's shown window since the last `events` call; None before `show` (a capture's
    /// hidden window reads none).
    static EVENTS: RefCell<Option<Vec<WindowEvent>>> = const { RefCell::new(None) };
    /// The system cursor over the shown window (`IDC_*`).
    static CURSOR: Cell<usize> = const { Cell::new(IDC_ARROW) };
}

pub const IDC_ARROW: usize = 32512;
pub const IDC_IBEAM: usize = 32513;
pub const IDC_SIZEWE: usize = 32644;
pub const IDC_HAND: usize = 32649;

extern "system" fn wnd_proc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    let shown = EVENTS.with_borrow(Option::is_some);
    let (x, y) = (i32::from(lp as u16 as i16), i32::from((lp >> 16) as u16 as i16));
    let event = match msg {
        _ if !shown => None,
        WM_CLOSE => Some(WindowEvent::Close),
        WM_MOUSEMOVE => Some(WindowEvent::MouseMove(x, y)),
        WM_LBUTTONDOWN => Some(WindowEvent::Button(true, x, y)),
        WM_LBUTTONUP => Some(WindowEvent::Button(false, x, y)),
        WM_MOUSEWHEEL => Some(WindowEvent::Wheel(f32::from((wp >> 16) as u16 as i16) / 120.0)),
        WM_CHAR => Some(WindowEvent::Char(wp as u32)),
        WM_KEYDOWN => Some(WindowEvent::KeyDown {
            vk: wp as i32,
            ctrl: GetKeyState(VK_CONTROL) < 0,
            shift: GetKeyState(VK_SHIFT) < 0,
        }),
        WM_SETCURSOR if lp as usize & 0xFFFF == HTCLIENT => {
            SetCursor(LoadCursorA(0, CURSOR.get()));
            return 1;
        }
        _ => None,
    };
    let Some(event) = event else { return DefWindowProcA(hwnd, msg, wp, lp) };
    EVENTS.with_borrow_mut(|q| q.get_or_insert_default().push(event));
    0
}

/// A hidden window with an OpenGL context current on this thread, of its own pixel format.
pub struct GlWindow {
    pub hwnd: Handle,
    pub dc: Handle,
    pub rc: Handle,
}

impl GlWindow {
    pub fn create(w: i32, h: i32) -> Option<GlWindow> {
        GlWindow::with_version(w, h, None)
    }

    /// `core`: only the modern functions, of this version (32 for OpenGL 3.2), as newer versions of Minecraft have them.
    pub fn with_version(w: i32, h: i32, core: Option<i32>) -> Option<GlWindow> {
        // SAFETY: null asks for the executable's module.
        let inst = unsafe { GetModuleHandleA(std::ptr::null()) };
        let class = b"VigilPreviewRust\0";
        let wc = WndClassA {
            style: CS_OWNDC,
            wnd_proc,
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: 0,
            cursor: 0,
            background: 0,
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        // SAFETY: `wc` and its class name outlive the call (the name is static).
        unsafe { RegisterClassA(&wc) };
        let mut r = Rect { left: 0, top: 0, right: w, bottom: h };
        // SAFETY: `r` is valid for the call.
        unsafe { AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, 0) };
        // SAFETY: registered class, NUL-terminated strings, no parent or menu.
        let hwnd = unsafe {
            CreateWindowExA(
                0,
                class.as_ptr(),
                c"Vigil Preview (Rust)".as_ptr().cast(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                inst,
                std::ptr::null_mut(),
            )
        };
        if hwnd == 0 {
            return None;
        }
        let dc = GetDC(hwnd);
        let mut pfd = PixelFormatDescriptor {
            n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
            n_version: 1,
            dw_flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            i_pixel_type: 0,
            c_color_bits: 32,
            ..PixelFormatDescriptor::default()
        };
        pfd.rest[13] = 24; // cDepthBits
        // SAFETY: `pfd` is a valid descriptor for both calls.
        unsafe {
            let fmt = ChoosePixelFormat(dc, &pfd);
            SetPixelFormat(dc, fmt, &pfd);
        }
        let mut rc = wglCreateContext(dc);
        if rc == 0 || wglMakeCurrent(dc, rc) == 0 {
            return None;
        }
        if let Some(version) = core {
            rc = modern::core_context(dc, rc, version)?;
        }
        Some(GlWindow { hwnd, dc, rc })
    }

    /// Shows the window; from now on it answers input (`events`).
    pub fn show(&self) {
        EVENTS.set(Some(Vec::new()));
        ShowWindow(self.hwnd, SW_SHOW);
    }

    /// Dispatches the thread's waiting messages: what the shown window received, in order.
    pub fn events(&self) -> Vec<WindowEvent> {
        let mut msg = Msg::default();
        // SAFETY: a writable MSG, then the message PeekMessageA wrote to it.
        unsafe {
            while PeekMessageA(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageA(&msg);
            }
        }
        EVENTS.with_borrow_mut(|q| q.as_mut().map(std::mem::take)).unwrap_or_default()
    }

    /// The client area's width and height.
    pub fn size(&self) -> (i32, i32) {
        let mut r = Rect::default();
        // SAFETY: a writable RECT.
        unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right, r.bottom)
    }

    /// The cursor over the window (`IDC_*`), from its next WM_SETCURSOR.
    pub fn set_cursor(&self, id: usize) {
        CURSOR.set(id);
    }

    pub fn swap_buffers(&self) {
        SwapBuffers(self.dc);
    }
}

impl Drop for GlWindow {
    fn drop(&mut self) {
        wglMakeCurrent(0, 0);
        wglDeleteContext(self.rc);
        ReleaseDC(self.hwnd, self.dc);
        DestroyWindow(self.hwnd);
    }
}

/// `MapVirtualKeyA` + `GetKeyNameTextA`, as `keyName` falls back to them.
pub fn key_name_text(vk: i32) -> Option<String> {
    let scan = MapVirtualKeyA(vk as u32, MAPVK_VK_TO_VSC);
    if scan == 0 {
        return None;
    }
    let mut buf = [0u8; 64];
    // SAFETY: at most 64 bytes written to `buf`.
    let n = unsafe { GetKeyNameTextA((scan << 16) as i32, buf.as_mut_ptr(), 64) };
    if n <= 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(64);
    Some(String::from_utf8_lossy(&buf[..len]).into_owned())
}

// ── The clipboard (the text field's Ctrl+V) ──────────────────────────────────────────────────

const CF_TEXT: u32 = 1;

#[link(name = "user32")]
unsafe extern "system" {
    pub safe fn OpenClipboard(owner: Handle) -> i32;
    pub safe fn CloseClipboard() -> i32;
    pub safe fn GetClipboardData(format: u32) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(h: Handle) -> *const u8;
    fn GlobalUnlock(h: Handle) -> i32;
}

/// A clipboard of the program's own, for the tests of the interface: with one, neither the computer's clipboard is read nor
/// is anything put on it.
static OWN_CLIPBOARD: Mutex<Option<ClipboardImport>> = Mutex::new(None);

/// From now on this program has a clipboard of its own, which holds `content`.
pub fn use_own_clipboard(content: ClipboardImport) {
    *OWN_CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(content);
}

/// What is on the program's own clipboard; None when it uses the computer's.
pub fn own_clipboard() -> Option<ClipboardImport> {
    OWN_CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The clipboard's `CF_TEXT` bytes (up to the NUL), as `textField` reads them; None when it cannot be
/// opened or holds no text.
pub fn clipboard_text() -> Option<Vec<u8>> {
    if let Some(own) = own_clipboard() {
        return Some(own.text).filter(|t| !t.is_empty());
    }
    if OpenClipboard(0) == 0 {
        return None;
    }
    let mut out = None;
    let h = GetClipboardData(CF_TEXT);
    if h != 0 {
        // SAFETY: CF_TEXT data is a NUL-terminated byte string that stays valid while it is locked and
        // the clipboard is open.
        unsafe {
            let p = GlobalLock(h);
            if !p.is_null() {
                out = Some(std::ffi::CStr::from_ptr(p.cast()).to_bytes().to_vec());
                GlobalUnlock(h);
            }
        }
    }
    CloseClipboard();
    out
}

// ── The clipboard: copy, and import of files copied in Explorer ────────────────────────────────

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE: u32 = 0x0002;
const CP_UTF8: u32 = 65001;
const MAX_PATH: usize = 260;

#[link(name = "user32")]
unsafe extern "system" {
    pub safe fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: Handle) -> Handle;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalFree(mem: Handle) -> Handle;
    fn MultiByteToWideChar(cp: u32, flags: u32, s: *const u8, n: i32, w: *mut u16, wn: i32) -> i32;
    fn WideCharToMultiByte(
        cp: u32,
        flags: u32,
        w: *const u16,
        wn: i32,
        s: *mut u8,
        n: i32,
        default_char: *const u8,
        used_default: *mut i32,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragQueryFileW(drop: Handle, index: u32, file: *mut u16, n: u32) -> u32;
}

/// `copyToClipboard`: `text` (UTF-8, cut at the first NUL as the C string is) as `CF_UNICODETEXT`.
pub fn copy_to_clipboard(text: &[u8]) {
    if own_clipboard().is_some() {
        return use_own_clipboard(ClipboardImport { files: Vec::new(), text: text.to_vec() });
    }
    if OpenClipboard(0) == 0 {
        return;
    }
    EmptyClipboard();
    let mut c = text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())].to_vec();
    c.push(0);
    // SAFETY: `c` is NUL-terminated (length -1 reads up to it); the second call writes at most `n` units
    // into the locked block of `n` units; the block is handed to the clipboard or freed.
    unsafe {
        let n = MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, std::ptr::null_mut(), 0);
        if n > 0 {
            let mem = GlobalAlloc(GMEM_MOVEABLE, n as usize * 2);
            if mem != 0 {
                let p = GlobalLock(mem) as *mut u16;
                if !p.is_null() {
                    MultiByteToWideChar(CP_UTF8, 0, c.as_ptr(), -1, p, n);
                    GlobalUnlock(mem);
                    if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                        GlobalFree(mem);
                    }
                } else {
                    GlobalFree(mem);
                }
            }
        }
    }
    CloseClipboard();
}

/// A file for programs that take one with Ctrl+V, as if it was copied in its folder. Whether it is there now.
pub fn copy_file(path: &std::path::Path) -> bool {
    if own_clipboard().is_some() {
        use_own_clipboard(ClipboardImport { files: vec![path.to_owned()], text: Vec::new() });
        return true;
    }
    // A DROPFILES structure: where the names begin, no point, and that they are wide; the list ends with an empty name.
    let mut drop: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
    let name = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str());
    drop.extend(name.chain([0, 0]).flat_map(u16::to_le_bytes));
    if OpenClipboard(0) == 0 {
        return false;
    }
    EmptyClipboard();
    // SAFETY: the locked block has `drop.len()` bytes; it is handed to the clipboard or freed.
    let there = unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, drop.len());
        let p = if mem != 0 { GlobalLock(mem) as *mut u8 } else { std::ptr::null_mut() };
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(drop.as_ptr(), p, drop.len());
            GlobalUnlock(mem);
        }
        let there = !p.is_null() && SetClipboardData(CF_HDROP, mem) != 0;
        if !there && mem != 0 {
            GlobalFree(mem);
        }
        there
    };
    CloseClipboard();
    there
}

/// A picture for programs that take one with Ctrl+V: `rgba` has its rows from the top. Whether it is there now.
pub fn copy_picture(w: usize, h: usize, rgba: &[u8]) -> bool {
    const CF_DIB: u32 = 8;
    const HEADER: usize = 40;
    if w == 0 || h == 0 || rgba.len() != w * h * 4 || w > 16384 || h > 16384 {
        return false;
    }
    if own_clipboard().is_some() {
        use_own_clipboard(ClipboardImport { files: Vec::new(), text: format!("a picture of {w} x {h}").into_bytes() });
        return true;
    }
    // A BITMAPINFOHEADER: 32 bits each pixel, not compressed, rows from the bottom.
    let mut dib = Vec::with_capacity(HEADER + rgba.len());
    dib.extend_from_slice(&(HEADER as u32).to_le_bytes());
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes());
    dib.extend_from_slice(&[1, 0, 32, 0]);
    dib.resize(HEADER, 0);
    for row in rgba.chunks_exact(w * 4).rev() {
        dib.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    }
    if OpenClipboard(0) == 0 {
        return false;
    }
    EmptyClipboard();
    let mut there = false;
    // SAFETY: the locked block has `dib.len()` bytes, and exactly those are written; it is handed to the clipboard or freed.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, dib.len());
        if mem != 0 {
            let p = GlobalLock(mem) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(dib.as_ptr(), p, dib.len());
                GlobalUnlock(mem);
                there = SetClipboardData(CF_DIB, mem) != 0;
            }
            if !there {
                GlobalFree(mem);
            }
        }
    }
    CloseClipboard();
    there
}

/// What the clipboard holds for an import: up to 32 files copied in Explorer (`CF_HDROP`), or else its text as UTF-8 (under 9
/// MB). File names stay wide paths, so a file opens whatever its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardImport {
    pub files: Vec<std::path::PathBuf>,
    pub text: Vec<u8>,
}

pub fn read_clipboard_for_import() -> ClipboardImport {
    if let Some(own) = own_clipboard() {
        return own;
    }
    let mut out = ClipboardImport::default();
    if OpenClipboard(0) == 0 {
        return out;
    }
    let h = GetClipboardData(CF_HDROP);
    if h != 0 {
        // SAFETY: CF_HDROP data is an HDROP while locked; every buffer passed is as large as declared.
        unsafe {
            let drop = GlobalLock(h);
            if !drop.is_null() {
                let d = drop as Handle;
                let n = DragQueryFileW(d, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
                for i in 0..n.min(32) {
                    let mut path = [0u16; MAX_PATH];
                    if DragQueryFileW(d, i, path.as_mut_ptr(), MAX_PATH as u32) != 0 {
                        use std::os::windows::ffi::OsStringExt;
                        let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
                        out.files.push(std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..len])));
                    }
                }
                GlobalUnlock(h);
            }
        }
    }
    if out.files.is_empty() {
        let h = GetClipboardData(CF_UNICODETEXT);
        if h != 0 {
            // SAFETY: CF_UNICODETEXT is NUL-terminated UTF-16 while locked; the second call writes `n`
            // bytes into a buffer of `n` bytes.
            unsafe {
                let w = GlobalLock(h) as *const u16;
                if !w.is_null() {
                    let n = WideCharToMultiByte(
                        CP_UTF8,
                        0,
                        w,
                        -1,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                    );
                    if n > 1 && n < 9 * 1024 * 1024 {
                        let mut buf = vec![0u8; n as usize];
                        WideCharToMultiByte(
                            CP_UTF8,
                            0,
                            w,
                            -1,
                            buf.as_mut_ptr(),
                            n,
                            std::ptr::null(),
                            std::ptr::null_mut(),
                        );
                        buf.truncate(n as usize - 1);
                        out.text = buf;
                    }
                    GlobalUnlock(h);
                }
            }
        }
    }
    CloseClipboard();
    out
}

// ── Local time (the C runtime's `localtime_s`) ─────────────────────────────────────────────────

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
}

unsafe extern "C" {
    fn _localtime64_s(tm: *mut Tm, t: *const i64) -> i32;
}

/// Broken-down local time of `t` (seconds since 1970) as `localtime_s` gives it: (year, month 1–12,
/// day, hour, minute, second); None where the CRT refuses (outside `0 ..= 32 536 799 999`, checked
/// first: with the default invalid-parameter handler the CRT would terminate the process).
pub fn local_time(t: i64) -> Option<(i32, i32, i32, i32, i32, i32)> {
    if !(0..=32_536_799_999).contains(&t) {
        return None;
    }
    let mut tm = Tm::default();
    // SAFETY: both pointers are valid for the call.
    let r = unsafe { _localtime64_s(&mut tm, &t) };
    if r != 0 {
        return None;
    }
    Some((tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec))
}

// ── Memory (the test programs) ───────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Default)]
struct JobLimits {
    times: [i64; 2],
    flags: u32,
    sets: [usize; 2],
    active: u32,
    affinity: usize,
    classes: [u32; 2],
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peaks: [usize; 2],
}

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    size: u32,
    faults: u32,
    sets: [usize; 6],
    commit: usize,
    commit_peak: usize,
}

// SAFETY: the documented kernel32.dll exports with their C signatures.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, size: u32) -> i32;
    safe fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    safe fn GetCurrentProcess() -> Handle;
    fn K32GetProcessMemoryInfo(process: Handle, out: *mut MemoryCounters, size: u32) -> i32;
}

/// From now on Windows gives this program no more than `mb` of memory: a leak ends a test program, not the computer. Every
/// test program that draws calls it first.
pub fn limit_memory(mb: usize) {
    const PROCESS_MEMORY: u32 = 0x100;
    let limits = JobLimits { flags: PROCESS_MEMORY, process_memory: mb << 20, ..JobLimits::default() };
    // SAFETY: a job without a name; `limits` is JOBOBJECT_EXTENDED_LIMIT_INFORMATION (class 9) with its size. The handle stays open:
    // the limit lasts as long as the program.
    let ok = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        SetInformationJobObject(job, 9, (&raw const limits).cast(), size_of::<JobLimits>() as u32) != 0
            && AssignProcessToJobObject(job, GetCurrentProcess()) != 0
    };
    assert!(ok, "the memory limit could not be set");
}

/// The most memory this program had at any time, in MB.
pub fn peak_memory_mb() -> usize {
    let mut m = MemoryCounters { size: size_of::<MemoryCounters>() as u32, ..MemoryCounters::default() };
    // SAFETY: `m` is PROCESS_MEMORY_COUNTERS with its size.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<MemoryCounters>() as u32) };
    m.commit_peak >> 20
}

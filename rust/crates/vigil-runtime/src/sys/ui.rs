//! The interface behind vigil-ffi (`src/shadow/rust_ui.{h,cpp}`'s `RustUi`), ported call for call
//! like [`super::engine`]: the runtime calls the same `vigil_rs_ui_*` functions with the same arguments,
//! and answers the interface's queries and actions through the same callbacks.

use super::engine::{check_rust_library, s, take};
use crate::ui_host::UiHost;
use std::ffi::c_void;
use vigil_rs::abi::{self as ffi, VigilRsEngine, VigilRsOut, VigilRsStr, VigilRsUi, VigilRsUiHost, VigilRsUiState};
use vigil_rs::{STATUS_OK, STATUS_PANICKED, STATUS_POISONED};

/// The engine handle a frame or trace reads (`EngineHost::rust().handle()`, or null).
#[derive(Clone, Copy, Debug)]
pub struct EngineHandle(pub *mut VigilRsEngine);

/// `RustUi::State`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UiState {
    pub frames: u64,
    pub open: bool,
    pub close_finished: bool,
    pub text_input_active: bool,
    pub cursor: i32,
}

/// The callbacks' context: the host answering for the duration of one `vigil_rs_ui_*` call.
struct Impl {
    host: Option<*mut (dyn UiHost + 'static)>,
}

impl Impl {
    fn with<R>(&mut self, f: impl FnOnce(&mut dyn UiHost) -> R) -> Option<R> {
        // SAFETY: `host` is set only while a `RustUi` call that borrowed the host mutably is running
        // on this thread (`RustUi::scoped`), and the interface calls back only from inside that call.
        self.host.map(|h| f(unsafe { &mut *h }))
    }
}

thread_local! {
    /// The callbacks' context of the `vigil_rs_ui_*` call in progress on this thread (strict replay).
    static ACTIVE: std::cell::Cell<*mut Impl> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// Strict replay: the interface's host query, answered as `query_cb` does, by the host of the
/// `vigil_rs_ui_*` call in progress on this thread (the tape replays the interface itself).
pub fn replay_query(kind: u32, arg: &[u8]) -> Vec<u8> {
    let p = ACTIVE.with(std::cell::Cell::get);
    if p.is_null() {
        return Vec::new();
    }
    // SAFETY: set by `RustUi::scoped` for the duration of its call on this thread, and cleared after.
    unsafe { &mut *p }.with(|h| h.answer(kind, arg)).unwrap_or_default()
}

/// Strict replay: the interface's host action, as `action_cb` performs it.
pub fn replay_action(kind: u32, arg: &[u8], number: f64) -> i32 {
    let p = ACTIVE.with(std::cell::Cell::get);
    if p.is_null() {
        return 0;
    }
    // SAFETY: as in `replay_query`.
    unsafe { &mut *p }.with(|h| h.perform(kind, arg, number)).unwrap_or(0)
}

unsafe extern "C" fn query_cb(ctx: *mut c_void, kind: u32, arg: VigilRsStr, out: *mut VigilRsOut) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `ctx` is the boxed `Impl` of a live `RustUi`; `arg` is valid for this call.
        let (me, a) = unsafe { (&mut *ctx.cast::<Impl>(), bytes(&arg)) };
        let answer = me.with(|h| h.answer(kind, a)).unwrap_or_default();
        // SAFETY: `out` is the interface's answer slot for this call.
        unsafe { ffi::vigil_rs_out_put(out, s(&answer)) };
    }));
}

unsafe extern "C" fn action_cb(ctx: *mut c_void, kind: u32, arg: VigilRsStr, number: f64) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: as in `query_cb`.
        let (me, a) = unsafe { (&mut *ctx.cast::<Impl>(), bytes(&arg)) };
        me.with(|h| h.perform(kind, a, number)).unwrap_or(0)
    }))
    .unwrap_or(0)
}

/// # Safety
/// `v` must describe `len` readable bytes (or be null) for the returned lifetime.
unsafe fn bytes<'a>(v: &VigilRsStr) -> &'a [u8] {
    if v.ptr.is_null() {
        &[]
    } else {
        // SAFETY: the caller's contract.
        unsafe { std::slice::from_raw_parts(v.ptr, v.len) }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExA(flags: u32, name: *const u8, module: *mut *mut c_void) -> i32;
    fn FindResourceA(module: *mut c_void, name: *const u8, kind: *const u8) -> *mut c_void;
    fn LoadResource(module: *mut c_void, res: *mut c_void) -> *mut c_void;
    fn SizeofResource(module: *mut c_void, res: *mut c_void) -> u32;
    fn LockResource(data: *mut c_void) -> *const c_void;
}

/// The interface's fonts when this code is not in Vigil.dll (the replay harness embeds the same files).
static FONTS: std::sync::OnceLock<[&'static [u8]; 4]> = std::sync::OnceLock::new();

/// Sets the fonts [`RustUi::create`] passes instead of the module's resources 201-204 (once per process).
pub fn set_fonts(fonts: [&'static [u8]; 4]) {
    let _ = FONTS.set(fonts);
}

/// Without Windows' resources the library brings its fonts through [`set_fonts`].
#[cfg(not(windows))]
fn font_resource(_id: u16) -> VigilRsStr {
    VigilRsStr { ptr: std::ptr::null(), len: 0 }
}

/// `fontResource(id)`: an RCDATA resource of the module this code is linked into.
#[cfg(windows)]
fn font_resource(id: u16) -> VigilRsStr {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    const RT_RCDATA: usize = 10;
    let none = VigilRsStr { ptr: std::ptr::null(), len: 0 };
    let mut module = std::ptr::null_mut();
    let anchor = font_resource as *const u8;
    // SAFETY: the documented calls; MAKEINTRESOURCE ids are passed as integer pointers, and a resource
    // stays mapped for the life of the module.
    unsafe {
        if GetModuleHandleExA(FROM_ADDRESS | UNCHANGED_REFCOUNT, anchor, &mut module) == 0 {
            return none;
        }
        let res = FindResourceA(module, usize::from(id) as *const u8, RT_RCDATA as *const u8);
        if res.is_null() {
            return none;
        }
        let data = LoadResource(module, res);
        let size = SizeofResource(module, res);
        let ptr = if data.is_null() { std::ptr::null() } else { LockResource(data) };
        if ptr.is_null() || size == 0 {
            return none;
        }
        VigilRsStr { ptr: ptr.cast(), len: size as usize }
    }
}

/// `RustUi`.
#[derive(Debug)]
pub struct RustUi {
    ui: *mut VigilRsUi,
    imp: Box<ImplBox>,
    failure: String,
    panicked: bool,
}

/// The boxed callback context (a stable address for `VigilRsUiHost::context`).
struct ImplBox(Impl);

impl std::fmt::Debug for ImplBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RustUiCallbacks")
    }
}

// SAFETY: the handle is used from the runtime's client thread only, as the C++ does; the runtime's
// lock serializes every call.
unsafe impl Send for RustUi {}

impl Default for RustUi {
    fn default() -> Self {
        RustUi {
            ui: std::ptr::null_mut(),
            imp: Box::new(ImplBox(Impl { host: None })),
            failure: String::new(),
            panicked: false,
        }
    }
}

impl Drop for RustUi {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustUi {
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }
    pub fn exists(&self) -> bool {
        !self.ui.is_null()
    }

    /// Runs `f` with `host` answering the interface's callbacks.
    fn scoped<R>(&mut self, host: &mut dyn UiHost, f: impl FnOnce(&mut Self) -> R) -> R {
        let p: *mut (dyn UiHost + '_) = host;
        // SAFETY: only the lifetime is erased; the pointer is cleared before `host`'s borrow ends.
        let p: *mut (dyn UiHost + 'static) = unsafe { std::mem::transmute(p) };
        self.imp.0.host = Some(p);
        let imp: *mut Impl = &mut self.imp.0;
        let prev = ACTIVE.with(|a| a.replace(imp));
        let r = f(self);
        ACTIVE.with(|a| a.set(prev));
        self.imp.0.host = None;
        r
    }

    fn check(&mut self, st: i32, what: &str) -> bool {
        if st == STATUS_OK {
            return true;
        }
        self.panicked = st == STATUS_PANICKED || st == STATUS_POISONED;
        let mut msg = Vec::new();
        if !self.ui.is_null() {
            // SAFETY: a live handle; a null buffer asks for the length.
            let n = unsafe { ffi::vigil_rs_ui_message(self.ui, std::ptr::null_mut(), 0) };
            msg.resize(n, 0);
            if !msg.is_empty() {
                // SAFETY: a live handle and a buffer of `msg.len()` bytes.
                unsafe { ffi::vigil_rs_ui_message(self.ui, msg.as_mut_ptr(), msg.len()) };
            }
        }
        let kind = match st {
            STATUS_PANICKED => " panicked",
            STATUS_POISONED => ": the interface is poisoned",
            _ => " was refused",
        };
        let msg = String::from_utf8_lossy(&msg);
        let tail = if msg.is_empty() { String::new() } else { format!(" ({msg})") };
        self.failure = format!("{what}{kind}{tail}");
        false
    }

    /// `create`: a fresh interface (its first command, 14, loads the host's declarations).
    pub fn create(&mut self, host: &mut dyn UiHost) -> bool {
        self.destroy();
        if let Err((why, _)) = check_rust_library() {
            self.failure = why;
            return false;
        }
        let ids = [201u16, 202, 203, 204];
        let cb = VigilRsUiHost {
            context: (&raw mut self.imp.0).cast(),
            query: Some(query_cb),
            action: Some(action_cb),
            fonts: match FONTS.get() {
                Some(f) => f.map(|b| VigilRsStr { ptr: b.as_ptr(), len: b.len() }),
                None => ids.map(font_resource),
            },
        };
        let mut ui = std::ptr::null_mut();
        // SAFETY: `cb` is read during the call; its context outlives the handle (both are owned here).
        let st = self.scoped(host, |_| unsafe { ffi::vigil_rs_ui_new(&cb, &mut ui) });
        self.ui = ui;
        if !self.check(st, "creating the interface") || self.ui.is_null() {
            if self.failure.is_empty() {
                self.failure = "the Rust interface could not be created".into();
            }
            self.destroy();
            return false;
        }
        if !self.command(host, 14, &[]) {
            self.destroy();
            return false;
        }
        true
    }

    pub fn destroy(&mut self) {
        if !self.ui.is_null() {
            // SAFETY: freed once; the handle is cleared.
            unsafe { ffi::vigil_rs_ui_free(self.ui) };
        }
        self.ui = std::ptr::null_mut();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        host: &mut dyn UiHost,
        engine: EngineHandle,
        generation: u64,
        width: i32,
        height: i32,
        now_ms: f64,
        in_game_hud: bool,
    ) -> bool {
        if self.ui.is_null() {
            return false;
        }
        let ui = self.ui;
        // SAFETY: a live handle; `engine` is the engine host's live handle or null.
        let st = self.scoped(host, |_| unsafe {
            ffi::vigil_rs_ui_render(ui, engine.0, generation, width, height, now_ms, u32::from(in_game_hud))
        });
        self.check(st, "a frame of the interface")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn input(&mut self, host: &mut dyn UiHost, kind: u32, a: i32, b: i32, c: i32, d: i32, f: f64) -> bool {
        if self.ui.is_null() {
            return false;
        }
        let ui = self.ui;
        // SAFETY: a live handle.
        let st = self.scoped(host, |_| unsafe { ffi::vigil_rs_ui_input(ui, kind, a, b, c, d, f) });
        self.check(st, "input to the interface")
    }

    /// `command(kind, s1..s4)`: missing strings are empty.
    pub fn command(&mut self, host: &mut dyn UiHost, kind: u32, args: &[&[u8]]) -> bool {
        if self.ui.is_null() {
            return false;
        }
        let a = |i: usize| s(args.get(i).copied().unwrap_or(b""));
        let ui = self.ui;
        // SAFETY: a live handle; the strings outlive the call.
        let st = self.scoped(host, |_| unsafe { ffi::vigil_rs_ui_command(ui, kind, a(0), a(1), a(2), a(3)) });
        self.check(st, "a command to the interface")
    }

    pub fn state(&mut self, host: &mut dyn UiHost) -> Option<UiState> {
        if self.ui.is_null() {
            return None;
        }
        let mut st = VigilRsUiState::default();
        let ui = self.ui;
        // SAFETY: a live handle and a state to fill.
        let status = self.scoped(host, |_| unsafe { ffi::vigil_rs_ui_state(ui, &mut st) });
        if !self.check(status, "the interface's state") {
            return None;
        }
        Some(UiState {
            frames: st.frames,
            open: st.open != 0,
            close_finished: st.close_finished != 0,
            text_input_active: st.text_input_active != 0,
            cursor: i32::from(st.cursor),
        })
    }

    pub fn trace(&mut self, host: &mut dyn UiHost, engine: EngineHandle, kind: u32, arg: &[u8]) -> Vec<u8> {
        if self.ui.is_null() {
            return Vec::new();
        }
        let mut buf = super::engine::empty();
        let ui = self.ui;
        // SAFETY: a live handle; the buffer is released by `take`.
        let st = self.scoped(host, |_| unsafe { ffi::vigil_rs_ui_trace(ui, engine.0, kind, s(arg), &mut buf) });
        if !self.check(st, "a trace of the interface") {
            return Vec::new();
        }
        take(&mut buf)
    }

    /// `selftestPanic` (instruments only): the interface's next frame (1), input (2), command (3) or marks
    /// application (4) panics.
    pub fn selftest_panic(&mut self, place: u32) -> bool {
        // SAFETY: a live handle, or null (refused).
        unsafe { ffi::vigil_rs_ui_selftest_panic(self.ui, place) == STATUS_OK }
    }
}

/// `vigil_rs_theme_highlight`: the severity and verdict colours for a confidence.
pub fn theme_highlight(confidence: f32) -> Option<(u32, u32)> {
    let (mut sev, mut ver) = (0u32, 0u32);
    // SAFETY: two writable u32s.
    let st = unsafe { ffi::vigil_rs_theme_highlight(confidence, &mut sev, &mut ver) };
    (st == STATUS_OK).then_some((sev, ver))
}

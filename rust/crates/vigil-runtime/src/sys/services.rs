//! The Rust services and identity service behind their C ABI (`src/shadow/rust_services.cpp`,
//! `rust_identity.cpp`), ported call for call so both runtimes record the same `abi` and `callback` records.

use super::engine::{check_rust_library, empty, s, take};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use vigil_rs::abi::{
    self as ffi, VigilRsFetchOut, VigilRsIdentity, VigilRsIdentityConfigOut, VigilRsIdentityHost, VigilRsServices,
    VigilRsStr,
};
use vigil_rs::{STATUS_OK, STATUS_PANICKED, STATUS_POISONED, STATUS_REFUSED};
use vigil_services::service::{Config, FetchResult};

fn text(v: VigilRsStr) -> Vec<u8> {
    if v.ptr.is_null() || v.len == 0 {
        return Vec::new();
    }
    // SAFETY: the library passes `len` readable bytes for the duration of the callback.
    unsafe { std::slice::from_raw_parts(v.ptr, v.len) }.to_vec()
}

fn message(n: usize, mut msg: Vec<u8>) -> String {
    msg.truncate(n.min(msg.len()));
    String::from_utf8_lossy(&msg).into_owned()
}

/// `RustServices`: the utilities, one script at a time.
#[derive(Debug, Default)]
pub struct RustServices {
    handle: Option<std::ptr::NonNull<VigilRsServices>>,
    abi: u32,
    build_info: Vec<u8>,
    failure: String,
    panicked: bool,
}

// SAFETY: the handle is used by one thread at a time (the driver holds it under its lock), as the ABI requires.
unsafe impl Send for RustServices {}

impl Drop for RustServices {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustServices {
    fn h(&self) -> *mut VigilRsServices {
        self.handle.map_or(std::ptr::null_mut(), std::ptr::NonNull::as_ptr)
    }
    pub fn exists(&self) -> bool {
        self.handle.is_some()
    }
    pub fn abi(&self) -> u32 {
        self.abi
    }
    pub fn build_info(&self) -> &[u8] {
        &self.build_info
    }
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }

    pub fn destroy(&mut self) {
        if let Some(h) = self.handle.take() {
            // SAFETY: a handle from vigil_rs_services_new, freed once.
            unsafe { ffi::vigil_rs_services_free(h.as_ptr()) };
        }
    }

    fn check(&mut self, st: i32, what: &str) -> bool {
        if st == STATUS_OK {
            return true;
        }
        let mut msg = String::new();
        if self.handle.is_some() {
            let mut buf = vec![0u8; 512];
            // SAFETY: a live handle and a 512-byte buffer.
            let n = unsafe { ffi::vigil_rs_services_message(self.h(), buf.as_mut_ptr(), buf.len()) };
            msg = message(n, buf);
        }
        if st == STATUS_PANICKED || st == STATUS_POISONED {
            self.panicked = true;
            self.failure = format!("the Rust services panicked in {what} (caught; the game is unaffected): {msg}");
        } else {
            self.failure = format!("the Rust services refused {what}: {msg}");
        }
        false
    }

    pub fn create(&mut self) -> bool {
        self.destroy();
        self.failure.clear();
        self.panicked = false;
        match check_rust_library() {
            Ok((abi, info)) => (self.abi, self.build_info) = (abi, info),
            Err((f, (abi, info))) => {
                (self.failure, self.abi, self.build_info) = (f, abi, info);
                return false;
            }
        }
        let mut out: *mut VigilRsServices = std::ptr::null_mut();
        // SAFETY: `out` is valid for one write.
        let st = unsafe { ffi::vigil_rs_services_new(&mut out) };
        self.handle = std::ptr::NonNull::new(out);
        if !self.check(st, "their creation") || self.handle.is_none() {
            if self.failure.is_empty() {
                self.failure = "the Rust services could not be created".into();
            }
            return false;
        }
        true
    }

    /// Tests: a panic inside the services' guard (they are poisoned). True: it did not panic.
    pub fn selftest_panic(&mut self) -> bool {
        // SAFETY: the handle (or null, refused).
        let st = unsafe { ffi::vigil_rs_services_selftest_panic(self.h()) };
        self.check(st, "a self-test")
    }

    /// `run`: a script's results (`None` with the failure set).
    pub fn run(&mut self, script: &[u8]) -> Option<Vec<u8>> {
        let mut buf = empty();
        // SAFETY: the handle (or null, refused) and `buf`, valid for one write.
        let st = unsafe { ffi::vigil_rs_services_run(self.h(), s(script), &mut buf) };
        let out = take(&mut buf);
        self.check(st, "a services script").then_some(out)
    }
}

pub type ConfigHook = Arc<dyn Fn() -> Config + Send + Sync>;
pub type FetchHook = Arc<dyn Fn(&[u8]) -> FetchResult + Send + Sync>;
pub type LogHook = Arc<dyn Fn(&[u8]) + Send + Sync>;
pub type ClockHook = Arc<dyn Fn() -> f64 + Send + Sync>;
pub type TapHook = Arc<dyn Fn(&[u8], &[u8], &[u8]) + Send + Sync>;

/// `IdentityHooks`.
#[derive(Clone)]
pub struct IdentityHooks {
    pub config: Option<ConfigHook>,
    pub fetch: Option<FetchHook>,
    pub log: Option<LogHook>,
    pub clock: Option<ClockHook>,
    pub tap: Option<TapHook>,
    pub pause_ms: u32,
}

impl Default for IdentityHooks {
    fn default() -> Self {
        IdentityHooks { config: None, fetch: None, log: None, clock: None, tap: None, pause_ms: 150 }
    }
}

impl std::fmt::Debug for IdentityHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityHooks").field("pause_ms", &self.pause_ms).finish_non_exhaustive()
    }
}

struct Context {
    hooks: IdentityHooks,
}

fn ctx<'a>(c: *mut std::ffi::c_void) -> &'a Context {
    // SAFETY: the context the host struct was given: a live `Context` until it is freed after the handle.
    unsafe { &*(c as *const Context) }
}

/// The live identity service's hooks (strict replay answers the service's callbacks with them).
static LIVE: std::sync::atomic::AtomicPtr<Context> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Strict replay: the identity service's callback `op` (`taps::callback`) with the tape's inputs, answered
/// as the `on_*` callbacks and the library's host do (the tape replays the service itself).
pub fn replay_identity(op: u16, inputs: &[vigil_jni::tape::Value]) -> Vec<vigil_jni::tape::Value> {
    use vigil_jni::tape::Value;
    use vigil_jni::taps::callback as cb;
    let p = LIVE.load(std::sync::atomic::Ordering::Acquire);
    let hooks = if p.is_null() {
        None
    } else {
        // SAFETY: a live `Context` until `destroy` clears LIVE before freeing it.
        Some(unsafe { &(*p).hooks })
    };
    let arg = |k: usize| inputs.get(k).map_or(&[][..], Value::as_bytes);
    match op {
        cb::IDENTITY_CONFIG => ffi::tv_config(&hooks.and_then(|h| h.config.as_ref()).map(|f| f()).unwrap_or_default()),
        cb::IDENTITY_CLOCK => {
            let t = match hooks.and_then(|h| h.clock.as_ref()) {
                Some(f) => f(),
                None => ffi::identity_clock_now(),
            };
            vec![Value::f64(t)]
        }
        cb::IDENTITY_LOG => {
            if let Some(f) = hooks.and_then(|h| h.log.as_ref()) {
                f(arg(0));
            }
            vec![]
        }
        cb::IDENTITY_FETCH => {
            let r = match hooks.and_then(|h| h.fetch.as_ref()) {
                Some(f) => f(arg(0)),
                None => FetchResult { error: b"no transport".to_vec(), ..FetchResult::default() },
            };
            vec![Value::Bool(r.ok), Value::Int(r.status), Value::bytes(&r.body), Value::bytes(&r.error)]
        }
        cb::IDENTITY_TAP => {
            if let Some(f) = hooks.and_then(|h| h.tap.as_ref()) {
                f(arg(0), arg(1), arg(2));
            }
            vec![]
        }
        _ => panic!("no identity callback {op}"),
    }
}

unsafe extern "C" fn on_config(c: *mut std::ffi::c_void, out: *mut VigilRsIdentityConfigOut) {
    let cfg = catch_unwind(AssertUnwindSafe(|| ctx(c).hooks.config.as_ref().map(|f| f()).unwrap_or_default()))
        .unwrap_or_default();
    let b = |v: bool| u8::from(v);
    // SAFETY: `out` is the library's, valid for this call.
    unsafe {
        ffi::vigil_rs_identity_config_put(
            out,
            b(cfg.skin_denick),
            b(cfg.auto_lookup),
            b(cfg.number_denick),
            b(cfg.announce),
            s(&cfg.bordic_key),
        )
    };
}

unsafe extern "C" fn on_fetch(c: *mut std::ffi::c_void, url: VigilRsStr, out: *mut VigilRsFetchOut) {
    let r = catch_unwind(AssertUnwindSafe(|| match ctx(c).hooks.fetch.as_ref() {
        Some(f) => f(&text(url)),
        None => FetchResult { error: b"no transport".to_vec(), ..FetchResult::default() },
    }))
    .unwrap_or_else(|_| FetchResult { error: b"the transport failed".to_vec(), ..FetchResult::default() });
    // SAFETY: `out` is the library's, valid for this call.
    unsafe { ffi::vigil_rs_fetch_put(out, u8::from(r.ok), r.status, s(&r.body), s(&r.error)) };
}

unsafe extern "C" fn on_log(c: *mut std::ffi::c_void, line: VigilRsStr) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(f) = ctx(c).hooks.log.as_ref() {
            f(&text(line));
        }
    }));
}

unsafe extern "C" fn on_tap(c: *mut std::ffi::c_void, event: VigilRsStr, result: VigilRsStr, view: VigilRsStr) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(f) = ctx(c).hooks.tap.as_ref() {
            f(&text(event), &text(result), &text(view));
        }
    }));
}

unsafe extern "C" fn on_clock(c: *mut std::ffi::c_void) -> f64 {
    catch_unwind(AssertUnwindSafe(|| ctx(c).hooks.clock.as_ref().map_or(0.0, |f| f()))).unwrap_or(0.0)
}

/// `RustIdentity`: the threaded identity service. Its calls may come from several threads at once.
#[derive(Default)]
pub struct RustIdentity {
    handle: Option<std::ptr::NonNull<VigilRsIdentity>>,
    ctx: Option<std::ptr::NonNull<Context>>,
    failure: Mutex<String>,
}

impl std::fmt::Debug for RustIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RustIdentity").field("exists", &self.exists()).finish()
    }
}

// SAFETY: the identity handle may be used from several threads at once (the ABI's contract: its service is
// internally synchronized); the context is only read, and its hooks are Send + Sync.
unsafe impl Send for RustIdentity {}
// SAFETY: as above.
unsafe impl Sync for RustIdentity {}

impl Drop for RustIdentity {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustIdentity {
    fn h(&self) -> *const VigilRsIdentity {
        self.handle.map_or(std::ptr::null(), |h| h.as_ptr() as *const _)
    }
    pub fn exists(&self) -> bool {
        self.handle.is_some()
    }
    pub fn failure(&self) -> String {
        self.failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn check(&self, st: i32, what: &str) -> i32 {
        if st == STATUS_OK {
            return st;
        }
        let mut msg = String::new();
        if self.handle.is_some() {
            let mut buf = vec![0u8; 512];
            // SAFETY: a live handle and a 512-byte buffer.
            let n = unsafe { ffi::vigil_rs_identity_message(self.h(), buf.as_mut_ptr(), buf.len()) };
            msg = message(n, buf);
        }
        *self.failure.lock().unwrap_or_else(PoisonError::into_inner) = if st == STATUS_PANICKED || st == STATUS_POISONED
        {
            format!("the Rust identity service panicked in {what} (caught; the game is unaffected): {msg}")
        } else {
            format!("the Rust identity service refused {what}: {msg}")
        };
        st
    }

    /// `create`: checks nothing itself (`RustServices::create` checked the library).
    pub fn create(&mut self, hooks: IdentityHooks) -> bool {
        self.destroy();
        self.failure.lock().unwrap_or_else(PoisonError::into_inner).clear();
        let (has_tap, has_clock, pause_ms) = (hooks.tap.is_some(), hooks.clock.is_some(), hooks.pause_ms);
        let ctx = Box::into_raw(Box::new(Context { hooks }));
        let host = VigilRsIdentityHost {
            context: ctx.cast(),
            config: Some(on_config),
            fetch: Some(on_fetch),
            log: Some(on_log),
            tap: if has_tap { Some(on_tap) } else { None },
            clock: if has_clock { Some(on_clock) } else { None },
            pause_ms,
        };
        let mut out: *mut VigilRsIdentity = std::ptr::null_mut();
        // SAFETY: a host whose callbacks and context stay valid until the handle is freed; `out` is valid.
        let st = unsafe { ffi::vigil_rs_identity_new(&host, &mut out) };
        self.handle = std::ptr::NonNull::new(out);
        if self.check(st, "its creation") != STATUS_OK || self.handle.is_none() {
            let mut f = self.failure.lock().unwrap_or_else(PoisonError::into_inner);
            if f.is_empty() {
                *f = "the Rust identity service could not be created".into();
            }
            drop(f);
            // SAFETY: no handle holds the context: it is freed once.
            drop(unsafe { Box::from_raw(ctx) });
            self.handle = None;
            return false;
        }
        self.ctx = std::ptr::NonNull::new(ctx);
        LIVE.store(ctx, std::sync::atomic::Ordering::Release);
        true
    }

    pub fn observe(&self, key: &[u8], name: &[u8], uuid: &[u8], textures: &[u8]) -> i32 {
        // SAFETY: the handle (or null, refused) and byte views valid for the call.
        let st = unsafe { ffi::vigil_rs_identity_observe(self.h(), s(key), s(name), s(uuid), s(textures)) };
        self.check(st, "a player")
    }
    pub fn request(&self, key: &[u8]) -> i32 {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_identity_request(self.h(), s(key)) };
        self.check(st, "a lookup request")
    }
    pub fn chat(&self, line: &[u8]) -> i32 {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_identity_chat(self.h(), s(line)) };
        self.check(st, "a chat line")
    }
    pub fn reset(&self) -> i32 {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_identity_reset(self.h()) };
        self.check(st, "a new game")
    }
    /// Joins the worker.
    pub fn stop(&self) -> i32 {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_identity_stop(self.h()) };
        self.check(st, "a stop")
    }
    pub fn take(&self, out: &mut Vec<Vec<u8>>) -> i32 {
        out.clear();
        let mut buf = empty();
        // SAFETY: as above; `buf` is valid for one write.
        let st = unsafe { ffi::vigil_rs_identity_take(self.h(), &mut buf) };
        let b = take(&mut buf);
        if st != STATUS_OK {
            return self.check(st, "taking announcements");
        }
        let short = || self.check(STATUS_REFUSED, "taking announcements (short buffer)");
        let u32_at = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
        if b.len() < 4 {
            return short();
        }
        let mut at = 4;
        for _ in 0..u32_at(0) {
            if at + 4 > b.len() {
                return short();
            }
            let len = u32_at(at);
            at += 4;
            if at + len > b.len() {
                return short();
            }
            out.push(b[at..at + len].to_vec());
            at += len;
        }
        STATUS_OK
    }
    pub fn view(&self, out: &mut Vec<u8>) -> i32 {
        let mut buf = empty();
        // SAFETY: as above; `buf` is valid for one write.
        let st = unsafe { ffi::vigil_rs_identity_view(self.h(), &mut buf) };
        *out = take(&mut buf);
        self.check(st, "its view")
    }
    pub fn digest(&self, out: &mut u64) -> i32 {
        // SAFETY: as above; `out` is valid for one write.
        let st = unsafe { ffi::vigil_rs_identity_digest(self.h(), out) };
        self.check(st, "its digest")
    }
    pub fn status(&self) -> i32 {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_identity_status(self.h()) };
        self.check(st, "its worker")
    }

    /// Tests: place 1, the worker panics when it takes its next job.
    pub fn selftest_panic(&self, place: u32) -> i32 {
        // SAFETY: the handle (or null, refused).
        let st = unsafe { ffi::vigil_rs_identity_selftest_panic(self.h(), place) };
        self.check(st, "a self-test")
    }

    /// `abandon`: frees the handle without joining; the context is kept alive (a request in flight may
    /// still call it).
    pub fn abandon(&mut self) {
        if let Some(h) = self.handle.take() {
            // SAFETY: a handle from vigil_rs_identity_new, freed once.
            unsafe { ffi::vigil_rs_identity_free(h.as_ptr()) };
        }
        self.ctx = None;
    }

    /// `leak`: forgets the handle and context (the process is ending).
    pub fn leak(&mut self) {
        self.handle = None;
        self.ctx = None;
    }

    /// `destroy`: an orderly end — stop (joins) and free; a failed stop abandons instead.
    pub fn destroy(&mut self) {
        if self.handle.is_some() {
            // SAFETY: a live handle. Called directly, as C++ does: a failed stop sets no failure message.
            if unsafe { ffi::vigil_rs_identity_stop(self.h()) } != STATUS_OK {
                return self.abandon();
            }
            if let Some(h) = self.handle.take() {
                // SAFETY: as in `abandon`.
                unsafe { ffi::vigil_rs_identity_free(h.as_ptr()) };
            }
        }
        if let Some(c) = self.ctx.take() {
            let _ = LIVE.compare_exchange(
                c.as_ptr(),
                std::ptr::null_mut(),
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            );
            // SAFETY: the worker is joined and the handle freed: nothing calls the context any more.
            drop(unsafe { Box::from_raw(c.as_ptr()) });
        }
    }
}

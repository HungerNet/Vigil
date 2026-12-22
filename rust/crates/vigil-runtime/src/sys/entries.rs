//! The runtime's entries (ABI 9, P9_PLAN.md §3), declared in `src/shadow/vigil_runtime_abi.h`. In Stage 1
//! the C++ platform stays (the claim, the window search, the window and present hooks): when
//! `diagnostics.runtime` is 2 it hands the bootstrap's JNI ([`vigil_rs_runtime_attach`],
//! [`vigil_rs_runtime_schedule_pump`]: `game/bootstrap.rs`) and each runtime call to these functions instead
//! of the C++ ones, inside its own tape entry and with its recording environment. The platform answers the
//! runtime through [`VigilRsPlatform`].
//!
//! Every entry runs under `catch_unwind`, and the ones given a `JNIEnv*` clear a pending Java exception
//! before returning to the JVM (a panic must never reach the game). The game entries follow the failure
//! policy (`game::failure`, D11): restart once, then stop.

use crate::env::Platform;
use crate::game::failure::{self, entry as e};
use crate::game::{bootstrap, jvm, runtime, world_render};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use vigil_jni::jni::{Jni, Mid, Obj};
use vigil_jni::record;
use vigil_jni::sys::{RawJni, proxy};
use vigil_jni::tape::{tag, thread};
use vigil_jni::taps::entry;

/// The platform's side (`VigilRsPlatform`). Every function pointer is required; `context` is passed back.
/// `after_render_native` and `install_native` are the platform's JNI natives the hook classes bind
/// (they forward to [`vigil_rs_runtime_render_entities`] and [`vigil_rs_runtime_install_render_global`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsPlatform {
    pub context: *mut c_void,
    pub signal_launcher: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub present_hook_slots: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub window_hook_active: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub jvm_attached: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// The calling thread's (recording) `JNIEnv*`, or null.
    pub current_env: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub after_render_native: *const c_void,
    pub install_native: *const c_void,
}

struct CallbackPlatform(VigilRsPlatform);

// SAFETY: the platform's callbacks are thread-safe C functions (the C++ hooks' state is atomic) and
// the context is the platform's, valid for the process.
unsafe impl Send for CallbackPlatform {}

impl CallbackPlatform {
    fn int(&self, f: Option<unsafe extern "C" fn(*mut c_void) -> i32>) -> i32 {
        // SAFETY: a function the platform gave, with its context.
        f.map_or(0, |f| unsafe { f(self.0.context) })
    }
}

impl Platform for CallbackPlatform {
    fn signal_launcher(&self) -> bool {
        self.int(self.0.signal_launcher) != 0
    }
    fn present_hook_slots(&self) -> i32 {
        self.int(self.0.present_hook_slots)
    }
    fn window_hook_active(&self) -> bool {
        self.int(self.0.window_hook_active) != 0
    }
    fn jvm_attached(&self) -> bool {
        self.int(self.0.jvm_attached) != 0
    }
    fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        // SAFETY: a function the platform gave, with its context.
        let env = self.0.current_env.map_or(std::ptr::null_mut(), |c| unsafe { c(self.0.context) });
        if !env.is_null() {
            // SAFETY: the calling thread's environment, valid for this call.
            f(&unsafe { RawJni::new(env as usize) });
        }
    }
}

/// Runs the entry `name`'s `f` with the environment under the failure policy, then clears what it left
/// pending.
fn with_env(name: &'static str, env: *mut c_void, f: impl FnOnce(&dyn Jni)) {
    if env.is_null() {
        return;
    }
    // SAFETY: the calling thread's `JNIEnv*`, given by the platform for this call.
    let jni = unsafe { RawJni::new(env as usize) };
    failure::contain(name, (), || f(&jni));
    failure::release_after_stop(&jni);
    if jni.exception_check() {
        jni.exception_clear();
    }
}

/// Installs the runtime over the platform (once). 0 on success, -1 for a missing callback.
///
/// # Safety
/// `platform` points to a complete `VigilRsPlatform` whose context and functions stay valid for the
/// process.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_install(platform: *const VigilRsPlatform) -> i32 {
    if platform.is_null() {
        return -1;
    }
    // SAFETY: the caller's contract.
    let p = unsafe { *platform };
    let complete = p.signal_launcher.is_some()
        && p.present_hook_slots.is_some()
        && p.window_hook_active.is_some()
        && p.jvm_attached.is_some()
        && p.current_env.is_some()
        && !p.after_render_native.is_null()
        && !p.install_native.is_null();
    if !complete {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        world_render::set_hook_natives(world_render::HookNatives {
            after_render_entities: p.after_render_native as usize,
            install_render_global: p.install_native as usize,
        });
        runtime::install(Box::new(CallbackPlatform(p)));
        0
    }))
    .unwrap_or(-1)
}

/// The bootstrap's JVM globals (`g_mcClassGlobal`, `g_midGetMinecraftStatic`, `g_injectClassLoaderGlobal`),
/// as global references the platform keeps.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_set_globals(mc_class: *mut c_void, get_minecraft: *mut c_void, loader: *mut c_void) {
    let _ = catch_unwind(|| {
        let mut g = jvm::globals();
        g.mc_class = Obj(mc_class as usize);
        g.mid_get_minecraft = Mid(get_minecraft as usize);
        g.inject_class_loader = Obj(loader as usize);
    });
}

/// `Runtime::initialize(dllDirectory, gameWindow)` on the bootstrap thread. 0 when initialized.
///
/// # Safety
/// `dll_dir` is null or valid for `len` UTF-16 units.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_initialize(dll_dir: *const u16, len: usize, hwnd: u64) -> i32 {
    let dir = if dll_dir.is_null() || len == 0 {
        std::path::PathBuf::new()
    } else {
        // SAFETY: the caller's contract.
        let units = unsafe { std::slice::from_raw_parts(dll_dir, len) };
        std::path::PathBuf::from(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(units))
    };
    catch_unwind(AssertUnwindSafe(|| {
        let mut guard = runtime::lock();
        match guard.as_mut() {
            Some(rt) => {
                rt.initialize(&dir, hwnd as usize);
                if rt.initialized() { 0 } else { -1 }
            }
            None => -1,
        }
    }))
    .unwrap_or(-1)
}

/// `Runtime::pump(env, mc)`; `scheduled` is `notePumpSource` (the scheduled client pump).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_pump(env: *mut c_void, mc: *mut c_void, scheduled: u32) {
    runtime::note_pump_source(scheduled != 0);
    with_env(e::PUMP, env, |jni| {
        runtime::with_runtime(|rt| rt.pump(jni, Obj(mc as usize)));
    });
}

/// The body of `VigilRenderGlobal.nativeAfterRenderEntities` (the world pass).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_render_entities(env: *mut c_void) {
    with_env(e::RENDER_ENTITIES, env, |jni| {
        world_render::after_render_entities(jni, &mut |jni: &dyn Jni, mc: Obj, mc_class: Obj| {
            runtime::with_runtime(|rt| rt.on_render_entities(jni, mc, mc_class));
        });
    });
}

/// The body of `VigilHitboxInstaller.nativeInstallRenderGlobal`.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_install_render_global(env: *mut c_void) {
    with_env(e::INSTALL_RENDER_GLOBAL, env, world_render::install_render_global);
}

/// `Runtime::onSwapBuffers(hdc)`.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_swap_buffers(hdc: u64) {
    failure::contain(e::SWAP_BUFFERS, (), || {
        runtime::with_runtime(|rt| rt.on_swap_buffers(hdc as usize));
    });
}

/// `Runtime::onWindowMessage`: 1 when handled, with its result in `*result`.
///
/// # Safety
/// `result` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_window_message(msg: u32, wparam: u64, lparam: i64, result: *mut i64) -> i32 {
    // Stopped (or failing), every message passes to the game.
    let (handled, r) = failure::contain(e::WINDOW_MESSAGE, (false, 0), || {
        runtime::with_runtime(|rt| rt.on_window_message(msg, wparam as usize, lparam as isize)).unwrap_or((false, 0))
    });
    if !result.is_null() {
        // SAFETY: the caller's contract.
        unsafe { *result = r as i64 };
    }
    i32::from(handled)
}

/// `Runtime::shutdown(env)` (`env` may be null).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_shutdown(env: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = runtime::lock();
        let Some(rt) = guard.as_mut() else { return };
        if env.is_null() {
            rt.shutdown(None);
        } else {
            // SAFETY: the calling thread's `JNIEnv*`.
            let jni = unsafe { RawJni::new(env as usize) };
            rt.shutdown(Some(&jni));
            if jni.exception_check() {
                jni.exception_clear();
            }
        }
    }));
}

/// The bootstrap thread's environment (`attachJvm`'s, as recorded), for [`vigil_rs_runtime_schedule_pump`].
static BOOT_ENV: AtomicUsize = AtomicUsize::new(0);

/// `tapeEnv`: the recording proxy for `env` while a tape records, else `env`.
fn tape_env(env: usize) -> usize {
    if record::active() { proxy::wrap(env) } else { env }
}

/// `VigilClientPump.nativeClientPump`, bound by [`vigil_rs_runtime_attach`]: the scheduled pump on the
/// client thread, in its tape entry.
extern "system" fn native_client_pump(env: usize, _cls: usize) {
    record::set_thread(thread::CLIENT);
    record::begin(tag::ENTRY, entry::CLIENT_PUMP, vec![]);
    let env = tape_env(env);
    if env != 0 {
        // SAFETY: the JVM's environment for this native call (or its recording proxy).
        let jni = unsafe { RawJni::new(env) };
        // Exceptions are looked at only after a failure, as before the policy (the tape's calls).
        let ran = failure::contain(e::CLIENT_PUMP, false, || {
            bootstrap::client_pump(&jni);
            true
        });
        failure::release_after_stop(&jni);
        if !ran && jni.exception_check() {
            jni.exception_clear();
        }
    }
    record::end(tag::ENTRY, vec![]);
}

/// The bootstrap's JNI up to the window search (`attachJvm`, the Minecraft class and loader, the pump class
/// and its native), on the bootstrap thread inside its tape entry. 0 with the JavaVM* in `*vm`, or a
/// startup failure (`bootstrap::fail`; its log line is written, the user's message is the platform's).
///
/// # Safety
/// `vm` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_attach(vm: *mut *mut c_void) -> i32 {
    let rc = catch_unwind(|| {
        let make = |real: usize| {
            let env = tape_env(real);
            BOOT_ENV.store(env, Ordering::Relaxed);
            // SAFETY: the environment AttachCurrentThread gave this thread (or its recording proxy).
            unsafe { RawJni::new(env) }
        };
        match bootstrap::attach(make, native_client_pump as *const () as usize) {
            Ok(_) => 0,
            Err(code) => code,
        }
    })
    .unwrap_or(bootstrap::fail::JVM);
    if !vm.is_null() {
        // SAFETY: the caller's contract.
        unsafe { *vm = bootstrap::vm() as *mut c_void };
    }
    rc
}

/// `schedulePump`, from the bootstrap loop (every 50 ms) on the thread [`vigil_rs_runtime_attach`] attached.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_schedule_pump() {
    let env = BOOT_ENV.load(Ordering::Relaxed);
    if env == 0 {
        return;
    }
    // SAFETY: the bootstrap thread's environment, valid while it stays attached (the loop never ends).
    let jni = unsafe { RawJni::new(env) };
    let ran = failure::contain(e::SCHEDULE_PUMP, false, || {
        bootstrap::schedule_pump(&jni);
        true
    });
    if !ran && jni.exception_check() {
        jni.exception_clear();
    }
}

/// The bootstrap's globals (as [`vigil_rs_runtime_set_globals`] takes them), for the platform when the C++
/// runtime takes over after the Rust bootstrap.
///
/// # Safety
/// Each pointer is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_globals(
    mc_class: *mut *mut c_void,
    get_minecraft: *mut *mut c_void,
    loader: *mut *mut c_void,
) {
    let g = catch_unwind(|| *jvm::globals()).unwrap_or_default();
    for (out, v) in
        [(mc_class, g.mc_class.0), (get_minecraft, g.mid_get_minecraft.0), (loader, g.inject_class_loader.0)]
    {
        if !out.is_null() {
            // SAFETY: the caller's contract.
            unsafe { *out = v as *mut c_void };
        }
    }
}

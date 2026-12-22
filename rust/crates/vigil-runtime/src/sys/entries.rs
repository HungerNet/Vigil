//! The runtime's entries (ABI 9, P9_PLAN.md §3), declared in `src/shadow/vigil_runtime_abi.h`. The C++
//! platform stays in P9 (the claim, the window search, the window and present hooks): unless
//! `diagnostics.runtime` is 1 it hands everything before the claim ([`vigil_rs_runtime_start`]:
//! `start.rs`), the bootstrap's JNI ([`vigil_rs_runtime_attach`], [`vigil_rs_runtime_schedule_pump`]:
//! `game/bootstrap.rs`), the frame ([`vigil_rs_runtime_swap`]) and each other runtime call to these functions
//! instead of the C++ ones, inside its own tape entry. The platform answers the runtime through
//! [`VigilRsPlatform`].
//!
//! Every entry runs under `catch_unwind`, and the ones given a `JNIEnv*` clear a pending Java exception
//! before returning to the JVM (a panic must never reach the game). The game entries follow the failure
//! policy (`game::failure`, D11): restart once, then stop.

use crate::env::Platform;
use crate::game::failure::{self, entry as e};
use crate::game::{bootstrap, jvm, runtime, world_render};
use crate::start::{self, Started};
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
    under_policy(name, &jni, f);
}

/// [`with_env`] for an environment at hand.
fn under_policy(name: &'static str, jni: &dyn Jni, f: impl FnOnce(&dyn Jni)) {
    failure::contain(name, (), || f(jni));
    failure::release_after_stop(jni);
    if jni.exception_check() {
        jni.exception_clear();
    }
}

/// `vigil_rs_runtime_start`'s results.
const STARTED: i32 = 0;
const CPP_WANTED: i32 = 1;
const NOT_STARTED: i32 = -1;

/// Everything `mainThread` does before the claim (`start.rs`): the data folder, the switches, the log, the
/// tape's header and recording, and the installation over the platform. `dll_path` is the DLL's own path.
///
/// * 0: the Rust runtime drives.
/// * 1: `diagnostics.runtime` is 1. Nothing was done; the C++ runtime's own start does it.
/// * -1: it could not start (an incomplete platform, or a panic, caught). The log and the tape may run
///   already; the C++ runtime takes over and says so.
///
/// # Safety
/// `dll_path` is null or valid for `len` UTF-16 units; `platform` as in [`vigil_rs_runtime_install`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_start(
    dll_path: *const u16,
    len: usize,
    platform: *const VigilRsPlatform,
) -> i32 {
    // SAFETY: the caller's contract, passed on.
    let path = unsafe { super::exports::wide_path(dll_path, len) };
    // SAFETY: the caller's contract, passed on.
    let install = || unsafe { vigil_rs_runtime_install(platform) } == 0;
    match catch_unwind(AssertUnwindSafe(|| start::start(&path, install))) {
        Ok(Started::Rust) => STARTED,
        Ok(Started::CppWanted) => CPP_WANTED,
        Ok(Started::Failed) | Err(_) => NOT_STARTED,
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
    // SAFETY: the caller's contract, passed on.
    let dir = unsafe { super::exports::wide_path(dll_dir, len) };
    catch_unwind(AssertUnwindSafe(|| {
        if failure::planted() == Some(e::INITIALIZE) {
            panic!("planted by the probe");
        }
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

/// The present hook's frame (`hookedSwapBuffers`), inside the platform's tape entry: the pump with this
/// thread's environment, then [`vigil_rs_runtime_swap_buffers`]. The platform makes no JNI call itself.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_swap(hdc: u64) {
    let _ = catch_unwind(|| {
        let Some(env) = bootstrap::current_env().filter(|&env| env != 0) else { return };
        // SAFETY: this thread's environment, or its recording proxy, valid for this call.
        let jni = unsafe { RawJni::new(tape_env(env)) };
        bootstrap::frame_pump(&jni, |jni, mc| {
            under_policy(e::PUMP, jni, |jni| {
                runtime::with_runtime(|rt| rt.pump(jni, mc));
            });
        });
    });
    vigil_rs_runtime_swap_buffers(hdc);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use vigil_jni::sys::slots::{SLOT_COUNT, idx};

    static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn note(call: String) {
        CALLS.lock().unwrap().push(call);
    }

    extern "system" fn get_env(_vm: usize, out: *mut usize, version: i32) -> i32 {
        note(format!("GetEnv {version:#x}"));
        // SAFETY: `vm_get_env`'s out pointer.
        unsafe { *out = TEST_ENV.load(Ordering::Relaxed) };
        TEST_RC.load(Ordering::Relaxed) as i32
    }
    extern "system" fn get_minecraft(_env: usize, class: usize, method: usize, _args: *const u64) -> usize {
        note(format!("getMinecraft {class:#x} {method:#x}"));
        0x3C
    }
    extern "system" fn exception_check(_env: usize) -> u8 {
        note("ExceptionCheck".into());
        0
    }
    extern "system" fn delete_local_ref(_env: usize, obj: usize) {
        note(format!("DeleteLocalRef {obj:#x}"));
    }

    static TEST_ENV: AtomicUsize = AtomicUsize::new(0);
    static TEST_RC: AtomicUsize = AtomicUsize::new(0);

    /// The swap's JNI, call for call the C++ hook's: the environment, Minecraft, the pump (nothing to do before
    /// the runtime is initialized; its entry's exception check), the reference released after it.
    #[test]
    fn the_swap_makes_the_hooks_calls_in_its_order() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut vm_table = [0usize; 8];
        vm_table[6] = get_env as *const () as usize;
        let vm = vm_table.as_ptr();
        let mut env_table = vec![0usize; SLOT_COUNT];
        env_table[idx::CallStaticObjectMethodA] = get_minecraft as *const () as usize;
        env_table[idx::ExceptionCheck] = exception_check as *const () as usize;
        env_table[idx::DeleteLocalRef] = delete_local_ref as *const () as usize;
        let env = env_table.as_ptr();
        let before = *jvm::globals();
        let swap = || {
            CALLS.lock().unwrap().clear();
            vigil_rs_runtime_swap(1);
            CALLS.lock().unwrap().clone()
        };

        assert!(swap().is_empty(), "no JVM known: no JNI");
        bootstrap::set_vm_for_test(&raw const vm as usize);
        TEST_ENV.store(&raw const env as usize, Ordering::Relaxed);
        assert_eq!(swap(), ["GetEnv 0x10006"], "no Minecraft class yet");
        vigil_rs_runtime_set_globals(0xC1 as *mut c_void, 0x1D as *mut c_void, std::ptr::null_mut());
        let calls =
            ["GetEnv 0x10006", "getMinecraft 0xc1 0x1d", "ExceptionCheck", "ExceptionCheck", "DeleteLocalRef 0x3c"];
        assert_eq!(swap(), calls);
        TEST_RC.store(-2i32 as usize, Ordering::Relaxed); // JNI_EDETACHED
        assert_eq!(swap(), ["GetEnv 0x10006"], "a thread the JVM does not know");

        bootstrap::set_vm_for_test(0);
        *jvm::globals() = before;
    }

    #[test]
    fn a_start_without_a_platform_fails_and_a_cpp_start_does_nothing() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("vigil-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("a folder");
        crate::paths::set_override(Some(data.clone()));
        let dll: Vec<u16> = r"C:\x\Vigil.dll".encode_utf16().collect();
        // SAFETY: a valid path; no platform.
        let start = || unsafe { vigil_rs_runtime_start(dll.as_ptr(), dll.len(), std::ptr::null()) };

        std::fs::write(data.join("config.json"), r#"{"settings":{"diagnostics.runtime":1}}"#).expect("written");
        assert_eq!(start(), CPP_WANTED);
        assert!(!data.join("logs").exists(), "the C++ start opens the log");
        std::fs::remove_file(data.join("config.json")).expect("removed");
        assert_eq!(start(), NOT_STARTED, "a new install starts the Rust runtime");
        let log = std::fs::read_to_string(data.join("logs").join("vigil.log")).expect("a log");
        assert!(log.ends_with(") loaded from C:\\x\\Vigil.dll\n"), "{log}");
        assert!(!log.contains("drives"), "{log}");
        assert!(!data.join("tapes").exists());

        crate::log::init(std::path::Path::new(""));
        crate::paths::set_override(None);
        let _ = std::fs::remove_dir_all(&data);
    }
}

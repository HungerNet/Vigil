//! The runtime's entries (ABI 10, P9_COMPLETION_PLAN.md §3), declared in `src/platform/vigil_runtime_abi.h`. The
//! C++ platform (the claim, the window search, the window and present hooks; P10) hands everything else to
//! these functions: what comes before the claim ([`vigil_rs_runtime_start`]: `start.rs`), the bootstrap's JNI
//! ([`vigil_rs_runtime_attach`], [`vigil_rs_runtime_schedule_pump`]: `game/bootstrap.rs`), the frame
//! ([`vigil_rs_runtime_swap`]) and the window's messages, the last two inside its own tape entries. The platform
//! answers the runtime through [`VigilRsPlatform`]. The JVM enters through the natives the runtime binds itself.
//!
//! Every entry runs under `catch_unwind`, and the ones given a `JNIEnv*` clear a pending Java exception
//! before returning to the JVM (a panic must never reach the game). The game entries follow the failure
//! policy (`game::failure`, D11): restart once, then stop.

use crate::env::Platform;
use crate::game::failure::{self, entry as e};
use crate::game::{bootstrap, runtime, world_render};
use crate::start;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use vigil_jni::jni::{Jni, Obj};
use vigil_jni::record;
use vigil_jni::sys::{RawJni, proxy};
use vigil_jni::tape::{tag, thread};
use vigil_jni::taps::entry;

/// The platform's side (`VigilRsPlatform`). Every function pointer is required; `context` is passed back.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsPlatform {
    pub context: *mut c_void,
    pub signal_launcher: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub present_hook_slots: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub window_hook_active: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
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
        bootstrap::vm() != 0
    }
    fn with_current_env(&self, f: &mut dyn FnMut(&dyn Jni)) {
        if let Some(jni) = current_jni() {
            f(&jni);
        }
    }
}

/// This thread's environment (or its recording proxy), when the JVM knows the thread.
fn current_jni() -> Option<RawJni> {
    let env = bootstrap::current_env().filter(|&env| env != 0)?;
    // SAFETY: this thread's environment, valid while the native frame it was asked in lasts.
    Some(unsafe { RawJni::new(tape_env(env)) })
}

/// Runs the entry `name`'s `f` with the environment under the failure policy, then clears what it left
/// pending.
fn under_policy(name: &'static str, jni: &dyn Jni, f: impl FnOnce(&dyn Jni)) {
    failure::contain(name, (), || f(jni));
    failure::release_after_stop(jni);
    if jni.exception_check() {
        jni.exception_clear();
    }
}

/// `VIGIL_RS_RUNTIME_ABI`: this interface's version, checked by the platform before anything else. The component ABI
/// behind it (`vigil_ffi::ABI_VERSION`, 8) is checked by the engine's start and is on every tape.
const RUNTIME_ABI: u32 = 10;

#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_abi() -> u32 {
    RUNTIME_ABI
}

/// Everything the bootstrap thread does before the claim (`start.rs`): the data folder, the log, the tape's
/// header and recording, and the installation over the platform. `dll_path` is the DLL's own path. 0, or -1
/// when it could not start (an incomplete platform, or a panic, caught); the log and the tape may run then.
///
/// # Safety
/// `dll_path` is null or valid for `len` UTF-16 units; `platform` is null or points to a `VigilRsPlatform` whose
/// context and functions stay valid for the process.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_runtime_start(
    dll_path: *const u16,
    len: usize,
    platform: *const VigilRsPlatform,
) -> i32 {
    // SAFETY: the caller's contract, passed on.
    let path = unsafe { super::exports::wide_path(dll_path, len) };
    // SAFETY: the caller's contract.
    let platform = unsafe { platform.as_ref() }.copied();
    let started = catch_unwind(AssertUnwindSafe(|| start::start(&path, || install(platform))));
    if started.unwrap_or(false) { 0 } else { -1 }
}

/// Puts the runtime over the platform (once); false for a missing callback.
fn install(platform: Option<VigilRsPlatform>) -> bool {
    let Some(p) = platform
        .filter(|p| p.signal_launcher.is_some() && p.present_hook_slots.is_some() && p.window_hook_active.is_some())
    else {
        return false;
    };
    world_render::set_hook_natives(world_render::HookNatives {
        after_render_entities: native_after_render_entities as *const () as usize,
        install_render_global: native_install_render_global as *const () as usize,
    });
    runtime::install(Box::new(CallbackPlatform(p)));
    true
}

/// The runtime over the found window, on the bootstrap thread. 0 when initialized.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_initialize(hwnd: u64) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if failure::planted() == Some(e::INITIALIZE) {
            panic!("planted by the probe");
        }
        let mut guard = runtime::lock();
        match guard.as_mut() {
            Some(rt) => {
                rt.initialize(&start::dll_dir(), hwnd as usize);
                if rt.initialized() { 0 } else { -1 }
            }
            None => -1,
        }
    }))
    .unwrap_or(-1)
}

/// The present hook's frame, inside the platform's tape entry: the pump with this thread's environment, then the
/// interface (`on_swap_buffers`). The platform makes no JNI call itself.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_swap(hdc: u64) {
    let _ = catch_unwind(|| {
        let Some(jni) = current_jni() else { return };
        bootstrap::frame_pump(&jni, |jni, mc| {
            under_policy(e::PUMP, jni, |jni| {
                runtime::with_runtime(|rt| rt.pump(jni, mc));
            });
        });
    });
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

/// A native of the world pass's hook classes, on the client thread in the tape entry `op`: `f` with its environment
/// under the failure policy.
fn hook_native(op: u16, name: &'static str, env: usize, f: impl FnOnce(&dyn Jni)) {
    record::set_thread(thread::CLIENT);
    record::begin(tag::ENTRY, op, vec![]);
    let env = tape_env(env);
    if env != 0 {
        // SAFETY: the JVM's environment for this native call (or its recording proxy).
        let jni = unsafe { RawJni::new(env) };
        under_policy(name, &jni, f);
    }
    record::end(tag::ENTRY, vec![]);
}

/// `VigilRenderGlobal.nativeAfterRenderEntities` (the world pass).
extern "system" fn native_after_render_entities(env: usize, _cls: usize) {
    hook_native(entry::AFTER_RENDER_ENTITIES, e::RENDER_ENTITIES, env, |jni| {
        world_render::after_render_entities(jni, &mut |jni: &dyn Jni, mc: Obj, mc_class: Obj| {
            runtime::with_runtime(|rt| rt.on_render_entities(jni, mc, mc_class));
        });
    });
}

/// `VigilHitboxInstaller.nativeInstallRenderGlobal`.
extern "system" fn native_install_render_global(env: usize, _cls: usize) {
    hook_native(entry::INSTALL_RENDER_GLOBAL, e::INSTALL_RENDER_GLOBAL, env, world_render::install_render_global);
}

/// The bootstrap's JNI up to the window search (`game/bootstrap.rs`), on the bootstrap thread inside its tape
/// entry. 0, or a startup failure (`bootstrap::fail`; its log line is written, the user's message is the
/// platform's).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_attach() -> i32 {
    catch_unwind(|| {
        let make = |real: usize| {
            let env = tape_env(real);
            BOOT_ENV.store(env, Ordering::Relaxed);
            // SAFETY: the environment AttachCurrentThread gave this thread (or its recording proxy).
            unsafe { RawJni::new(env) }
        };
        bootstrap::attach(make, native_client_pump as *const () as usize).map_or_else(|code| code, |_| 0)
    })
    .unwrap_or(bootstrap::fail::JVM)
}

/// Detaches the bootstrap thread, when the bootstrap ends after a successful attach.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_runtime_detach() {
    let _ = catch_unwind(|| {
        BOOT_ENV.store(0, Ordering::Relaxed);
        bootstrap::detach();
    });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::jvm;
    use std::sync::Mutex;
    use vigil_jni::jni::Mid;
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
        *jvm::globals() = jvm::Globals { mc_class: Obj(0xC1), mid_get_minecraft: Mid(0x1D), ..Default::default() };
        let calls =
            ["GetEnv 0x10006", "getMinecraft 0xc1 0x1d", "ExceptionCheck", "ExceptionCheck", "DeleteLocalRef 0x3c"];
        assert_eq!(swap(), calls);
        TEST_RC.store(-2i32 as usize, Ordering::Relaxed); // JNI_EDETACHED
        assert_eq!(swap(), ["GetEnv 0x10006"], "a thread the JVM does not know");

        bootstrap::set_vm_for_test(0);
        *jvm::globals() = before;
    }

    #[test]
    fn a_start_without_a_platform_fails_and_the_old_switch_is_ignored() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("vigil-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).expect("a folder");
        crate::paths::set_override(Some(data.clone()));
        let dll: Vec<u16> = r"C:\x\Vigil.dll".encode_utf16().collect();
        // SAFETY: a valid path; no platform.
        let start = || unsafe { vigil_rs_runtime_start(dll.as_ptr(), dll.len(), std::ptr::null()) };

        // 1.0-dev.34's switch to the C++ runtime, which is gone.
        std::fs::write(data.join("config.json"), r#"{"settings":{"diagnostics.runtime":1}}"#).expect("written");
        assert_eq!(start(), -1, "no platform");
        let log = std::fs::read_to_string(data.join("logs").join("vigil.log")).expect("a log");
        assert!(log.ends_with(") loaded from C:\\x\\Vigil.dll\n"), "{log}");
        assert!(!log.contains("drives"), "{log}");
        assert!(!data.join("tapes").exists());

        crate::log::init(std::path::Path::new(""));
        crate::paths::set_override(None);
        let _ = std::fs::remove_dir_all(&data);
    }
}

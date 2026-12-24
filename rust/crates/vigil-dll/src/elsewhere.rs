//! The library where there is no Windows, as the Vigil mod has Java load it (docs/plans/LINUX_MACOS.md, X4). [`JNI_OnLoad`] is given the Java
//! that loads it and starts one thread. There is nothing to hook and no window to find: the game calls Vigil for its frames, its keys and its
//! mouse.

use std::ffi::{CStr, OsStr, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Once;
use std::time::Duration;
use vigil_runtime::sys::entries::{self, Hooks};
use vigil_runtime::{log, replay};

const JNI_VERSION_1_6: i32 = 0x0001_0006;

/// Nobody waits for an answer, and nothing is hooked.
const HOOKS: Hooks =
    Hooks { signal_launcher: || false, present_hook_slots: || 0, window_hook_active: || false, game_window: || 0 };

/// Java calls it once for each library that it loads.
#[unsafe(no_mangle)]
extern "system" fn JNI_OnLoad(vm: usize, _reserved: *mut c_void) -> i32 {
    static START: Once = Once::new();
    START.call_once(|| {
        vigil_runtime::vigil_jni::sys::set_java_vm(vm);
        let run = || {
            let _ = std::panic::catch_unwind(run);
        };
        let _ = std::thread::Builder::new().name("vigil".into()).spawn(run);
    });
    JNI_VERSION_1_6
}

/// What `vigil_platform::bootstrap` does on Windows. A failure is a line in the log, which the runtime has written.
fn run() {
    replay::set_fonts([
        include_bytes!("../../../../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../../../../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
        include_bytes!("../../../../assets/fonts/InterDisplay-SemiBold.ttf"),
    ]);
    // Here Vigil is always the mod, which comes before the game's own thread.
    if !entries::start(&own_path(), HOOKS) || entries::attach(true).is_err() {
        return;
    }
    if !entries::initialize(0) {
        log::write(b"vigil", b"startup failed: the runtime could not initialize");
        entries::detach();
        return;
    }
    log::write(b"vigil", b"runtime initialized");
    entries::add_shutdown_hook();
    loop {
        entries::schedule_pump();
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The C library's `Dl_info`, the same on Linux and macOS.
#[repr(C)]
struct DlInfo {
    file: *const c_char,
    base: *const c_void,
    symbol: *const c_char,
    address: *const c_void,
}

unsafe extern "C" {
    fn dladdr(address: *const c_void, info: *mut DlInfo) -> i32;
}

/// Where this library was loaded from; empty when nobody knows.
fn own_path() -> PathBuf {
    let mut info =
        DlInfo { file: std::ptr::null(), base: std::ptr::null(), symbol: std::ptr::null(), address: std::ptr::null() };
    // SAFETY: an address in this library, and a place for the answer.
    let known = unsafe { dladdr(JNI_OnLoad as *const c_void, &mut info) } != 0 && !info.file.is_null();
    if !known {
        return PathBuf::new();
    }
    // SAFETY: the loader's own name of the library, which ends with a zero and stays as long as the library.
    OsStr::from_bytes(unsafe { CStr::from_ptr(info.file) }.to_bytes()).into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_knows_where_it_is() {
        assert!(super::own_path().is_file(), "{:?}", super::own_path());
    }
}

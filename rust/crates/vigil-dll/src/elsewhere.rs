//! The library where there is no Windows, as the Vigil mod has Java load it (docs/plans/LINUX_MACOS.md, X4). [`JNI_OnLoad`] is given the Java
//! that loads it and starts one thread. There is nothing to hook and no window to find: the game calls Vigil for its frames, its keys and its
//! mouse.

use std::ffi::{CStr, OsStr, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};
use std::time::Duration;
use vigil_handshake::elsewhere::Claim;
use vigil_handshake::unix::meeting_folder;
use vigil_runtime::game::bootstrap::fail;
use vigil_runtime::sys::entries::{self, Hooks};
use vigil_runtime::ui_host::{BUILD_ID, VERSION};
use vigil_runtime::{log, names, replay};

const JNI_VERSION_1_6: i32 = 0x0001_0006;

/// What this game says of its Vigil, for vigil-inject. It stays as long as the game.
static CLAIM: OnceLock<Claim> = OnceLock::new();

/// Nothing is hooked.
const HOOKS: Hooks = Hooks {
    signal_launcher: || CLAIM.get().map(Claim::ready).is_some(),
    present_hook_slots: || 0,
    window_hook_active: || false,
    game_window: || 0,
};

const COULD_NOT_START: &str = "Vigil could not start inside Minecraft.";

/// What the player reads in vigil-inject's window.
fn message(failure: i32) -> &'static str {
    match failure {
        fail::JVM => "Vigil could not attach to the game's Java runtime.",
        fail::MINECRAFT_CLASS => "Vigil could not find Minecraft after waiting for startup. The log says more.",
        fail::GET_MINECRAFT => "Vigil does not support this Minecraft version.",
        _ => COULD_NOT_START,
    }
}

fn failed(why: &str) {
    if let Some(claim) = CLAIM.get() {
        claim.failed(why);
    }
}

/// Java calls it once for each library that it loads.
#[unsafe(no_mangle)]
extern "system" fn JNI_OnLoad(vm: usize, _reserved: *mut c_void) -> i32 {
    static START: Once = Once::new();
    START.call_once(|| {
        vigil_runtime::vigil_jni::sys::set_java_vm(vm);
        let run = || {
            if std::panic::catch_unwind(run).is_err() {
                failed(COULD_NOT_START);
            }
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
    // Here Vigil always comes before the game's own thread: with a mod loader, or with Java itself (java/mod/src/vigil/mod/Agent.java).
    let own = own_path();
    let by_mod = !is_javas(&own);
    // (Without the file the game has its Vigil all the same.)
    if let Ok(claim) = Claim::take(&meeting_folder(), VERSION, BUILD_ID, by_mod) {
        let _ = CLAIM.set(claim);
    }
    if !entries::start(&own, HOOKS) {
        return failed(COULD_NOT_START);
    }
    if by_mod {
        crate::wait::for_the_player();
    }
    if let Err(failure) = entries::attach(true) {
        return failed(message(failure));
    }
    names::note_mod(by_mod);
    if !entries::initialize(0) {
        log::write(b"vigil", b"startup failed: the runtime could not initialize");
        entries::detach();
        return failed(COULD_NOT_START);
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

/// Whether Java itself started Vigil, without a mod loader: by the name that `Library.java` gave the library.
fn is_javas(library: &Path) -> bool {
    library.file_name().is_some_and(|name| name.as_bytes().starts_with(b"libVigil-start"))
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
        let of = |name| super::is_javas(std::path::Path::new(name));
        assert!(of("/a/libVigil-start.so") && of("libVigil-start.dylib") && !of("/a/libVigil-mod.so") && !of(""));
    }
}

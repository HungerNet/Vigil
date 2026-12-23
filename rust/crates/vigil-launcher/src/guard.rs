//! The runtime a game already holds, and the version resource of a file. The handshake itself, names, blocks and
//! comparison, is `vigil-handshake`, which `Vigil.dll` shares.

use crate::sys;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use vigil_handshake::sys::create_mutex;
pub use vigil_handshake::{
    RuntimeInfo, RuntimeMatch, compare_runtime, create_failure_channel, is_runtime_module, object_name,
    read_failure_reason,
};

/// `readModuleVersion`: ProductVersion and VigilBuild of a PE file (040904b0); sets `out` and returns
/// whether a version was found.
pub fn read_module_version(path: &Path, out: &mut RuntimeInfo) -> bool {
    let Some(block) = sys::file_version_info(path) else { return false };
    let query = |key: &str| {
        sys::version_string(&block, &format!("\\StringFileInfo\\040904b0\\{key}"))
            .map(|w| sys::narrow(&w))
            .unwrap_or_default()
    };
    out.version = query("ProductVersion");
    out.build = query("VigilBuild");
    out.path = sys::narrow(&sys::wide_path(path));
    !out.version.is_empty()
}

/// `findRunningRuntime`: the runtime `pid` holds, from its published block, else (runtimes before
/// 1.0-dev.9) from a loaded Vigil module's version resource or file name.
pub fn find_running_runtime(pid: u32) -> Option<RuntimeInfo> {
    if let Some(published) = vigil_handshake::published_by(pid) {
        return Some(published);
    }
    let (mut out, mut found) = (RuntimeInfo::default(), false);
    sys::modules_of(pid, |m| {
        if !is_runtime_module(&m.name) {
            return false;
        }
        found = true;
        if !read_module_version(&sys::path_of_wide(&m.path), &mut out) {
            // The version in the file name ("Vigil-1.0-dev.8.dll").
            let name = sys::narrow(&m.name);
            out.path = sys::narrow(&m.path);
            out.version = if name.len() > 10 && name.starts_with("Vigil-") {
                String::from_utf8_lossy(&name.as_bytes()[6..name.len() - 4]).into_owned()
            } else {
                "unknown".to_string()
            };
        }
        true
    })?;
    found.then_some(out)
}

/// What only one Vigil.exe may do at a time, for as long as this lives.
#[derive(Debug)]
pub struct Turn(sys::OwnedHandle);

impl Drop for Turn {
    fn drop(&mut self) {
        sys::ReleaseMutex(self.0.get());
    }
}

/// Waits until no other Vigil.exe has the turn of this name. None: `quit` was set meanwhile.
pub fn take_turn(name: &str, quit: &AtomicBool) -> Option<Turn> {
    let (mutex, _) = create_mutex(name);
    // Anything but a timeout ends the waiting: its turn, one that was left behind by a Vigil.exe that ended, or no such object at all.
    while sys::WaitForSingleObject(mutex.get(), 200) == sys::WAIT_TIMEOUT {
        if quit.load(Ordering::SeqCst) {
            return None;
        }
    }
    Some(Turn(mutex))
}

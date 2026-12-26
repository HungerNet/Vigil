//! The runtime a game already holds, and what only one program does at a time.

use crate::signals::{Only, only_one};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
pub use vigil_handshake::{RuntimeInfo, RuntimeMatch, compare_runtime, object_name};

/// The runtime that `pid` holds, from what it says of itself. (Those before 1.0-dev.61 say nothing.)
pub fn find_running_runtime(pid: u32) -> Option<RuntimeInfo> {
    vigil_attach::attach::vigil_in(pid).map(|told| told.runtime)
}

/// Waits until no other Vigil has the turn of this name. None: `quit` was set meanwhile.
pub fn take_turn(name: &str, quit: &AtomicBool) -> Option<Only> {
    loop {
        if let Some(turn) = only_one(name) {
            return Some(turn);
        }
        if quit.load(Ordering::SeqCst) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

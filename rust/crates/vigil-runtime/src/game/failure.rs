//! The runtime's failure policy (P9_PLAN.md D11). A caught panic in any runtime entry restarts the
//! runtime once per game start: the adapter's caches and bindings are dropped and resolved again, and
//! the engine, services, interface and registry are kept. A second failure stops it: the entries return
//! at once, the window procedure passes every message to the game, the natives return, and the menu host
//! screen is released once (at the next entry given an environment).
//!
//! The probe plants panics (V14) with `VIGIL_PROBE_PANIC=<entry>`: every call of that entry panics. It
//! is read only with `VIGIL_DATA_DIR` set (a private data folder: a probe or a replay, G8). The two steps
//! before the game is entered read it too (`start`, `initialize`): their failure is a failed start.
//! `inside-<entry>[-n]` is one panic in the middle of the entry's work ([`plant_inside`]), the `n`th time it gets
//! there: a real one leaves work half done, and the restart must still bring the runtime back.

use crate::game::runtime;
use crate::log;
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use vigil_jni::jni::Jni;

/// The runtime entries, by the names the log and `VIGIL_PROBE_PANIC` use.
pub mod entry {
    pub const PUMP: &str = "pump";
    pub const RENDER_ENTITIES: &str = "render-entities";
    pub const INSTALL_RENDER_GLOBAL: &str = "install-render-global";
    pub const SWAP_BUFFERS: &str = "swap-buffers";
    /// Minecraft 1.21.11 and later, where the game draws Vigil's picture.
    pub const DRAW: &str = "draw";
    pub const WINDOW_MESSAGE: &str = "window-message";
    /// Minecraft 1.21.11 and later, where its screen tells Vigil's menu of keys and the mouse.
    pub const INPUT: &str = "input";
    pub const CLIENT_PUMP: &str = "client-pump";
    pub const SCHEDULE_PUMP: &str = "schedule-pump";
    /// Before the game is entered: no restart, Vigil does not start.
    pub const START: &str = "start";
    pub const INITIALIZE: &str = "initialize";
    pub const ATTACH: &str = "attach";
    /// The game ends: there is nothing left to restart.
    pub const SHUTDOWN: &str = "shutdown";
}

static FAILURES: AtomicU32 = AtomicU32::new(0);
/// The menu host screen is still to be released after the stop.
static RELEASE_PENDING: AtomicBool = AtomicBool::new(false);

/// True once a second failure stopped the runtime.
pub fn stopped() -> bool {
    FAILURES.load(Ordering::Relaxed) >= 2
}

/// The entry `VIGIL_PROBE_PANIC` names, if any.
/// [`contain`] plants it in the game's entries; the start and the initialization ask for themselves.
pub fn planted() -> Option<&'static str> {
    static PLANTED: OnceLock<Option<String>> = OnceLock::new();
    PLANTED
        .get_or_init(|| {
            std::env::var_os("VIGIL_DATA_DIR")?;
            std::env::var("VIGIL_PROBE_PANIC").ok().filter(|v| !v.is_empty())
        })
        .as_deref()
}

/// Plants `inside-<name>[-n]`, once; called in the middle of the entry `name`'s work.
pub fn plant_inside(name: &str) {
    static TIMES: AtomicU32 = AtomicU32::new(0);
    let Some(at) = planted().and_then(|p| p.strip_prefix("inside-")?.strip_prefix(name)) else { return };
    let at = at.strip_prefix('-').and_then(|n| n.parse().ok()).unwrap_or(1);
    if TIMES.fetch_add(1, Ordering::Relaxed) + 1 == at {
        panic!("planted by the probe");
    }
}

/// Runs `f`, a step before the game is entered. None when it panics; vigil.log says why, for the step `name`.
pub fn attempt<R>(name: &str, f: impl FnOnce() -> R) -> Option<R> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(payload) => {
            let line = format!("the runtime failed in {name} ({})", message(payload.as_ref()));
            let _ = catch_unwind(|| log::write(b"vigil", line.as_bytes()));
            None
        }
    }
}

/// Runs the entry `name`'s body under the policy: `default` once stopped, or when the body panics.
pub fn contain<R>(name: &'static str, default: R, f: impl FnOnce() -> R) -> R {
    if stopped() {
        return default;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        if planted() == Some(name) {
            panic!("planted by the probe");
        }
        f()
    }));
    match result {
        Ok(r) => r,
        Err(payload) => {
            failed(name, payload.as_ref());
            default
        }
    }
}

/// An entry given an environment, once stopped: releases the menu host screen the first time.
pub fn release_after_stop(env: &dyn Jni) {
    if stopped() && RELEASE_PENDING.swap(false, Ordering::Relaxed) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            runtime::with_runtime(|rt| rt.release_menu_screen(env));
        }));
    }
}

fn message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

fn failed(name: &str, payload: &(dyn Any + Send)) {
    let what = message(payload);
    if FAILURES.fetch_add(1, Ordering::Relaxed) == 0 {
        log::write(
            b"runtime",
            format!("the runtime failed in {name} ({what}): restarted, its game bindings are resolved again")
                .as_bytes(),
        );
        let _ = catch_unwind(|| runtime::with_runtime(|rt| rt.restart_adapter()));
    } else {
        RELEASE_PENDING.store(true, Ordering::Relaxed);
        log::write(
            b"runtime",
            format!("the runtime failed again in {name} ({what}): stopped until the game restarts").as_bytes(),
        );
    }
}

#[cfg(test)]
pub(crate) fn reset_for_test() {
    FAILURES.store(0, Ordering::Relaxed);
    RELEASE_PENDING.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_once_then_stops() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // it logs
        reset_for_test();
        assert_eq!(contain(entry::PUMP, 0, || 7), 7);
        assert_eq!(contain(entry::PUMP, 0, || -> i32 { panic!("one") }), 0);
        assert!(!stopped());
        assert_eq!(contain(entry::SWAP_BUFFERS, 0, || 7), 7, "restarted: entries run");
        assert_eq!(contain(entry::WINDOW_MESSAGE, (false, 0), || -> (bool, i32) { panic!("two") }), (false, 0));
        assert!(stopped());
        let mut ran = false;
        assert_eq!(
            contain(entry::PUMP, 1, || {
                ran = true;
                7
            }),
            1,
            "stopped: entries return at once"
        );
        assert!(!ran);
        reset_for_test();
    }
}

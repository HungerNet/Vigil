//! The input hook: Vigil's window procedure in front of the game's.
//!
//! Other tools do the same. A tool that comes after Vigil calls Vigil's procedure, and hooking again on top of it
//! would make the two call each other for ever, if there were only one procedure. So **every hook has a
//! procedure of its own** (a slot), with the procedure it was put in front of. Only the active slot of a window
//! tells the runtime; an older one that is still in the chain passes the message on. A chain that holds Vigil twice
//! ends at the game all the same, whatever the other tool forwards.
//!
//! Vigil still hooks again only when it has left the chain: a registered message sent to the window tells. Only a
//! window that handled it can say no; silence (a busy, frozen or closed window) proves nothing.

use crate::sys::{self, Hwnd, Procedure, ProcedureCell, WindowProcedure};
use crate::{Runtime, window};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering};

/// Hooks for which there is a procedure. One is free again when its window is gone, but the never used ones go first.
const SLOTS: usize = 64;

struct Slot {
    /// The window it was set on; 0: never used.
    window: AtomicIsize,
    /// What the window had before, stored before the hook is set: a message may come at once.
    original: ProcedureCell,
    active: AtomicBool,
    /// Messages in it now.
    inside: AtomicU32,
}

static TABLE: [Slot; SLOTS] = [const {
    Slot {
        window: AtomicIsize::new(0),
        original: ProcedureCell::new(),
        active: AtomicBool::new(false),
        inside: AtomicU32::new(0),
    }
}; SLOTS];

static RUNTIME: OnceLock<&'static dyn Runtime> = OnceLock::new();

/// The window that is kept hooked; 0: none yet.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Its messages reach Vigil, as far as is known: Vigil is in front, or the last probe came through.
static REACHED: AtomicBool = AtomicBool::new(false);

/// The probe's message, and one more than the slot that saw it last (0: none did).
static PROBE: AtomicU32 = AtomicU32::new(0);
static PROBE_SEEN: AtomicUsize = AtomicUsize::new(0);

extern "system" fn procedure<const I: usize>(w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    received(I, w, msg, wparam, lparam)
}

macro_rules! procedures {
    ($($i:literal)*) => { [$(procedure::<{ $i * 8 }>, procedure::<{ $i * 8 + 1 }>, procedure::<{ $i * 8 + 2 }>,
        procedure::<{ $i * 8 + 3 }>, procedure::<{ $i * 8 + 4 }>, procedure::<{ $i * 8 + 5 }>,
        procedure::<{ $i * 8 + 6 }>, procedure::<{ $i * 8 + 7 }>),*] };
}
static PROCEDURES: [WindowProcedure; SLOTS] = procedures!(0 1 2 3 4 5 6 7);

fn received(i: usize, w: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    if msg != 0 && msg == PROBE.load(Ordering::Relaxed) {
        PROBE_SEEN.store(i + 1, Ordering::SeqCst);
        return 0; // ours; never forwarded
    }
    let slot = &TABLE[i];
    slot.inside.fetch_add(1, Ordering::SeqCst);
    let taken = if slot.active.load(Ordering::SeqCst) {
        let ask = || RUNTIME.get().and_then(|r| r.window_message(msg, wparam, lparam));
        // A panic never leaves the hook: the game gets the message.
        catch_unwind(AssertUnwindSafe(ask)).unwrap_or(None)
    } else {
        None
    };
    let result = taken.unwrap_or_else(|| match slot.original.get() {
        Some(original) => sys::call_procedure(original, w, msg, wparam, lparam),
        None => sys::default_procedure(w, msg, wparam, lparam),
    });
    slot.inside.fetch_sub(1, Ordering::SeqCst);
    result
}

/// Which of Vigil's procedures this is.
fn slot_of(p: Procedure) -> Option<usize> {
    PROCEDURES.iter().position(|&own| p.is(own))
}

fn slots_of(w: Hwnd) -> impl Iterator<Item = &'static Slot> {
    TABLE.iter().filter(move |s| s.window.load(Ordering::SeqCst) == w)
}

/// Slot `i` is the one that tells the runtime about its window from now on.
fn activate(i: usize, w: Hwnd) {
    TABLE[i].active.store(true, Ordering::SeqCst);
    slots_of(w).filter(|s| !std::ptr::eq(*s, &TABLE[i])).for_each(|s| s.active.store(false, Ordering::SeqCst));
}

/// Puts a slot's procedure in front of the window's own. The Windows error when it cannot.
fn hook(w: Hwnd) -> Result<(), u32> {
    let front = sys::procedure_of(w)?;
    if slot_of(front).is_some() {
        REACHED.store(true, Ordering::Relaxed);
        return Ok(());
    }
    let free = |s: &Slot| match s.window.load(Ordering::SeqCst) {
        0 => true,
        old => !sys::is_window(old) && s.inside.load(Ordering::SeqCst) == 0,
    };
    let unused = |s: &Slot| s.window.load(Ordering::SeqCst) == 0;
    let i = TABLE.iter().position(unused).or_else(|| TABLE.iter().position(free)).ok_or(sys::ERROR_TOO_MANY)?;
    let slot = &TABLE[i];
    slot.original.set(front);
    slot.active.store(true, Ordering::SeqCst);
    slot.window.store(w, Ordering::SeqCst);
    match sys::set_procedure(w, PROCEDURES[i]) {
        Ok(before) => {
            // Another tool was faster than the lines above.
            if before != front && slot_of(before).is_none() {
                slot.original.set(before);
            }
            activate(i, w);
            REACHED.store(true, Ordering::Relaxed);
            Ok(())
        }
        Err(error) => {
            slot.active.store(false, Ordering::SeqCst);
            slot.window.store(0, Ordering::SeqCst);
            Err(error)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chain {
    /// This slot is the first of Vigil's that a message reaches.
    In(usize),
    Out,
    Unknown,
}

fn chain_of(w: Hwnd) -> Chain {
    if PROBE.load(Ordering::Relaxed) == 0 {
        PROBE.store(sys::register_message("Vigil.WndProc.Probe"), Ordering::Relaxed);
    }
    let probe = PROBE.load(Ordering::Relaxed);
    PROBE_SEEN.store(0, Ordering::SeqCst);
    if probe == 0 || !sys::send_and_wait(w, probe, 100) {
        return Chain::Unknown;
    }
    match PROBE_SEEN.load(Ordering::SeqCst) {
        0 => Chain::Out,
        seen => Chain::In(seen - 1),
    }
}

/// The hook on the game's window, kept by the bootstrap loop.
pub struct InputHook {
    runtime: &'static dyn Runtime,
    window: Option<Hwnd>,
    last_search: Option<u64>,
    last_probe: Option<u64>,
    last_failure_line: Option<u64>,
}

impl std::fmt::Debug for InputHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputHook").field("window", &self.window).finish_non_exhaustive()
    }
}

/// Whether `ms` have passed since `then`, or it never was.
fn due(then: Option<u64>, now: u64, ms: u64) -> bool {
    then.is_none_or(|t| now.wrapping_sub(t) >= ms)
}

impl InputHook {
    /// Hooks the game's window for the first time.
    pub fn install(runtime: &'static dyn Runtime, w: Hwnd) -> InputHook {
        let _ = RUNTIME.set(runtime);
        let mut this =
            InputHook { runtime, window: None, last_search: None, last_probe: None, last_failure_line: None };
        this.select(w);
        let (pid, what) = (sys::window_process(w), window::describe(w));
        this.log(&format!("window hook target: hwnd={w:016X} pid={pid} {what}"));
        if let Err(error) = hook(w) {
            this.log(&format!("window procedure hook failed: error {error}"));
            this.log("window procedure hook not installed yet; will retry");
        }
        this
    }

    fn log(&self, line: &str) {
        self.runtime.log("runtime", line);
    }

    /// From the bootstrap loop: follows the game to a new window (it makes one for fullscreen), and hooks again when
    /// another tool took Vigil out. `now` in milliseconds.
    pub fn ensure(&mut self, now: u64) {
        if self.window.is_none() || due(self.last_search, now, 1000) {
            self.last_search = Some(now);
            if let Some(w) = window::find().filter(|&w| Some(w) != self.window) {
                self.select(w);
                self.last_probe = None;
                self.log(&format!("game window selected: hwnd={w:016X} {}", window::describe(w)));
            }
        }
        // A closed game, or one between two windows.
        let Some(w) = self.window.filter(|&w| sys::is_window(w)) else { return };
        let front = sys::procedure_of(w);
        if let Some(i) = front.ok().and_then(slot_of) {
            if !TABLE[i].active.load(Ordering::SeqCst) {
                activate(i, w); // a newer one left the chain together with the tool it was on
            }
            REACHED.store(true, Ordering::Relaxed);
            return;
        }
        if slots_of(w).next().is_some() {
            // Another tool is in front.
            if !due(self.last_probe, now, 2000) {
                return;
            }
            self.last_probe = Some(now);
            match chain_of(w) {
                Chain::In(i) => {
                    if !TABLE[i].active.load(Ordering::SeqCst) {
                        activate(i, w);
                    }
                    REACHED.store(true, Ordering::Relaxed);
                    return;
                }
                Chain::Unknown => return,
                Chain::Out => {
                    REACHED.store(false, Ordering::Relaxed);
                    self.log("window procedure: Vigil left the chain; re-hooking");
                }
            }
        }
        match hook(w) {
            Ok(()) => self.log("window procedure hooked"),
            Err(error) if due(self.last_failure_line, now, 2000) => {
                self.last_failure_line = Some(now);
                self.log(&format!("window procedure re-hook failed: error {error}"));
            }
            Err(_) => {}
        }
    }

    fn select(&mut self, w: Hwnd) {
        self.window = Some(w);
        REACHED.store(false, Ordering::Relaxed);
        WINDOW.store(w, Ordering::Relaxed);
    }
}

/// The game's window as the bootstrap loop knows it now, 0 before it found one. (With a mod that is not always the one it began with: NeoForge
/// shows a window of its own while it loads, and closes it.)
pub fn window() -> usize {
    WINDOW.load(Ordering::Relaxed) as usize
}

/// Whether the messages of the game's window reach Vigil (Status page). Another tool in front of Vigil is no fault:
/// every overlay that hooks a new window after Vigil is. When one takes Vigil out, the next probe tells.
pub fn is_reached() -> bool {
    REACHED.load(Ordering::Relaxed) && sys::is_window(WINDOW.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_has_a_procedure_of_its_own() {
        let mut all: Vec<usize> = PROCEDURES.iter().map(|&p| p as *const () as usize).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), SLOTS, "the linker must not fold them: slot_of could not tell them apart");
    }

    #[test]
    fn intervals() {
        assert!(due(None, 0, 1000) && due(Some(5), 1005, 1000) && !due(Some(5), 1004, 1000));
    }
}

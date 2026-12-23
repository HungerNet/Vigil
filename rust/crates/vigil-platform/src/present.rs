//! The `SwapBuffers` hook: Vigil's point to draw. The address of `gdi32!SwapBuffers` is replaced in the import table of
//! every loaded module but known overlays (`imports`).

use crate::imports;
use crate::sys::{self, Swap, SwapCell};
use crate::{Runtime, sys::Hdc};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

static RUNTIME: OnceLock<&'static dyn Runtime> = OnceLock::new();
static ORIGINAL: SwapCell = SwapCell::new();
static PATCHED: AtomicI32 = AtomicI32::new(0);
/// A frame is being drawn: a swap inside of it is not the game's.
static IN_SWAP: AtomicBool = AtomicBool::new(false);

extern "system" fn hooked_swap(hdc: Hdc) -> i32 {
    if sys::has_gl_context() && !IN_SWAP.swap(true, Ordering::SeqCst) {
        // A panic never leaves the hook: the frame is shown.
        let _ = catch_unwind(AssertUnwindSafe(|| RUNTIME.get().map(|r| r.swap(hdc as usize))));
        IN_SWAP.store(false, Ordering::SeqCst);
    }
    ORIGINAL.get().map_or(0, |original| sys::call_swap(original, hdc))
}

/// How many import slots lead to Vigil (Status page).
pub fn patched_slots() -> i32 {
    PATCHED.load(Ordering::SeqCst)
}

/// The hook, kept by the bootstrap loop until it has found a slot.
pub struct PresentHook {
    runtime: &'static dyn Runtime,
    last_try: Option<u64>,
    reported_none: bool,
}

impl std::fmt::Debug for PresentHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PresentHook").field("patched", &patched_slots()).finish_non_exhaustive()
    }
}

impl PresentHook {
    pub fn install(runtime: &'static dyn Runtime) -> PresentHook {
        let _ = RUNTIME.set(runtime);
        let mut this = PresentHook { runtime, last_try: None, reported_none: false };
        this.patch_all();
        this
    }

    fn patch_all(&mut self) {
        let real = sys::gdi_swap_buffers();
        let address = real.map_or(0, Swap::address);
        let mut patched = 0;
        for name_and_base in sys::own_modules() {
            if imports::is_foreign_overlay(&name_and_base.name) {
                continue;
            }
            // Held while it is read: another thread may unload it.
            let Some(module) = sys::HeldModule::new(&name_and_base) else { continue };
            for slot in imports::swap_buffers_slots(&module, address) {
                patched += i32::from(module.replace_swap(slot, hooked_swap, &ORIGINAL));
            }
        }
        if let (None, Some(real)) = (ORIGINAL.get(), real) {
            ORIGINAL.set(real);
        }
        let total = PATCHED.fetch_add(patched, Ordering::SeqCst) + patched;
        if total > 0 {
            self.runtime.log("runtime", &format!("present hook: {total} import slots patched"));
        } else if !self.reported_none {
            self.reported_none = true;
            self.runtime.log("runtime", "present hook: no SwapBuffers import slots found; will retry");
        }
    }

    /// From the bootstrap loop, every 2 s until a slot is found. `now` in milliseconds.
    pub fn ensure(&mut self, now: u64) {
        if patched_slots() > 0 || self.last_try.is_some_and(|t| now.wrapping_sub(t) < 2000) {
            return;
        }
        self.last_try = Some(now);
        self.patch_all();
    }
}

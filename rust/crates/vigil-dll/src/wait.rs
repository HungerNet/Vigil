//! The Vigil mod starts with the game. A player who wants other programs in the game first has it wait for the menu's key (the setting
//! `mod.waitsForKey`), as the Vigil beside the clock can ask before it connects. Until then the library only reads the keyboard: nothing of the
//! game is looked up, replaced or drawn.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use vigil_runtime::{log, start};

static WAITING: AtomicBool = AtomicBool::new(false);
/// The player has asked for Vigil in another way.
static ASKED: AtomicBool = AtomicBool::new(false);

pub fn is_waiting() -> bool {
    WAITING.load(Ordering::Relaxed)
}

/// The button in a list of mods: Vigil need not wait any longer.
pub fn no_longer() {
    ASKED.store(true, Ordering::Relaxed);
}

/// Returns when Vigil may start: at once, or once the player has pressed the key.
pub fn for_the_player() {
    let Some(vk) = start::waits_for_key() else { return };
    let name = vigil_runtime::keys::key_name(vk);
    WAITING.store(true, Ordering::Relaxed);
    let mut keys = system::Keys::new(vk);
    log::write(
        b"vigil",
        format!("waiting: Vigil starts when {name} is pressed in the game, or by its button in the list of mods")
            .as_bytes(),
    );
    if let Err(why) = &keys {
        log::write(b"vigil", format!("only by the button: {why}").as_bytes());
    }
    vigil_runtime::new_version::while_nothing_is_tried(&start::data_dir(), || until_asked(&mut keys));
    WAITING.store(false, Ordering::Relaxed);
}

fn until_asked(keys: &mut Result<system::Keys, String>) {
    loop {
        if ASKED.load(Ordering::Relaxed) {
            break log::write(b"vigil", b"the player starts Vigil: the button");
        }
        match keys.as_mut().map(system::Keys::are_held) {
            Ok(Some(true)) => break log::write(b"vigil", b"the player starts Vigil: the key"),
            Ok(None) => {
                log::write(b"vigil", b"only by the button from now on: the keyboard does not answer");
                *keys = Err(String::new());
            }
            Ok(Some(false)) | Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[cfg(windows)]
mod system {
    // SAFETY: the documented user32.dll exports with their C signatures.
    #[link(name = "user32")]
    unsafe extern "system" {
        safe fn GetAsyncKeyState(vk: i32) -> i16;
        safe fn GetForegroundWindow() -> usize;
        fn GetWindowThreadProcessId(window: usize, process: *mut u32) -> u32;
    }

    pub struct Keys(i32);

    impl Keys {
        pub fn new(vk: i32) -> Result<Keys, String> {
            Ok(Keys(vk))
        }

        /// While the player is in the game. None: that cannot be known any more.
        pub fn are_held(&mut self) -> Option<bool> {
            let mut process = 0;
            // SAFETY: a place for the answer; a window that is gone is answered with 0.
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
            Some(process == std::process::id() && GetAsyncKeyState(self.0) < 0)
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use vigil_handshake::x11;

    pub struct Keys(x11::Keys, u8);

    impl Keys {
        pub fn new(vk: i32) -> Result<Keys, String> {
            let key = vigil_runtime::keys::x11_key(vk).ok_or("this key has no number on Linux")?;
            Ok(Keys(x11::Keys::open()?, key))
        }

        pub fn are_held(&mut self) -> Option<bool> {
            self.0.is_held(self.1).ok()
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{CStr, c_char, c_void};

    // SAFETY: the documented functions of Core Graphics and of Objective-C's runtime with their C signatures.
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        safe fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    }
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    /// The keys of everybody who is signed in here, as they are now.
    const COMBINED_SESSION: i32 = 0;

    /// `[[NSRunningApplication currentApplication] isActive]`, which every thread may ask.
    fn is_in_front() -> bool {
        let name = |text: &CStr| {
            // SAFETY: a text that ends with a zero.
            unsafe { sel_registerName(text.as_ptr()) }
        };
        // SAFETY: the methods' types as they are documented; null answers null. The pool is this thread's, and ends here.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let object: extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const c_void);
            let yes: extern "C" fn(*mut c_void, *const c_void) -> bool =
                std::mem::transmute(objc_msgSend as *const c_void);
            let class = objc_getClass(c"NSRunningApplication".as_ptr());
            let front = yes(object(class, name(c"currentApplication")), name(c"isActive"));
            objc_autoreleasePoolPop(pool);
            front
        }
    }

    pub struct Keys(u16);

    impl Keys {
        pub fn new(vk: i32) -> Result<Keys, String> {
            Ok(Keys(vigil_runtime::keys::mac_key(vk).ok_or("this key has no number on a Mac")?))
        }

        pub fn are_held(&mut self) -> Option<bool> {
            Some(CGEventSourceKeyState(COMBINED_SESSION, self.0) && is_in_front())
        }
    }
}

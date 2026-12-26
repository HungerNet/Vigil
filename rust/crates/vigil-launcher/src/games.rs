//! The games that are open, by their windows, and a hold on one.

use crate::sys;
use crate::watch::{Process, Window};
use std::sync::Mutex;
use vigil_handshake::score;

/// A window's title. Where it does not say that it is Minecraft, a mod may have changed it: then what the game was started as is in its place.
/// Only a Java program is asked how it was started, once, and nothing but the version is kept: the line also has the player's sign-in.
pub fn title_of(hwnd: sys::Handle, class: &[u8]) -> Vec<u8> {
    static ASKED: Mutex<Vec<(sys::Handle, u32, Option<&'static str>)>> = Mutex::new(Vec::new());
    let title = sys::window_text_a(hwnd);
    if !score::hides_the_game(class, &title) {
        return title;
    }
    let pid = sys::window_pid(hwnd);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let known = asked.iter().find(|a| (a.0, a.1) == (hwnd, pid)).map(|a| a.2);
    let version = known.unwrap_or_else(|| {
        let version = sys::with_the_start_of_a_java_program(pid, score::version_in_start).flatten();
        if asked.len() == 64 {
            asked.remove(0);
        }
        asked.push((hwnd, pid, version));
        version
    });
    version.map_or(title, |v| format!("Minecraft {v}").into_bytes())
}

/// The visible windows that may be games. `only`: of these processes.
pub fn windows(only: Option<&[u32]>) -> Vec<Window> {
    let mut all = Vec::new();
    sys::enum_windows(|hwnd| {
        if sys::IsWindowVisible(hwnd) == 0 {
            return;
        }
        let class = sys::class_name_a(hwnd);
        if !score::is_game_class(&class) {
            return;
        }
        let pid = sys::window_pid(hwnd);
        if only.is_none_or(|only| only.contains(&pid)) {
            let title = title_of(hwnd, &class);
            all.push(Window { pid, class, title });
        }
    });
    all
}

/// A process, held open.
pub type Held = sys::OwnedHandle;

impl Process for Held {
    fn ended(&self) -> bool {
        sys::WaitForSingleObject(self.get(), 0) == sys::WAIT_OBJECT_0
    }
}

pub fn hold(pid: u32) -> Option<Held> {
    let process = sys::OwnedHandle(sys::OpenProcess(sys::SYNCHRONIZE, 0, pid));
    process.is_valid().then_some(process)
}

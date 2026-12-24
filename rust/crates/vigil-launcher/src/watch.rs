//! Which game to connect to, for the Vigil that waits beside the clock (docs/plans/INSTALLING.md, I1 and I4).

use crate::sys;
use std::sync::Mutex;
use vigil_handshake::score;

/// A visible window: its process, class and title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub pid: u32,
    pub class: Vec<u8>,
    pub title: Vec<u8>,
}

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

/// The game's name in its window's title, without what the title says besides: "Minecraft 1.21.11" of "Minecraft* 1.21.11 - Multiplayer".
pub fn name_of(title: &[u8]) -> String {
    let title = String::from_utf8_lossy(title).replace('*', "");
    let end = [" - ", " ("].iter().filter_map(|s| title.find(s)).min().unwrap_or(title.len());
    let name: String = title[..end].trim().chars().take(40).collect();
    if name.is_empty() { "Minecraft".to_string() } else { name }
}

/// A process that is held open, so that its number is not given to another one meanwhile.
pub trait Process {
    fn ended(&self) -> bool;
}

#[derive(Debug)]
pub struct Watch<P> {
    /// Games that were connected to, or tried. Without a process: Windows did not let Vigil hold it (it runs as administrator); then it counts
    /// as long as it has a window.
    tried: Vec<(u32, Option<P>)>,
    /// Another version of Minecraft that is open.
    pub other: Option<String>,
}

impl<P> Default for Watch<P> {
    fn default() -> Watch<P> {
        Watch { tried: Vec::new(), other: None }
    }
}

impl<P: Process> Watch<P> {
    /// The next game to connect to. Each process is named once, whatever comes of it.
    pub fn next(&mut self, windows: &[Window], open: impl FnOnce(u32) -> Option<P>) -> Option<u32> {
        self.tried.retain(|(pid, p)| match p {
            Some(p) => !p.ended(),
            None => windows.iter().any(|w| w.pid == *pid),
        });
        self.other = windows.iter().find_map(|w| score::other_version(&w.class, &w.title));
        let new = |w: &&Window| score::is_supported(&w.class, &w.title) && !self.tried.iter().any(|t| t.0 == w.pid);
        let pid = windows.iter().find(new)?.pid;
        self.tried.push((pid, open(pid)));
        Some(pid)
    }

    /// This game counts as tried.
    pub fn leave(&mut self, pid: u32, process: Option<P>) {
        self.tried.push((pid, process));
    }

    /// Whether this game was tried and is still there.
    pub fn has(&self, pid: u32) -> bool {
        self.tried.iter().any(|t| t.0 == pid)
    }

    /// Whether this game, which was tried, is closed.
    pub fn ended(&self, pid: u32) -> bool {
        self.tried.iter().find(|t| t.0 == pid).is_none_or(|t| t.1.as_ref().is_some_and(P::ended))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Fake(Rc<Cell<bool>>);
    impl Process for Fake {
        fn ended(&self) -> bool {
            self.0.get()
        }
    }

    fn window(pid: u32, class: &str, title: &str) -> Window {
        Window { pid, class: class.into(), title: title.into() }
    }

    #[test]
    fn each_game_once_and_only_the_supported_version() {
        let mut w: Watch<Fake> = Watch::default();
        let ended = [Rc::new(Cell::new(false)), Rc::new(Cell::new(false))];
        let (a, b) = (window(1, "LWJGL", "Lunar Client 1.8.9 (x)"), window(2, "LWJGL", "Lunar Client 1.8.9 (x)"));
        let newer = window(3, "SDL_app", "Minecraft 27.1");
        let browser = window(4, "Chrome_WidgetWin_1", "Lunar Client 1.8.9");
        let starting = window(1, "LWJGL", "Lunar Client");
        let open = |i: usize| {
            let ended = ended[i].clone();
            move |_| Some(Fake(ended))
        };

        assert_eq!(w.next(&[browser.clone(), newer.clone(), starting], open(0)), None);
        assert_eq!(w.other.as_deref(), Some("27.1"));
        let all = [browser, newer, a.clone(), b.clone()];
        assert_eq!(w.next(&all, open(0)), Some(1));
        assert_eq!(w.next(&all, open(1)), Some(2), "two games at once: one after the other");
        assert_eq!(w.next(&all, open(1)), None);

        // The window is gone for a moment (full screen): the same game, not a new one.
        assert_eq!(w.next(&[], open(0)), None);
        assert_eq!(w.other, None);
        assert_eq!(w.next(std::slice::from_ref(&a), open(0)), None);
        assert!(w.has(1) && w.has(2));

        // Ended; another game has got its number.
        ended[0].set(true);
        assert!(w.ended(1) && !w.ended(2));
        assert_eq!(w.next(std::slice::from_ref(&b), open(1)), None);
        assert!(!w.has(1) && w.ended(1) && w.has(2));
        ended[0].set(false);
        assert_eq!(w.next(&[a, b], open(0)), Some(1));
    }

    #[test]
    fn a_process_that_cannot_be_held_is_tried_once_too() {
        let mut w: Watch<Fake> = Watch::default();
        let game = [window(1, "LWJGL", "Lunar Client 1.8.9")];
        assert_eq!(w.next(&game, |_| None), Some(1));
        assert_eq!(w.next(&game, |_| None), None);
        assert!(w.has(1) && !w.ended(1));
        assert_eq!(w.next(&[], |_| None), None);
        assert!(!w.has(1));
    }

    #[test]
    fn a_game_that_is_left() {
        let mut w: Watch<Fake> = Watch::default();
        w.leave(1, Some(Fake(Rc::new(Cell::new(false)))));
        assert_eq!(w.next(&[window(1, "LWJGL", "Lunar Client 1.8.9")], |_| None), None);
        assert_eq!(w.next(&[window(2, "LWJGL", "Lunar Client 1.8.9")], |_| None), Some(2));
    }

    #[test]
    fn the_games_name() {
        for (title, name) in [
            ("Minecraft 26.4.1", "Minecraft 26.4.1"),
            ("Minecraft* 1.21.11 - Multiplayer (3rd-party Server)", "Minecraft 1.21.11"),
            ("Lunar Client 1.8.9 (b8fae84/dev)", "Lunar Client 1.8.9"),
            ("", "Minecraft"),
        ] {
            assert_eq!(name_of(title.as_bytes()), name);
        }
    }
}

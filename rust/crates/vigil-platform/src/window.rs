//! Which window is the game's: the visible window of this process with the highest score
//! (`vigil_handshake::score::for_runtime`), the first of equals.

use crate::sys::{self, Hwnd};
use vigil_handshake::score;

/// Class, title and client size of a window.
pub type Seen = (Vec<u8>, Vec<u8>, i32, i32);

/// The best of `windows`, in the system's order. `look` is asked only for the title and size of a window whose
/// class is a game window's: Windows sends the question to the window's thread.
pub fn best<W: Copy>(windows: impl IntoIterator<Item = W>, mut look: impl FnMut(W) -> Option<Seen>) -> Option<W> {
    let mut best = None;
    for w in windows {
        let Some((class, title, width, height)) = look(w) else { continue };
        let score = score::for_runtime(&class, &title, width, height);
        if score >= 0 && best.is_none_or(|(_, b)| score > b) {
            best = Some((w, score));
        }
    }
    best.map(|(w, _)| w)
}

/// The game's window, now. Waits while the game's thread does not answer Windows.
pub fn find() -> Option<Hwnd> {
    best(sys::own_visible_windows(), |w| {
        let class = sys::class_name(w);
        if !score::is_game_class(&class) {
            return None;
        }
        let (width, height) = sys::client_size(w);
        Some((class, sys::window_text(w), width, height))
    })
}

/// "class=LWJGL title=Minecraft 1.8.9", for the log.
pub fn describe(w: Hwnd) -> String {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    format!("class={} title={}", text(&sys::class_name(w)), text(&sys::window_text(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(windows: &[(&str, &str, i32, i32)]) -> Option<usize> {
        best(0..windows.len(), |i| {
            let (class, title, w, h) = windows[i];
            Some((class.into(), title.into(), w, h))
        })
    }

    #[test]
    fn the_games_window_wins() {
        let (game, helper) = (("LWJGL", "Lunar Client 1.8.9", 854, 480), ("LWJGL", "", 1, 1));
        assert_eq!(pick(&[helper, game]), Some(1));
        assert_eq!(pick(&[game, helper]), Some(0));
        assert_eq!(pick(&[game, game]), Some(0), "the first of equals");
        assert_eq!(pick(&[("Chrome_WidgetWin_1", "Lunar Client", 800, 600)]), None);
        assert_eq!(pick(&[("GLFW30", "", 0, 0)]), Some(0), "a minimized window counts");
        assert_eq!(pick(&[]), None);
    }
}

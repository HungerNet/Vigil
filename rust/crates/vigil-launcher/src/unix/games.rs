//! The games that are open, by what they were started with, and a hold on one. There is no way to ask every desktop for its windows; so a game
//! counts from its start on, and is described as its window would be.

use crate::watch::{Process, Window};
use vigil_attach::attach::{self, Game};

/// The class of the game's windows of 1.8.9, for all of them: these programs are known to be the game.
const CLASS: &[u8] = b"LWJGL";

/// The title that the game's window would have.
pub fn title_of(game: &Game) -> String {
    let name = if game.said.lunar { "Lunar Client" } else { "Minecraft" };
    format!("{name} {}", game.said.version).trim_end().to_string()
}

/// The open games. `only`: of these processes.
pub fn windows(only: Option<&[u32]>) -> Vec<Window> {
    let games = attach::games().into_iter().filter(|g| only.is_none_or(|only| only.contains(&g.pid)));
    games.map(|g| Window { pid: g.pid, class: CLASS.to_vec(), title: title_of(&g).into_bytes() }).collect()
}

/// A process, by its number. Vigil looks every two seconds: no other program has got its number by then.
#[derive(Debug)]
pub struct Held(u32);

impl Process for Held {
    fn ended(&self) -> bool {
        !vigil_attach::sys::is_alive(self.0)
    }
}

pub fn hold(pid: u32) -> Option<Held> {
    Some(Held(pid))
}

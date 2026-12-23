//! The window, where there is no Windows. Step X3 of docs/plans/LINUX_MACOS.md asks the game in its place; until then nobody knows its size.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Stdio};

pub fn window_from_dc(_hdc: usize) -> usize {
    0
}

/// OpenGL is the game's business: it draws Vigil's picture (`game/modern/picture.rs`).
pub fn has_gl_context() -> bool {
    false
}

pub fn client_rect(_hwnd: usize) -> (bool, [i32; 4]) {
    (false, [0; 4])
}

pub fn map_virtual_key(_code: u32, _map_type: u32) -> u32 {
    0
}

pub fn key_state(_vk: i32) -> i16 {
    0
}

pub fn set_system_cursor(_id: usize) {}

/// Opens a folder in the program that the user has for it. As `ShellExecute` answers: more than 32 when that began.
pub fn shell_open(path: &[u8]) -> usize {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut command = Command::new(opener);
    command.arg(OsStr::from_bytes(path)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let Ok(mut opening) = command.spawn() else { return 0 };
    // Someone has to ask how it ended, or it stays in the system's list.
    let _ = std::thread::Builder::new().name("vigil-open".into()).spawn(move || opening.wait());
    33
}

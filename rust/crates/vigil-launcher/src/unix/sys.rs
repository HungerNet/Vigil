//! What this program asks of the system where there is no Windows.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub mod http;
#[cfg(target_os = "macos")]
#[path = "mac/objc.rs"]
pub mod objc;
#[cfg(not(target_os = "macos"))]
pub mod tray;
#[cfg(target_os = "macos")]
#[path = "mac/tray.rs"]
pub mod tray;

/// This program's own file. (Linux says when it was replaced since; the new one is in its place then.)
pub fn own_program() -> PathBuf {
    let path = std::env::current_exe().unwrap_or_default();
    match path.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        Some(there) => there.into(),
        None => path,
    }
}

/// Nobody has to be asked here.
pub fn let_come_to_front(_pid: u32) {}

/// Opens an address, a file or a folder with what the player uses for it.
pub fn shell_open(what: &Path) {
    let program = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    start(program, &[what.as_os_str()]);
}

/// Starts a program that goes on by itself. False: there is none of that name.
pub fn start(program: &str, arguments: &[&OsStr]) -> bool {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn();
    let there = child.is_ok();
    if let Ok(mut child) = child {
        // Somebody has to take note of its end, or it stays in the system's list.
        std::thread::spawn(move || child.wait());
    }
    there
}

/// Signed updates need Windows' own check of a signature; here a new version is told of and put into its place by hand ([`crate::update`]).
pub mod crypto {
    pub fn is_signed(_key: &[u8; 64], _hash: &[u8; 32], _signature: &[u8; 64]) -> bool {
        false
    }
}

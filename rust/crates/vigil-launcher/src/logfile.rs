//! `launcher.log`, as core/log.cpp writes it: "YYYY-MM-DD HH:MM:SS  message\n" in local time, appended,
//! the file moved to `.old` once it is over 4 MiB, a message cut to 2047 bytes (`writef`'s buffer).

use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_MESSAGE: usize = 2047;

/// The folder. One writes at a time.
#[cfg(not(test))]
fn with_dir<T>(f: impl FnOnce(&mut Option<PathBuf>) -> T) -> T {
    static DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
    f(&mut DIR.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The unit tests run beside each other in one process: each thread has a folder of its own.
#[cfg(test)]
fn with_dir<T>(f: impl FnOnce(&mut Option<PathBuf>) -> T) -> T {
    thread_local!(static DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) });
    DIR.with_borrow_mut(f)
}

/// `log::init`: the folder the channels are written to (created).
pub fn init(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    with_dir(|d| *d = Some(dir));
}

fn timestamp() -> String {
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    match vigil_ui::sys::local_time(now) {
        Some((y, mo, d, h, mi, s)) => format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"),
        None => String::new(),
    }
}

/// `log::writef(channel, …)`: one line in `<dir>\<channel>.log`.
pub fn write(channel: &str, message: &str) {
    with_dir(|dir| dir.as_ref().map(|dir| write_in(dir, channel, message)));
}

fn write_in(dir: &Path, channel: &str, message: &str) {
    let mut bytes = message.as_bytes();
    if bytes.len() > MAX_MESSAGE {
        bytes = &bytes[..MAX_MESSAGE];
    }
    // vsnprintf stops at an embedded NUL.
    if let Some(nul) = bytes.iter().position(|&b| b == 0) {
        bytes = &bytes[..nul];
    }
    let path = dir.join(format!("{channel}.log"));
    if std::fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        let mut old = path.clone().into_os_string();
        old.push(".old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&path, &old);
    }
    let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(&path) else { return };
    let mut line = timestamp().into_bytes();
    line.extend_from_slice(b"  ");
    line.extend_from_slice(bytes);
    line.push(b'\n');
    let _ = f.write_all(&line);
}

/// `log::writef("launcher", …)`.
pub fn launcher(message: &str) {
    write("launcher", message);
}

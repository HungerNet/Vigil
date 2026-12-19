//! `launcher.log`, as core/log.cpp writes it: "YYYY-MM-DD HH:MM:SS  message\n" in local time, appended,
//! the file moved to `.old` once it is over 4 MiB, a message cut to 2047 bytes (`writef`'s buffer).

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_MESSAGE: usize = 2047;

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// `log::init`: the folder the channels are written to (created).
pub fn init(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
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
    let guard = DIR.lock().unwrap_or_else(|e| e.into_inner());
    let Some(dir) = guard.as_ref() else { return };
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

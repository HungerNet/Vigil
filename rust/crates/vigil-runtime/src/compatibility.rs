//! Keeps `compatibility.json` up to date (docs/COMPATIBILITY.md): what Vigil says about how far it was tried in a game can change after a release.
//!
//! Once a day, on a thread of its own, unless the user switched it off, and not before the introduction was seen, which has the switch. What came is
//! kept in the data folder for the next start. Nothing is sent but the request. None of this is on a tape: a replay shows what the build has.

use crate::sys::http;
use crate::{log, paths};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use vigil_app::compatibility::{File, SIZE_LIMIT, replace};

const ADDRESS: &str = "https://raw.githubusercontent.com/HungerNet/Vigil/master/compatibility.json";
const NAME: &str = "compatibility.json";
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const TIMEOUT_MS: i32 = 8000;
/// With a data folder of its own Vigil is being tested, and tests do not go online; but for the one of this, which says so with this variable.
const ANYWAY: &str = "VIGIL_COMPATIBILITY_DOWNLOAD";

static ALLOWED: AtomicBool = AtomicBool::new(false);

/// Whether the user lets Vigil fetch it, as the settings say now.
pub fn allow(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
}

/// Uses what is kept in `data`, and fetches a newer one when it is time.
pub fn start(data: &Path) {
    static START: Once = Once::new();
    let file = data.join(NAME);
    START.call_once(move || {
        if let Ok(kept) = read_kept(&file) {
            take(&kept, "kept");
        }
        if std::env::var_os(paths::DATA_DIR_ENV).is_some_and(|d| !d.is_empty()) && std::env::var_os(ANYWAY).is_none() {
            return;
        }
        let run = move || {
            let _ = std::panic::catch_unwind(|| run(&file));
        };
        let _ = std::thread::Builder::new().name("vigil compatibility".into()).spawn(run);
    });
}

fn read_kept(file: &Path) -> std::io::Result<Vec<u8>> {
    if std::fs::metadata(file)?.len() > SIZE_LIMIT as u64 {
        return Ok(Vec::new());
    }
    std::fs::read(file)
}

fn run(file: &PathBuf) {
    loop {
        std::thread::sleep(Duration::from_secs(20));
        if !ALLOWED.load(Ordering::Relaxed) || !is_due(file, SystemTime::now()) {
            continue;
        }
        match http::get(ADDRESS.as_bytes(), crate::ui_host::VERSION.as_bytes(), TIMEOUT_MS) {
            Ok(r) if r.status == 200 && take(&r.body, "fetched") => {
                // Its date says when it was fetched, so it is written also when nothing is new.
                if let Err(e) = std::fs::write(file, &r.body) {
                    log::write_line(b"vigil", format!("compatibility.json could not be kept: {e}").as_bytes());
                }
            }
            Ok(r) if r.status == 200 => {}
            Ok(r) => {
                log::write_line(b"vigil", format!("compatibility.json could not be fetched: {}", r.status).as_bytes())
            }
            Err(r) => {
                log::write_line(b"vigil", format!("compatibility.json could not be fetched: {}", r.error).as_bytes())
            }
        }
        // Also after a failure: the next try is tomorrow, or at the game's next start.
        std::thread::sleep(EVERY);
    }
}

/// Whether the file that is kept is a day old. One from the future was dated by a wrong clock.
fn is_due(file: &Path, now: SystemTime) -> bool {
    let at = std::fs::metadata(file).and_then(|m| m.modified());
    at.map_or(true, |at| now.duration_since(at).map_or(true, |age| age >= EVERY))
}

/// Reads it and uses it. False when it is not one that this Vigil can read.
fn take(bytes: &[u8], how: &str) -> bool {
    match File::read(bytes) {
        Ok(file) => {
            let updated = file.updated();
            let what = if replace(file) { "is used" } else { "is older than the one in use" };
            log::write_line(b"vigil", format!("compatibility.json of {updated} ({how}) {what}").as_bytes());
            true
        }
        Err(why) => {
            log::write_line(b"vigil", format!("compatibility.json ({how}) is not used: {why}").as_bytes());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_due_once_a_day() {
        let dir = std::env::temp_dir().join(format!("vigil-compatibility-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(NAME);
        let now = SystemTime::now();
        assert!(is_due(&file, now), "nothing is kept yet");
        std::fs::write(&file, b"{}").unwrap();
        let written = std::fs::metadata(&file).unwrap().modified().unwrap();
        assert!(!is_due(&file, written + EVERY / 2));
        assert!(is_due(&file, written + EVERY));
        assert!(is_due(&file, written - EVERY), "a clock that was wrong");
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn what_it_cannot_read_is_not_used() {
        assert!(!take(b"<html>", "test"));
        assert!(!take(b"", "test"));
    }
}

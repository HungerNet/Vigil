//! Looks whether there is a newer Vigil, for the mod: Vigil.exe and vigil-inject do that for themselves (the launcher's update.rs).
//!
//! Every few hours of play, on a thread of its own, unless the player switched it off, and not before the introduction was seen, which has the
//! switch. The version comes from the newest release's `SHA256SUMS`; nothing is sent but the request, and nothing is installed. None of this is
//! on a tape.

use crate::sys::http;
use crate::ui_host::VERSION;
use crate::{log, paths};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, PoisonError};
use std::time::Duration;
use vigil_app::new_version;
use vigil_formats::json::{self, Value};
use vigil_formats::version::{version_in_sums, version_order};

const ADDRESS: &str = "https://github.com/HungerNet/Vigil/releases/latest/download/SHA256SUMS";
/// In the data folder: when Vigil last looked, what it found, and what the player was told.
const NAME: &str = "new-version.json";
/// New versions come several times a day.
const EVERY: u64 = 4 * 60 * 60;
const TIMEOUT_MS: i32 = 8000;
/// As in `compatibility.rs`: only the test of this goes online; its value is where to look.
const ANYWAY: &str = "VIGIL_NEW_VERSION_FROM";

static ALLOWED: AtomicBool = AtomicBool::new(false);
/// The version that the player is to be told of.
static TO_TELL: Mutex<Option<String>> = Mutex::new(None);

/// Whether the player lets Vigil look, as the settings say now.
pub fn allow(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
}

/// A version that the player was not told of yet, once.
pub fn to_tell() -> Option<String> {
    TO_TELL.lock().unwrap_or_else(PoisonError::into_inner).take()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Memory {
    /// Seconds since 1970.
    looked_at: u64,
    newest: String,
    told: String,
}

impl Memory {
    fn read(file: &[u8]) -> Memory {
        let doc = json::parse(file).unwrap_or_else(|_| Value::object());
        let text = |key: &str| String::from_utf8_lossy(doc.get(key).as_bytes()).into_owned();
        Memory { looked_at: doc.get("lookedAt").as_number_or(0.0) as u64, newest: text("newest"), told: text("told") }
    }

    fn write(&self) -> Vec<u8> {
        let mut doc = Value::object();
        doc.set("lookedAt", Value::num(self.looked_at as f64));
        doc.set("newest", Value::str(&self.newest));
        doc.set("told", Value::str(&self.told));
        json::write(&doc, 2)
    }

    /// Also when the clock was turned back.
    fn is_due(&self, now: u64) -> bool {
        now < self.looked_at || now - self.looked_at >= EVERY
    }

    /// The version to show, if it is newer than `version`, and whether the player has to be told of it now.
    fn news(&mut self, version: &str) -> Option<(String, bool)> {
        if version_order(&self.newest) <= version_order(version) {
            return None;
        }
        let told = std::mem::replace(&mut self.told, self.newest.clone()) == self.newest;
        Some((self.newest.clone(), !told))
    }
}

pub fn start(data: &Path) {
    static START: Once = Once::new();
    let file = data.join(NAME);
    START.call_once(move || {
        let given = std::env::var(ANYWAY).ok();
        if std::env::var_os(paths::DATA_DIR_ENV).is_some_and(|d| !d.is_empty()) && given.is_none() {
            return;
        }
        let run = move || {
            let _ = std::panic::catch_unwind(|| run(&file, given.as_deref().unwrap_or(ADDRESS)));
        };
        let _ = std::thread::Builder::new().name("vigil new version".into()).spawn(run);
    });
}

fn run(file: &Path, address: &str) {
    let now = || crate::sys::time_now().max(0) as u64;
    let mut before = None;
    loop {
        std::thread::sleep(Duration::from_secs(10));
        if !ALLOWED.load(Ordering::Relaxed) {
            continue;
        }
        let mut memory = Memory::read(&std::fs::read(file).unwrap_or_default());
        if memory.is_due(now()) {
            memory.looked_at = now(); // Also after a failure: the next try is in a few hours.
            match look(address) {
                Ok(newest) => memory.newest = newest,
                Err(why) => {
                    log::write_line(b"vigil", format!("no look for a new version: {why}").as_bytes());
                }
            }
        }
        if let Some((newest, tell)) = memory.news(VERSION) {
            new_version::set(&newest);
            if tell {
                log::write_line(b"vigil", format!("there is a new version: {newest}").as_bytes());
                *TO_TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some(newest);
            }
        }
        if before.as_ref() != Some(&memory) {
            let _ = std::fs::write(file, memory.write());
            before = Some(memory);
        }
    }
}

fn look(address: &str) -> Result<String, String> {
    let answer = http::get(address.as_bytes(), VERSION.as_bytes(), TIMEOUT_MS).map_err(|r| r.error.to_string())?;
    if answer.status != 200 {
        return Err(format!("GitHub answers {}", answer.status));
    }
    version_in_sums(&answer.body).ok_or_else(|| "the answer names no version".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_is_told_once() {
        let mut m = Memory { looked_at: 1000, newest: "1.0-dev.62".into(), told: String::new() };
        assert_eq!(m.news("1.0-dev.61"), Some(("1.0-dev.62".into(), true)));
        assert_eq!(m.news("1.0-dev.61"), Some(("1.0-dev.62".into(), false)));
        assert_eq!((m.news("1.0-dev.62"), m.news("1.0")), (None, None));
        assert_eq!(Memory::read(&m.write()), m);
        assert_eq!(Memory::read(b"nonsense"), Memory::default());
        assert!(
            Memory::default().is_due(EVERY) && m.is_due(999) && m.is_due(1000 + EVERY) && !m.is_due(1000 + EVERY - 1)
        );
    }
}

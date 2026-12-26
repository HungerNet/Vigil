//! Looks whether there is a newer Vigil, for the mod: Vigil.exe and vigil-inject do that for themselves (the launcher's update.rs).
//!
//! Every few hours of play, on a thread of its own, unless the player switched it off, and not before the introduction was seen, which has the
//! switch. Nothing is sent but the request. None of this is on a tape.
//!
//! When the player wants it, the newer mod's file and its signed offer are put into `mod/next/`, and the mod loads the library in it at the next
//! start: only if Vigil's owner has signed the offer, which the mod's own classes look at (`java/mod/src/vigil/mod/Newer.java`,
//! docs/plans/MOD.md). A release without such an offer is only told of, by the version in its `SHA256SUMS`.

use crate::sys::http;
use crate::ui_host::VERSION;
use crate::{log, paths};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, PoisonError};
use std::time::Duration;
use vigil_app::new_version::{self, How};
use vigil_formats::json::{self, Value};
use vigil_formats::sha256;
use vigil_formats::version::{is_plain, version_in_sums, version_order};

const RELEASES: &str = "https://github.com/HungerNet/Vigil/releases";
/// In the data folder: when Vigil last looked, what it found, and what the player was told.
const NAME: &str = "new-version.json";
/// New versions come several times a day.
const EVERY: u64 = 4 * 60 * 60;
const TIMEOUT_MS: i32 = 8000;
/// As in `compatibility.rs`: only the test of this goes online; its value is where to look.
const ANYWAY: &str = "VIGIL_NEW_VERSION_FROM";

static ALLOWED: AtomicBool = AtomicBool::new(false);
/// A new version is to be fetched without being asked for, and now is a good moment: nobody plays a match.
static BY_ITSELF: AtomicBool = AtomicBool::new(false);
/// What the player is to be told.
static TO_TELL: Mutex<Option<(String, &str)>> = Mutex::new(None);

/// Whether the player lets Vigil look, as the settings say now.
pub fn allow(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
}

pub fn fetch_by_itself(now: bool) {
    BY_ITSELF.store(now, Ordering::Relaxed);
}

/// What the player was not told yet about a new version, once.
pub fn to_tell() -> Option<(String, &'static str)> {
    TO_TELL.lock().unwrap_or_else(PoisonError::into_inner).take()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Memory {
    /// Seconds since 1970.
    looked_at: u64,
    newest: String,
    /// The newest has an offer for the mod that is here.
    can_be_fetched: bool,
    told: String,
}

impl Memory {
    fn read(file: &[u8]) -> Memory {
        let doc = json::parse(file).unwrap_or_else(|_| Value::object());
        let text = |key: &str| String::from_utf8_lossy(doc.get(key).as_bytes()).into_owned();
        Memory {
            looked_at: doc.get("lookedAt").as_number_or(0.0) as u64,
            newest: text("newest"),
            can_be_fetched: doc.get("canBeFetched").as_bool(),
            told: text("told"),
        }
    }

    fn write(&self) -> Vec<u8> {
        let mut doc = Value::object();
        doc.set("lookedAt", Value::num(self.looked_at as f64));
        doc.set("newest", Value::str(&self.newest));
        doc.set("canBeFetched", Value::Bool(self.can_be_fetched));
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

/// What the release offers to a mod that is there, as its owner signed it. (The mod looks at the signature.)
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    version: String,
    size: usize,
    sha256: String,
    /// The mod's own classes that it needs, by their number.
    classes: u32,
}

const MOST: usize = 64 << 20;

fn read_offer(file: &[u8]) -> Option<Offer> {
    let doc = json::parse(file.split(|&b| b == b'\n').next()?).ok()?;
    let text = |key: &str| String::from_utf8_lossy(doc.get(key).as_bytes()).into_owned();
    let number = |key: &str| doc.get(key).as_number_or(0.0);
    let offer = Offer {
        version: text("version"),
        size: number("size") as usize,
        sha256: text("sha256"),
        classes: number("classes") as u32,
    };
    let good = text("program") == "Vigil Mod"
        && is_plain(&offer.version)
        && (1..=MOST).contains(&offer.size)
        && offer.classes > 0;
    good.then_some(offer)
}

/// The folder in which the mod's classes look for a newer version, `mod/next/`, as `Newer.java` has it.
struct Next {
    /// The mod's folder.
    all: PathBuf,
}

impl Next {
    fn of(data: &Path) -> Next {
        Next { all: data.join("mod") }
    }
    fn offer(&self) -> PathBuf {
        self.all.join("next").join("Vigil-Mod.update")
    }
    fn file(&self) -> PathBuf {
        self.all.join("next").join("Vigil-Mod.jar")
    }
    fn tries(&self) -> PathBuf {
        self.all.join("next").join("tries")
    }

    /// The number of the classes that have loaded this Vigil; 0: they know nothing of newer versions.
    fn classes(&self) -> u32 {
        let about = std::fs::read_to_string(self.all.join("loader")).unwrap_or_default();
        about.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    fn offered(&self) -> Option<Offer> {
        read_offer(&std::fs::read(self.offer()).ok()?)
    }

    /// How often `version` was started without a sign of life, as the mod's classes count it.
    fn tries_of(&self, version: &str) -> u32 {
        let text = std::fs::read_to_string(self.tries()).unwrap_or_default();
        let Some((of, n)) = text.trim().split_once(' ') else { return 0 };
        // ("?": they could not even read which version it was.)
        let same = of == version || of == "?" && self.offered().is_some_and(|o| o.version == version);
        if same { n.parse().unwrap_or(0) } else { 0 }
    }

    /// How the player gets the newest version.
    fn how(&self, newest: &str, can_be_fetched: bool) -> How {
        if self.tries_of(newest) >= 2 {
            How::ByHand
        } else if self.offered().is_some_and(|o| o.version == newest) && self.file().is_file() {
            How::Ready
        } else if can_be_fetched {
            How::Fetch
        } else {
            How::ByHand
        }
    }

    /// Gets the newest version for the next start, and says which it is. `ask` is for a small file, `save` for a large one: its address, how much
    /// may come, and where it goes.
    fn fetch(
        &self,
        releases: &str,
        ask: impl Fn(&str) -> Result<Option<Vec<u8>>, String>,
        save: impl Fn(&str, usize, &Path) -> Result<(), String>,
    ) -> Result<String, String> {
        let signed = ask(&format!("{releases}/latest/download/Vigil-Mod.update"))?;
        let offer = signed.as_deref().and_then(read_offer).ok_or("the newest release has no offer for the mod")?;
        let version = offer.version.clone();
        if version_order(&version) <= version_order(VERSION) {
            return Err("there is no newer version".into());
        }
        if offer.classes > self.classes() {
            return Err("this version needs a new file of the mod".into());
        }
        let folder = self.all.join("next");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let part = folder.join(format!("Vigil-Mod-{}.part", std::process::id()));
        let put = || -> Result<(), String> {
            let url = format!("{releases}/download/{version}/Vigil-Mod-{version}.jar");
            // (One byte more than there should be: a longer one is seen.)
            save(&url, offer.size + 1, &part)?;
            let came = std::fs::read(&part).map_err(|e| e.to_string())?;
            if came.len() != offer.size || !sha256::hex(&came).eq_ignore_ascii_case(&offer.sha256) {
                return Err("the download is not the file that was signed".into());
            }
            // A game that starts now finds either nothing or both: without the file nobody looks at the offer.
            let gone = |file: PathBuf| match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
            gone(self.file())?;
            gone(self.tries())?;
            std::fs::write(self.offer(), signed.as_deref().unwrap_or_default()).map_err(|e| e.to_string())?;
            std::fs::rename(&part, self.file()).map_err(|e| e.to_string())
        };
        let done = put();
        let _ = std::fs::remove_file(&part);
        done.map(|()| version)
    }
}

/// This Vigil draws. If it is one that was fetched, the mod may go on using it: it takes one that never came so far for broken.
pub fn it_draws(data: &Path) {
    let next = Next::of(data);
    if next.tries_of(VERSION) == 1 || next.tries_of(VERSION) == 2 {
        let _ = std::fs::remove_file(next.tries());
    }
}

/// Runs `wait`, in which this Vigil does nothing yet: a game that ends meanwhile says nothing against a version that was fetched.
pub fn while_nothing_is_tried<T>(data: &Path, wait: impl FnOnce() -> T) -> T {
    let next = Next::of(data);
    let before = std::fs::read(next.tries()).ok().filter(|_| next.tries_of(VERSION) > 0);
    if before.is_some() {
        let _ = std::fs::remove_file(next.tries());
    }
    let done = wait();
    if let Some(before) = before {
        let _ = std::fs::write(next.tries(), before);
    }
    done
}

pub fn start(data: &Path) {
    static START: Once = Once::new();
    let data = data.to_path_buf();
    START.call_once(move || {
        let given = std::env::var(ANYWAY).ok();
        if std::env::var_os(paths::DATA_DIR_ENV).is_some_and(|d| !d.is_empty()) && given.is_none() {
            return;
        }
        let run = move || {
            let _ = std::panic::catch_unwind(|| run(&data, given.as_deref().unwrap_or(RELEASES)));
        };
        let _ = std::thread::Builder::new().name("vigil new version".into()).spawn(run);
    });
}

fn run(data: &Path, releases: &str) {
    let now = || crate::sys::time_now().max(0) as u64;
    let (file, next) = (&data.join(NAME), Next::of(data));
    let mut before = None;
    // The version that was fetched in this game, and what came of it: by itself each is tried once.
    let mut tried: Option<(String, How)> = None;
    loop {
        let asked = new_version::wait(Duration::from_secs(10));
        if !asked && !ALLOWED.load(Ordering::Relaxed) {
            continue;
        }
        let mut memory = Memory::read(&std::fs::read(file).unwrap_or_default());
        if memory.is_due(now()) {
            memory.looked_at = now(); // Also after a failure: the next try is in a few hours.
            match look(releases, next.classes()) {
                Ok(found) => (memory.newest, memory.can_be_fetched) = found,
                Err(why) => {
                    log::write_line(b"vigil", format!("no look for a new version: {why}").as_bytes());
                }
            }
        }
        if let Some((newest, mut tell)) = memory.news(VERSION) {
            let mut how = next.how(&newest, memory.can_be_fetched);
            if tell {
                log::write_line(b"vigil", format!("there is a new version: {newest}").as_bytes());
            }
            let result = tried.as_ref().filter(|(version, _)| *version == newest).map(|(_, result)| result.clone());
            if how == How::Fetch && (asked || result.is_none() && BY_ITSELF.load(Ordering::Relaxed)) {
                new_version::set(&newest, How::Fetching);
                match next.fetch(releases, ask, save) {
                    Ok(version) => {
                        log::write_line(b"vigil", format!("version {version} starts with the next game").as_bytes());
                        (memory.newest, memory.told) = (version.clone(), version);
                        (how, tell) = (How::Ready, true);
                    }
                    Err(why) => {
                        log::write_line(b"vigil", format!("version {newest} was not fetched: {why}").as_bytes());
                        how = How::Failed(why);
                    }
                }
                tried = Some((newest, how.clone()));
            } else if let (How::Fetch, Some(failed)) = (&how, result) {
                how = failed;
            }
            if tell {
                *TO_TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some((memory.newest.clone(), words(&how)));
            }
            new_version::set(&memory.newest, how);
        }
        if before.as_ref() != Some(&memory) {
            let _ = std::fs::write(file, memory.write());
            before = Some(memory);
        }
    }
}

/// What the chat says after "Vigil 1.0-dev.66".
fn words(how: &How) -> &'static str {
    match how {
        How::Ready => "is ready. \u{a7}7It starts with your next game.",
        How::ByHand => "is out. \u{a7}7Settings \u{203a} About has its download page.",
        _ => "is out. \u{a7}7Settings \u{203a} About gets it for you.",
    }
}

/// The newest version, and whether the mod's classes that are here can start it.
fn look(releases: &str, classes: u32) -> Result<(String, bool), String> {
    let signed = ask(&format!("{releases}/latest/download/Vigil-Mod.update"))?;
    if let Some(offer) = signed.as_deref().and_then(read_offer) {
        return Ok((offer.version, offer.classes <= classes));
    }
    let sums = ask(&format!("{releases}/latest/download/SHA256SUMS"))?.unwrap_or_default();
    version_in_sums(&sums).map(|v| (v, false)).ok_or_else(|| "the answer names no version".into())
}

/// A small file; None: there is none.
fn ask(url: &str) -> Result<Option<Vec<u8>>, String> {
    let answer = http::get(url.as_bytes(), VERSION.as_bytes(), TIMEOUT_MS).map_err(|r| r.error)?;
    match answer.status {
        200 => Ok(Some(answer.body)),
        404 => Ok(None),
        other => Err(format!("GitHub answers {other}")),
    }
}

fn save(url: &str, most: usize, to: &Path) -> Result<(), String> {
    let answer = http::save(url.as_bytes(), VERSION.as_bytes(), TIMEOUT_MS, most, to).map_err(|r| r.error)?;
    if answer.status == 200 { Ok(()) } else { Err(format!("GitHub answers {}", answer.status)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_version_is_told_once() {
        let mut m = Memory { looked_at: 1000, newest: "1.0-dev.62".into(), can_be_fetched: true, told: String::new() };
        assert_eq!(m.news("1.0-dev.61"), Some(("1.0-dev.62".into(), true)));
        assert_eq!(m.news("1.0-dev.61"), Some(("1.0-dev.62".into(), false)));
        assert_eq!((m.news("1.0-dev.62"), m.news("1.0")), (None, None));
        assert_eq!(Memory::read(&m.write()), m);
        assert_eq!(Memory::read(b"nonsense"), Memory::default());
        assert!(
            Memory::default().is_due(EVERY) && m.is_due(999) && m.is_due(1000 + EVERY) && !m.is_due(1000 + EVERY - 1)
        );
    }

    fn offer(version: &str, classes: u32) -> String {
        let (sum, news) = ("0".repeat(64), r#"["\"version\": \"9\""]"#);
        format!(
            "{{\"program\": \"Vigil Mod\", \"version\": \"{version}\", \"size\": 5, \"sha256\": \"{sum}\", \"classes\": {classes}, \"news\": {news}}}\nsigned\n"
        )
    }

    #[test]
    fn an_offer_for_the_mod() {
        let good = offer("1.0-dev.66", 1);
        let read = read_offer(good.as_bytes()).expect("an offer");
        assert_eq!((read.version.as_str(), read.size, read.classes), ("1.0-dev.66", 5, 1));
        for wrong in [good.replace("Vigil Mod", "Vigil"), offer("1.0-dev.66", 0), offer("../x", 1), String::new()] {
            assert_eq!(read_offer(wrong.as_bytes()), None, "{wrong}");
        }
    }

    #[test]
    fn a_version_is_fetched_whole_or_not_at_all() {
        let data = std::env::temp_dir().join(format!("vigil-fetch-{}", std::process::id()));
        let next = Next::of(&data);
        std::fs::create_dir_all(data.join("mod/next")).expect("a folder");
        std::fs::write(data.join("mod/loader"), "1 1.0-dev.1").expect("written");
        let good = offer("99.0", 1).replace(&"0".repeat(64), &sha256::hex(b"12345"));
        let fetch = |offer: Option<&str>, file: &'static [u8]| {
            next.fetch(
                "R",
                |url| {
                    assert_eq!(url, "R/latest/download/Vigil-Mod.update");
                    Ok(offer.map(|o| o.as_bytes().to_vec()))
                },
                |url, most, to| {
                    assert_eq!((url, most), ("R/download/99.0/Vigil-Mod-99.0.jar", 6));
                    std::fs::write(to, file).map_err(|e| e.to_string())
                },
            )
        };
        let newer_classes = good.replace("\"classes\": 1", "\"classes\": 2");
        for (offer, file, why) in [
            (None, &b"12345"[..], "no offer"),
            (Some(offer(VERSION, 1).as_str()), b"12345", "no newer version"),
            (Some(newer_classes.as_str()), b"12345", "a new file of the mod"),
            (Some(good.as_str()), b"1234", "not the file"),
            (Some(good.as_str()), b"12346", "not the file"),
        ] {
            let said = fetch(offer, file).unwrap_err();
            assert!(said.contains(why), "{said}");
            assert_eq!(std::fs::read_dir(data.join("mod/next")).expect("there").count(), 0, "{why}");
        }
        // One that did not start lies there already.
        std::fs::write(next.file(), "older").expect("written");
        std::fs::write(next.tries(), "98.0 2").expect("written");
        assert_eq!(fetch(Some(&good), b"12345").as_deref(), Ok("99.0"));
        assert_eq!(std::fs::read(next.file()).expect("there"), b"12345");
        assert_eq!(std::fs::read(next.offer()).expect("there"), good.as_bytes(), "to the byte: it is signed");
        assert!(!next.tries().exists() && next.how("99.0", true) == How::Ready);
        assert_eq!(std::fs::read_dir(data.join("mod/next")).expect("there").count(), 2);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn how_the_player_gets_it() {
        let data = std::env::temp_dir().join(format!("vigil-next-{}", std::process::id()));
        let next = Next::of(&data);
        std::fs::create_dir_all(data.join("mod/next")).expect("a folder");
        assert_eq!(next.classes(), 0, "an older file of the mod says nothing");
        std::fs::write(data.join("mod/loader"), "1 1.0-dev.65").expect("written");
        assert_eq!(next.classes(), 1);
        assert_eq!((next.how("2.0", false), next.how("2.0", true)), (How::ByHand, How::Fetch));
        std::fs::write(next.offer(), offer("2.0", 1)).expect("written");
        assert_eq!(next.how("2.0", true), How::Fetch, "its file is not there");
        std::fs::write(next.file(), "12345").expect("written");
        assert_eq!((next.how("2.0", true), next.how("2.1", true)), (How::Ready, How::Fetch));
        for (tries, how) in [("2.0 1", How::Ready), ("2.0 2", How::ByHand), ("? 9", How::ByHand), ("1.9 2", How::Ready)]
        {
            std::fs::write(next.tries(), tries).expect("written");
            assert_eq!(next.how("2.0", true), how, "{tries}");
        }
        // This Vigil says that it lives, and only for itself.
        it_draws(&data);
        assert!(next.tries().is_file());
        let mine = format!("{VERSION} 1");
        std::fs::write(next.tries(), &mine).expect("written");
        while_nothing_is_tried(&data, || assert!(!next.tries().is_file()));
        assert_eq!(std::fs::read_to_string(next.tries()).ok(), Some(mine));
        it_draws(&data);
        assert!(!next.tries().is_file());
        let _ = std::fs::remove_dir_all(&data);
    }
}

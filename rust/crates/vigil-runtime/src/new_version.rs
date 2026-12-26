//! Looks whether there is a newer Vigil, for the mod: Vigil.exe and vigil-inject do that for themselves (the launcher's update.rs).
//!
//! Every few hours of play, on a thread of its own, unless the player switched it off, and not before the introduction was seen, which has the
//! switch. Nothing is sent but the request. None of this is on a tape.
//!
//! When the player wants it, the newer mod's file and its signed offer are put into `mod/next/`, and the mod loads the library in it at the next
//! start: only if Vigil's owner has signed the offer, which the mod's own classes look at (`java/mod/src/vigil/mod/Newer.java`,
//! docs/plans/MOD.md). A release without such an offer is only told of, by the version in its `SHA256SUMS`.
//!
//! Those classes count each start of a fetched version, and leave it alone after two that did not end well. What "well" means is said here:
//! the game was closed without a crash, or had been played for a while ([`it_ended`], [`in_a_world`]). The last version that did well is kept
//! in `mod/good/` for that case.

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
static TO_TELL: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Whether the player lets Vigil look, as the settings say now.
pub fn allow(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
}

pub fn fetch_by_itself(now: bool) {
    BY_ITSELF.store(now, Ordering::Relaxed);
}

/// What the player was not told yet about a new version, once.
pub fn to_tell() -> Option<(String, String)> {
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
    /// The version that did not do well here, once the player was told.
    went_back_from: String,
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
            went_back_from: text("wentBackFrom"),
        }
    }

    fn write(&self) -> Vec<u8> {
        let mut doc = Value::object();
        doc.set("lookedAt", Value::num(self.looked_at as f64));
        doc.set("newest", Value::str(&self.newest));
        doc.set("canBeFetched", Value::Bool(self.can_be_fetched));
        doc.set("told", Value::str(&self.told));
        doc.set("wentBackFrom", Value::str(&self.went_back_from));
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

/// So many starts that did not end well are enough, and with this number the mod's classes have refused the file itself.
const TRIES: u32 = 2;
const REFUSED: u32 = 9;

/// A folder in which the mod's classes look for a newer version, as `Newer.java` has it: `mod/next/`, then `mod/good/`.
struct Next {
    /// The mod's folder.
    all: PathBuf,
    name: &'static str,
}

impl Next {
    fn of(data: &Path) -> Next {
        Next { all: data.join("mod"), name: "next" }
    }
    /// The last version that did well.
    fn good(&self) -> Next {
        Next { all: self.all.clone(), name: "good" }
    }
    fn folder(&self) -> PathBuf {
        self.all.join(self.name)
    }
    fn offer(&self) -> PathBuf {
        self.folder().join("Vigil-Mod.update")
    }
    fn file(&self) -> PathBuf {
        self.folder().join("Vigil-Mod.jar")
    }
    fn tries(&self) -> PathBuf {
        self.folder().join("tries")
    }
    /// It is there when the version in this folder has done well once.
    fn worked(&self) -> PathBuf {
        self.folder().join("worked")
    }

    /// Whether this Vigil came out of this folder, as far as can be known.
    fn is_this(&self) -> bool {
        self.file().is_file() && self.offered().is_some_and(|o| o.version == VERSION)
    }

    /// Nothing more is held against this Vigil.
    fn forgive(&self) {
        if (1..REFUSED).contains(&self.tries_of(VERSION)) {
            let _ = std::fs::remove_file(self.tries());
        }
    }

    /// Before another version takes this one's place: it goes to `good`, unless it has yet to do well and one that did is there.
    fn keep_this_one(&self) -> Result<(), String> {
        let good = self.good();
        if !self.is_this() || good.file().is_file() && !self.worked().is_file() {
            return Ok(());
        }
        std::fs::create_dir_all(good.folder()).map_err(|e| e.to_string())?;
        // (The file goes first and comes last: without it nobody looks at the rest.)
        gone(&good.file())?;
        for (from, to) in [(self.tries(), good.tries()), (self.worked(), good.worked()), (self.offer(), good.offer())] {
            gone(&to)?;
            match std::fs::rename(from, to) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        std::fs::rename(self.file(), good.file()).map_err(|e| e.to_string())
    }

    /// The number of the classes that have loaded this Vigil; 0: they know nothing of newer versions.
    fn classes(&self) -> u32 {
        let about = std::fs::read_to_string(self.all.join("loader")).unwrap_or_default();
        about.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    fn offered(&self) -> Option<Offer> {
        read_offer(&std::fs::read(self.offer()).ok()?)
    }

    /// How often in a row `version` was started and did not end well, as the mod's classes count it.
    fn tries_of(&self, version: &str) -> u32 {
        let text = std::fs::read_to_string(self.tries()).unwrap_or_default();
        let Some((of, n)) = text.trim().split_once(' ') else { return 0 };
        // ("?": they could not even read which version it was.)
        let same = of == version || of == "?" && self.offered().is_some_and(|o| o.version == version);
        if same { n.parse().unwrap_or(0) } else { 0 }
    }

    /// How the player gets the newest version.
    fn how(&self, newest: &str, can_be_fetched: bool) -> How {
        let tries = self.tries_of(newest);
        if tries >= REFUSED {
            How::ByHand
        } else if tries >= TRIES {
            How::DidNotWork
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
        let folder = self.folder();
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
            if let Err(why) = self.keep_this_one() {
                log::write_line(b"vigil", format!("version {VERSION} could not be kept: {why}").as_bytes());
            }
            // A game that starts now finds either nothing or both: without the file nobody looks at the offer.
            for file in [self.file(), self.tries(), self.worked()] {
                gone(&file)?;
            }
            std::fs::write(self.offer(), signed.as_deref().unwrap_or_default()).map_err(|e| e.to_string())?;
            std::fs::rename(&part, self.file()).map_err(|e| e.to_string())
        };
        let done = put();
        let _ = std::fs::remove_file(&part);
        done.map(|()| version)
    }
}

fn gone(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Which version the mod's own file has, as its classes say; empty: they say nothing.
pub fn of_the_file(data: &Path) -> String {
    let about = std::fs::read_to_string(data.join("mod").join("loader")).unwrap_or_default();
    about.split_once(' ').map(|(_, version)| version.trim().to_string()).unwrap_or_default()
}

/// Nobody will say when this game ends: then a version that draws has to be good enough.
static END_IS_UNSEEN: AtomicBool = AtomicBool::new(false);
static DRAWS: AtomicBool = AtomicBool::new(false);

pub fn the_end_is_unseen(data: &Path) {
    END_IS_UNSEEN.store(true, Ordering::Relaxed);
    if DRAWS.load(Ordering::Relaxed) {
        does_well(data);
    }
}

/// This Vigil draws.
pub fn it_draws(data: &Path) {
    DRAWS.store(true, Ordering::Relaxed);
    if END_IS_UNSEEN.load(Ordering::Relaxed) {
        does_well(data);
    }
}

/// If this Vigil is one that was fetched, the mod may go on using it, and go back to it from a later one.
fn does_well(data: &Path) {
    forgive(data);
    let next = Next::of(data);
    if next.is_this() {
        let _ = std::fs::write(next.worked(), VERSION);
    }
}

/// So long somebody plays before a crash says nothing against this version any more (milliseconds).
const LONG_ENOUGH: f64 = 10.0 * 60.0 * 1000.0;

/// How long the player has been in worlds in this game, and when that was last looked at.
#[derive(Debug, Default)]
struct Played {
    ms: f64,
    last: f64,
}

impl Played {
    /// Whether it is long enough now, once.
    fn goes_on(&mut self, now: f64) -> bool {
        let before = self.ms;
        // (Between two worlds nothing is played, nor while the game hangs.)
        self.ms += (now - self.last).clamp(0.0, 1000.0);
        self.last = now;
        before < LONG_ENOUGH && self.ms >= LONG_ENOUGH
    }
}

/// The player is in a world, and Vigil has done its part there; `now` in milliseconds.
pub fn in_a_world(data: &Path, now: f64) {
    static PLAYED: Mutex<Played> = Mutex::new(Played { ms: 0.0, last: 0.0 });
    if PLAYED.lock().unwrap_or_else(PoisonError::into_inner).goes_on(now) {
        does_well(data);
    }
}

/// The game ends, and Java still has the time to say so. That is not the end of a game that was killed, or whose program crashed; one that
/// closed itself after an error of its own has written a report of it into its folder `reports`. Whether it ended well.
pub fn it_ended(data: &Path, reports: &Path) -> bool {
    let next = Next::of(data);
    // Both were written when this game started.
    let started = [next.tries(), next.good().tries()].iter().filter_map(|f| changed(f)).max();
    let Some(started) = started else {
        does_well(data);
        return true;
    };
    let crashed = std::fs::read_dir(reports).is_ok_and(|all| {
        all.flatten()
            .any(|f| f.file_name().to_string_lossy().starts_with("crash-") && changed(&f.path()) > Some(started))
    });
    if crashed {
        log::write_line(b"vigil", b"the game crashed");
    } else {
        does_well(data);
    }
    !crashed
}

/// The mod's file and this Java's folder, when the Vigil in that file is another one.
static FILE: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);

/// At the start: what [`replace_the_file`] will need, and what came of it the last time.
pub fn note_the_file(data: &Path, ask: impl FnOnce() -> Option<(String, String)>) {
    let before = data.join("mod").join("replaced");
    if let Ok(said) = std::fs::read_to_string(&before) {
        log::write_line(b"vigil", said.as_bytes());
        let _ = std::fs::remove_file(before);
    }
    if [String::new(), VERSION.into()].contains(&of_the_file(data)) {
        return;
    }
    // (1.8.9's Forge names it from the game's folder.)
    let found = ask().and_then(|(file, java)| Some((std::path::absolute(file).ok()?, PathBuf::from(java))));
    *FILE.lock().unwrap_or_else(PoisonError::into_inner) = found;
}

/// When the game has ended well: a program of its own, out of the fetched file, puts that in the place of the mod's own as soon as the game is
/// gone (`Swap.java`).
pub fn replace_the_file(data: &Path) {
    let Some((old, java)) = FILE.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    let next = Next::of(data);
    let Some(new) = [next.good(), next].into_iter().find(|one| one.is_this() && one.worked().is_file()) else { return };
    let started = (|| {
        let offer = new.offered().ok_or("its offer is gone")?;
        // (What Java will run has to be the signed file still.)
        let file = std::fs::read(new.file()).map_err(|e| e.to_string())?;
        if !sha256::hex(&file).eq_ignore_ascii_case(&offer.sha256) {
            return Err("the fetched file has changed".to_string());
        }
        let program = java.join("bin").join(if cfg!(windows) { "javaw.exe" } else { "java" });
        let mut command = std::process::Command::new(program);
        command.args(["-Xmx128m", "-cp"]).arg(new.file()).arg("vigil.mod.Swap").arg(&old).arg(new.file());
        command.args([&offer.sha256, &offer.version]).arg(data.join("mod").join("replaced")).current_dir(data);
        for options in ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS"] {
            command.env_remove(options);
        }
        let nothing = std::process::Stdio::null;
        command.stdin(nothing()).stdout(nothing()).stderr(nothing()).spawn().map(drop).map_err(|e| e.to_string())
    })();
    match started {
        Ok(()) => log::write_line(b"vigil", b"the mod's file is replaced once the game is gone"),
        Err(why) => log::write_line(b"vigil", format!("the mod's file is not replaced: {why}").as_bytes()),
    }
}

fn changed(file: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(file).and_then(|m| m.modified()).ok()
}

/// Vigil does not know this game's version of Minecraft: that says nothing against a version that was fetched.
pub fn forgive(data: &Path) {
    for one in [Next::of(data), Next::of(data).good()] {
        one.forgive();
    }
}

/// Vigil cannot run in this game, and still looks for a newer version, as the player's settings in `config` have it.
pub fn look_without_a_runtime(data: &Path, config: &[u8]) {
    let (looks, by_itself) = wanted(config);
    allow(looks);
    fetch_by_itself(by_itself);
    start(data);
}

/// The two switches, before there is a registry and with its defaults: whether to look, and whether to fetch.
pub fn wanted(config: &[u8]) -> (bool, bool) {
    let root = json::parse(config).unwrap_or_else(|_| Value::object());
    let of = |key: &str| root.get("settings").get(key);
    let looks =
        of("ui.onboarded").as_bool() && (!of("mod.looksForUpdates").is_bool() || of("mod.looksForUpdates").as_bool());
    (looks, looks && of("mod.updatesItself").as_bool())
}

/// Runs `wait`, in which this Vigil does nothing yet: a game that ends meanwhile says nothing against a version that was fetched.
pub fn while_nothing_is_tried<T>(data: &Path, wait: impl FnOnce() -> T) -> T {
    let both = [Next::of(data), Next::of(data).good()];
    let before = both.each_ref().map(|one| std::fs::read(one.tries()).ok().filter(|_| one.tries_of(VERSION) > 0));
    let counted = || both.iter().zip(&before).filter_map(|(one, before)| Some((one.tries(), before.as_ref()?)));
    for (file, _) in counted() {
        let _ = std::fs::remove_file(file);
    }
    let done = wait();
    for (file, before) in counted() {
        let _ = std::fs::write(file, before);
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
            let wanted = match how {
                How::Fetch => asked || result.is_none() && BY_ITSELF.load(Ordering::Relaxed),
                // Only because the player says so.
                How::DidNotWork => asked,
                _ => false,
            };
            if how == How::DidNotWork && !wanted && memory.went_back_from != newest {
                log::write_line(
                    b"vigil",
                    format!("version {newest} did not end well {TRIES} times in a row").as_bytes(),
                );
                memory.went_back_from = newest.clone();
                tell = true;
            }
            if wanted {
                new_version::set(&newest, How::Fetching);
                match next.fetch(releases, ask, save) {
                    Ok(version) => {
                        log::write_line(b"vigil", format!("version {version} starts with the next game").as_bytes());
                        (memory.newest, memory.told) = (version.clone(), version);
                        memory.went_back_from.clear();
                        (how, tell) = (How::Ready, true);
                    }
                    Err(why) => {
                        log::write_line(b"vigil", format!("version {newest} was not fetched: {why}").as_bytes());
                        how = How::Failed(why);
                    }
                }
                tried = Some((newest, how.clone()));
            } else if let (How::Fetch | How::DidNotWork, Some(failed @ How::Failed(_))) = (&how, result) {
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
fn words(how: &How) -> String {
    match how {
        How::Ready => "is ready. \u{a7}7It starts with your next game.".into(),
        How::ByHand => "is out. \u{a7}7Settings \u{203a} About has its download page.".into(),
        How::DidNotWork => format!("did not run well here. \u{a7}7This is {VERSION} again."),
        _ => "is out. \u{a7}7Settings \u{203a} About gets it for you.".into(),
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
        let mut m = Memory { looked_at: 1000, newest: "1.0-dev.62".into(), can_be_fetched: true, ..Memory::default() };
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
        for (tries, how) in
            [("2.0 1", How::Ready), ("2.0 2", How::DidNotWork), ("? 9", How::ByHand), ("1.9 2", How::Ready)]
        {
            std::fs::write(next.tries(), tries).expect("written");
            assert_eq!(next.how("2.0", true), how, "{tries}");
        }
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A data folder in which this Vigil is one that was fetched, started for the `tries`-th time.
    fn fetched(name: &str, tries: u32) -> (PathBuf, Next) {
        let data = std::env::temp_dir().join(format!("vigil-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let next = Next::of(&data);
        std::fs::create_dir_all(next.folder()).expect("a folder");
        std::fs::create_dir_all(data.join("reports")).expect("a folder");
        std::fs::write(data.join("mod/loader"), "1 1.0-dev.1").expect("written");
        std::fs::write(next.offer(), offer(VERSION, 1)).expect("written");
        std::fs::write(next.file(), "this").expect("written");
        std::fs::write(next.tries(), format!("{VERSION} {tries}")).expect("written");
        (data, next)
    }

    #[test]
    fn only_a_good_end_speaks_for_a_version() {
        let (data, next) = fetched("end", 1);
        assert_eq!(of_the_file(&data), "1.0-dev.1");
        let reports = data.join("reports");
        let (old, new) = (reports.join("crash-1-client.txt"), reports.join("crash-2-client.txt"));
        std::fs::write(&old, "").expect("written");
        let set = |file: &Path, seconds: u64| {
            let time = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds);
            std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(time)).expect("its time");
        };
        set(&old, 1);
        set(&next.tries(), 2);
        while_nothing_is_tried(&data, || assert!(!next.tries().is_file()));
        assert_eq!(next.tries_of(VERSION), 1, "waiting for the player is no try");
        set(&next.tries(), 2);

        std::fs::write(&new, "").expect("written");
        set(&new, 3);
        it_ended(&data, &reports);
        assert!(next.tries().is_file() && !next.worked().is_file(), "a crash in this game");
        std::fs::remove_file(&new).expect("removed");
        it_ended(&data, &reports);
        assert!(!next.tries().is_file() && next.worked().is_file(), "the crash was in an earlier game");

        // What is said of another version, or of a file that was refused, stays.
        for other in ["1.0-dev.2 1".to_string(), format!("{VERSION} {REFUSED}")] {
            std::fs::write(next.tries(), &other).expect("written");
            it_ended(&data, &reports);
            assert_eq!(std::fs::read_to_string(next.tries()).ok(), Some(other));
        }
        std::fs::write(next.tries(), format!("{VERSION} 2")).expect("written");
        forgive(&data);
        assert!(!next.tries().is_file());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_long_game_speaks_for_a_version_too() {
        let mut played = Played::default();
        let mut now = 5e9;
        assert!(!played.goes_on(now) && played.ms <= 1000.0, "the time before the first world does not count");
        now += 3_600_000.0;
        assert!(!played.goes_on(now) && played.ms <= 2000.0, "nor an hour outside");
        let steps = (0..20_000).filter(|_| {
            now += 50.0;
            played.goes_on(now)
        });
        assert_eq!(steps.count(), 1);
    }

    #[test]
    fn the_version_that_did_well_is_kept() {
        let sum = sha256::hex(b"12345");
        let get = |next: &Next, version: &str| {
            let offer = offer(version, 1).replace(&"0".repeat(64), &sum);
            next.fetch(
                "R",
                |_| Ok(Some(offer.clone().into_bytes())),
                |_, _, to| std::fs::write(to, "12345").map_err(|e| e.to_string()),
            )
        };
        for (worked, another, kept) in [(true, true, true), (false, true, false), (false, false, true)] {
            let (data, next) = fetched("keep", 1);
            let good = next.good();
            if worked {
                std::fs::write(next.worked(), VERSION).expect("written");
            }
            if another {
                std::fs::create_dir_all(good.folder()).expect("a folder");
                std::fs::write(good.offer(), offer("1.0-dev.3", 1)).expect("written");
                std::fs::write(good.file(), "before").expect("written");
                std::fs::write(good.tries(), "1.0-dev.3 2").expect("written");
            }
            assert_eq!(get(&next, "99.0").as_deref(), Ok("99.0"));
            let what = std::fs::read(good.file()).expect("there");
            assert_eq!(what, if kept { &b"this"[..] } else { b"before" }, "{worked} {another}");
            assert_eq!(good.is_this(), kept);
            assert_eq!(good.tries_of(VERSION), u32::from(kept), "its count comes along");
            assert_eq!(good.worked().is_file(), worked);
            assert!(next.how("99.0", true) == How::Ready && !next.worked().is_file() && !next.tries().is_file());
            // Another version is fetched, and this Vigil, which is `good` now, stays there.
            assert_eq!(get(&next, "99.1").as_deref(), Ok("99.1"));
            assert_eq!(std::fs::read(good.file()).expect("there"), what);
            if kept {
                does_well(&data);
                assert!(!good.tries().is_file() && !next.worked().is_file());
            }
            let _ = std::fs::remove_dir_all(&data);
        }
    }

    #[test]
    fn the_switches_without_a_registry() {
        for (config, both) in [
            ("", (false, false)),
            (r#"{"settings":{"mod.updatesItself":true}}"#, (false, false)),
            (r#"{"settings":{"ui.onboarded":true}}"#, (true, false)),
            (r#"{"settings":{"ui.onboarded":true,"mod.updatesItself":true}}"#, (true, true)),
            (
                r#"{"settings":{"ui.onboarded":true,"mod.updatesItself":true,"mod.looksForUpdates":false}}"#,
                (false, false),
            ),
        ] {
            assert_eq!(wanted(config.as_bytes()), both, "{config}");
        }
    }
}

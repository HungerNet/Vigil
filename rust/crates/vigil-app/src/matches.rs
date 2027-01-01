//! The match history: each match after it ended, with whom Vigil flagged in it. It is a file on the user's computer
//! (`<data>/history/matches.json`), and a copy of what Vigil had on the flagged players lies beside it (`<data>/matches`), so that an old
//! match can still be looked at.

use std::path::{Path, PathBuf};

use vigil_detection::engine::Engine;
use vigil_detection::evidence::Text;
use vigil_detection::snapshot;
use vigil_formats::catalog::CheckCatalog;
use vigil_formats::json::{self, Value};
use vigil_formats::profile;

use crate::host::{self, Host};
use crate::match_summary::MatchSummary;

/// The most matches in the file, flagged players of one, and profiles kept with them (of all matches, and of one).
const MOST_MATCHES: usize = 500;
const MOST_FLAGGED: usize = 32;
const MOST_FILES: usize = 100;
const FILES_OF_ONE: usize = 5;
const MOST_REASONS: usize = 3;
const MOST_TEXT: usize = 200;
/// A larger file is not one of Vigil's.
const LARGEST_FILE: u64 = 16 << 20;

/// Somebody whom Vigil flagged in a match.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PastPlayer {
    pub key: Text,
    pub name: Text,
    /// The check that was surest.
    pub check: String,
    pub confidence: f32,
    pub reasons: Vec<String>,
    pub reported: bool,
    /// The name of the kept profile's file, without its ending; empty: none.
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PastMatch {
    /// When it began (milliseconds since 1970): also what it is known by.
    pub when: f64,
    pub server: String,
    pub mode: String,
    pub length_ms: f64,
    pub players: usize,
    pub flagged: Vec<PastPlayer>,
    /// So many players were reported during the match.
    pub reported: usize,
}

/// What the matches on one server, or of one mode, came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub name: String,
    pub matches: usize,
    /// In so many of them somebody was flagged.
    pub with_flagged: usize,
    pub flagged: usize,
    pub length_ms: f64,
    pub latest: f64,
}

impl Tally {
    /// The share of the matches with somebody flagged.
    pub fn share(&self) -> f32 {
        if self.matches == 0 { 0.0 } else { self.with_flagged as f32 / self.matches as f32 }
    }

    fn add(&mut self, m: &PastMatch) {
        self.matches += 1;
        self.with_flagged += usize::from(!m.flagged.is_empty());
        self.flagged += m.flagged.len();
        self.length_ms += m.length_ms;
        self.latest = self.latest.max(m.when);
    }
}

/// The matches counted by what `name` gives, those with the most matches first.
pub fn tallies<'a>(list: impl Iterator<Item = &'a PastMatch>, name: impl Fn(&PastMatch) -> String) -> Vec<Tally> {
    let mut all: Vec<Tally> = Vec::new();
    for m in list {
        let n = name(m);
        let i = all.iter().position(|t| t.name == n).unwrap_or_else(|| {
            all.push(Tally { name: n, ..Tally::default() });
            all.len() - 1
        });
        all[i].add(m);
    }
    all.sort_by(|a, b| b.matches.cmp(&a.matches).then(b.latest.total_cmp(&a.latest)));
    all
}

/// "BED WARS" as "Bed Wars".
pub fn mode_name(mode: &str) -> String {
    if mode.is_empty() {
        return "Match".into();
    }
    if mode.chars().any(char::is_lowercase) {
        return mode.into();
    }
    let mut start = true;
    mode.chars()
        .flat_map(|c| {
            let lower = !start;
            start = !c.is_alphanumeric();
            if lower { c.to_lowercase().collect::<Vec<char>>() } else { vec![c] }
        })
        .collect()
}

/// The server as the history names it.
fn server_name(hypixel: bool, address: &str) -> String {
    if hypixel {
        return "Hypixel".into();
    }
    let a = address.trim().trim_end_matches('.').to_lowercase();
    let a = a.strip_suffix(":25565").unwrap_or(&a);
    if a.is_empty() { "Singleplayer".into() } else { short(a) }
}

fn short(text: &str) -> String {
    text.chars().take(MOST_TEXT).collect()
}

fn text_of(v: &Value) -> String {
    short(&String::from_utf8_lossy(v.as_bytes()))
}

impl PastMatch {
    fn to_value(&self) -> Value {
        let mut v = Value::object();
        v.set("when", Value::Number(self.when));
        v.set("server", Value::from(self.server.as_str()));
        v.set("mode", Value::from(self.mode.as_str()));
        v.set("length", Value::Number(self.length_ms));
        v.set("players", Value::Number(self.players as f64));
        v.set("reported", Value::Number(self.reported as f64));
        let mut flagged = Value::array();
        for p in &self.flagged {
            let mut f = Value::object();
            f.set("key", Value::from(&p.key));
            f.set("name", Value::from(&p.name));
            f.set("check", Value::from(p.check.as_str()));
            f.set("confidence", Value::Number(f64::from(p.confidence).round()));
            f.set("reasons", Value::Array(p.reasons.iter().map(|r| Value::from(r.as_str())).collect()));
            f.set("reported", Value::Bool(p.reported));
            f.set("file", Value::from(p.file.as_str()));
            flagged.push(f);
        }
        v.set("flagged", flagged);
        v
    }

    /// Somebody may have changed the file: everything is bounded.
    fn from_value(v: &Value) -> Option<PastMatch> {
        let number = |key: &str, most: f64| {
            let n = v.get(key).as_number();
            if n.is_finite() { n.clamp(0.0, most) } else { 0.0 }
        };
        let when = number("when", 1e14);
        if when <= 0.0 {
            return None;
        }
        let player = |f: &Value| PastPlayer {
            key: f.get("key").as_bytes().iter().copied().take(64).collect(),
            name: f.get("name").as_bytes().iter().copied().take(64).collect(),
            check: text_of(f.get("check")),
            confidence: (f.get("confidence").as_number() as f32).clamp(0.0, 100.0),
            reasons: f.get("reasons").items().iter().take(MOST_REASONS).map(text_of).collect(),
            reported: f.get("reported").as_bool(),
            file: Some(text_of(f.get("file"))).filter(|n| is_file_name(n)).unwrap_or_default(),
        };
        Some(PastMatch {
            when,
            server: text_of(v.get("server")),
            mode: text_of(v.get("mode")),
            length_ms: number("length", 1e10),
            players: number("players", 1000.0) as usize,
            reported: number("reported", 1000.0) as usize,
            flagged: v.get("flagged").items().iter().take(MOST_FLAGGED).map(player).collect(),
        })
    }
}

/// As the history names its files: a number, a line and letters. (A path in it would lead elsewhere.)
fn is_file_name(n: &str) -> bool {
    let (number, rest) = n.split_once('-').unwrap_or_default();
    (1..=16).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
        && (1..=40).contains(&rest.len())
        && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn read(file: &Path) -> Vec<PastMatch> {
    let small = std::fs::metadata(file).is_ok_and(|m| m.len() <= LARGEST_FILE);
    let text = if small { std::fs::read(file).unwrap_or_default() } else { Vec::new() };
    let Ok(v) = json::parse(&text) else { return Vec::new() };
    v.get("matches").items().iter().take(MOST_MATCHES).filter_map(PastMatch::from_value).collect()
}

#[derive(Debug, Default)]
pub struct Matches {
    file: PathBuf,
    folder: PathBuf,
    /// The newest first.
    list: Vec<PastMatch>,
    /// This program's own matches: when each began, and the same moment on the engine's clock.
    own: Vec<(f64, f64)>,
    /// Whose profile is still to be written, and with which match.
    waiting: Vec<(f64, Text)>,
}

impl Matches {
    pub fn configure(&mut self, data: &Path) {
        *self = Matches {
            file: data.join("history").join("matches.json"),
            folder: data.join("matches"),
            ..Matches::default()
        };
        self.list = read(&self.file);
        self.list.sort_by(|a, b| b.when.total_cmp(&a.when));
    }

    /// The newest first.
    pub fn list(&self) -> &[PastMatch] {
        &self.list
    }

    pub fn find(&self, when: f64) -> Option<&PastMatch> {
        self.list.iter().find(|m| m.when == when)
    }

    /// Where a kept profile is, if the name is one of the history's.
    pub fn profile_file(&self, name: &str) -> Option<PathBuf> {
        is_file_name(name).then(|| self.folder.join(format!("{name}.json")))
    }

    /// A match that has just ended.
    pub fn add(&mut self, sum: &MatchSummary, e: &Engine, h: &mut dyn Host, epoch_ms: f64) {
        if self.file.as_os_str().is_empty() {
            return;
        }
        let status = host::runtime_status(h);
        let when = (epoch_ms - (e.last_time_ms() - sum.from_ms)).round();
        let flagged = sum.flagged.iter().take(MOST_FLAGGED).map(|f| PastPlayer {
            key: f.key.clone(),
            name: f.name.clone(),
            check: f.check.as_str().into(),
            confidence: f.confidence,
            reasons: f.reasons.iter().take(MOST_REASONS).map(|r| short(&String::from_utf8_lossy(r))).collect(),
            reported: f.reported,
            file: String::new(),
        });
        let m = PastMatch {
            when,
            server: server_name(status.hypixel, &status.server),
            mode: short(&sum.mode),
            length_ms: sum.length_ms,
            players: sum.players,
            flagged: flagged.collect(),
            reported: sum.reported,
        };
        self.waiting.extend(m.flagged.iter().take(FILES_OF_ONE).map(|f| (when, f.key.clone())));
        self.own.push((when, sum.from_ms));
        self.list.insert(0, m);
        self.save();
    }

    /// Whether [`Matches::work`] has something to do.
    pub fn has_work(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Writes one waiting profile: one in a frame, so that no frame waits for all of them.
    pub fn work(&mut self, e: &Engine, cat: &CheckCatalog, version: &str) {
        let Some((when, key)) = (!self.waiting.is_empty()).then(|| self.waiting.remove(0)) else { return };
        let Some(r) = e.session().find(&key).map(|i| e.session().player(i)) else { return };
        let name = format!("{when:.0}-{}", snapshot::safe_stem(&r.name));
        let Some(path) = self.profile_file(&name) else { return };
        let text = profile::to_json(&snapshot::capture(e, r, version.as_bytes()), cat);
        if std::fs::create_dir_all(&self.folder).and_then(|()| std::fs::write(&path, text)).is_err() {
            return;
        }
        let entry = self.list.iter_mut().find(|m| m.when == when);
        if let Some(p) = entry.and_then(|m| m.flagged.iter_mut().find(|p| p.key == key)) {
            p.file = name;
        }
        if self.waiting.is_empty() {
            self.save();
            self.tidy();
        }
    }

    /// Who was reported since, in small letters, and when (the engine's time): many report after the match.
    pub fn note_reported(&mut self, reported: &[(Text, f64)]) {
        let mut changed = false;
        for (when, from) in &self.own {
            let Some(m) = self.list.iter_mut().find(|m| m.when == *when) else { continue };
            for p in m.flagged.iter_mut().filter(|p| !p.reported) {
                if reported.iter().any(|(n, at)| at >= from && n.eq_ignore_ascii_case(&p.name)) {
                    p.reported = true;
                    changed = true;
                }
            }
        }
        if changed {
            self.save();
        }
    }

    /// Whether somebody flagged in this program's matches is not reported yet.
    pub fn may_be_reported(&self) -> bool {
        self.own.iter().any(|(when, _)| self.find(*when).is_some_and(|m| m.flagged.iter().any(|p| !p.reported)))
    }

    /// Forgets a match and what was kept with it.
    pub fn forget(&mut self, when: f64) {
        for p in self.find(when).map(|m| m.flagged.clone()).unwrap_or_default() {
            if let Some(path) = self.profile_file(&p.file) {
                let _ = std::fs::remove_file(path);
            }
        }
        self.own.retain(|o| o.0 != when);
        self.waiting.retain(|w| w.0 != when);
        // (Not through `save`, which would find it in the file again.)
        self.merge();
        self.list.retain(|m| m.when != when);
        self.write();
    }

    /// Two games may run at once: what the other one wrote stays.
    fn merge(&mut self) {
        for m in read(&self.file) {
            if self.find(m.when).is_none() {
                self.list.push(m);
            }
        }
        self.list.sort_by(|a, b| b.when.total_cmp(&a.when));
        self.list.truncate(MOST_MATCHES);
    }

    fn save(&mut self) {
        self.merge();
        self.write();
    }

    fn write(&self) {
        let mut v = Value::object();
        v.set("matches", Value::Array(self.list.iter().map(PastMatch::to_value).collect()));
        let new = self.file.with_extension("tmp");
        let folder = self.file.parent().unwrap_or(Path::new("."));
        let _ = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&new, json::write(&v, 0)))
            .and_then(|()| std::fs::rename(&new, &self.file));
    }

    /// Only the newest profiles stay.
    fn tidy(&self) {
        let Ok(dir) = std::fs::read_dir(&self.folder) else { return };
        let mut names: Vec<String> = dir
            .flatten()
            .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_string()))
            .filter(|n| is_file_name(n))
            .collect();
        // They begin with the time.
        names.sort_unstable_by(|a, b| b.len().cmp(&a.len()).then(b.cmp(a)));
        for n in names.iter().skip(MOST_FILES) {
            let _ = std::fs::remove_file(self.folder.join(format!("{n}.json")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-matches-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn past(when: f64, server: &str, flagged: usize) -> PastMatch {
        let player =
            |i: usize| PastPlayer { key: vec![b'a' + i as u8], name: b"Kestrel".to_vec(), ..PastPlayer::default() };
        PastMatch { when, server: server.into(), flagged: (0..flagged).map(player).collect(), ..PastMatch::default() }
    }

    #[test]
    fn two_games_write_one_history() {
        let d = folder("two");
        let (mut a, mut b) = (Matches::default(), Matches::default());
        a.configure(&d);
        b.configure(&d);
        a.list.push(past(1000.0, "Hypixel", 1));
        a.save();
        b.list.push(past(2000.0, "example.net", 0));
        b.save();
        a.save();
        assert_eq!(a.list().iter().map(|m| m.when).collect::<Vec<_>>(), [2000.0, 1000.0]);
        a.forget(2000.0);
        b.configure(&d);
        assert_eq!(b.list(), a.list());
        assert_eq!(b.list().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_report_after_the_match_counts() {
        let d = folder("report");
        let mut m = Matches::default();
        m.configure(&d);
        m.list.push(past(1000.0, "Hypixel", 1));
        m.own.push((1000.0, 50.0));
        assert!(m.may_be_reported());
        m.note_reported(&[(b"kestrel".to_vec(), 49.0)]);
        assert!(m.may_be_reported(), "that was before it");
        m.note_reported(&[(b"kestrel".to_vec(), 60.0)]);
        assert!(!m.may_be_reported() && read(&m.file)[0].flagged[0].reported);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_somebody_changed_leads_nowhere() {
        assert!(is_file_name("1700000000000-Kestrel_1"));
        for bad in ["", "-a", "17", "17-", "17-../a", "../17-a", "17-a/b", "17-a\\b", "x-a", "17-a.json"] {
            assert!(!is_file_name(bad), "{bad}");
        }
        let v = json::parse(br#"{"when":5,"length":-3,"flagged":[{"file":"17-../../x","confidence":900}]}"#).unwrap();
        let m = PastMatch::from_value(&v).unwrap();
        assert_eq!((m.length_ms, m.flagged[0].file.as_str(), m.flagged[0].confidence), (0.0, "", 100.0));
        assert!(PastMatch::from_value(&Value::object()).is_none());
    }

    #[test]
    fn names_and_shares() {
        assert_eq!(mode_name("BED WARS"), "Bed Wars");
        assert_eq!(mode_name(""), "Match");
        assert_eq!(server_name(false, "Play.Example.net:25565"), "play.example.net");
        assert_eq!(server_name(true, "mc.hypixel.net"), "Hypixel");
        assert_eq!(server_name(false, ""), "Singleplayer");
        let list = [past(1.0, "a", 2), past(2.0, "b", 0), past(3.0, "b", 1), past(4.0, "b", 0)];
        let t = tallies(list.iter(), |m| m.server.clone());
        assert_eq!((t[0].name.as_str(), t[0].matches, t[0].with_flagged), ("b", 3, 1));
        assert!((t[1].share() - 1.0).abs() < 1e-6);
    }
}

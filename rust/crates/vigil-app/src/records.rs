//! The user's records outside the live session — saved profiles and the actions that create, share and bring them back — over
//! `vigil_detection::snapshot::SnapshotStore`.
//!
//! ```text
//!   Save      Players → profile → ⋯ → Save profile            → Records → Saved
//!   Export    the same menu, or Records → Saved → Export      → <data>\exports
//!   Import    Records → Saved → Import: a file copied in Explorer (Ctrl+C), a path or profile
//!             text on the clipboard, or files placed in <data>\imports
//! ```

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use vigil_formats::storage;

use vigil_detection::clock::{Civil, Clock, LocalTime};
use vigil_detection::engine::Engine;
use vigil_detection::evidence::{ConfidenceModel, Detection, Evidence, Role, Text};
use vigil_detection::lists::{Fifo, Series};
use vigil_detection::session::{
    BehaviorStats, CheckRecord, ConfidencePoint, PlayerRecord, TimelineEvent, TimelineKind,
};
use vigil_detection::snapshot::{self, SnapshotStore};
use vigil_formats::catalog::CheckCatalog;
use vigil_formats::profile::{self, Profile};
use vigil_ui::sound::Sound;

use crate::evidence_card;
use crate::host::{self, Host};
use crate::matches::Matches;

/// Local time as the C runtime tells it: saved profiles are named after it.
pub fn crt_local_time() -> LocalTime {
    LocalTime::new(|t| match vigil_ui::sys::local_time(t) {
        Some((year, month, day, hour, minute, second)) => Civil {
            year: i64::from(year),
            month: month as u32,
            day: day as u32,
            hour: hour as u32,
            minute: minute as u32,
            second: second as u32,
        },
        None => vigil_detection::clock::civil_utc(t),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    pub id: String,
    pub path: String,
}

/// A saved profile as the Records page shows it (`ProfileSnapshot` with an engine record).
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub profile: Profile,
    pub record: PlayerRecord,
}

/// Before the name of a profile that was kept with a match, where a saved profile's id is asked for.
pub const OF_A_MATCH: &str = "match:";

/// `RecordsService`.
#[derive(Debug)]
pub struct RecordsService {
    data_dir: String,
    chosen_cards: String,
    store: SnapshotStore,
    catalog: Option<CheckCatalog>,
    refreshed_at: f64,
    cache: BTreeMap<String, Snapshot>,
    /// The match history.
    pub matches: Matches,
    last: ActionResult,
    last_at: f64,
    /// `playSound` for an announced result (the shell plays it with the user's settings).
    pub pending_sound: Option<Sound>,
}

impl Default for RecordsService {
    fn default() -> Self {
        RecordsService {
            data_dir: String::new(),
            chosen_cards: String::new(),
            store: SnapshotStore::new(Clock::system(), crt_local_time()),
            catalog: None,
            refreshed_at: -100.0,
            cache: BTreeMap::new(),
            matches: Matches::default(),
            last: ActionResult::default(),
            last_at: -100.0,
            pending_sound: None,
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl RecordsService {
    /// Data folder (profiles/, exports/, imports/ under it).
    pub fn configure(&mut self, data_dir: &str) {
        self.data_dir = data_dir.to_string();
        let d = PathBuf::from(data_dir);
        self.store.set_directories(&d.join("profiles"), &d.join("exports"), &d.join("imports"));
        self.matches.configure(&d);
        self.refreshed_at = -100.0;
        self.cache.clear();
    }
    pub fn configured(&self) -> bool {
        !self.data_dir.is_empty()
    }
    pub fn store(&self) -> &SnapshotStore {
        &self.store
    }

    pub fn catalog(&mut self, e: &Engine) -> CheckCatalog {
        if self.catalog.is_none() {
            self.catalog = Some(snapshot::catalog_of(e));
        }
        self.catalog.clone().expect("catalog")
    }

    /// Rescans the profiles folder when it may have changed.
    pub fn refresh_if_stale(&mut self, e: &Engine, now_sec: f64) {
        if !self.configured() || now_sec - self.refreshed_at < 3.0 {
            return;
        }
        self.refreshed_at = now_sec;
        let cat = self.catalog(e);
        self.store.refresh(&cat);
    }

    pub fn save(&mut self, e: &Engine, h: &mut dyn Host, r: &PlayerRecord, version: &str) -> ActionResult {
        let mut res = ActionResult::default();
        if !self.configured() {
            res.message = "Profiles can't be saved here.".into();
            return res;
        }
        let mut s = snapshot::capture(e, r, version.as_bytes());
        if let Some(ip) = host::identity_find(h, &r.key) {
            if ip.nicked {
                s.nicked = true;
                s.likely_account = ip.real_name.into_bytes();
                s.candidates = ip.candidates.into_iter().map(String::into_bytes).collect();
            }
        }
        let cat = self.catalog(e);
        match self.store.save(&s, &cat) {
            Ok(id) => {
                res.ok = true;
                res.id = id;
                res.message = format!("Saved {}'s profile to Records.", String::from_utf8_lossy(&r.name));
            }
            Err(m) => res.message = m,
        }
        res
    }

    pub fn export_saved(&mut self, id: &str) -> ActionResult {
        let mut res = ActionResult::default();
        match self.store.export_to(id) {
            Ok(path) => {
                res.ok = true;
                res.id = id.to_string();
                res.message = format!("Exported to {} in the exports folder.", file_name(&path));
                res.path = path.to_string_lossy().into_owned();
            }
            Err(m) => res.message = m,
        }
        res
    }

    /// Saves a live profile, then exports it.
    pub fn export_live(&mut self, e: &Engine, h: &mut dyn Host, r: &PlayerRecord, version: &str) -> ActionResult {
        let saved = self.save(e, h, r, version);
        if !saved.ok {
            return saved;
        }
        let mut res = self.export_saved(&saved.id);
        if res.ok {
            res.message = format!(
                "Saved and exported {}'s profile ({}).",
                String::from_utf8_lossy(&r.name),
                file_name(Path::new(&res.path))
            );
        }
        res
    }

    /// Where the user wants the cards and the exported records (`vigil_formats::storage`).
    pub fn follow_places(&mut self, cards: &str, exports: &str) {
        if self.chosen_cards != cards {
            self.chosen_cards = cards.to_string();
        }
        if self.configured()
            && let Some((dir, _)) = storage::seen(Path::new(&self.data_dir), exports, storage::EXPORTS.1)
            && self.store.exports_dir() != dir
        {
            self.store.set_exports(&dir);
        }
    }

    /// The folder of the evidence cards.
    pub fn cards_dir(&self) -> PathBuf {
        storage::place(Path::new(&self.data_dir), &self.chosen_cards, storage::CARDS.1).0
    }

    /// Draws a player's evidence card, saves it, and copies it where the system can: `when` is the time that is on it.
    pub fn save_card(&mut self, e: &Engine, r: &PlayerRecord, version: &str, when: f64) -> ActionResult {
        let mut res = ActionResult::default();
        if !self.configured() {
            res.message = "Cards can't be saved here.".into();
            return res;
        }
        let picture = evidence_card::draw(e, r, version, when);
        let dir = self.cards_dir();
        let path = dir.join(evidence_card::file_name(&r.name, when) + ".png");
        let file = vigil_formats::picture::png(picture.w, picture.h, &picture.rgba).unwrap_or_default();
        if std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, file)).is_err() {
            res.message = "The card could not be written to the cards folder.".into();
            return res;
        }
        let copied = vigil_ui::sys::copy_picture(picture.w, picture.h, &picture.rgba);
        let name = String::from_utf8_lossy(&r.name);
        res.ok = true;
        res.path = path.to_string_lossy().into_owned();
        res.message = if copied {
            format!("{name}'s card is copied: paste it with Ctrl+V. It is in the cards folder too.")
        } else {
            format!("Saved {name}'s card in the cards folder.")
        };
        res
    }

    pub fn import(&mut self, e: &Engine, h: &mut dyn Host) -> ActionResult {
        let mut res = ActionResult::default();
        if !self.configured() {
            res.message = "Profiles can't be imported here.".into();
            return res;
        }
        let cat = self.catalog(e);
        let mut added = 0;
        let mut errors: Vec<String> = Vec::new();
        // 1. A file (or several) copied in Explorer, or a path / profile text on the clipboard.
        let clip = vigil_ui::sys::read_clipboard_for_import();
        let mut files = clip.files;
        let mut text = clip.text;
        while matches!(text.last(), Some(b'\n' | b'\r' | b' ')) {
            text.pop();
        }
        if text.len() >= 2 && text[0] == b'"' && text[text.len() - 1] == b'"' {
            text = text[1..text.len() - 1].to_vec();
        }
        if !text.is_empty() && text[0] != b'{' && text.len() < 260 {
            let p = PathBuf::from(String::from_utf8_lossy(&text).into_owned());
            if p.is_file() {
                files.push(p);
            }
        }
        for f in &files {
            if f.extension().is_none_or(|x| x != "json") {
                errors.push(format!("{}: not a profile file", file_name(f)));
                continue;
            }
            match self.store.import_file(f, &cat) {
                Ok(id) => {
                    added += 1;
                    res.id = id;
                }
                Err(m) => errors.push(format!("{}: {m}", file_name(f))),
            }
        }
        if files.is_empty() && !text.is_empty() && text[0] == b'{' {
            // Profile JSON copied as text: validated through the same path as a file.
            let tmp = self.store.imports_dir().join("clipboard-import.tmp.json");
            let _ = std::fs::create_dir_all(self.store.imports_dir());
            let _ = std::fs::write(&tmp, &text);
            match self.store.import_file(&tmp, &cat) {
                Ok(id) => {
                    added += 1;
                    res.id = id;
                }
                Err(m) => errors.push(format!("clipboard: {m}")),
            }
            let _ = std::fs::remove_file(&tmp);
        }
        // 2. Files waiting in the imports folder.
        added += self.store.import_pending(&cat, &mut errors);
        self.refreshed_at = -100.0;
        if added > 0 {
            res.ok = true;
            res.message = format!(
                "Imported {}{}{}",
                added,
                if added == 1 { " profile" } else { " profiles" },
                if errors.is_empty() { ".".to_string() } else { format!("; {} could not be read.", errors.len()) }
            );
            if added > 1 {
                res.id.clear();
            }
            return res;
        }
        if let Some(first) = errors.first() {
            res.message = first.clone();
            return res;
        }
        // Nothing to import: show where profiles go.
        let _ = std::fs::create_dir_all(self.store.imports_dir());
        host::open_folder(h, &self.store.imports_dir().to_string_lossy());
        res.message = if cfg!(windows) {
            "Copy a profile file in Explorer (Ctrl+C), or place it in the imports folder that just opened, then Import again."
        } else {
            "Place a profile file in the imports folder that just opened, or copy its path, then Import again."
        }
        .into();
        res
    }

    pub fn remove(&mut self, id: &str) -> ActionResult {
        let ok = self.store.remove(id);
        self.cache.remove(id);
        ActionResult {
            ok,
            message: if ok { "Deleted the saved profile." } else { "The saved profile could not be deleted." }.into(),
            ..ActionResult::default()
        }
    }

    pub fn set_note(&mut self, e: &Engine, id: &str, note: &[u8]) -> bool {
        let cat = self.catalog(e);
        let ok = self.store.set_note(id, note, &cat);
        if ok {
            if let Some(s) = self.cache.get_mut(id) {
                s.profile.note = note.to_vec();
            }
        }
        ok
    }

    /// A saved profile, loaded once and kept while it is viewed (`Err`: why it cannot be read).
    pub fn loaded(&mut self, e: &Engine, id: &str) -> Result<&Snapshot, String> {
        if !self.cache.contains_key(id) {
            let cat = self.catalog(e);
            let p = match id.strip_prefix(OF_A_MATCH) {
                Some(name) => self.load_of_match(name, &cat)?,
                None => self.store.load(id, &cat)?,
            };
            if self.cache.len() > 8 {
                self.cache.clear();
            }
            let record = record_from_profile(&p.record);
            self.cache.insert(id.to_string(), Snapshot { id: id.to_string(), profile: p, record });
        }
        Ok(&self.cache[id])
    }

    fn load_of_match(&self, name: &str, cat: &CheckCatalog) -> Result<Profile, String> {
        let path = self.matches.profile_file(name).ok_or("No profile was kept.")?;
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= 32 << 20);
        let text = if small { std::fs::read(&path).unwrap_or_default() } else { Vec::new() };
        if text.is_empty() {
            return Err("Only the profiles of the latest matches are kept, and this one is gone.".into());
        }
        profile::from_json(&text, cat)
    }

    /// Copies a profile that was kept with a match to the saved ones.
    pub fn save_of_match(&mut self, e: &Engine, s: &Profile) -> ActionResult {
        let cat = self.catalog(e);
        match self.store.save(s, &cat) {
            Ok(id) => ActionResult {
                ok: true,
                id,
                message: format!("Saved {}'s profile to Records.", String::from_utf8_lossy(&s.record.name)),
                ..ActionResult::default()
            },
            Err(message) => ActionResult { message, ..ActionResult::default() },
        }
    }

    /// The loaded profile, taken out of the cache while it is drawn (the page needs the service and the
    /// record at once); [`RecordsService::put_back`] returns it.
    pub fn take_loaded(&mut self, e: &Engine, id: &str) -> Result<Snapshot, String> {
        self.loaded(e, id)?;
        self.cache.remove(id).ok_or_else(|| "The file may have been moved or deleted.".to_string())
    }
    pub fn put_back(&mut self, s: Snapshot) {
        self.cache.insert(s.id.clone(), s);
    }

    /// The last action's message, shown briefly on the page that triggered it.
    pub fn announce(&mut self, r: ActionResult, now_sec: f64) {
        self.pending_sound = Some(if r.ok { Sound::Saved } else { Sound::Error });
        self.last = r;
        self.last_at = now_sec;
    }
    pub fn last_result(&self) -> &ActionResult {
        &self.last
    }
    pub fn last_result_at(&self) -> f64 {
        self.last_at
    }
}

fn points(p: &[profile::Point]) -> Vec<ConfidencePoint> {
    p.iter().map(|p| ConfidencePoint { time_ms: p.time_ms, value: p.value }).collect()
}

fn series(p: &[profile::Point]) -> Series<ConfidencePoint> {
    let mut s = Series::new();
    for x in points(p) {
        s.push(x);
    }
    s
}

/// The engine record a saved profile shows (`snapshotFromJson`'s `record`): every value as the file
/// holds it, check models restored to their confidence, envelopes derived again, not present.
pub fn record_from_profile(p: &profile::PlayerRecord) -> PlayerRecord {
    let st = &p.stats;
    PlayerRecord {
        key: p.key.clone(),
        uuid: p.uuid.clone(),
        name: p.name.clone(),
        local: p.local,
        teammate: p.teammate,
        present: false,
        first_seen_ms: p.first_seen_ms,
        last_seen_ms: p.last_seen_ms,
        suspicion: p.suspicion,
        peak_suspicion: p.peak_suspicion,
        prior_sessions: p.prior_sessions,
        prior_detections: p.prior_detections,
        prior_peak: p.prior_peak,
        suspicion_history: series(&p.suspicion_history),
        checks: p
            .checks
            .iter()
            .map(|c| {
                let mut model = ConfidenceModel::default();
                model.restore(c.confidence);
                CheckRecord {
                    model,
                    peak: c.peak,
                    evidence: c.evidence,
                    detections: c.detections,
                    indicator_counts: c.indicator_counts.clone(),
                    history: series(&c.history),
                    ..CheckRecord::default()
                }
            })
            .collect(),
        evidence: p
            .evidence
            .iter()
            .map(|e| Evidence {
                id: e.id,
                tick: e.tick,
                time_ms: e.time_ms,
                check: e.check as i32,
                indicator: e.indicator as i32,
                weight: e.weight,
                severity: e.severity,
                contribution: e.contribution,
                confidence_after: e.confidence_after,
                summary: e.summary.clone(),
                detail: e.detail.clone(),
                target: e.target.clone(),
                values: snapshot::evidence_values(e),
                envelope: snapshot::envelope_of(e),
            })
            .collect::<VecDeque<_>>(),
        detections: p
            .detections
            .iter()
            .map(|d| Detection {
                id: d.id,
                tick: d.tick,
                time_ms: d.time_ms,
                check: d.check as i32,
                confidence: d.confidence,
                evidence_count: d.evidence_count,
                distinct_indicators: d.distinct_indicators,
                evidence: d.evidence.clone(),
                summary: d.summary.clone(),
            })
            .collect(),
        timeline: p
            .timeline
            .iter()
            .map(|t| TimelineEvent {
                kind: match t.kind {
                    profile::TimelineKind::Seen => TimelineKind::Seen,
                    profile::TimelineKind::Left => TimelineKind::Left,
                    profile::TimelineKind::Evidence => TimelineKind::Evidence,
                    profile::TimelineKind::Detection => TimelineKind::Detection,
                    profile::TimelineKind::Hit => TimelineKind::Hit,
                    profile::TimelineKind::Hurt => TimelineKind::Hurt,
                    profile::TimelineKind::Carried => TimelineKind::Carried,
                },
                time_ms: t.time_ms,
                tick: t.tick,
                check: t.check,
                reference: t.reference,
                value: t.value,
                text: t.text.clone(),
            })
            .collect::<Fifo<_>>(),
        stats: BehaviorStats {
            ticks_observed: st.ticks_observed,
            ticks_in_combat: st.ticks_in_combat,
            hits_landed: st.hits_landed,
            hits_taken: st.hits_taken,
            swings: st.swings,
            reach_sum: st.reach_sum,
            reach_samples: st.reach_samples,
            reach_max: st.reach_max,
            reach_recent: st.reach_recent.iter().copied().collect(),
            aim_outside_sum: st.aim_outside_sum,
            speed_peak: st.speed_peak,
            speed_sum: st.speed_sum,
            speed_samples: st.speed_samples,
            jumps: st.jumps,
            air_ticks_sum: st.air_ticks_sum,
            speed_recent: st.speed_recent.iter().copied().collect(),
            cps_peak: st.cps_peak,
            ..BehaviorStats::default()
        },
        clips: p.clips.iter().cloned().collect(),
        ..PlayerRecord::default()
    }
}

/// The evidence value role (kept for callers that map roles; unused values are fine).
pub fn role_name(r: Role) -> &'static str {
    match r {
        Role::Measure => "measure",
        Role::Expected => "expected",
        Role::Context => "context",
    }
}

/// `Text` of a saved-profile id (records page keys are bytes).
pub fn id_text(id: &str) -> Text {
    id.as_bytes().to_vec()
}

//! `src/utilities/utilities.{h,cpp}`: the optional Bed Wars helpers, without the settings registry
//! binding (the values arrive as arguments, as `game/utilities_runtime.cpp` passes them).
//!
//! * Auto Who — sends `/who` when a game starts ([`AutoWho`], [`matches_who_trigger`]);
//! * Party Detector — batches lobby "has joined"/"has quit" lines ([`PartyChatDetector`]);
//! * Party Queue Detector — parties from runs of consecutive entity ids ([`QueuePartyDetector`]);
//! * Fast Buy — recognises the Quick Buy menu ([`is_quick_buy_menu`]);
//! * the activity log the Utilities page shows ([`Activity`]) and the live state ([`LiveState`]).

use std::collections::{BTreeSet, VecDeque};

use crate::text::{cpp_max, find, find_byte, lower, strip_formatting, trim};

/// `utilities::Kind` (its value is the index of its counter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AutoWho = 0,
    FastBuy = 1,
    PartyChat = 2,
    PartyQueue = 3,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::AutoWho, Kind::FastBuy, Kind::PartyChat, Kind::PartyQueue];

    /// The kind with this index, if any.
    pub fn from_index(i: i64) -> Option<Kind> {
        Kind::ALL.get(usize::try_from(i).ok()?).copied()
    }
}

/// `utilities::kindName`.
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::AutoWho => "Auto Who",
        Kind::FastBuy => "Fast Buy",
        Kind::PartyChat => "Party Detector",
        Kind::PartyQueue => "Party Queue Detector",
    }
}

// ── Activity ─────────────────────────────────────────────────────────────────────────────────

/// `utilities::ActivityEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityEntry {
    /// Wall clock (epoch ms) when it was added.
    pub time_ms: f64,
    pub kind: Kind,
    pub text: Vec<u8>,
    /// A result (a party found) rather than routine activity.
    pub highlight: bool,
}

/// `utilities::Activity`: the newest 200 entries, newest first, and a counter per kind. The C++
/// class reads the wall clock itself and locks a mutex; here the time is an argument and the owner
/// decides how to share it.
#[derive(Clone, Debug, Default)]
pub struct Activity {
    pub(crate) entries: VecDeque<ActivityEntry>,
    pub(crate) counts: [i32; 4],
}

impl Activity {
    /// `Activity::add`, at `now_ms`.
    pub fn add(&mut self, kind: Kind, text: Vec<u8>, highlight: bool, now_ms: f64) {
        self.entries.push_front(ActivityEntry { time_ms: now_ms, kind, text, highlight });
        while self.entries.len() > 200 {
            self.entries.pop_back();
        }
        self.counts[kind as usize] = self.counts[kind as usize].wrapping_add(1);
    }

    /// `Activity::recent(max)`: newest first, every kind.
    pub fn recent(&self, max: i32) -> Vec<ActivityEntry> {
        let mut out = Vec::new();
        for e in &self.entries {
            if out.len() as i64 >= i64::from(max) {
                break;
            }
            out.push(e.clone());
        }
        out
    }

    /// `Activity::recent(kind, max)`: newest first.
    pub fn recent_of(&self, kind: Kind, max: i32) -> Vec<ActivityEntry> {
        let mut out = Vec::new();
        for e in &self.entries {
            if out.len() as i64 >= i64::from(max) {
                break;
            }
            if e.kind == kind {
                out.push(e.clone());
            }
        }
        out
    }

    /// `Activity::count`.
    pub fn count(&self, kind: Kind) -> i32 {
        self.counts[kind as usize]
    }

    /// `Activity::clear`.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.counts = [0; 4];
    }
}

/// `utilities::LiveState`: what the runtime currently sees, for the Utilities page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveState {
    /// Running in the game (false in the preview).
    pub hosted: bool,
    pub hypixel: bool,
    /// Chat lines can be read.
    pub chat_reader: bool,
    /// In a Bed Wars pre-game lobby.
    pub bedwars_pregame: bool,
    /// "Doubles", "4v4v4v4", …
    pub mode: Vec<u8>,
    pub queue_max_party: i32,
    pub quick_buy_open: bool,
}

// ── Auto Who ─────────────────────────────────────────────────────────────────────────────────

/// Game-start lines across Hypixel modes, carried over from the legacy client; each is the first
/// line of a game in its mode.
const WHO_TRIGGERS: [&[u8]; 13] = [
    b"protect your bed",
    b"players swap teams",
    b"all generators are maxed",
    b"select an ultimate",
    b"collect lucky blocks",
    b"become a soul collector",
    b"every few seconds",
    b"gather resources",
    b"opponents:",
    b"opponent:",
    b"bed wars duels",
    b"teaming with the murderer is not allowed!",
    b"teaming with the detective/innocents is not allowed!",
];

/// `utilities::matchesWhoTrigger`. Player chat ("Name: protect your bed") must not trigger: game
/// messages have no "name:" prefix except the Duels "Opponent:" lines, which start with the keyword.
pub fn matches_who_trigger(clean_line: &[u8]) -> bool {
    if clean_line.is_empty() {
        return false;
    }
    let l = lower(clean_line);
    let colon = find_byte(&l, b':');
    for t in WHO_TRIGGERS {
        let Some(pos) = find(&l, t) else { continue };
        if let Some(c) = colon {
            if c < pos {
                continue;
            }
        }
        return true;
    }
    false
}

/// `utilities::AutoWho`. Disabled means fully disabled: while off, chat lines schedule nothing,
/// nothing is due, and turning it off discards anything already scheduled or retrying.
#[derive(Clone, Debug)]
pub struct AutoWho {
    pub(crate) enabled: bool,
    pub(crate) scheduled: bool,
    pub(crate) last_trigger: f64,
    pub(crate) scheduled_at: f64,
    pub(crate) retries: i32,
}

impl Default for AutoWho {
    fn default() -> Self {
        AutoWho { enabled: false, scheduled: false, last_trigger: -1e18, scheduled_at: 0.0, retries: 0 }
    }
}

impl AutoWho {
    pub fn set_enabled(&mut self, on: bool) {
        if self.enabled == on {
            return;
        }
        self.enabled = on;
        if !on {
            // Nothing scheduled, retrying or cooling down survives being turned off.
            self.scheduled = false;
            self.retries = 0;
            self.last_trigger = -1e18;
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// True when a `/who` was scheduled by this line.
    pub fn on_chat(&mut self, clean_line: &[u8], now_ms: f64, delay_ms: f64) -> bool {
        if !self.enabled {
            return false;
        }
        if !matches_who_trigger(clean_line) {
            return false;
        }
        if now_ms - self.last_trigger < 3000.0 {
            return false; // one /who per game start
        }
        self.last_trigger = now_ms;
        self.scheduled_at = now_ms + cpp_max(0.0, delay_ms);
        self.scheduled = true;
        self.retries = 0;
        true
    }

    /// True when `/who` should be sent now.
    pub fn due(&self, now_ms: f64) -> bool {
        self.enabled && self.scheduled && now_ms >= self.scheduled_at
    }

    pub fn mark_sent(&mut self) {
        self.scheduled = false;
        self.retries = 0;
    }

    pub fn mark_failed(&mut self, now_ms: f64) {
        if !self.enabled {
            self.reset();
            return;
        }
        self.retries += 1;
        if self.retries > 8 {
            self.reset();
            return;
        }
        self.scheduled_at = now_ms + 250.0;
    }

    pub fn reset(&mut self) {
        self.scheduled = false;
        self.retries = 0;
    }

    pub fn pending(&self) -> bool {
        self.scheduled
    }
}

// ── Party detector (lobby chat) ──────────────────────────────────────────────────────────────

/// `utilities::PartyAnnouncement`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartyAnnouncement {
    /// False = quit.
    pub joined: bool,
    pub size: i32,
    pub names: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Batch {
    pub(crate) names: Vec<Vec<u8>>,
    pub(crate) seen: BTreeSet<Vec<u8>>,
    pub(crate) last: f64,
}

/// `utilities::PartyChatDetector`.
#[derive(Clone, Debug, Default)]
pub struct PartyChatDetector {
    pub(crate) join: Batch,
    pub(crate) quit: Batch,
}

impl PartyChatDetector {
    /// Batch window after the last line.
    pub const SETTLE_MS: f64 = 600.0;

    /// `"Name has joined (5/16)!"` → `Name`.
    pub fn parse_join(clean_line: &[u8]) -> Option<Vec<u8>> {
        let pos = find(clean_line, b" has joined (")?;
        if pos == 0 {
            return None;
        }
        find_byte(&clean_line[pos..], b'/')?;
        let name = trim(&clean_line[..pos]);
        (!name.is_empty() && find_byte(name, b' ').is_none()).then(|| name.to_vec())
    }

    /// `"Name has quit!"` → `Name`.
    pub fn parse_quit(clean_line: &[u8]) -> Option<Vec<u8>> {
        let pos = find(clean_line, b" has quit!")?;
        if pos == 0 {
            return None;
        }
        let name = trim(&clean_line[..pos]);
        (!name.is_empty() && find_byte(name, b' ').is_none()).then(|| name.to_vec())
    }

    /// Feed every clean chat line while in a Bed Wars pre-game lobby.
    pub fn on_chat(&mut self, clean_line: &[u8], now_ms: f64) {
        if let Some(name) = Self::parse_join(clean_line) {
            if self.join.seen.insert(lower(&name)) {
                self.join.names.push(name);
            }
            self.join.last = now_ms;
        } else if let Some(name) = Self::parse_quit(clean_line) {
            if self.quit.seen.insert(lower(&name)) {
                self.quit.names.push(name);
            }
            self.quit.last = now_ms;
        }
    }

    fn flush(b: &mut Batch, joined: bool, out: &mut Vec<PartyAnnouncement>) {
        if b.names.len() >= 2 {
            out.push(PartyAnnouncement { joined, size: b.names.len() as i32, names: b.names.clone() });
        }
        *b = Batch::default();
    }

    /// Announcements whose batch has settled (size ≥ 2 only).
    pub fn poll(&mut self, now_ms: f64) -> Vec<PartyAnnouncement> {
        let mut out = Vec::new();
        if !self.join.names.is_empty() && now_ms - self.join.last >= Self::SETTLE_MS {
            Self::flush(&mut self.join, true, &mut out);
        }
        if !self.quit.names.is_empty() && now_ms - self.quit.last >= Self::SETTLE_MS {
            Self::flush(&mut self.quit, false, &mut out);
        }
        out
    }

    pub fn reset(&mut self) {
        self.join = Batch::default();
        self.quit = Batch::default();
    }
}

// ── Party queue detector (entity ids) ────────────────────────────────────────────────────────

/// `utilities::QueueParty`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueParty {
    pub size: i32,
    pub min_id: i32,
    pub max_id: i32,
}

/// `QueuePartyDetector::Result`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueResult {
    pub parties: Vec<QueueParty>,
    /// Every recent id was low: a brand new server.
    pub requeue_suggested: bool,
}

/// `utilities::QueuePartyDetector`: when a party joins a queue for a game already running, its
/// members are spawned one after another with consecutive entity ids; runs of consecutive ids,
/// split into chunks of the mode's maximum party size, reveal parties.
#[derive(Clone, Debug, Default)]
pub struct QueuePartyDetector {
    pub(crate) active: bool,
    pub(crate) max_party: i32,
    pub(crate) mode_known: bool,
    pub(crate) analyze_at: f64,
    pub(crate) requeue_announced: bool,
    pub(crate) spawns: VecDeque<(i32, f64)>,
    pub(crate) announced: BTreeSet<i32>,
}

impl QueuePartyDetector {
    /// Fresh servers hand out ids below this; the heuristic does not apply.
    pub const ID_THRESHOLD: i32 = 100;
    pub const WINDOW_MS: f64 = 6000.0;
    pub const ANALYZE_DELAY_MS: f64 = 600.0;

    fn prune(&mut self, now_ms: f64) {
        while let Some(front) = self.spawns.front() {
            if now_ms - front.1 > Self::WINDOW_MS {
                self.spawns.pop_front();
            } else {
                break;
            }
        }
    }

    fn schedule(&mut self, now_ms: f64) {
        if !self.active || !self.mode_known || self.max_party < 2 {
            return;
        }
        self.analyze_at = now_ms + Self::ANALYZE_DELAY_MS;
    }

    pub fn set_active(&mut self, active: bool, now_ms: f64) {
        if self.active == active {
            return;
        }
        self.active = active;
        if active {
            // Spawns that arrived just before the queue was recognised are kept.
            self.prune(now_ms);
            if !self.spawns.is_empty() {
                self.schedule(now_ms);
            }
        } else {
            self.reset();
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn set_max_party_size(&mut self, n: i32, now_ms: f64) {
        let changed = n != self.max_party || !self.mode_known;
        self.max_party = n;
        self.mode_known = true;
        if changed && self.active && !self.spawns.is_empty() {
            self.schedule(now_ms);
        }
    }

    pub fn max_party_size(&self) -> i32 {
        self.max_party
    }

    pub fn on_spawn(&mut self, entity_id: i32, now_ms: f64) {
        if entity_id <= 0 {
            return;
        }
        self.spawns.push_back((entity_id, now_ms));
        self.prune(now_ms);
        if self.active {
            self.schedule(now_ms);
        }
    }

    pub fn poll(&mut self, now_ms: f64) -> QueueResult {
        let mut r = QueueResult::default();
        self.prune(now_ms);
        if self.analyze_at <= 0.0 || now_ms < self.analyze_at {
            return r;
        }
        self.analyze_at = 0.0;
        if self.spawns.is_empty() || self.max_party < 2 {
            return r;
        }
        let mut ids = Vec::new();
        let mut all_low = true;
        for &(id, _) in &self.spawns {
            if id <= Self::ID_THRESHOLD {
                continue;
            }
            all_low = false;
            if self.announced.contains(&id) {
                continue;
            }
            ids.push(id);
        }
        if all_low {
            if !self.requeue_announced {
                self.requeue_announced = true;
                r.requeue_suggested = true;
            }
            return r;
        }
        ids.sort_unstable();
        ids.dedup();
        let max = usize::try_from(self.max_party).unwrap_or(0);
        let mut i = 0;
        while i < ids.len() {
            let mut j = i + 1;
            while j < ids.len() && ids[j] == ids[j - 1].wrapping_add(1) {
                j += 1;
            }
            // A run longer than the maximum party size is several parties (or a party plus solos).
            let mut c = i;
            while c < j {
                let len = max.min(j - c);
                if len >= 2 {
                    let p = QueueParty { size: len as i32, min_id: ids[c], max_id: ids[c + len - 1] };
                    // C++ loops `for (int id = minId; id <= maxId; ++id)`, which never ends when
                    // maxId is INT_MAX (P6_PLAN.md A5); this range always does.
                    for id in p.min_id..=p.max_id {
                        self.announced.insert(id);
                    }
                    r.parties.push(p);
                }
                // `len` is 0 only when the maximum is 0, which returned above.
                c += len.max(1);
            }
            i = j;
        }
        r
    }

    pub fn reset(&mut self) {
        self.spawns.clear();
        self.announced.clear();
        self.analyze_at = 0.0;
        self.requeue_announced = false;
        self.max_party = 0;
        self.mode_known = false;
    }
}

/// `utilities::maxPartySizeFromMode`: from a Bed Wars mode label ("Doubles", "3v3v3v3", "4v4v4v4",
/// "4v4", "Solo") or a locraw mode ("BEDWARS_EIGHT_TWO"). 0 = unknown, 1 = solo.
pub fn max_party_size_from_mode(mode_text: &[u8]) -> i32 {
    let m = lower(mode_text);
    let has = |s: &[u8]| find(&m, s).is_some();
    if has(b"eight_one") || has(b"solo") {
        return 1;
    }
    if has(b"eight_two") || has(b"doubles") {
        return 2;
    }
    if has(b"four_three") || has(b"3v3v3v3") {
        return 3;
    }
    if has(b"four_four") || has(b"4v4v4v4") {
        return 4;
    }
    if has(b"two_four") || has(b"4v4") {
        return 4;
    }
    0
}

// ── Fast Buy ─────────────────────────────────────────────────────────────────────────────────

/// `utilities::isQuickBuyMenu`: the Bed Wars shop's first slot is named "Quick Buy".
pub fn is_quick_buy_menu(first_slot_name: &[u8]) -> bool {
    trim(&strip_formatting(first_slot_name)) == b"Quick Buy"
}

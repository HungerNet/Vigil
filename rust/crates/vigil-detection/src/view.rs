//! The view (P5_PLAN.md §3.2): the Rust engine's state for the C++ UI, sent incrementally.
//!
//! When the Rust engine drives Vigil, the UI (still C++, until P7) reads a C++ `detection::Engine`
//! that never computes — the *view* — holding this engine's state. After every engine call the
//! host asks for an update ([`ViewSender::update`]) and the C++ side applies it
//! (`src/shadow/view.cpp`). Only what changed is sent:
//!
//! * the engine's scalars, statistics, match tracker, session counters — always (a few hundred
//!   bytes);
//! * alerts by sequence, the debug lines by push count (`Fifo`), combat events and filtered
//!   entities whole when their bytes changed, the marks whole when their revision changed;
//! * the roster: appended records, or the whole key list when records were removed (the session's
//!   membership epoch);
//! * one entry per record whose *signature* (every scalar and every list counter) changed: its
//!   scalars, and per list only the new items — by id (evidence, detections) or by push count
//!   (`Fifo`, `Series`; a compacted history is sent whole).
//!
//! Every delta is exact by construction (`lists.rs`): items are never modified after they are
//! pushed, ids strictly increase within a record, and the only other mutations either cannot be
//! expressed (no mutable access) or force a whole list. The host proves it anyway after every
//! update with the P4 digests (view vs this engine).
//!
//! Encoding: little endian; integers and floating point as their bits; booleans one byte; strings
//! and lists a `u32` length first. Starts with `VGVW` and the format, ends with `VEND`.

use std::collections::{BTreeMap, HashMap};

use vigil_formats::marks::Mark;

use crate::combat::CombatEvent;
use crate::digest::Digest;
use crate::engine::{Engine, FilteredEntity};
use crate::evidence::{Detection, Evidence, Text};
use crate::lists::{Fifo, Series};
use crate::session::{Alert, ConfidencePoint, DebugLine, PlayerRecord, TimelineEvent};

/// The view format (`kViewFormat` in `src/shadow/view.h`).
pub const FORMAT: u32 = 1;
pub const MAGIC: &[u8; 4] = b"VGVW";
pub const END: &[u8; 4] = b"VEND";

/// A list sent whole (the receiver replaces it) or as new items (appended, then the front trimmed).
const WHOLE: u8 = 1;
const DELTA: u8 = 0;

// ── Encoding ─────────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn raw(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn flag(&mut self, b: bool) {
        self.0.push(u8::from(b));
    }
    fn u32(&mut self, v: u32) {
        self.raw(&v.to_le_bytes());
    }
    /// A length (every list and string the engine holds is bounded far below 2^32).
    fn len(&mut self, n: usize) {
        self.u32(n as u32);
    }
    fn i32(&mut self, v: i32) {
        self.raw(&v.to_le_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.raw(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.raw(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.raw(&v.to_bits().to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.raw(&v.to_bits().to_le_bytes());
    }
    fn text(&mut self, t: &[u8]) {
        self.len(t.len());
        self.raw(t);
    }
    fn texts(&mut self, v: &[Text]) {
        self.len(v.len());
        for t in v {
            self.text(t);
        }
    }
}

fn alert(o: &mut Out, a: &Alert) {
    o.u64(a.seq);
    o.f64(a.time_ms);
    o.text(&a.player_key);
    o.text(&a.name);
    o.i32(a.check);
    o.f32(a.confidence);
    o.text(&a.summary);
    o.texts(&a.reasons);
}

fn debug_line(o: &mut Out, l: &DebugLine) {
    o.f64(l.time_ms);
    o.i64(l.tick);
    o.i32(l.check);
    o.text(&l.player);
    o.text(&l.text);
}

fn combat(o: &mut Out, c: &CombatEvent) {
    o.u64(c.id);
    o.i64(c.tick);
    o.f64(c.time_ms);
    o.i32(c.attacker);
    o.i32(c.victim);
    o.i32(c.candidates);
    o.f32(c.certainty);
    o.f64(c.reach);
    o.f64(c.reach_raw);
    o.f64(c.aim_outside);
    o.f64(c.yaw_error);
    o.f32(c.attacker_yaw);
    o.f32(c.attacker_pitch);
    for v in [c.attacker_eye, c.victim_pos, c.knockback_dir] {
        o.f64(v.x);
        o.f64(v.y);
        o.f64(v.z);
    }
    o.flag(c.victim_on_ground);
    o.flag(c.attacker_sprinting);
    o.i32(c.attacker_item);
}

fn filtered(o: &mut Out, f: &FilteredEntity) {
    o.i32(f.entity_id);
    o.text(&f.name);
    o.u8(f.kind as u8);
    o.text(&f.reason);
}

/// One mark: the map key, then every field (`detection::Mark`).
fn mark(o: &mut Out, key: &[u8], m: &Mark) {
    o.text(key);
    o.text(&m.key);
    o.text(&m.name);
    o.text(&m.uuid);
    o.flag(m.watch);
    o.flag(m.confirmed);
    o.flag(m.exempt);
    o.f64(m.added_epoch_ms);
    o.f64(m.confirmed_at_epoch_ms);
    o.f64(m.exempt_at_epoch_ms);
    o.f64(m.updated_epoch_ms);
    o.texts(&m.reasons);
    o.text(&m.note);
    o.f32(m.confidence_at_confirm);
    o.text(&m.origin);
}

fn evidence(o: &mut Out, ev: &Evidence) {
    o.u64(ev.id);
    o.i64(ev.tick);
    o.f64(ev.time_ms);
    o.i32(ev.check);
    o.i32(ev.indicator);
    o.f32(ev.weight);
    o.f32(ev.severity);
    o.f32(ev.contribution);
    o.f32(ev.confidence_after);
    o.text(&ev.summary);
    o.text(&ev.detail);
    o.text(&ev.target);
    o.len(ev.values.len());
    for v in &ev.values {
        o.text(&v.name);
        o.f64(v.value);
        o.text(&v.unit);
        o.f64(v.limit);
        o.flag(v.has_limit);
        o.u8(v.role as u8);
    }
    let en = &ev.envelope;
    o.text(&en.quantity);
    o.text(&en.unit);
    o.f64(en.observed);
    o.f64(en.limit);
    o.f64(en.expected);
    o.flag(en.has_expected);
    o.text(&en.expected_label);
    o.flag(en.upper);
    o.texts(&en.context);
}

fn detection(o: &mut Out, d: &Detection) {
    o.u64(d.id);
    o.i64(d.tick);
    o.f64(d.time_ms);
    o.i32(d.check);
    o.f32(d.confidence);
    o.i32(d.evidence_count);
    o.i32(d.distinct_indicators);
    o.len(d.evidence.len());
    for &id in &d.evidence {
        o.u64(id);
    }
    o.text(&d.summary);
}

fn timeline(o: &mut Out, t: &TimelineEvent) {
    o.u8(t.kind as u8);
    o.f64(t.time_ms);
    o.i64(t.tick);
    o.i32(t.check);
    o.u64(t.reference);
    o.f32(t.value);
    o.text(&t.text);
}

fn point(o: &mut Out, p: &ConfidencePoint) {
    o.f64(p.time_ms);
    o.f32(p.value);
}

fn recent(o: &mut Out, v: &f32) {
    o.f32(*v);
}

// ── Deltas ───────────────────────────────────────────────────────────────────────────────────

/// A `Fifo`: whole, or `[len now, n, the last n items]` (the receiver appends, then trims the front
/// to `len now`). `sent` is the push count the receiver has seen.
fn fifo<T>(o: &mut Out, list: &Fifo<T>, sent: &mut u64, whole: bool, item: fn(&mut Out, &T)) {
    let n = list.pushed().wrapping_sub(*sent);
    if whole || n > list.len() as u64 {
        o.u8(WHOLE);
        o.len(list.len());
        for v in list {
            item(o, v);
        }
    } else {
        let n = n as usize;
        o.u8(DELTA);
        o.len(list.len());
        o.len(n);
        for v in list.iter().skip(list.len() - n) {
            item(o, v);
        }
    }
    *sent = list.pushed();
}

#[derive(Clone, Copy, Debug, Default)]
struct SeriesSent {
    generation: u64,
    pushed: u64,
}

/// A `Series`: whole, or `[len now, n, the last n items]` (appended; a series only grows between
/// replacements).
fn series<T>(o: &mut Out, s: &Series<T>, sent: &mut SeriesSent, whole: bool, item: fn(&mut Out, &T)) {
    let n = s.pushed().wrapping_sub(sent.pushed);
    if whole || s.generation() != sent.generation || n > s.len() as u64 {
        o.u8(WHOLE);
        o.len(s.len());
        for v in s {
            item(o, v);
        }
    } else {
        let n = n as usize;
        o.u8(DELTA);
        o.len(s.len());
        o.len(n);
        for v in s.iter().skip(s.len() - n) {
            item(o, v);
        }
    }
    *sent = SeriesSent { generation: s.generation(), pushed: s.pushed() };
}

/// A list whose items carry strictly increasing ids: whole, or `[len now, n, the n items with an id
/// above the last one sent]` (appended, then the front trimmed). `last` is the last id sent.
fn by_id<'a, T: 'a, I>(o: &mut Out, items: I, last: &mut u64, whole: bool, id: fn(&T) -> u64, item: fn(&mut Out, &T))
where
    I: DoubleEndedIterator<Item = &'a T> + ExactSizeIterator + Clone,
{
    let len = items.len();
    if whole {
        o.u8(WHOLE);
        o.len(len);
        for v in items.clone() {
            item(o, v);
        }
    } else {
        let n = items.clone().rev().take_while(|v| id(v) > *last).count();
        o.u8(DELTA);
        o.len(len);
        o.len(n);
        for v in items.clone().skip(len - n) {
            item(o, v);
        }
    }
    if let Some(v) = items.clone().next_back() {
        *last = id(v);
    }
}

// ── The sender ───────────────────────────────────────────────────────────────────────────────

/// What the receiver holds of one record.
#[derive(Clone, Debug, Default)]
struct Sent {
    /// `None`: never sent (the next entry is whole).
    signature: Option<u64>,
    evidence: u64,
    detections: u64,
    timeline: u64,
    reach: u64,
    speed: u64,
    suspicion: SeriesSent,
    checks: Vec<SeriesSent>,
}

/// Counters of what was sent (Diagnostics).
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewStats {
    pub updates: u64,
    pub full_updates: u64,
    pub bytes: u64,
    pub records_sent: u64,
}

/// Follows what the C++ view holds and writes the updates that bring it to this engine's state.
#[derive(Debug, Default)]
pub struct ViewSender {
    started: bool,
    membership: u64,
    /// Per record, in session order: its identity (key, first sighting) and what was sent.
    roster: Vec<(Text, u64, Sent)>,
    alerts: u64,
    debug: u64,
    combat: Option<u64>,
    filtered: Option<u64>,
    detail: Option<Text>,
    marks: Option<u64>,
    stats: ViewStats,
}

/// Every scalar of a record and the counters of every list: equal signatures mean nothing in the
/// record changed (its list items are never modified after they are pushed).
fn signature(r: &PlayerRecord) -> u64 {
    let mut d = Digest::default();
    d.text(&r.key);
    d.text(&r.uuid);
    d.text(&r.name);
    d.text(&r.display_suffix);
    d.int(i64::from(r.entity_id));
    d.flag(r.present);
    d.flag(r.local);
    d.flag(r.teammate);
    d.num(r.first_seen_ms);
    d.num(r.last_seen_ms);
    d.real(r.suspicion);
    d.real(r.peak_suspicion);
    d.int(i64::from(r.scene));
    d.int(i64::from(r.match_scene));
    d.int(i64::from(r.scenes_seen));
    d.flag(r.participant);
    d.int(i64::from(r.prior_sessions));
    d.int(i64::from(r.prior_detections));
    d.real(r.prior_peak);
    d.num(r.last_seen_epoch_ms);
    let b = &r.stats;
    for v in [
        b.ticks_observed,
        b.ticks_in_combat,
        b.hits_landed,
        b.hits_taken,
        b.swings,
        b.reach_samples,
        b.speed_samples,
        b.jumps,
    ] {
        d.int(i64::from(v));
    }
    for v in [
        b.reach_sum,
        b.reach_max,
        b.aim_outside_sum,
        b.cps_peak,
        b.cps_recent,
        b.speed_peak,
        b.speed_sum,
        b.air_ticks_sum,
    ] {
        d.num(v);
    }
    d.uint(b.reach_recent.pushed());
    d.int(b.reach_recent.len() as i64);
    d.uint(b.speed_recent.pushed());
    d.int(b.speed_recent.len() as i64);
    d.uint(r.suspicion_history.generation());
    d.uint(r.suspicion_history.pushed());
    d.int(r.suspicion_history.len() as i64);
    d.int(r.checks.len() as i64);
    for cr in &r.checks {
        d.real(cr.model.value());
        d.num(cr.model.last_detection_ms());
        d.real(cr.peak);
        d.int(i64::from(cr.evidence));
        d.int(i64::from(cr.detections));
        d.num(cr.last_evidence_ms);
        d.real(cr.last_sampled);
        d.int(cr.indicator_counts.len() as i64);
        for &n in &cr.indicator_counts {
            d.int(i64::from(n));
        }
        d.uint(cr.history.generation());
        d.uint(cr.history.pushed());
        d.int(cr.history.len() as i64);
    }
    d.int(r.evidence.len() as i64);
    d.uint(r.evidence.back().map_or(0, |e| e.id));
    d.int(r.detections.len() as i64);
    d.uint(r.detections.last().map_or(0, |x| x.id));
    d.uint(r.timeline.pushed());
    d.int(r.timeline.len() as i64);
    d.value()
}

/// A digest of a small list's encoding (combat events, filtered entities).
fn bytes_digest(b: &[u8]) -> u64 {
    let mut d = Digest::default();
    d.text(b);
    d.value()
}

fn record(o: &mut Out, r: &PlayerRecord, s: &mut Sent, whole: bool) {
    o.text(&r.uuid);
    o.text(&r.name);
    o.text(&r.display_suffix);
    o.i32(r.entity_id);
    o.flag(r.present);
    o.flag(r.local);
    o.flag(r.teammate);
    o.f64(r.first_seen_ms);
    o.f64(r.last_seen_ms);
    o.f32(r.suspicion);
    o.f32(r.peak_suspicion);
    o.i32(r.scene);
    o.i32(r.match_scene);
    o.i32(r.scenes_seen);
    o.flag(r.participant);
    o.i32(r.prior_sessions);
    o.i32(r.prior_detections);
    o.f32(r.prior_peak);
    o.f64(r.last_seen_epoch_ms);
    let b = &r.stats;
    o.i32(b.ticks_observed);
    o.i32(b.ticks_in_combat);
    o.i32(b.hits_landed);
    o.i32(b.hits_taken);
    o.i32(b.swings);
    o.f64(b.reach_sum);
    o.i32(b.reach_samples);
    o.f64(b.reach_max);
    o.f64(b.aim_outside_sum);
    o.f64(b.cps_peak);
    o.f64(b.cps_recent);
    o.f64(b.speed_peak);
    o.f64(b.speed_sum);
    o.i32(b.speed_samples);
    o.i32(b.jumps);
    o.f64(b.air_ticks_sum);
    fifo(o, &b.reach_recent, &mut s.reach, whole, recent);
    fifo(o, &b.speed_recent, &mut s.speed, whole, recent);
    series(o, &r.suspicion_history, &mut s.suspicion, whole, point);
    o.len(r.checks.len());
    s.checks.resize(r.checks.len(), SeriesSent::default());
    for (cr, cs) in r.checks.iter().zip(s.checks.iter_mut()) {
        o.f32(cr.model.value());
        o.f64(cr.model.last_detection_ms());
        o.f32(cr.peak);
        o.i32(cr.evidence);
        o.i32(cr.detections);
        o.f64(cr.last_evidence_ms);
        o.f32(cr.last_sampled);
        o.len(cr.indicator_counts.len());
        for &n in &cr.indicator_counts {
            o.i32(n);
        }
        series(o, &cr.history, cs, whole, point);
    }
    by_id(o, r.evidence.iter(), &mut s.evidence, whole, |e: &Evidence| e.id, evidence);
    by_id(o, r.detections.iter(), &mut s.detections, whole, |x: &Detection| x.id, detection);
    fifo(o, &r.timeline, &mut s.timeline, whole, timeline);
}

impl ViewSender {
    pub fn new() -> ViewSender {
        ViewSender::default()
    }

    pub fn stats(&self) -> ViewStats {
        self.stats
    }

    /// The update that brings the view from what was sent before to `e`'s state (`full`, or the
    /// first update: everything, and the receiver starts from nothing).
    pub fn update(&mut self, e: &Engine, full: bool) -> Vec<u8> {
        let full = full || !self.started;
        if full {
            let stats = self.stats;
            *self = ViewSender { started: true, stats, ..ViewSender::default() };
        }
        let mut o = Out::default();
        o.raw(MAGIC);
        o.u32(FORMAT);
        o.flag(full);

        // The engine.
        o.i64(e.last_tick());
        o.f64(e.last_time_ms());
        o.u8(e.context() as u8);
        o.flag(e.active());
        o.flag(e.recording());
        o.u64(e.alert_seq());
        o.i64(e.stall_until());
        let detail_changed = self.detail.as_deref() != Some(e.context_detail());
        o.flag(detail_changed);
        if detail_changed {
            o.text(e.context_detail());
            self.detail = Some(e.context_detail().to_vec());
        }
        let st = e.stats();
        o.f64(st.avg_tick_micros);
        o.f64(st.peak_tick_micros);
        o.i32(st.tracked_players);
        o.i32(st.filtered_entities);
        o.u64(st.ticks_processed);
        o.i32(st.skipped_ticks);
        o.i32(st.combat_events);
        o.i32(st.stalls);
        o.i32(st.pruned_records);
        let m = e.match_tracker().state();
        o.u8(m.phase as u8);
        o.u8(m.last_solid as u8);
        o.flag(m.post_game);
        o.flag(m.end_reported);
        o.flag(m.pending_scene_change);
        o.i32(m.scene);
        o.i32(m.match_scene);
        o.i32(m.queue_scene);
        o.f64(m.match_started_ms);
        o.f64(m.match_ended_ms);
        o.u64(m.matches);
        let session = e.session();
        o.f64(session.start_ms());
        o.u64(session.start_epoch_ms());
        o.i32(session.total_evidence());
        o.i32(session.total_detections());
        o.u64(session.revision());

        // Global lists.
        by_id(&mut o, e.alerts().iter(), &mut self.alerts, full, |a: &Alert| a.seq, alert);
        fifo(&mut o, e.debug_log(), &mut self.debug, full, debug_line);
        for (list, sent) in [(0, &mut self.combat), (1, &mut self.filtered)] {
            let mut body = Out::default();
            if list == 0 {
                body.len(e.recent_combat().len());
                for c in e.recent_combat() {
                    combat(&mut body, c);
                }
            } else {
                body.len(e.filtered().len());
                for f in e.filtered() {
                    filtered(&mut body, f);
                }
            }
            let d = bytes_digest(&body.0);
            let changed = *sent != Some(d);
            o.flag(changed);
            if changed {
                o.raw(&body.0);
                *sent = Some(d);
            }
        }
        let marks = e.marks();
        let marks_changed = self.marks != Some(marks.revision());
        o.flag(marks_changed);
        if marks_changed {
            o.flag(marks.read_only());
            o.text(marks.load_note());
            o.len(marks.entries().len());
            for (k, mk) in marks.entries() {
                mark(&mut o, k, mk);
            }
            self.marks = Some(marks.revision());
        }

        // The roster: appended records, or every identity when records were removed.
        let players = session.players();
        let appended = !full && session.membership() == self.membership && players.len() >= self.roster.len();
        if appended {
            o.u8(DELTA);
            o.len(players.len() - self.roster.len());
            for r in &players[self.roster.len()..] {
                o.text(&r.key);
                o.f64(r.first_seen_ms);
                self.roster.push((r.key.clone(), r.first_seen_ms.to_bits(), Sent::default()));
            }
        } else {
            o.u8(WHOLE);
            o.len(players.len());
            let mut kept: HashMap<(Text, u64), Sent> =
                self.roster.drain(..).map(|(k, first, s)| ((k, first), s)).collect();
            for r in players {
                o.text(&r.key);
                o.f64(r.first_seen_ms);
                let id = (r.key.clone(), r.first_seen_ms.to_bits());
                let s = kept.remove(&id).unwrap_or_default();
                self.roster.push((id.0, id.1, s));
            }
            self.membership = session.membership();
        }

        // The records that changed.
        let mut changed: Vec<(usize, u64)> = Vec::new();
        for (i, r) in players.iter().enumerate() {
            let sig = signature(r);
            if self.roster[i].2.signature != Some(sig) {
                changed.push((i, sig));
            }
        }
        o.len(changed.len());
        for (i, sig) in changed {
            let s = &mut self.roster[i].2;
            let whole = s.signature.is_none();
            o.len(i);
            o.flag(whole);
            record(&mut o, &players[i], s, whole);
            s.signature = Some(sig);
            self.stats.records_sent += 1;
        }
        o.raw(END);

        self.stats.updates += 1;
        if full {
            self.stats.full_updates += 1;
        }
        self.stats.bytes += o.0.len() as u64;
        o.0
    }
}

// ── The user's marks (C++ → Rust) ────────────────────────────────────────────────────────────

/// A bounds-checked reader of the encoding above.
struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.b.len() - self.at < n {
            return Err(format!("marks: truncated at byte {}", self.at));
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn flag(&mut self) -> Result<bool, String> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(format!("marks: boolean byte {v} at {}", self.at - 1)),
        }
    }
    fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn f64(&mut self) -> Result<f64, String> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(f64::from_bits(u64::from_le_bytes(a)))
    }
    /// A length that cannot exceed what is left (each element takes at least `min` bytes).
    fn len(&mut self, min: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min.max(1)) > self.b.len() - self.at {
            return Err(format!("marks: length {n} beyond the end at byte {}", self.at - 4));
        }
        Ok(n)
    }
    fn text(&mut self) -> Result<Text, String> {
        let n = self.len(1)?;
        Ok(self.take(n)?.to_vec())
    }
}

/// The marks the C++ UI holds after an edit: `u32` count, then each mark as the view encodes it
/// (`src/shadow/view.cpp` `encodeMarks`). Refused when malformed or when anything follows.
pub fn decode_marks(bytes: &[u8]) -> Result<BTreeMap<Text, Mark>, String> {
    let mut r = In { b: bytes, at: 0 };
    let n = r.len(4)?;
    let mut out = BTreeMap::new();
    for _ in 0..n {
        let key = r.text()?;
        let mut m = Mark { key: r.text()?, name: r.text()?, uuid: r.text()?, ..Mark::default() };
        m.watch = r.flag()?;
        m.confirmed = r.flag()?;
        m.exempt = r.flag()?;
        m.added_epoch_ms = r.f64()?;
        m.confirmed_at_epoch_ms = r.f64()?;
        m.exempt_at_epoch_ms = r.f64()?;
        m.updated_epoch_ms = r.f64()?;
        let reasons = r.len(4)?;
        for _ in 0..reasons {
            m.reasons.push(r.text()?);
        }
        m.note = r.text()?;
        m.confidence_at_confirm = r.f32()?;
        m.origin = r.text()?;
        if out.insert(key, m).is_some() {
            return Err("marks: a key appears twice".into());
        }
    }
    if r.at != bytes.len() {
        return Err(format!("marks: {} bytes after the last mark", bytes.len() - r.at));
    }
    Ok(out)
}

/// The encoding [`decode_marks`] reads (tests; the C++ host writes it).
pub fn encode_marks(marks: &BTreeMap<Text, Mark>) -> Vec<u8> {
    let mut o = Out::default();
    o.len(marks.len());
    for (k, m) in marks {
        mark(&mut o, k, m);
    }
    o.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_round_trip_and_hostile_input() {
        let mut marks = BTreeMap::new();
        let m = Mark {
            key: b"user:alpha".to_vec(),
            name: b"Alpha".to_vec(),
            watch: true,
            reasons: vec![b"Reach".to_vec(), Vec::new()],
            note: vec![0xFF, b'n'],
            confidence_at_confirm: -1.0,
            added_epoch_ms: 1.5e12,
            ..Mark::default()
        };
        marks.insert(m.key.clone(), m);
        let bytes = encode_marks(&marks);
        assert_eq!(decode_marks(&bytes).unwrap(), marks);
        assert_eq!(decode_marks(&encode_marks(&BTreeMap::new())).unwrap(), BTreeMap::new());
        // Every truncation and a trailing byte are refused, never a panic.
        for cut in 0..bytes.len() {
            assert!(decode_marks(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode_marks(&long).is_err());
        assert!(decode_marks(&[0xFF, 0xFF, 0xFF, 0xFF]).is_err(), "a huge count");
        let mut flag = bytes.clone();
        // The first boolean (watch) follows four strings: key, key, name, uuid.
        let at = 4 + (4 + 10) + (4 + 10) + (4 + 5) + 4;
        flag[at] = 2;
        assert!(decode_marks(&flag).is_err(), "a boolean must be 0 or 1");
    }
}

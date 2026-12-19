//! Binary state digests for shadow mode (P4_PLAN.md §3.4). The twin of `src/shadow/digest.cpp`:
//! the same fields, in the same order, hashed the same way.
//!
//! The `VigilParity` dump (`parity.rs`) is the exact description of an engine's state, but it is
//! text and grows to megabytes in a long session; inside the game the two engines are compared with
//! these digests instead, every frame:
//!
//! * **pulse** — everything in the dump that is not an unbounded list (engine, statistics, match and
//!   session lines, list sizes and last ids, and per record its identity, state, statistics and every
//!   check line);
//! * **sweep** — one slot at a time: slot 0 the global lists (filtered entities, combat events,
//!   alerts, debug lines), slot *i* record *i − 1* in full (lists, confidence histories, evidence with
//!   values and envelopes, detections, timeline, and the history fields `prior*`);
//! * **marks** — the user's marks in key order, without their wall-clock times;
//! * **configuration** — the bits of every value.
//!
//! Encoding: integers as `i64` words, floating point as the bits of the value as an `f64` (`f32`
//! promoted exactly), booleans as 0/1 words, strings as their length and then byte by byte. Every
//! step `h ← mix((h ^ x) · P)` with `mix(h) = h ^ (h >> 32)` is a bijection of the state, so two
//! inputs that differ in exactly one field always give different digests.

use vigil_formats::config::EngineConfig;

use crate::engine::Engine;
use crate::marks::Marks;
use crate::session::PlayerRecord;

pub const KIND_PULSE: u32 = 1;
pub const KIND_SWEEP_SLOTS: u32 = 2;
pub const KIND_SWEEP: u32 = 3;
pub const KIND_MARKS: u32 = 4;
pub const KIND_CONFIG: u32 = 5;
/// ABI 7 (P7D).
pub const KIND_EXTRAS: u32 = 6;

const OFFSET: u64 = 1_469_598_103_934_665_603;
const PRIME: u64 = 1_099_511_628_211;

/// The running digest.
#[derive(Clone, Copy, Debug)]
pub struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Digest(OFFSET)
    }
}

impl Digest {
    fn word(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(PRIME);
        self.0 = h ^ (h >> 32);
    }
    pub fn int(&mut self, v: i64) {
        self.word(v as u64);
    }
    pub fn uint(&mut self, v: u64) {
        self.word(v);
    }
    pub fn num(&mut self, v: f64) {
        self.word(v.to_bits());
    }
    pub fn real(&mut self, v: f32) {
        self.num(f64::from(v));
    }
    pub fn flag(&mut self, b: bool) {
        self.word(u64::from(b));
    }
    pub fn text(&mut self, s: &[u8]) {
        self.int(s.len() as i64);
        for &b in s {
            self.word(u64::from(b));
        }
    }
    pub fn value(&self) -> u64 {
        self.0
    }
}

/// The pulse: compared after every frame.
pub fn pulse(e: &Engine) -> u64 {
    let mut d = Digest::default();
    d.int(e.last_tick());
    d.num(e.last_time_ms());
    d.int(e.context() as i64);
    d.int(e.phase() as i64);
    d.int(i64::from(e.scene()));
    d.flag(e.active());
    d.flag(e.recording());
    d.flag(e.stalled());
    d.flag(e.monitoring_enabled());
    let st = e.stats();
    d.int(i64::from(st.tracked_players));
    d.int(i64::from(st.filtered_entities));
    d.uint(st.ticks_processed);
    d.int(i64::from(st.skipped_ticks));
    d.int(i64::from(st.combat_events));
    d.int(i64::from(st.stalls));
    d.int(i64::from(st.pruned_records));
    d.uint(e.match_tracker().match_count());
    d.int(i64::from(e.session().total_evidence()));
    d.int(i64::from(e.session().total_detections()));
    d.uint(e.session().revision());
    d.uint(e.alert_seq());
    d.int(e.alerts().len() as i64);
    d.int(e.debug_log().len() as i64);
    d.int(e.recent_combat().len() as i64);
    d.uint(e.recent_combat().last().map_or(0, |c| c.id));
    d.int(e.filtered().len() as i64);
    let players = e.session().players();
    d.int(players.len() as i64);
    for r in players {
        pulse_record(e, r, &mut d);
    }
    d.value()
}

fn pulse_record(e: &Engine, r: &PlayerRecord, d: &mut Digest) {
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
    d.int(i64::from(r.top_check()));
    let ps = e.player_state(r);
    d.flag(ps.listed);
    d.flag(ps.local);
    d.flag(ps.teammate);
    d.flag(ps.exempt);
    d.flag(ps.in_this_game);
    d.flag(ps.judged);
    let b = &r.stats;
    d.int(i64::from(b.ticks_observed));
    d.int(i64::from(b.ticks_in_combat));
    d.int(i64::from(b.hits_landed));
    d.int(i64::from(b.hits_taken));
    d.int(i64::from(b.swings));
    d.num(b.reach_sum);
    d.int(i64::from(b.reach_samples));
    d.num(b.reach_max);
    d.num(b.aim_outside_sum);
    d.num(b.cps_peak);
    d.num(b.cps_recent);
    d.num(b.speed_peak);
    d.num(b.speed_sum);
    d.int(i64::from(b.speed_samples));
    d.int(i64::from(b.jumps));
    d.num(b.air_ticks_sum);
    d.int(b.speed_recent.len() as i64);
    d.int(b.reach_recent.len() as i64);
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
        d.int(cr.history.len() as i64);
    }
    d.int(r.evidence.len() as i64);
    d.uint(r.evidence.back().map_or(0, |ev| ev.id));
    d.int(r.detections.len() as i64);
    d.uint(r.detections.last().map_or(0, |x| x.id));
    d.int(r.timeline.len() as i64);
}

/// Number of sweep slots: the global lists, then one per record.
pub fn sweep_slots(e: &Engine) -> u64 {
    e.session().players().len() as u64 + 1
}

/// One sweep slot (a slot beyond the last record digests as "absent").
pub fn sweep(e: &Engine, slot: u64) -> u64 {
    let mut d = Digest::default();
    if slot == 0 {
        sweep_global(e, &mut d);
    } else {
        match e.session().players().get((slot - 1) as usize) {
            Some(r) => sweep_record(r, &mut d),
            None => d.int(-1),
        }
    }
    d.value()
}

fn sweep_global(e: &Engine, d: &mut Digest) {
    d.text(e.context_detail());
    d.int(e.filtered().len() as i64);
    for f in e.filtered() {
        d.int(i64::from(f.entity_id));
        d.text(&f.name);
        d.int(f.kind as i64);
        d.text(&f.reason);
    }
    d.int(e.recent_combat().len() as i64);
    for c in e.recent_combat() {
        d.uint(c.id);
        d.int(c.tick);
        d.num(c.time_ms);
        d.int(i64::from(c.attacker));
        d.int(i64::from(c.victim));
        d.int(i64::from(c.candidates));
        d.real(c.certainty);
        d.num(c.reach);
        d.num(c.reach_raw);
        d.num(c.aim_outside);
        d.num(c.yaw_error);
        d.real(c.attacker_yaw);
        d.real(c.attacker_pitch);
        for v in [c.attacker_eye, c.victim_pos, c.knockback_dir] {
            d.num(v.x);
            d.num(v.y);
            d.num(v.z);
        }
        d.flag(c.victim_on_ground);
        d.flag(c.attacker_sprinting);
        d.int(i64::from(c.attacker_item));
    }
    d.int(e.alerts().len() as i64);
    for a in e.alerts() {
        d.uint(a.seq);
        d.num(a.time_ms);
        d.text(&a.player_key);
        d.text(&a.name);
        d.int(i64::from(a.check));
        d.real(a.confidence);
        d.text(&a.summary);
        d.int(a.reasons.len() as i64);
        for r in &a.reasons {
            d.text(r);
        }
    }
    d.int(e.debug_log().len() as i64);
    for l in e.debug_log() {
        d.num(l.time_ms);
        d.int(l.tick);
        d.int(i64::from(l.check));
        d.text(&l.player);
        d.text(&l.text);
    }
}

fn sweep_record(r: &PlayerRecord, d: &mut Digest) {
    d.text(&r.key);
    let b = &r.stats;
    d.int(b.speed_recent.len() as i64);
    for &v in &b.speed_recent {
        d.real(v);
    }
    d.int(b.reach_recent.len() as i64);
    for &v in &b.reach_recent {
        d.real(v);
    }
    d.int(r.suspicion_history.len() as i64);
    for p in &r.suspicion_history {
        d.num(p.time_ms);
        d.real(p.value);
    }
    d.int(r.checks.len() as i64);
    for cr in &r.checks {
        d.int(cr.history.len() as i64);
        for p in &cr.history {
            d.num(p.time_ms);
            d.real(p.value);
        }
    }
    d.int(r.evidence.len() as i64);
    for ev in &r.evidence {
        d.uint(ev.id);
        d.int(ev.tick);
        d.num(ev.time_ms);
        d.int(i64::from(ev.check));
        d.int(i64::from(ev.indicator));
        d.real(ev.weight);
        d.real(ev.severity);
        d.real(ev.contribution);
        d.real(ev.confidence_after);
        d.text(&ev.summary);
        d.text(&ev.detail);
        d.text(&ev.target);
        d.int(ev.values.len() as i64);
        for v in &ev.values {
            d.text(&v.name);
            d.num(v.value);
            d.text(&v.unit);
            d.num(v.limit);
            d.flag(v.has_limit);
            d.int(v.role as i64);
        }
        let en = &ev.envelope;
        d.text(&en.quantity);
        d.text(&en.unit);
        d.num(en.observed);
        d.num(en.limit);
        d.num(en.expected);
        d.flag(en.has_expected);
        d.text(&en.expected_label);
        d.flag(en.upper);
        d.int(en.context.len() as i64);
        for c in &en.context {
            d.text(c);
        }
    }
    d.int(r.detections.len() as i64);
    for x in &r.detections {
        d.uint(x.id);
        d.int(x.tick);
        d.num(x.time_ms);
        d.int(i64::from(x.check));
        d.real(x.confidence);
        d.int(i64::from(x.evidence_count));
        d.int(i64::from(x.distinct_indicators));
        d.int(x.evidence.len() as i64);
        for &id in &x.evidence {
            d.uint(id);
        }
        d.text(&x.summary);
    }
    d.int(r.timeline.len() as i64);
    for t in &r.timeline {
        d.int(t.kind as i64);
        d.num(t.time_ms);
        d.int(t.tick);
        d.int(i64::from(t.check));
        d.uint(t.reference);
        d.real(t.value);
        d.text(&t.text);
    }
    d.int(i64::from(r.prior_sessions));
    d.int(i64::from(r.prior_detections));
    d.real(r.prior_peak);
    d.num(r.last_seen_epoch_ms);
}

/// The user's marks in key order, without their wall-clock times (added, confirmed at, exempt at,
/// updated), which never influence a decision.
pub fn marks(m: &Marks) -> u64 {
    let mut d = Digest::default();
    d.int(m.entries().len() as i64);
    for (key, mk) in m.entries() {
        d.text(key);
        d.text(&mk.name);
        d.text(&mk.uuid);
        d.flag(mk.watch);
        d.flag(mk.confirmed);
        d.flag(mk.exempt);
        d.int(mk.reasons.len() as i64);
        for r in &mk.reasons {
            d.text(r);
        }
        d.text(&mk.note);
        d.real(mk.confidence_at_confirm);
        d.text(&mk.origin);
    }
    d.value()
}

/// The bits of every configuration value.
pub fn config(c: &EngineConfig) -> u64 {
    let mut d = Digest::default();
    d.int(c.values.len() as i64);
    for &v in &c.values {
        d.num(v);
    }
    d.value()
}

/// The extras: what the other digests do not cover — the match tracker's whole state, the session's
/// start, the marks' load state and the stall; the offline host harness folds its session line from
/// it (P7D_PLAN.md §1.2). It was the twin of the C++ view's `EngineAccess::extrasDigest` until the
/// P7D completion removed the view; the fold is unchanged (the load note is folded FNV-1a first), so
/// the frozen host-sessions reference still applies.
pub fn extras(e: &Engine) -> u64 {
    let mut d = Digest::default();
    let m = e.match_tracker().state();
    d.uint(m.phase as u64);
    d.uint(m.last_solid as u64);
    d.flag(m.post_game);
    d.flag(m.end_reported);
    d.flag(m.pending_scene_change);
    d.int(i64::from(m.scene));
    d.int(i64::from(m.match_scene));
    d.int(i64::from(m.queue_scene));
    d.num(m.match_started_ms);
    d.num(m.match_ended_ms);
    d.uint(m.matches);
    d.num(e.session().start_ms());
    d.flag(e.marks().read_only());
    let mut note = OFFSET;
    for &c in e.marks().load_note() {
        note ^= u64::from(c);
        note = note.wrapping_mul(PRIME);
    }
    d.uint(note);
    d.int(e.stall_until());
    d.value()
}

/// One digest by kind (the ABI's `vigil_rs_engine_digest`); `None` for an unknown kind.
pub fn of(e: &Engine, kind: u32, slot: u64) -> Option<u64> {
    match kind {
        KIND_PULSE => Some(pulse(e)),
        KIND_SWEEP_SLOTS => Some(sweep_slots(e)),
        KIND_SWEEP => Some(sweep(e, slot)),
        KIND_MARKS => Some(marks(e.marks())),
        KIND_CONFIG => Some(config(e.config())),
        KIND_EXTRAS => Some(extras(e)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_single_field_difference_changes_the_digest() {
        // The step is a bijection of the state, so one differing word always gives a different
        // digest, wherever it appears in the stream.
        let base: Vec<u64> = (0..64).map(|i| i * 0x9E37_79B9_7F4A_7C15).collect();
        let run = |words: &[u64]| {
            let mut d = Digest::default();
            for &w in words {
                d.uint(w);
            }
            d.value()
        };
        let reference = run(&base);
        for i in 0..base.len() {
            for bit in [0, 1, 31, 32, 52, 63] {
                let mut w = base.clone();
                w[i] ^= 1u64 << bit;
                assert_ne!(run(&w), reference, "word {i} bit {bit}");
            }
        }
        // Strings carry their length: "ab" + "c" is not "a" + "bc".
        let mut a = Digest::default();
        a.text(b"ab");
        a.text(b"c");
        let mut b = Digest::default();
        b.text(b"a");
        b.text(b"bc");
        assert_ne!(a.value(), b.value());
        // Floating point compares bits: -0 and 0, and two NaN payloads, differ.
        let mut z = Digest::default();
        z.num(0.0);
        let mut nz = Digest::default();
        nz.num(-0.0);
        assert_ne!(z.value(), nz.value());
    }
}

//! State digests of the services, the twin of `src/shadow/services_digest.cpp`: the same fields, in
//! the same order, hashed the same way as the engine's shadow digests (`vigil-detection` `digest`):
//! integers as `i64` words, floating point as the bits of the `f64`, booleans as 0/1 words, strings
//! as their length and then byte by byte; every step `h ← mix((h ^ x) · P)`, `mix(h) = h ^ (h >> 32)`.
//!
//! The shadow compares them after every event (P6_PLAN.md §3.3): a utility object in full; the
//! identity service's globals (statistics, the job queue, announcements, counts) and the profiles the
//! event touched; at the end of a session, everything.

use crate::service::{Job, Profile, State};
use crate::utilities::{Activity, AutoWho, Batch, PartyChatDetector, QueuePartyDetector};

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
    pub fn num(&mut self, v: f64) {
        self.word(v.to_bits());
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

pub fn auto_who(a: &AutoWho) -> u64 {
    let mut d = Digest::default();
    d.flag(a.enabled);
    d.flag(a.scheduled);
    d.num(a.last_trigger);
    d.num(a.scheduled_at);
    d.int(i64::from(a.retries));
    d.value()
}

fn batch(d: &mut Digest, b: &Batch) {
    d.int(b.names.len() as i64);
    for n in &b.names {
        d.text(n);
    }
    d.int(b.seen.len() as i64);
    for s in &b.seen {
        d.text(s);
    }
    d.num(b.last);
}

pub fn party_chat(p: &PartyChatDetector) -> u64 {
    let mut d = Digest::default();
    batch(&mut d, &p.join);
    batch(&mut d, &p.quit);
    d.value()
}

pub fn queue(q: &QueuePartyDetector) -> u64 {
    let mut d = Digest::default();
    d.flag(q.active);
    d.int(i64::from(q.max_party));
    d.flag(q.mode_known);
    d.num(q.analyze_at);
    d.flag(q.requeue_announced);
    d.int(q.spawns.len() as i64);
    for &(id, t) in &q.spawns {
        d.int(i64::from(id));
        d.num(t);
    }
    d.int(q.announced.len() as i64);
    for &id in &q.announced {
        d.int(i64::from(id));
    }
    d.value()
}

pub fn activity(a: &Activity) -> u64 {
    let mut d = Digest::default();
    d.int(a.entries.len() as i64);
    for e in &a.entries {
        d.num(e.time_ms);
        d.int(e.kind as i64);
        d.text(&e.text);
        d.flag(e.highlight);
    }
    for &c in &a.counts {
        d.int(i64::from(c));
    }
    d.value()
}

pub fn job(d: &mut Digest, j: &Job) {
    d.int(j.ty as i64);
    d.text(&j.key);
    d.text(&j.arg);
    d.text(&j.kind);
}

/// A profile by key: whether it exists, then every field.
pub fn profile(d: &mut Digest, key: &[u8], p: Option<&Profile>) {
    d.text(key);
    d.flag(p.is_some());
    let Some(p) = p else { return };
    d.text(&p.key);
    d.text(&p.name);
    d.text(&p.uuid);
    d.int(i64::from(p.uuid_version));
    d.flag(p.nicked);
    d.text(&p.textures.skin_url);
    d.text(&p.textures.skin_hash);
    d.text(&p.textures.profile_id);
    d.text(&p.textures.profile_name);
    d.int(p.skin as i64);
    d.int(p.skin_lookup as i64);
    d.text(&p.real_name);
    d.text(&p.real_uuid);
    d.text(&p.skin_note);
    d.int(p.number_lookup as i64);
    d.text(&p.finals_number);
    d.text(&p.beds_number);
    d.flag(p.finals_checked);
    d.flag(p.beds_checked);
    d.int(p.candidates.len() as i64);
    for c in &p.candidates {
        d.text(c);
    }
    d.text(&p.number_note);
    d.num(p.updated_ms);
}

/// Statistics (without `pending`, which is the queue's length), the queue, the announcements and the
/// two map sizes.
pub fn globals(d: &mut Digest, s: &State) {
    d.int(i64::from(s.stats.requests));
    d.int(i64::from(s.stats.failures));
    d.text(&s.stats.last_error);
    d.num(s.stats.last_request_ms);
    d.int(s.jobs.len() as i64);
    for j in &s.jobs {
        job(d, j);
    }
    d.int(s.announcements.len() as i64);
    for a in &s.announcements {
        d.text(a);
    }
    d.int(s.profiles.len() as i64);
    d.int(s.by_name.len() as i64);
}

/// After an identity event: the globals, the profiles it touched, and (for an observed name) the
/// name's entry in the name index.
pub fn identity_event(s: &State, touched: &[Vec<u8>], name_entry: Option<&[u8]>) -> u64 {
    let mut d = Digest::default();
    globals(&mut d, s);
    d.int(touched.len() as i64);
    for k in touched {
        profile(&mut d, k, s.profiles.get(k));
    }
    if let Some(lower_name) = name_entry {
        d.text(lower_name);
        match s.by_name.get(lower_name) {
            Some(k) => {
                d.flag(true);
                d.text(k);
            }
            None => d.flag(false),
        }
    }
    d.value()
}

/// Everything: the globals, every profile in key order, the whole name index.
pub fn identity_full(s: &State) -> u64 {
    let mut d = Digest::default();
    globals(&mut d, s);
    for (k, p) in &s.profiles {
        profile(&mut d, k, Some(p));
    }
    for (n, k) in &s.by_name {
        d.text(n);
        d.text(k);
    }
    d.value()
}

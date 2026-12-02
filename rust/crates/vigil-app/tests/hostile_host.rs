//! Hostile host records (P7C_PLAN.md V10): every record the C++ host bridge sends (`wire`) is read
//! defensively. Truncated, oversized, wrong-count and random records give the decoders' defaults —
//! never a panic, never an allocation sized by an untrusted count.

use vigil_app::host::{self, Action, ActivityKind, Host, Query};
use vigil_app::settings::Settings;

/// Answers every query with the next record of a fixed list (cycling).
struct Hostile {
    records: Vec<Vec<u8>>,
    next: usize,
}

impl Host for Hostile {
    fn query(&mut self, _q: Query, _arg: &[u8]) -> Vec<u8> {
        let r = self.records[self.next % self.records.len()].clone();
        self.next += 1;
        r
    }
    fn action(&mut self, _a: Action, _arg: &[u8], _number: f64) -> i32 {
        1
    }
}

/// A deterministic byte stream (64-bit LCG).
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut s = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 56) as u8
        })
        .collect()
}

fn hostile_records() -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0],
        vec![0xFF; 3],
        // A length prefix far beyond the record.
        u32::MAX.to_le_bytes().to_vec(),
        [u32::MAX.to_le_bytes().as_slice(), b"abc"].concat(),
        // Counts: the largest u64, one past the item bound, a plausible count with nothing after it.
        [8u32.to_le_bytes().as_slice(), u64::MAX.to_le_bytes().as_slice()].concat(),
        [8u32.to_le_bytes().as_slice(), 65_537u64.to_le_bytes().as_slice()].concat(),
        [8u32.to_le_bytes().as_slice(), 3u64.to_le_bytes().as_slice()].concat(),
        // A field of the wrong width (a bool sent as 8 bytes, an f64 as 1).
        [8u32.to_le_bytes().as_slice(), &[1u8; 8], 1u32.to_le_bytes().as_slice(), &[7u8]].concat(),
        // Invalid UTF-8 in a string field.
        [4u32.to_le_bytes().as_slice(), &[0xC3, 0x28, 0xFF, 0xFE]].concat(),
    ];
    for seed in 0..200u64 {
        v.push(noise(seed, (seed as usize * 37) % 900));
    }
    v
}

fn exercise(h: &mut dyn Host) {
    let _ = host::runtime_status(h);
    let _ = host::trace_info(h);
    let _ = host::data_directory(h);
    let _ = host::connected_to_hypixel(h);
    let _ = host::signal_summary(h);
    let _ = host::marks_path(h);
    let _ = host::version(h);
    let _ = host::log_recent(h, 12);
    let _ = host::player_face(h, b"5f1c0004-7a2b-4c3d-9e8f-000000031676");
    let _ = host::identity_find(h, b"k");
    let _ = host::identity_find_by_name(h, b"Kestrel");
    let _ = host::identity_nicked(h);
    let _ = host::identity_stats(h);
    let _ = host::activity(h, None, 50);
    let _ = host::activity(h, Some(ActivityKind::PartyChat), 50);
    let _ = host::activity_count(h, ActivityKind::PartyChat);
    let _ = host::live_state(h);
    let mut s = Settings::new();
    for _ in 0..4 {
        s.sync(h);
        s.refresh(h);
    }
    let _ = s.all().len();
}

#[test]
fn hostile_records_are_refused_without_panic() {
    let records = hostile_records();
    // Every record in every position: rotate the list so each decoder meets each record.
    for start in 0..records.len() {
        let mut h = Hostile { records: records.clone(), next: start };
        exercise(&mut h);
    }
}

#[test]
fn a_silent_host_gives_defaults() {
    let mut h = host::NullHost;
    let st = host::runtime_status(&mut h);
    assert!(!st.hosted, "no host: not hosted");
    assert!(host::identity_find(&mut h, b"k").is_none());
    assert!(host::identity_nicked(&mut h).is_empty());
    assert!(host::activity(&mut h, None, 10).is_empty());
    let mut s = Settings::new();
    s.sync(&mut h);
    assert!(s.all().is_empty(), "no declarations: no settings");
}

/// Counts the queries that reach the host; its answers change with every action.
struct Counting {
    queries: usize,
    state: u8,
}

impl Host for Counting {
    fn query(&mut self, _q: Query, _arg: &[u8]) -> Vec<u8> {
        self.queries += 1;
        vec![self.state]
    }
    fn action(&mut self, _a: Action, _arg: &[u8], _number: f64) -> i32 {
        self.state += 1;
        1
    }
}

#[test]
fn the_frame_cache_keeps_answers_until_an_action() {
    let mut inner = Counting { queries: 0, state: 0 };
    let mut h = host::FrameCache::new(&mut inner);
    let a = h.query(Query::LiveState, &[]);
    let b = h.query(Query::LiveState, &[]);
    assert_eq!((a.clone(), b), (vec![0], vec![0]), "the same answer within the frame");
    let _ = h.query(Query::IdentityFind, b"k1");
    let _ = h.query(Query::IdentityFind, b"k2");
    let _ = h.query(Query::IdentityFind, b"k1");
    h.action(Action::ActivityAdd, b"x", 0.0);
    let c = h.query(Query::LiveState, &[]);
    assert_eq!(c, vec![1], "after an action the host is asked again");
    let _ = h.query(Query::SettingsRevision, &[]);
    let _ = h.query(Query::SettingsRevision, &[]);
    drop(h);
    assert_eq!(inner.queries, 1 + 2 + 1 + 2, "kept: repeated queries; never kept: the settings queries");
}

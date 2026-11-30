//! Hostile input never panics (RUST_PLAN.md §8 Reliability; P6_PLAN.md V2, V8): every parser and the
//! script runner on seeded random bytes and on mutations of real inputs, and the bed-break matcher on
//! lines that make MSVC's `std::regex` give up, in linear time.

use std::time::Instant;

use vigil_services::identity::{
    base64_decode, decode_textures, normalize_uuid, parse_bed_break, parse_final_kill, uuid_version,
};
use vigil_services::script::Services;
use vigil_services::service::{Config, FetchResult, Job, JobType, State};
use vigil_services::utilities::{PartyChatDetector, is_quick_buy_menu, matches_who_trigger, max_party_size_from_mode};

/// xorshift64*: a small deterministic generator (the tests need variety, not a C++ twin).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    fn bytes(&mut self, max: u64) -> Vec<u8> {
        let n = self.below(max);
        (0..n).map(|_| self.next() as u8).collect()
    }
    fn mutate(&mut self, s: &[u8]) -> Vec<u8> {
        let mut v = s.to_vec();
        for _ in 0..1 + self.below(4) {
            let at = self.below(v.len() as u64 + 1) as usize;
            match self.below(3) {
                0 if !v.is_empty() && at < v.len() => {
                    v.remove(at);
                }
                1 => v.insert(at, self.next() as u8),
                _ if at < v.len() => v[at] = self.next() as u8,
                _ => {}
            }
        }
        v
    }
}

const SEEDS: &[&[u8]] = &[
    b"Octa117 was itzalex's final #23,835. FINAL KILL!",
    b"BED DESTRUCTION > Your Bed was bed #21,362 destroyed by AidenH!",
    b"Kestrel has joined (5/16)!",
    b"Kestrel has quit!",
    b"Protect your bed and destroy the enemy beds.",
    b"\xC2\xA7aQuick Buy",
    b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b",
    b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSJ9",
    b"aw.chat 50726f74 x408f400000000000 x4079000000000000",
    b"id.observe 6b 6e 0b4f2ba36c5d1e8f9a0b1c2d3e4f5a6b - 1 1 1 1 6b x0000000000000000",
];

#[test]
fn parsers_never_panic() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..30_000 {
        let k = r.below(SEEDS.len() as u64) as usize;
        let s = if i % 2 == 0 { r.bytes(120) } else { r.mutate(SEEDS[k]) };
        let _ = matches_who_trigger(&s);
        let _ = PartyChatDetector::parse_join(&s);
        let _ = PartyChatDetector::parse_quit(&s);
        let _ = parse_final_kill(&s);
        let _ = parse_bed_break(&s);
        let _ = is_quick_buy_menu(&s);
        let _ = max_party_size_from_mode(&s);
        let _ = normalize_uuid(&s);
        let _ = uuid_version(&s);
        let _ = base64_decode(&s);
        let _ = decode_textures(&s);
        // A script line: refused or run, never a panic.
        let _ = Services::default().run(&s);
    }
}

#[test]
fn bed_break_is_linear_on_hostile_lines() {
    // ~1 000 unmatched candidates make MSVC throw error_complexity (P6_PLAN.md A10); 50 000 here.
    let mut line = b"BED DESTRUCTION >".to_vec();
    for _ in 0..50_000 {
        line.extend_from_slice(b" bed #1,2 destroyed");
    }
    let t0 = Instant::now();
    assert_eq!(parse_bed_break(&line), None);
    line.extend_from_slice(b" by Last!");
    assert_eq!(parse_bed_break(&line), Some((b"Last".to_vec(), b"12".to_vec())));
    // Many headers, many candidates.
    let many: Vec<u8> = b"BED DESTRUCTION > bed #1 ".repeat(20_000);
    assert_eq!(parse_bed_break(&many), None);
    assert!(t0.elapsed().as_secs_f64() < 5.0, "linear: {:?}", t0.elapsed());
}

#[test]
fn hostile_service_steps_never_panic() {
    let mut r = Rng(42);
    let mut s = State::default();
    let cfg =
        Config { skin_denick: true, auto_lookup: true, number_denick: true, bordic_key: b"k".to_vec(), announce: true };
    for _ in 0..5_000 {
        let key = r.bytes(4);
        let (name, uuid, tex) = (r.bytes(10), r.mutate(b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"), r.mutate(SEEDS[7]));
        s.observe(&key, &name, &uuid, &tex, &cfg, &mut || 1.0);
        let k = r.below(2) as usize;
        s.on_chat_line(&r.mutate(SEEDS[k]), &cfg);
        if let Some(j) = s.take_job() {
            let _ = State::request_url(&j, &r.bytes(8));
            let body = r.mutate(br#"{"name":"A","distance":0,"data":[{"name":"B","distance":-1}]}"#);
            let ok = r.below(2) == 0;
            let status = [200, 204, 401, 500][r.below(4) as usize];
            let res = FetchResult { ok, status, body, error: r.bytes(5) };
            s.request_end(res.ok, res.status, &res.error);
            let _ = s.complete(&j, &res, &cfg, &mut || 2.0);
        }
        let ghost = Job { ty: JobType::Number, key: b"missing".to_vec(), arg: b"1".to_vec(), kind: b"beds".to_vec() };
        let _ = s.complete(&ghost, &FetchResult::default(), &cfg, &mut || 3.0);
    }
}

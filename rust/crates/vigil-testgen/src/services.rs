//! tests/services_generator.h: sessions for the services (`VigilServices --plans`), driven the way
//! Vigil.dll drives them, with every event and its result. A utility session makes the calls
//! `UtilitiesRuntime` makes; an identity session observes players and chat on the threaded identity
//! service with a scripted transport (good, malformed, hostile, refused and failed answers).
//!
//! An even identity session is quiescent: the worker finishes before the next action and one counting
//! clock runs, so it is the same in every run, line for line. An odd one is free-running: its actions
//! race the worker, and only the actions are the same.
//!
//! Every draw keeps its place: MSVC evaluates call arguments and the operands of a chain of string `+`
//! right to left, so there the last part is drawn first ([`joined`], and the comments).

use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vigil_services::script::{self, Event, Services, tok_digest};
use vigil_services::service::{Config, FetchResult, Service};

use crate::rng::Mt19937_64 as Rng;

/// An event line and its result line.
pub type Lines = Vec<(String, String)>;

fn chance(r: &mut Rng, p: f64) -> bool {
    r.real(0.0, 1.0) < p
}

fn one_of<'a, T: ?Sized>(r: &mut Rng, from: &[&'a T]) -> &'a T {
    from[r.below(from.len() as u64) as usize]
}

/// One operand of a chain of string `+`.
type Part<'a> = &'a dyn Fn(&mut Rng) -> Vec<u8>;

/// A chain of string `+` whose parts draw: the parts are made from the last to the first.
fn joined(r: &mut Rng, parts: &[Part]) -> Vec<u8> {
    let mut made: Vec<Vec<u8>> = parts.iter().rev().map(|p| p(r)).collect();
    made.reverse();
    made.concat()
}

// ── Text ─────────────────────────────────────────────────────────────────────────────────────

const NAMES: [&str; 16] = [
    "Kestrel",
    "Octa117",
    "itzalex",
    "AidenH",
    "Bravo",
    "Charlie",
    "x_X",
    "a-b",
    "Zeta_9",
    "MCNick",
    "Disguised",
    "Alpha",
    "q",
    "LongName_1234567",
    "Ünï",
    "nick name",
];

fn name(r: &mut Rng) -> Vec<u8> {
    one_of(r, &NAMES).as_bytes().to_vec()
}

fn case_variant(r: &mut Rng, s: &[u8]) -> Vec<u8> {
    s.iter().map(|&c| if c.is_ascii_alphabetic() && chance(r, 0.3) { c ^ 0x20 } else { c }).collect()
}

fn number(r: &mut Rng) -> Vec<u8> {
    match r.below(6) {
        0 => r.below(10).to_string().into_bytes(),
        1 => r.below(100_000).to_string().into_bytes(),
        2 => {
            let n = r.below(100_000);
            format!("{},{}", n / 1000, 100 + n % 900).into_bytes()
        }
        3 => b",".to_vec(),
        4 => b"1,2,3".to_vec(),
        _ => {
            let digits = |r: &mut Rng| r.below(1000).to_string().into_bytes();
            joined(r, &[&digits, &|_| b",".to_vec(), &digits])
        }
    }
}

fn space(r: &mut Rng) -> Vec<u8> {
    let s: [&[u8]; 10] = [b" ", b" ", b" ", b"  ", b"\t", b"\x0b", b"\x0c", b" \r", b"", b"\xC2\xA0"];
    one_of(r, &s).to_vec()
}

fn apostrophe(r: &mut Rng) -> Vec<u8> {
    let a: [&[u8]; 7] = [b"'", b"'", b"'", b"\xE2\x80\x99", b"\xC2\xB4", b"`", b"\xE2\x80\x99\xE2\x80\x99"];
    one_of(r, &a).to_vec()
}

fn formatted(r: &mut Rng, s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &c in s {
        if chance(r, 0.08) {
            out.extend_from_slice(b"\xC2\xA7");
            out.push(b"0123456789abcdefklmnor"[r.below(22) as usize]);
        }
        out.push(c);
    }
    if chance(r, 0.1) {
        out.extend_from_slice(b"\xC2\xA7");
    }
    out
}

/// `caseVariant` of a fixed word, as a part of a chain.
fn word(w: &'static str) -> impl Fn(&mut Rng) -> Vec<u8> {
    move |r| case_variant(r, w.as_bytes())
}

/// A part that draws nothing.
fn text(t: &[u8]) -> impl Fn(&mut Rng) -> Vec<u8> + '_ {
    move |_| t.to_vec()
}

fn final_kill_line(r: &mut Rng, killer: &[u8]) -> Vec<u8> {
    let victim = name(r);
    let mut s = joined(
        r,
        &[
            &text(&victim),
            &space,
            &word("was"),
            &space,
            &text(killer),
            &apostrophe,
            &word("s"),
            &space,
            &word("final"),
            &space,
            &text(b"#"),
            &number,
            &text(b"."),
            &space,
            &word("FINAL"),
            &space,
            &word("KILL!"),
        ],
    );
    if chance(r, 0.1) {
        s.extend_from_slice(one_of(r, &[" ", "!", "\n", "x"]).as_bytes());
    }
    if chance(r, 0.05) {
        s = [b"[MVP+] ".as_slice(), &s].concat();
    }
    s
}

fn bed_line(r: &mut Rng, breaker: &[u8]) -> Vec<u8> {
    let owner =
        |r: &mut Rng| one_of(r, &["Your Bed was", "Red Bed was", "Blue Bed", "", "Bed #3 was"]).as_bytes().to_vec();
    let was = |r: &mut Rng| if chance(r, 0.2) { b"was ".to_vec() } else { Vec::new() };
    let mut s = joined(
        r,
        &[
            &word("BED"),
            &space,
            &word("DESTRUCTION"),
            &space,
            &text(b">"),
            &space,
            &owner,
            &space,
            &word("bed"),
            &space,
            &text(b"#"),
            &number,
            &space,
            &was,
            &word("destroyed"),
            &space,
            &word("by"),
            &space,
            &text(breaker),
            &space,
            &text(b"!"),
        ],
    );
    if chance(r, 0.1) {
        s = [b"\xC2\xA7cBED".as_slice(), &s[3..]].concat();
    }
    if chance(r, 0.1) {
        s.extend_from_slice(b" (bed #1 destroyed by Other!)");
    }
    if chance(r, 0.05) {
        s = [b"Player: ".as_slice(), &s].concat();
    }
    s
}

const MODE_LINES: [&str; 13] = [
    "Protect your bed and destroy the enemy beds.",
    "Players swap teams every few seconds",
    "All generators are maxed!",
    "Select an ultimate",
    "Collect lucky blocks",
    "Become a soul collector",
    "Gather resources and equipment on your island",
    "Opponents: A, B",
    "Opponent: [MVP+] Someone",
    "Bed Wars Duels",
    "Teaming with the Murderer is not allowed!",
    "Teaming with the Detective/Innocents is not allowed!",
    "Welcome to Hypixel!",
];

fn who_line(r: &mut Rng) -> Vec<u8> {
    let line = one_of(r, &MODE_LINES);
    let mut s = case_variant(r, line.as_bytes());
    if chance(r, 0.2) {
        s = [&name(r), b": ".as_slice(), &s].concat();
    }
    if chance(r, 0.2) {
        s = [b"                ".as_slice(), &s].concat();
    }
    if chance(r, 0.1) {
        s = [b"x".as_slice(), &s].concat();
    }
    s
}

fn party_line(r: &mut Rng) -> Vec<u8> {
    let who = if chance(r, 0.9) { name(r) } else { Vec::new() };
    let after = |before: &str, tail: &str| [before.as_bytes(), &who, tail.as_bytes()].concat();
    match r.below(5) {
        0 | 1 => after("", &format!(" has joined ({}/16)!", r.below(16))),
        2 => after("", " has quit!"),
        3 => after("[VIP] ", ": has joined (lol/)"),
        _ => {
            let slash = |r: &mut Rng| if chance(r, 0.5) { b"/".to_vec() } else { Vec::new() };
            joined(r, &[&text(b" "), &text(&who), &space, &text(b" has joined ("), &slash, &text(b")")])
        }
    }
}

fn random_bytes(r: &mut Rng, n: u64) -> Vec<u8> {
    (0..n).map(|_| r.below(256) as u8).collect()
}

fn mutate(r: &mut Rng, mut s: Vec<u8>) -> Vec<u8> {
    for _ in 0..1 + r.below(3) {
        let len = s.len() as u64;
        match r.below(5) {
            0 if len > 0 => {
                s.remove(r.below(len) as usize);
            }
            1 => {
                let c = r.below(256) as u8; // the last argument first
                s.insert(r.below(len + 1) as usize, c);
            }
            2 if len > 0 => {
                let c = r.below(256) as u8; // an assignment's right side first
                s[r.below(len) as usize] = c;
            }
            3 if len > 0 => {
                let a = r.below(len) as usize;
                let n = 1 + r.below(8) as usize;
                let again = s[a..(a + n).min(s.len())].to_vec();
                s.splice(a..a, again);
            }
            0 | 2 | 3 => {}
            _ => s = case_variant(r, &s),
        }
    }
    s
}

/// A chat line of any kind the services see.
fn chat_line(r: &mut Rng) -> Vec<u8> {
    let mut s = match r.below(9) {
        0 => who_line(r),
        1 => party_line(r),
        2 => {
            let killer = name(r);
            final_kill_line(r, &killer)
        }
        3 => {
            let breaker = name(r);
            bed_line(r, &breaker)
        }
        4 => {
            let n = r.below(40);
            random_bytes(r, n)
        }
        5 => [b"[MVP++] ".as_slice(), &name(r), b": gg"].concat(),
        _ => b"Quick Buy".to_vec(),
    };
    if chance(r, 0.15) {
        s = formatted(r, &s);
    }
    if chance(r, 0.2) {
        s = mutate(r, s);
    }
    s
}

fn mode_text(r: &mut Rng) -> Vec<u8> {
    const MODES: [&str; 14] = [
        "Mode: Doubles",
        "4v4v4v4",
        "3v3v3v3",
        "BEDWARS_EIGHT_ONE",
        "BEDWARS_EIGHT_TWO",
        "BEDWARS_FOUR_THREE",
        "BEDWARS_FOUR_FOUR",
        "BEDWARS_TWO_FOUR",
        "4v4",
        "Solo",
        "",
        "Castle",
        "doubles",
        "SOLO 4v4",
    ];
    let mut s = one_of(r, &MODES).as_bytes().to_vec();
    if chance(r, 0.2) {
        s = case_variant(r, &s);
    }
    if chance(r, 0.1) {
        s = mutate(r, s);
    }
    s
}

fn quick_buy_name(r: &mut Rng) -> Vec<u8> {
    let names: [&[u8]; 8] = [
        b"Quick Buy",
        b"\xC2\xA7aQuick Buy",
        b" Quick Buy ",
        b"Quick buy",
        b"Blocks",
        b"",
        b"\xC2\xA7",
        b"Quick Buy\x0b",
    ];
    let s = one_of(r, &names).to_vec();
    if chance(r, 0.1) { mutate(r, s) } else { s }
}

// ── Identity inputs ──────────────────────────────────────────────────────────────────────────

fn hex_digits(r: &mut Rng, n: u64) -> Vec<u8> {
    (0..n).map(|_| b"0123456789abcdef"[r.below(16) as usize]).collect()
}

/// A UUID of version `v` (1 = Hypixel nick), dashed or not, any case.
fn uuid_of(r: &mut Rng, v: u8) -> Vec<u8> {
    let mut h = hex_digits(r, 32);
    h[12] = b'0' + v;
    if chance(r, 0.3) {
        h = case_variant(r, &h);
    }
    if chance(r, 0.6) {
        h = [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join(&b'-');
    }
    h
}

fn base64(input: &[u8], url: bool) -> Vec<u8> {
    let table = |v: u32| match v & 63 {
        v @ 0..26 => b'A' + v as u8,
        v @ 26..52 => b'a' + (v - 26) as u8,
        v @ 52..62 => b'0' + (v - 52) as u8,
        62 => {
            if url {
                b'-'
            } else {
                b'+'
            }
        }
        _ => {
            if url {
                b'_'
            } else {
                b'/'
            }
        }
    };
    let mut out = Vec::new();
    for c in input.chunks(3) {
        let v = c.iter().fold(0u32, |v, &b| v << 8 | u32::from(b)) << (8 * (3 - c.len()));
        for k in 0..4 {
            out.push(if k <= c.len() { table(v >> (18 - 6 * k)) } else { b'=' });
        }
    }
    out
}

const POOL_HASHES: [&str; 3] = [
    "4c7b0468044bfecacc43d00a3a69335a834b73937688292c20d3988cae58248d",
    "04426382d98452d90ef2cdb492af67853ca8542972595351acc6cbf88f51532",
    "10e62bc629872c7d91c2f2edb9643b7455e7238a8c9b4074f1c5312ef162ba22",
];

/// A signed textures value: an owner (or junk), a skin URL with a pool or other hash.
fn textures_for(r: &mut Rng, own_uuid: &[u8]) -> Vec<u8> {
    if chance(r, 0.08) {
        return Vec::new();
    }
    if chance(r, 0.05) {
        let n = r.below(30);
        return random_bytes(r, n);
    }
    if chance(r, 0.05) {
        return base64(b"[1,2,3]", false);
    }
    let owner = if chance(r, 0.3) {
        own_uuid.to_vec()
    } else if chance(r, 0.1) {
        b"not-a-uuid".to_vec()
    } else {
        uuid_of(r, 4)
    };
    let mut hash = if chance(r, 0.3) {
        one_of(r, &POOL_HASHES).as_bytes().to_vec()
    } else {
        let n = 1 + r.below(64);
        hex_digits(r, n)
    };
    if chance(r, 0.2) {
        hash = case_variant(r, &hash);
    }
    let mut url = [b"http://textures.minecraft.net/texture/".as_slice(), &hash].concat();
    if chance(r, 0.1) {
        url.extend(format!("?v={}", r.below(9)).bytes());
    }
    if chance(r, 0.05) {
        url = hash;
    }
    if chance(r, 0.05) {
        url.push(b'/');
    }
    let mut json = b"{".to_vec();
    if !chance(r, 0.1) {
        json.extend([b"\"profileId\":\"".as_slice(), &owner, b"\","].concat());
    }
    if !chance(r, 0.1) {
        json.extend([b"\"profileName\":\"".as_slice(), &name(r), b"\","].concat());
    }
    if chance(r, 0.05) {
        json.extend_from_slice(b"\"profileId\":42,");
    }
    json.extend_from_slice(b"\"textures\":");
    if chance(r, 0.05) {
        json.extend_from_slice(b"[]");
    } else {
        json.extend([b"{\"SKIN\":{\"url\":\"".as_slice(), &url, b"\"}}"].concat());
    }
    json.push(b'}');
    if chance(r, 0.05) {
        json = mutate(r, json);
    }
    let mut b = base64(&json, chance(r, 0.2));
    if chance(r, 0.1) {
        let c = if chance(r, 0.5) { b'\n' } else { b'=' }; // the last argument first
        b.insert(r.below(b.len() as u64 + 1) as usize, c);
    }
    b
}

// ── Utility sessions ─────────────────────────────────────────────────────────────────────────

/// The Rust services' answers, every call kept.
#[derive(Default)]
struct Calls {
    services: Services,
    lines: Lines,
}

impl Calls {
    /// Makes one call; the first value of its answer.
    fn call(&mut self, e: Event) -> i64 {
        let result = self.services.apply(&e);
        let value = result.split(' ').nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
        self.lines.push((script::event_line(&e), result));
        value
    }
    fn due(&mut self, now: f64) -> bool {
        self.call(Event::AwDue(now)) != 0
    }
}

/// The services' time limits, and a quarter of a millisecond either side: Auto Who's retry (250) and
/// cooldown (3 000), the party settle and queue analysis delays (600), the queue window (6 000).
const EDGES: [f64; 12] =
    [249.75, 250.0, 250.25, 599.75, 600.0, 600.25, 2999.75, 3000.0, 3000.25, 5999.75, 6000.0, 6000.25];

fn edge(r: &mut Rng) -> f64 {
    EDGES[r.below(12) as usize]
}

/// The utility session `i` of `seed`.
pub fn utilities_session(seed: u64, i: u64) -> Lines {
    let r = &mut Rng::new(seed.wrapping_mul(1_000_003).wrapping_add(i));
    let steps = 150 + r.below(300);
    let mut c = Calls::default();
    let mut t = r.below(1_000_000) as f64 + r.below(1000) as f64 / 7.0;
    let mut id_base = if chance(r, 0.2) { 1 + r.below(90) as i32 } else { 100 + r.below(2_000_000) as i32 };
    for _ in 0..steps {
        t += match r.below(24) {
            0 => 0.0,
            1..15 => r.below(900) as f64 + 0.25 * r.below(4) as f64,
            15..19 => 3000.0 + r.below(7000) as f64,
            19..23 => edge(r),
            _ => -(r.below(50) as f64),
        };
        let now = t;
        match r.below(33) {
            0 => {
                c.call(Event::AwEnable(chance(r, 0.7)));
            }
            29 | 30 => {
                // Edge probes: the same decision taken again exactly at, and just either side of, a limit.
                let at = t + edge(r);
                c.call(Event::AwEnable(true));
                let line = who_line(r);
                c.call(Event::AwChat { line: line.clone(), now, delay: 0.0 });
                c.call(Event::AwChat { line, now: at, delay: 0.0 });
                if c.due(at) {
                    c.call(Event::AwFailed(at));
                }
                c.due(at + edge(r));
                c.call(Event::PcChat { line: party_line(r), now });
                c.call(Event::PcChat { line: party_line(r), now });
                c.call(Event::PcPoll(at));
                c.call(Event::QpActive { on: true, now });
                c.call(Event::QpMax { n: 2, now });
                c.call(Event::QpSpawn { id: id_base, now });
                c.call(Event::QpSpawn { id: id_base + 1, now });
                c.call(Event::QpPoll(at));
                c.call(Event::QpSpawn { id: id_base + 2, now: at });
                id_base += 3;
                c.call(Event::QpPoll(at + edge(r)));
                t = at;
            }
            1..=3 => {
                let delay = [0.0, 400.0, 50.0, 3000.0, -100.0][r.below(5) as usize]; // the last argument first
                c.call(Event::AwChat { line: chat_line(r), now, delay });
            }
            4 | 5 => {
                if c.due(now) {
                    c.call(if chance(r, 0.7) { Event::AwSent } else { Event::AwFailed(now) });
                }
            }
            6 => {
                c.call(Event::AwFailed(now));
            }
            7 => {
                if chance(r, 0.3) {
                    c.call(Event::AwReset);
                }
            }
            8..=10 => {
                let line = if chance(r, 0.7) { party_line(r) } else { chat_line(r) };
                c.call(Event::PcChat { line, now });
            }
            11 | 12 => {
                c.call(Event::PcPoll(now));
            }
            13 => {
                if chance(r, 0.2) {
                    c.call(Event::PcReset);
                }
            }
            14 => {
                c.call(Event::QpActive { on: chance(r, 0.8), now });
            }
            15 => {
                c.call(Event::QpMax { n: r.below(6) as i32, now });
            }
            16..=18 => {
                for _ in 0..1 + r.below(6) {
                    let mut id = id_base;
                    id_base += 1;
                    if chance(r, 0.05) {
                        id = -(r.below(5) as i32);
                    }
                    if chance(r, 0.05) {
                        id = id_base - 3;
                    }
                    c.call(Event::QpSpawn { id, now });
                }
                if chance(r, 0.3) {
                    id_base += r.below(5) as i32;
                }
            }
            19 | 20 => {
                c.call(Event::QpPoll(now));
            }
            21 => {
                if chance(r, 0.2) {
                    c.call(Event::QpReset);
                }
            }
            22 => {
                c.call(Event::FnMode(mode_text(r)));
            }
            23 => {
                c.call(Event::FnQuickBuy(quick_buy_name(r)));
            }
            // The activity log's calls (the interface's, not in the plans): only their draws, the last
            // argument first.
            24 => {
                chance(r, 0.3);
                chat_line(r);
                r.below(4);
            }
            25 => {
                r.below(6);
            }
            26 => {
                r.below(4);
                r.below(4);
            }
            27 => {
                r.below(4);
            }
            28 => {
                chance(r, 0.1);
            }
            _ => {
                // The pump's own sequence (UtilitiesRuntime::update): enable, due, poll, active, max, poll.
                c.call(Event::AwEnable(true));
                c.due(now);
                c.call(Event::PcPoll(now));
                c.call(Event::QpActive { on: true, now });
                let n = c.call(Event::FnMode(mode_text(r))) as i32;
                c.call(Event::QpMax { n, now });
                c.call(Event::QpPoll(now));
            }
        }
    }
    c.lines
}

// ── Identity sessions ────────────────────────────────────────────────────────────────────────

fn fnv(s: &[u8], seed: u64) -> u64 {
    s.iter().fold(1_469_598_103_934_665_603 ^ seed, |h, &c| (h ^ u64::from(c)).wrapping_mul(1_099_511_628_211))
}

/// The scripted transport's answer to `url`, asked for the `n`-th time.
fn answer(url: &[u8], n: u64, seed: u64) -> FetchResult {
    let r = &mut Rng::new(fnv(url, seed).wrapping_add(n));
    let failed = |error: &[u8]| FetchResult { ok: false, status: 0, body: Vec::new(), error: error.to_vec() };
    let mut out = FetchResult { ok: true, status: 200, ..FetchResult::default() };
    match r.below(100) {
        0..6 => return failed(b"request failed (error 12002)"),
        6..9 => return failed(b""),
        9..13 => {
            out.status = [204, 404, 429, 500, 401, 403, 302][r.below(7) as usize];
            return out;
        }
        13..16 => {
            let n = r.below(40);
            out.body = random_bytes(r, n);
            return out;
        }
        _ => {}
    }
    let body: Vec<u8> = if url.windows(13).any(|w| w == b"sessionserver") {
        let id = url.rsplit(|&c| c == b'/').next().unwrap_or_default();
        match r.below(6) {
            0 => [b"{\"id\":\"", id, b"\",\"name\":\"", &name(r), b"\"}"].concat(),
            1 => [b"{\"name\":\"\",\"id\":\"", id, b"\"}"].concat(),
            2 => {
                let who = name(r);
                [b"{\"id\":\"zz\",\"name\":\"".as_slice(), &case_variant(r, &who), b"\",\"name\":\"Dup\"}"].concat()
            }
            3 => b"[\"name\"]".to_vec(),
            4 => b"{\"name\":7}".to_vec(),
            _ => [b"{\"id\":\"", id, b"\",\"name\":\"", &name(r), b"\",\"properties\":[]}"].concat(),
        }
    } else {
        let candidate =
            |r: &mut Rng| one_of(r, &["Alpha", "ALPHA", "alpha", "Bravo", "bRAVO", "Charlie"]).as_bytes().to_vec();
        let distance =
            |r: &mut Rng| one_of(r, &["0", "0", "-1", "5", "\"0\"", "null", "0.0", "-0", "1e-300"]).as_bytes().to_vec();
        let items: Vec<Vec<u8>> = (0..1 + r.below(4))
            .map(|_| {
                joined(r, &[&text(b"{\"name\":\""), &candidate, &text(b"\",\"distance\":"), &distance, &text(b"}")])
            })
            .collect();
        let items = items.join(&b',');
        match r.below(4) {
            0 => [b"{\"success\":true,\"data\":[".as_slice(), &items, b"]}"].concat(),
            1 => [b"{\"data\":{\"nested\":[".as_slice(), &items, b"],\"name\":\"Echo\",\"distance\":0}}"].concat(),
            2 => [b"[".as_slice(), &items, b"]"].concat(),
            _ => b"{\"success\":false}".to_vec(),
        }
    };
    out.body = if chance(r, 0.05) { mutate(r, body) } else { body };
    out
}

struct Player {
    key: Vec<u8>,
    name: Vec<u8>,
    uuid: Vec<u8>,
    textures: Vec<u8>,
}

/// Waits until the worker has nothing queued and nothing in flight.
fn settle(service: &Service) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(20);
    while !service.idle() {
        if Instant::now() > until {
            return Err("the worker never went idle".into());
        }
        std::thread::sleep(Duration::from_micros(100));
    }
    Ok(())
}

/// The identity session `i` of `seed`, on a fresh threaded service.
pub fn identity_session(seed: u64, i: u64) -> Result<Lines, String> {
    let quiescent = i % 2 == 0;
    let r = &mut Rng::new(seed.wrapping_mul(7919).wrapping_add(i));
    let actions = 20 + r.below(60);
    let fetch_seed = seed.wrapping_add(i);

    let settings = Config {
        skin_denick: !chance(r, 0.1),
        auto_lookup: !chance(r, 0.2),
        number_denick: chance(r, 0.8),
        announce: !chance(r, 0.2),
        bordic_key: if chance(r, 0.15) {
            Vec::new()
        } else if chance(r, 0.2) {
            b"k e/y&=+%\xC3\xA9".to_vec()
        } else {
            b"test-key".to_vec()
        },
    };
    let pause = Duration::from_millis(r.below(3));
    let settings = Arc::new(Mutex::new(settings));
    let change = |f: &dyn Fn(&mut Config)| f(&mut settings.lock().unwrap_or_else(PoisonError::into_inner));
    let read = Arc::clone(&settings);
    let ticks = AtomicU64::new(0);
    let clock = move || {
        if quiescent {
            1.7e12 + ticks.fetch_add(1, Ordering::SeqCst) as f64
        } else {
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
        }
    };
    let service =
        Service::new(move || read.lock().unwrap_or_else(PoisonError::into_inner).clone(), clock, |_| {}, pause);
    let asked: Mutex<HashMap<Vec<u8>, u64>> = Mutex::default();
    service.set_fetcher(Arc::new(move |url| {
        let mut asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        let n = asked.entry(url.to_vec()).or_default();
        *n += 1;
        answer(url, *n - 1, fetch_seed)
    }));
    let tapped: Arc<Mutex<Lines>> = Arc::default();
    let tap = Arc::clone(&tapped);
    service.set_tap(Some(Box::new(move |s| {
        tap.lock().unwrap_or_else(PoisonError::into_inner).push((s.event.clone(), s.result.clone()));
    })));

    let mut players: Vec<Player> = Vec::new();
    for _ in 0..2 + r.below(10) {
        let name = if chance(r, 0.1) { Vec::new() } else { name(r) };
        let version = if chance(r, 0.6) {
            1
        } else if chance(r, 0.8) {
            4
        } else {
            r.below(10) as u8
        };
        let uuid = if chance(r, 0.05) { b"bad-uuid".to_vec() } else { uuid_of(r, version) };
        let key = if chance(r, 0.1) {
            [b"name:".as_slice(), &name].concat()
        } else if chance(r, 0.03) {
            Vec::new()
        } else {
            uuid.clone()
        };
        let textures = textures_for(r, &uuid);
        players.push(Player { key, name, uuid, textures });
    }
    for _ in 0..actions {
        let who = r.below(players.len() as u64) as usize;
        let p = &mut players[who];
        match r.below(14) {
            0..=2 => service.observe(&p.key, &p.name, &p.uuid, &p.textures),
            12 | 13 => {
                // Both counters of one player, one after the other (the number denicker's intersection).
                // Quiescent: the worker finishes the first lookup before the second line (otherwise
                // which comes first is a race; free-running sessions keep it).
                let who = case_variant(r, &p.name);
                let finals = final_kill_line(r, &who);
                let who = case_variant(r, &p.name);
                let beds = bed_line(r, &who);
                service.on_chat_line(&finals);
                if quiescent {
                    settle(&service)?;
                }
                service.on_chat_line(&beds);
            }
            3 => {
                // Seen again: a new name, other textures, or the same.
                if chance(r, 0.3) {
                    p.name = name(r);
                }
                if chance(r, 0.3) {
                    p.textures = textures_for(r, &p.uuid);
                }
                service.observe(&p.key, &case_variant(r, &p.name), &p.uuid, &p.textures);
            }
            4 => service.request_skin_lookup(if chance(r, 0.9) { &p.key } else { b"missing" }),
            k @ 5..=8 => {
                let who = if chance(r, 0.8) { case_variant(r, &p.name) } else { name(r) };
                service.on_chat_line(&if k < 7 { final_kill_line(r, &who) } else { bed_line(r, &who) });
            }
            9 => service.on_chat_line(&chat_line(r)),
            10 => {
                if chance(r, 0.3) {
                    service.reset_game();
                } else {
                    service.take_announcements();
                }
            }
            _ if chance(r, 0.8) => {
                let on = chance(r, 0.7); // the last argument first
                let which = r.below(4);
                change(&|c| {
                    *match which {
                        0 => &mut c.skin_denick,
                        1 => &mut c.auto_lookup,
                        2 => &mut c.number_denick,
                        _ => &mut c.announce,
                    } = on;
                });
            }
            _ => {
                let key: &[u8] = if chance(r, 0.5) { b"" } else { b"test-key" };
                change(&|c| c.bordic_key = key.to_vec());
            }
        }
        if quiescent {
            settle(&service)?;
        } else if chance(r, 0.2) {
            std::thread::sleep(Duration::from_micros(r.below(3000)));
        }
    }
    settle(&service)?;
    service.take_announcements();
    service.stop();
    if let Some(why) = service.failure() {
        return Err(why);
    }
    let last = ("id.final".to_string(), format!("id.final {}", tok_digest(service.digest_full())));
    service.set_tap(None);
    let mut lines = std::mem::take(&mut *tapped.lock().unwrap_or_else(PoisonError::into_inner));
    lines.push(last);
    Ok(lines)
}

/// One session as `VigilServices --plans` writes it: `kind` is `u` or `i`.
pub fn write_session(out: &mut impl Write, kind: char, i: u64, lines: &Lines) -> io::Result<()> {
    writeln!(out, "{kind} {i} {}", lines.len())?;
    for (event, result) in lines {
        writeln!(out, "{event}\t{result}")?;
    }
    Ok(())
}

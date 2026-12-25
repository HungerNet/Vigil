//! Cheats that hide themselves, as a cheat client was seen to do it in a world of our own (2026-12-24), and honest players beside them who look
//! much alike: with a bad connection, with practice, or with both.

mod common;

use common::duel::{Duel, GOOD, Net, PLAIN, Software, Way};
use vigil_detection::rules::Game;

const ALL: [(&str, &str); 11] = [
    ("velocity", "cut"),
    ("velocity", "vertical"),
    ("velocity", "horizontal"),
    ("fakelag", "fights"),
    ("fakelag", "push"),
    ("fakelag", "ground"),
    ("fakelag", "hits"),
    ("fakelag", "past"),
    ("fakelag", "silence"),
    ("autoblock", "timed"),
    ("reach", "reach"),
];

/// Software and connections, and what the engine says about each: not a test, but where the numbers of the tests come from.
/// `cargo test --release -p vigil-detection --test hidden -- --ignored --nocapture survey`
#[test]
#[ignore]
fn survey() {
    let nets = [
        ("good", GOOD),
        ("usual", Net { way: 2, lost: 0.003, again: 5 }),
        ("far", Net { way: 3, lost: 0.003, again: 7 }),
        ("bad", Net { way: 2, lost: 0.015, again: 6 }),
        ("awful", Net { way: 3, lost: 0.04, again: 7 }),
    ];
    let of = |f: fn(&mut Software)| {
        let mut s = Software::default();
        f(&mut s);
        s
    };
    let software = [
        ("honest", Software::default()),
        ("push 4 60%", of(|s| s.push_waits = Some((4, 0.6)))),
        ("push 5 60%", of(|s| s.push_waits = Some((5, 0.6)))),
        ("past 6", of(|s| s.opponent_waits = 6)),
        ("past 10", of(|s| s.opponent_waits = 10)),
        ("late 5", of(|s| s.sends_late = 5)),
        ("late 10", of(|s| s.sends_late = 10)),
        ("blink 30", of(|s| s.blinks = 30)),
        ("velocity 0 1", of(|s| s.velocity = Some((0.0, 1.0)))),
        ("velocity 1 0", of(|s| s.velocity = Some((1.0, 0.0)))),
        ("velocity 0 0", of(|s| s.velocity = Some((0.0, 0.0)))),
        ("velocity .5 1", of(|s| s.velocity = Some((0.5, 1.0)))),
        ("blocks", of(|s| s.blocks_in_time = true)),
    ];
    let game = if std::env::var("MODERN").is_ok() { Game::V26_4_1 } else { Game::V1_8_9 };
    let hops = Way { hops: true, ..PLAIN };
    let ways = [
        ("hops", [hops, PLAIN]),
        ("both hop", [hops, hops]),
        ("plain", [PLAIN, PLAIN]),
        ("resets", [Way { jump_resets: 0.7, blockhits: 0.3, blocks: 10.0, ..PLAIN }, PLAIN]),
        ("chases", [PLAIN, Way { flees: true, ..PLAIN }]),
    ];
    let only = std::env::var("ONLY").unwrap_or_default();
    let seeds: u32 = std::env::var("SEEDS").ok().and_then(|x| x.parse().ok()).unwrap_or(6);
    let mut cases = Vec::new();
    for (what, s) in software.into_iter().filter(|x| x.0.contains(&*only)) {
        for (net, n) in nets {
            for (way, both) in ways {
                cases.push((format!("{what:14} {net:6} {way:8}"), s, n, both));
            }
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let said = std::sync::Mutex::new(vec![String::new(); cases.len()]);
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, s, n, both)) = cases.get(k) else { return };
                    let mut sums = [0; ALL.len()];
                    let mut alerts = [0; 4];
                    let mut hits = 0;
                    for seed in 0..seeds {
                        let mut d = Duel::new(game, seed, [*n, GOOD], GOOD, *s, *both);
                        d.run(3600);
                        for (sum, (c, i)) in sums.iter_mut().zip(ALL) {
                            *sum += d.count(c, i);
                        }
                        for (sum, c) in alerts.iter_mut().zip(["velocity", "fakelag", "autoblock", "reach"]) {
                            *sum += d.w.detections(d.who[0], c);
                        }
                        hits += d.w.rec(d.who[0]).map_or(0, |r| r.stats.hits_taken);
                    }
                    said.lock().unwrap()[k] = format!("{name} {sums:?} alerts {alerts:?} hit {hits} times");
                }
            });
        }
    });
    println!("{ALL:?}");
    for line in said.into_inner().unwrap() {
        println!("{line}");
    }
}

/// Each time that an honest player is suspected: what was seen of them right before.
#[test]
#[ignore]
fn why() {
    let wanted = std::env::var("WHY").unwrap_or("velocity cut".into());
    let (check, indicator) = wanted.split_once(' ').unwrap();
    let nets = [
        GOOD,
        Net { way: 2, lost: 0.003, again: 5 },
        Net { way: 3, lost: 0.003, again: 7 },
        Net { way: 2, lost: 0.015, again: 6 },
    ];
    let mut shown = 0;
    let from: u32 = std::env::var("SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(0);
    let only: Option<usize> = std::env::var("NET").ok().and_then(|x| x.parse().ok());
    for (n, net) in nets.into_iter().enumerate().filter(|x| only.is_none_or(|o| o == x.0)) {
        for seed in from..from + 12 {
            let hops = std::env::var("HOPS").is_ok();
            let game = if std::env::var("MODERN").is_ok() { Game::V26_4_1 } else { Game::V1_8_9 };
            let way = Way { jump_resets: if seed % 2 == 0 { 0.0 } else { 0.7 }, hops, ..PLAIN };
            let other = Way { flees: seed % 3 == 0, ..PLAIN };
            let mut d = Duel::new(game, seed, [net, GOOD], GOOD, Software::default(), [way, other]);
            let mut c = d.w.engine.config().clone();
            for (i, p) in d.w.engine.schema().params.iter().enumerate() {
                if p.key.ends_with(b"debug") {
                    c.values[i] = 1.0;
                }
            }
            d.w.engine.set_config(&c);
            let mut before = 0;
            let mut trail: Vec<String> = Vec::new();
            let mut last = [0.0; 3];
            for tick in 0..3600 {
                d.run(1);
                let f = &d.w[d.who[0]].f;
                let mark = if f.hurt_time == 10 { "HURT " } else { "" };
                let step = [0, 1, 2].map(|k| f.pos[k] - last[k]);
                last = f.pos;
                trail.push(format!(
                    "{tick} {mark}{} {:.2} ({:+.2} {:+.2} {:+.2}) really {:?}",
                    if f.on_ground { "ground" } else { "air" },
                    f.pos[1] - 64.0,
                    step[0],
                    step[1],
                    step[2],
                    d.real(0),
                ));
                let now = d.count(check, indicator);
                if now > before && shown < 12 {
                    shown += 1;
                    let r = d.w.rec(d.who[0]).unwrap();
                    let e = r.evidence.back().unwrap();
                    println!("── net {n} seed {seed} tick {tick}: {}", String::from_utf8_lossy(&e.summary));
                    println!("   {}", String::from_utf8_lossy(&e.detail));
                    let log: Vec<String> =
                        d.w.engine
                            .debug_log()
                            .iter()
                            .filter(|l| d.w.engine.checks()[l.check as usize].base.id == check)
                            .filter(|l| l.player == b"First")
                            .map(|l| format!("{} {}", l.tick, String::from_utf8_lossy(&l.text)))
                            .collect();
                    for line in &log[log.len().saturating_sub(24)..] {
                        println!("   : {line}");
                    }
                    let far: usize = std::env::var("FAR").ok().and_then(|x| x.parse().ok()).unwrap_or(22);
                    for line in &trail[trail.len().saturating_sub(far)..] {
                        println!("   {line}");
                    }
                }
                before = now;
            }
        }
    }
}

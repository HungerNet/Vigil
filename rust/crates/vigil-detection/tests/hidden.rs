//! Cheats that hide themselves, as a cheat client was seen to do it in a world of our own (2026-12-24), and honest players beside them who look
//! much alike: with a bad connection, with practice, or with both.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::duel::{Duel, GOOD, Net, PLAIN, Software, Way, world};
use vigil_detection::rules::Game;
use vigil_testgen::rng::Mt19937;
use vigil_testgen::sim::{Sim, v3};

const ALL: [(&str, &str); 12] = [
    ("velocity", "cut"),
    ("velocity", "vertical"),
    ("velocity", "horizontal"),
    ("fakelag", "fights"),
    ("fakelag", "push"),
    ("fakelag", "ground"),
    ("fakelag", "hits"),
    ("fakelag", "past"),
    ("fakelag", "silence"),
    ("fakelag", "aware"),
    ("autoblock", "timed"),
    ("reach", "reach"),
];

const GAMES: [Game; 2] = [Game::V1_8_9, Game::V26_4_1];
/// Connections, from a usual one to one with which nobody likes to play: 200 ms there and back, 300 ms, and one that loses something every few seconds.
const USUAL: Net = Net { way: 2, lost: 0.003, again: 5 };
const FAR: Net = Net { way: 3, lost: 0.003, again: 7 };
const BAD: Net = Net { way: 2, lost: 0.015, again: 6 };
/// Now and then nothing arrives for more than a second.
const BREAKS: Net = Net { way: 2, lost: 0.002, again: 25 };
/// How people play: hitting on, with jumps against the push and blocks after hits, and with jumps all the time.
const RESETS: Way = Way { jump_resets: 0.7, blockhits: 0.3, blocks: 10.0, ..PLAIN };
const HOPS: Way = Way { hops: true, ..PLAIN };
const FLEES: Way = Way { flees: true, ..PLAIN };
/// In new versions: all four pieces of netherite.
const NETHERITE: Way = Way { jump_resets: 0.2, resists: 0.4, ..PLAIN };

/// Fights of three minutes, a few at once: how often each of them brought up the indicator, and whether its check gave an alert.
fn fights(
    (check, indicator): (&str, &str),
    game: Game,
    net: Net,
    software: Software,
    ways: [Way; 2],
    seeds: std::ops::Range<u32>,
) -> Vec<(i32, bool)> {
    std::thread::scope(|threads| {
        let all: Vec<_> = seeds
            .map(|seed| {
                threads.spawn(move || {
                    let mut d = Duel::new(game, seed, [net, GOOD], GOOD, software, ways);
                    d.run(3600);
                    (d.count(check, indicator), d.w.detections(d.who[0], check) > 0)
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().expect("a fight")).collect()
    })
}

/// Software that is found in each of these fights.
fn is_found(what: (&str, &str), software: Software, nets: &[Net], ways: [Way; 2]) {
    for game in GAMES {
        for &net in nets {
            let said = fights(what, game, net, software, ways, 0..4);
            assert!(said.iter().all(|x| x.0 >= 2), "{what:?} {game:?} {net:?}: {said:?}");
            assert!(said.iter().filter(|x| x.1).count() >= 3, "alerts: {what:?} {game:?} {net:?}: {said:?}");
        }
    }
}

/// People over every connection. Once in a while one of these things happens to them, but nothing ever comes of it.
#[test]
fn people_are_not_suspected() {
    let at_most = [
        ("velocity", "cut", 2),
        ("fakelag", "push", 0),
        ("fakelag", "ground", 0),
        ("fakelag", "fights", 0),
        ("fakelag", "hits", 1),
        ("fakelag", "past", 1),
        ("fakelag", "silence", 0),
        ("fakelag", "aware", 0),
        ("autoblock", "timed", 0),
    ];
    let mut cases = Vec::new();
    for game in GAMES {
        for net in [GOOD, USUAL, FAR, BAD, BREAKS] {
            for ways in [[PLAIN, PLAIN], [RESETS, PLAIN], [PLAIN, FLEES], [HOPS, PLAIN], [NETHERITE, PLAIN]] {
                cases.extend((0..3).map(|seed| (game, net, ways, seed)));
            }
        }
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| {
                while let Some(&(game, net, ways, seed)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut d = Duel::new(game, seed, [net, GOOD], GOOD, Software::default(), ways);
                    d.run(3600);
                    let whose = format!("{game:?} {net:?} {ways:?} {seed}");
                    for (check, indicator, most) in at_most {
                        let count = d.count(check, indicator);
                        assert!(count <= most, "{check} {indicator}: {count} times, {whose}");
                    }
                    // ("velocity" does take a push for missing now and then, when several come at once after a connection broke off:
                    // [`pushes_that_come_after_a_break`].)
                    for check in ["fakelag", "autoblock"] {
                        assert_eq!(d.w.detections(d.who[0], check), 0, "{check}: an alert, {whose}");
                    }
                }
            });
        }
    });
}

/// In new versions, in full netherite: somebody who jumps against every single push is never found to take none, and software that takes all of it
/// along the ground still is, for who jumps as well.
#[test]
fn jumps_against_every_push() {
    let ways = [Way { jump_resets: 1.0, resists: 0.4, ..PLAIN }, PLAIN];
    let what = ("velocity", "horizontal");
    for net in [GOOD, USUAL, FAR] {
        let people = fights(what, Game::V26_4_1, net, Software::default(), ways, 0..6);
        assert!(people.iter().all(|x| *x == (0, false)), "{net:?}: {people:?}");
        let software = Software { takes: Some((0.0, 1.0)), ..Software::default() };
        let found = fights(what, Game::V26_4_1, net, software, ways, 0..4);
        assert!(found.iter().all(|x| x.0 >= 2 && x.1), "{net:?}: {found:?}");
    }
}

/// A connection breaks off when somebody is hit, again and again, and the push comes a second later: it was not cancelled. (Where a
/// single push is seen after three hits, at the time that is usual for the last of them, nobody can tell.)
#[test]
fn pushes_that_come_after_a_break() {
    let far = Net { way: 3, lost: 0.04, again: 7 };
    for (net, most) in [(BREAKS, 2), (far, 0)] {
        for game in GAMES {
            for ways in [[PLAIN, PLAIN], [RESETS, PLAIN]] {
                let said = fights(("velocity", "vertical"), game, net, Software::default(), ways, 0..4);
                assert!(said.iter().filter(|x| x.1).count() <= most, "{game:?} {net:?} {ways:?}: {said:?}");
            }
        }
    }
}

/// Who cancels pushes is found over the same connections, also if they jump at their opponent all the time: a jump is no push that came late.
#[test]
fn pushes_that_never_come() {
    let cancels = |cancels: f64| Software { cancels, ..Software::default() };
    is_found(("velocity", "vertical"), cancels(1.0), &[GOOD, USUAL, FAR, BAD, BREAKS], [PLAIN, PLAIN]);
    is_found(("velocity", "vertical"), cancels(0.4), &[GOOD, USUAL, BAD, BREAKS], [PLAIN, PLAIN]);
    let hopping: Vec<_> = [USUAL, BAD]
        .map(|net| fights(("velocity", "horizontal"), Game::V1_8_9, net, cancels(1.0), [HOPS, PLAIN], 0..6))
        .into_iter()
        .flatten()
        .collect();
    assert!(hopping.iter().filter(|x| x.1).count() >= 9, "{hopping:?}");
}

#[test]
fn pushes_that_are_cut_short() {
    for velocity in [(0.0, 1.0), (1.0, 0.0), (0.0, 0.0)] {
        let cut = Software { velocity: Some(velocity), ..Software::default() };
        is_found(("velocity", "cut"), cut, &[GOOD, USUAL, BAD], [PLAIN, PLAIN]);
        is_found(("velocity", "cut"), cut, &[GOOD], [RESETS, PLAIN]);
    }
}

/// Half of every push is gone (Velocity with 50 %): that takes a while, but it adds up. In netherite as well.
#[test]
fn pushes_that_are_halved() {
    let halved = Software { velocity: Some((0.5, 1.0)), ..Software::default() };
    for (game, ways) in [(GAMES[0], PLAIN), (GAMES[1], PLAIN), (GAMES[1], NETHERITE)] {
        let said = fights(("velocity", "cut"), game, GOOD, halved, [ways, PLAIN], 0..6);
        assert!(said.iter().map(|x| x.0).sum::<i32>() >= 6, "{game:?} {ways:?}: {said:?}");
    }
}

#[test]
fn pushes_that_wait() {
    // (KnockbackDelay with 200 ms and more: five ticks, and not every time.)
    let waits = Software { push_waits: Some((5, 0.6)), ..Software::default() };
    is_found(("fakelag", "push"), waits, &[GOOD, USUAL], [PLAIN, PLAIN]);
    is_found(("fakelag", "push"), waits, &[GOOD], [RESETS, PLAIN]);
}

#[test]
fn steps_that_come_with_the_hits() {
    // (Everything is sent a quarter or half a second late, and at once with a hit.)
    for sends_late in [5, 10] {
        let late = Software { sends_late, ..Software::default() };
        is_found(("fakelag", "hits"), late, &[GOOD, USUAL, BAD], [PLAIN, PLAIN]);
        is_found(("fakelag", "hits"), late, &[USUAL], [PLAIN, FLEES]);
    }
}

#[test]
fn hits_into_the_past() {
    // (Half a second, which a connection has only when it is slow for everything else as well. In a fight on the spot it is not seen every time.)
    let past = Software { opponent_waits: 10, ..Software::default() };
    for game in GAMES {
        let said = fights(("fakelag", "past"), game, GOOD, past, [HOPS, PLAIN], 0..6);
        assert!(said.iter().filter(|x| x.0 > 0).count() >= 5 && said.iter().any(|x| x.1), "{game:?}: {said:?}");
    }
}

#[test]
fn silences_one_after_the_other() {
    // (Two seconds each, behind somebody who runs away.)
    let blinks = Software { blinks: 40, ..Software::default() };
    for game in GAMES {
        let said = fights(("fakelag", "silence"), game, USUAL, blinks, [PLAIN, FLEES], 0..6);
        assert!(said.iter().filter(|x| x.0 > 0).count() >= 5, "{game:?}: {said:?}");
    }
}

/// When their connection is really gone for three seconds now and then, the pushes of the hits that landed meanwhile come after it.
#[test]
fn connections_that_are_gone_for_a_while() {
    let gone = Software { cut_off: 60, ..Software::default() };
    for game in GAMES {
        for net in [GOOD, USUAL, BAD] {
            for ways in [[PLAIN, PLAIN], [FLEES, PLAIN]] {
                let honest = fights(("fakelag", "aware"), game, net, gone, ways, 0..6);
                assert!(honest.iter().all(|x| x.0 == 0 && !x.1), "{game:?} {net:?} {ways:?}: {honest:?}");
            }
        }
    }
}

/// When somebody with a sword blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Blocks {
    /// Software knows when the next hit comes: up to three ticks before it, seven times of eight ("Predict").
    InTime,
    /// As often, but whenever they like.
    Whenever,
    /// Right after each of their own hits.
    AfterHits,
    /// As soon as they see that they were hit.
    WhenHurt,
    /// Again and again, as fast as they can.
    AllTheTime,
}

/// Three minutes in which two hit each other, at moments that have nothing to do with each other. What "timed" said, and whether there was an alert.
fn blocking(game: Game, blocks: Blocks, seed: u32) -> (i32, bool) {
    let mut w = world(game);
    let (one, other) = (w.add(Sim::new(2, "Blocks")), w.add(Sim::new(3, "Hits")));
    w[other].set_pos(v3(0.0, 64.0, 2.6));
    let mut dice = Mt19937::new(seed);
    let mut within = |from: i32, to: i32| from + (dice.canonical() * f64::from(to - from + 1)) as i32;
    let (mut own, mut theirs, mut raises, mut lowers) = (20, 27, -1, -1);
    for tick in 0..3600 {
        w.look_at(one, other);
        w.look_at(other, one);
        w[one].tick_animations();
        w[other].tick_animations();
        // (A hit is told a tick after the hand that dealt it. Nobody swings while they block.)
        if tick == own - 1 {
            w[one].swing();
        } else if tick == own {
            w[other].hurt();
            if blocks == Blocks::AfterHits {
                raises = tick + within(1, 3);
            }
            own += within(12, 30);
        }
        if tick == theirs - 1 {
            w[other].swing();
        } else if tick == theirs {
            w[one].hurt();
            if blocks == Blocks::WhenHurt {
                raises = tick + within(4, 8);
            }
            theirs += within(12, 30);
            if blocks == Blocks::InTime && within(1, 8) < 8 {
                raises = theirs - within(1, 3);
            } else if blocks == Blocks::Whenever {
                raises = tick + within(1, theirs - tick - 1);
            }
        }
        if blocks == Blocks::AllTheTime && raises < tick && lowers < tick {
            raises = tick + within(1, 4);
        }
        if tick == raises {
            w[one].f.blocking = true;
            lowers = tick + within(3, 5);
        }
        if tick >= lowers || tick == own - 1 {
            w[one].f.blocking = false;
        }
        w.frame();
    }
    (w.indicator_count(one, "autoblock", "timed"), w.detections(one, "autoblock") > 0)
}

#[test]
fn a_sword_that_goes_up_just_in_time() {
    for game in GAMES {
        for seed in 0..6 {
            let (timed, alert) = blocking(game, Blocks::InTime, seed);
            assert!(timed >= 5 && alert, "{game:?} {seed}: {timed} {alert}");
        }
    }
}

#[test]
fn swords_of_people_go_up_at_any_time() {
    for game in GAMES {
        for blocks in [Blocks::Whenever, Blocks::AfterHits, Blocks::WhenHurt, Blocks::AllTheTime] {
            for seed in 0..12 {
                let (timed, alert) = blocking(game, blocks, seed);
                assert!(timed <= 1 && !alert, "{game:?} {blocks:?} {seed}: {timed} {alert}");
            }
        }
    }
}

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
        ("breaks", BREAKS),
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
        ("takes 0 1", of(|s| s.takes = Some((0.0, 1.0)))),
        ("takes .2 1", of(|s| s.takes = Some((0.2, 1.0)))),
        ("takes 1 0", of(|s| s.takes = Some((1.0, 0.0)))),
        ("takes .2 .2", of(|s| s.takes = Some((0.2, 0.2)))),
        ("cancels all", of(|s| s.cancels = 1.0)),
        ("cancels 70%", of(|s| s.cancels = 0.7)),
        ("cancels 40%", of(|s| s.cancels = 0.4)),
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
        ("netherit", [NETHERITE, PLAIN]),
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
    let next = AtomicUsize::new(0);
    let said = std::sync::Mutex::new(vec![String::new(); cases.len()]);
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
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
        BREAKS,
    ];
    let mut shown = 0;
    let from: u32 = std::env::var("SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(0);
    let only: Option<usize> = std::env::var("NET").ok().and_then(|x| x.parse().ok());
    for (n, net) in nets.into_iter().enumerate().filter(|x| only.is_none_or(|o| o == x.0)) {
        for seed in from..from + 12 {
            let hops = std::env::var("HOPS").is_ok();
            let game = if std::env::var("MODERN").is_ok() { Game::V26_4_1 } else { Game::V1_8_9 };
            let resists = std::env::var("RESISTS").ok().and_then(|x| x.parse().ok()).unwrap_or(0.0);
            let way = Way { jump_resets: if seed % 2 == 0 { 0.0 } else { 0.7 }, hops, resists, ..PLAIN };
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

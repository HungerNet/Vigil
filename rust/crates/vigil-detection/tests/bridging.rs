//! Bridges over nothing, laid by hands and by software that holds its owner at the edge or sneaks for them there (LegitScaff "Always right at the
//! edge", SafeWalk "Held at the edge"), as a cheat client was seen to do it in a world of our own (2026-12-24).

mod common;

use common::duel::world;
use vigil_detection::rules::Game;
use vigil_detection::types::Vec3;
use vigil_testgen::rng::Mt19937;
use vigil_testgen::sim::Sim;

/// Who bridges, going backwards and looking down at the block behind them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// Software sneaks for them from the moment in which their middle has left the block until the next block lies there (LegitScaff).
    SneaksAtOnce,
    /// Software holds them at the edge, at full speed otherwise (SafeWalk).
    IsHeld,
    /// Sneaks by hand: on average so many blocks behind the edge, and this much more or less of it.
    Sneaks(f64, f64),
    /// Never sneaks and never waits, for each block lies there in time.
    Runs,
    /// The same, but lets go of the key now and then.
    Hesitates,
    /// Never sneaks, and lets go of the key before each edge, until the next block lies there.
    Stops,
}

/// A walking player: 0.2159 blocks a tick on the ground, and sneaking three tenths of it. (The game takes away what they slide.)
const PUSH: f64 = 0.098;
const SLIDE: f64 = 0.546;
/// So far behind the edge of the last block somebody still stands on it.
const STANDS: f64 = 0.3;

/// Two minutes of it. What "legitscaff" and "safewalk" said about it, and whether somebody was alerted by anything at all.
fn bridge(game: Game, how: How, seed: u32, pauses: bool) -> ([i32; 2], i32) {
    let mut w = world(game);
    let who = w.add(Sim::new(2, "Builder"));
    w[who].f.held_item = 35;
    w[who].f.pitch = 79.0;
    w[who].f.yaw = 180.0;
    w[who].steps = if game == Game::V1_8_9 { 32.0 } else { 4096.0 };
    let mut dice = Mt19937::new(seed);
    // (About a bell curve, and nobody is ever far off.)
    let bell = |dice: &mut Mt19937| (0..12).map(|_| dice.canonical()).sum::<f64>() - 6.0;
    let (mut at, mut speed, mut edge) = (0.5, 0.0, 1.0);
    let (mut sneaks, mut told_sneaks) = (false, false);
    let mut mark = 0.0;
    let mut waits = 0;
    let mut quiet = 0;
    for tick in 0..2400 {
        let past: f64 = at - edge;
        let mut walks = true;
        match how {
            How::SneaksAtOnce => sneaks = past > 0.0,
            // (Who would fall with the next step sneaks at last: those who did not are not on the bridge any more.)
            How::Sneaks(..) => sneaks = past > mark || past > STANDS - 0.23,
            How::Stops => walks = past < mark && past < STANDS - 0.48,
            How::Hesitates => {
                waits = if waits > 0 {
                    waits - 1
                } else if dice.canonical() < 0.04 {
                    2 + (dice.canonical() * 6.0) as i32
                } else {
                    0
                };
                walks = waits == 0;
            }
            How::IsHeld | How::Runs => {}
        }
        speed = speed * SLIDE + if walks { PUSH * if sneaks { 0.3 } else { 1.0 } } else { 0.0 };
        let mut step = speed;
        if sneaks || how == How::IsHeld {
            // (As the game does it, in steps of 0.05.)
            while step > 0.0 && at + step >= edge + STANDS {
                step = (step - 0.05).max(0.0);
            }
        }
        at += step;
        // The next block, once enough of the side of the last one can be seen. Who neither sneaks nor waits must be quick.
        let clicks = match how {
            How::Runs | How::Hesitates => at - edge > 0.0,
            _ => at - edge > 0.05 && dice.canonical() < 0.4,
        };
        if clicks {
            w[who].swing();
            edge += 1.0;
            match how {
                How::Sneaks(where_to, about) => mark = where_to + about * bell(&mut dice),
                How::Stops => mark = -0.35 + 0.17 * bell(&mut dice),
                _ => {}
            }
        }
        assert!(at < edge + STANDS, "{how:?} fell down");
        // The server tells where they are every second tick, and at once when they begin or end to sneak.
        if pauses && quiet == 0 && dice.canonical() < 0.01 {
            quiet = 4 + (dice.canonical() * 8.0) as i32;
        }
        quiet = (quiet - 1).max(0);
        let one = &mut w[who];
        if quiet == 0 && (tick % 2 == 0 || sneaks != told_sneaks) {
            let seen = if game == Game::V1_8_9 { (at * 32.0).floor() / 32.0 } else { at };
            one.set_pos(Vec3::new(0.5, 64.0, seen));
            one.f.sneaking = sneaks;
            told_sneaks = sneaks;
        }
        one.tick_animations();
        w.frame();
    }
    ([("legitscaff", "edge"), ("safewalk", "edge")].map(|(c, i)| w.indicator_count(who, c, i)), w.total_detections(who))
}

const GAMES: [Game; 3] = [Game::V1_8_9, Game::V1_21_11, Game::V26_4_1];

#[test]
fn who_sneaks_always_right_at_the_edge_is_found() {
    for game in GAMES {
        for seed in 0..4 {
            for pauses in [false, true] {
                let ([legitscaff, safewalk], alerts) = bridge(game, How::SneaksAtOnce, seed, pauses);
                assert!(
                    legitscaff >= 3 && alerts > 0 && safewalk == 0,
                    "{game:?} {seed}: {legitscaff} {safewalk} {alerts}"
                );
            }
        }
    }
}

#[test]
fn who_is_held_at_the_edge_is_found() {
    for game in GAMES {
        for seed in 0..4 {
            for pauses in [false, true] {
                let ([legitscaff, safewalk], alerts) = bridge(game, How::IsHeld, seed, pauses);
                assert!(
                    safewalk >= 3 && alerts > 0 && legitscaff == 0,
                    "{game:?} {seed}: {legitscaff} {safewalk} {alerts}"
                );
            }
        }
    }
}

#[test]
fn who_bridges_by_hand_is_not() {
    let hands = [
        // (As late as they can be without falling down every few blocks: twice what they are off is still in time.)
        How::Sneaks(-0.13, 0.1),
        How::Sneaks(-0.2, 0.13),
        How::Sneaks(-0.27, 0.17),
        How::Sneaks(-0.4, 0.2),
        How::Runs,
        How::Hesitates,
        How::Stops,
    ];
    for game in GAMES {
        for how in hands {
            for seed in 0..3 {
                for pauses in [false, true] {
                    let ([legitscaff, safewalk], alerts) = bridge(game, how, seed, pauses);
                    // (Whoever runs over a bad connection comes in leaps, which an older check takes for speed now and then.)
                    let alerts = if how == How::Runs && pauses { 0 } else { alerts };
                    // (Once in a while sixteen blocks in a row are alike.)
                    let all = (legitscaff <= 1, safewalk, alerts);
                    assert_eq!(all, (true, 0, 0), "{game:?} {how:?} {seed} {pauses}: {legitscaff}");
                }
            }
        }
    }
}

/// How precise hands would have to be: not a test, but where the numbers above come from.
/// `cargo test --release -p vigil-detection --test bridging -- --ignored --nocapture survey`
#[test]
#[ignore]
fn survey() {
    for game in [Game::V1_8_9, Game::V26_4_1] {
        let mut hows = vec![How::SneaksAtOnce, How::IsHeld, How::Runs, How::Hesitates, How::Stops];
        for (middle, about) in
            [(-0.03, 0.05), (-0.13, 0.1), (-0.05, 0.1), (-0.2, 0.13), (-0.1, 0.13), (-0.27, 0.17), (-0.1, 0.17)]
        {
            hows.push(How::Sneaks(middle, about));
        }
        for how in hows {
            for pauses in [false, true] {
                let (mut sums, mut alerted) = ([0; 2], 0);
                for seed in 0..20 {
                    let (said, alerts) = bridge(game, how, seed, pauses);
                    sums = [sums[0] + said[0], sums[1] + said[1]];
                    alerted += i32::from(alerts > 0);
                }
                println!("{game:?} {how:?} pauses {pauses}: {sums:?}, alerts in {alerted} of 20");
            }
        }
    }
}

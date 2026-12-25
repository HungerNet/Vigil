//! How long the push of a hit takes: software that holds pushes back does it longer for somebody on the ground than for somebody in the air
//! (FakeLag, "Pushed later on the ground"). A connection does not know where they stand.

mod common;

use common::sim::World;
use vigil_detection::body::{self, HurtBy};
use vigil_detection::engine::Engine;
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_testgen::sim::{Sim, setup_local, v3};

/// Eighty hits on somebody who stands or is in the middle of a jump, every other time. `late` says after how many ticks each push reaches them, by the
/// number of the hit and whether they were on the ground. How often they were found, and how often there was an alert.
fn hits(game: Game, late: impl Fn(i32, bool) -> i32, sees_one_in: i64) -> (i32, i32) {
    hits_on(true, game, late, sees_one_in)
}

fn hits_on(walks: bool, game: Game, late: impl Fn(i32, bool) -> i32, sees_one_in: i64) -> (i32, i32) {
    let (w, v) = played(walks, game, late, sees_one_in, None);
    (w.indicator_count(v, "fakelag", "ground"), w.detections(v, "fakelag"))
}

/// The same hits, and how often a push was found that came later than usual. `connection`: how late everything of theirs arrives, by the tick.
fn held_back(game: Game, late: impl Fn(i32, bool) -> i32, connection: Option<fn(i64) -> i64>) -> i32 {
    let (w, v) = played(true, game, late, 1, connection);
    w.indicator_count(v, "fakelag", "push")
}

fn played(
    walks: bool,
    game: Game,
    late: impl Fn(i32, bool) -> i32,
    sees_one_in: i64,
    connection: Option<fn(i64) -> i64>,
) -> (World, usize) {
    let (mut w, a, v) = two(game);
    w.sees_one_in = sees_one_in;
    if let Some(late) = connection {
        w.connect(v, late);
    }
    for n in 0..80 {
        let ground = n % 2 == 0;
        for t in 0..36 {
            if t == 5 && !ground {
                w[v].motion.y = 0.42;
                w[v].f.on_ground = false;
            }
            tick(&mut w, (a, v), [t - 10, t - 10 - late(n, ground)], walks.then_some(n * 36 + t));
        }
    }
    (w, v)
}

/// Somebody, and whom they hit.
fn two(game: Game) -> (World, usize, usize) {
    let mut w = World::with(Engine::of(game));
    let combat = if game == Game::V1_8_9 { Combat::OneEight } else { Combat::Modern };
    w.engine.set_rules(Rules { game, trial_alerts: true, combat });
    let mut local = Sim::new(1, "Observer");
    setup_local(&mut local);
    w.add(local);
    let a = w.add(Sim::new(2, "Hitter"));
    let v = w.add(Sim::new(3, "Target"));
    w[v].set_pos(v3(0.0, 64.0, 2.5));
    w[v].cadence = 2;
    // (0.4 blocks up by a push and 0.42 by a jump are told apart by how the server rounds them.)
    (w[v].steps, w[v].down) = if game == Game::V1_8_9 { (32.0, true) } else { (4096.0, false) };
    (w, a, v)
}

/// One tick, so long after the last hit and after its push (0: now). Whoever is hit is on the move all the time, to one side and back, if `walks`
/// says how long already.
fn tick(w: &mut World, (a, v): (usize, usize), [hit, pushed]: [i32; 2], walks: Option<i32>) {
    let game = w.engine.rules().game;
    w.look_at(a, v);
    if hit == -1 {
        w[a].swing();
    }
    w[a].tick_animations();
    let one = &mut w[v];
    if hit == 0 {
        one.hurt();
    }
    if pushed == 0 {
        one.motion.z = one.motion.z / 2.0 + 0.4;
        if one.f.on_ground || game == Game::V1_8_9 {
            one.motion.y = (one.motion.y / 2.0 + 0.4).min(0.4);
            one.f.on_ground = false;
        }
    }
    // They go back to where they were, slowly in the air.
    let home = if one.pos().z > 2.6 { 1.0 } else { 0.0 };
    one.motion.z -= home * if one.f.on_ground { 0.1 } else { 0.02 };
    one.motion.x = walks.map_or(0.0, |t| if t % 30 < 15 { 0.15 } else { -0.15 });
    one.set_pos(one.pos() + one.motion);
    one.motion.z *= if one.f.on_ground { 0.546 } else { 0.91 };
    if !one.f.on_ground {
        one.motion.y = (one.motion.y - 0.08) * 0.98;
        if one.f.pos[1] <= one.ground_y {
            one.f.pos[1] = one.ground_y;
            one.motion.y = 0.0;
            one.f.on_ground = true;
        }
    }
    if one.f.hurt_time > 0 {
        one.f.hurt_time -= 1;
    }
    let hurt_by = if (0..3).contains(&hit) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
    if game != Game::V1_8_9 {
        w.engine.set_bodies(vec![(3, body::Body { hurt_by, ..body::of_1_8_9(&w[v].f) })]);
    }
    w.frame();
}

/// How often a push was found that came later than usual, where each takes `late` ticks: of one hit, or of two that are ten ticks apart.
fn one_or_two(game: Game, late: i32) -> i32 {
    let (mut w, a, v) = two(game);
    for n in 0..60 {
        for t in 0..60 {
            let since = |first: i32| if n % 2 == 1 && t >= first + 9 { t - first - 10 } else { t - first };
            // (They do not turn round between a hit and its push: that would look like a pause.)
            tick(&mut w, (a, v), [since(10), since(10 + late)], Some(n * 60 + t + 7));
        }
    }
    w.indicator_count(v, "fakelag", "push")
}

/// Numbers that look like chance: `n` spread over 0 to `most`.
fn spread(n: i32, most: i32) -> i32 {
    (n * 7919 + 31) % 101 * (most + 1) / 101
}

/// A connection that comes and goes: mostly quick, now and then slower, and the slower the less often.
fn uneven(n: i32) -> i32 {
    [0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 5, 6, 8][spread(n, 14) as usize]
}

#[test]
fn pushes_on_the_ground_and_in_the_air() {
    for game in [Game::V1_8_9, Game::V26_4_1] {
        // Software: 200 to 250 ms on the ground, 50 to 100 ms in the air.
        let held = |n, ground| if ground { 4 + spread(n, 1) } else { 1 + spread(n, 1) };
        let (found, alerts) = hits(game, held, 1);
        assert!(found >= 2 && alerts >= 1, "{game:?}: {found} {alerts}");
        // Behind a slow connection too.
        let (found, _) = hits(game, |n, ground| 5 + held(n, ground), 1);
        assert!(found >= 2, "{game:?} behind 250 ms: {found}");
        // Connections: quick, slow, uneven; also one that this computer sees every second tick of.
        for seen in [1, 2] {
            assert_eq!(hits(game, |_, _| 0, seen), (0, 0), "{game:?}");
            assert_eq!(hits(game, |_, _| 5, seen), (0, 0), "{game:?}");
            // Who stands still between two hits sends nothing, so that their first step says little.
            assert_eq!(hits_on(false, game, |_, _| 0, seen), (0, 0), "{game:?}");
            assert_eq!(hits_on(false, game, |n, _| spread(n, 4), seen), (0, 0), "{game:?}");
            assert_eq!(hits(game, |n, _| 2 + spread(n, 2), seen), (0, 0), "{game:?}");
            assert_eq!(hits(game, |n, _| spread(n, 4), seen), (0, 0), "{game:?}");
            assert_eq!(hits(game, |n, _| uneven(n), seen), (0, 0), "{game:?}");
            assert_eq!(hits(game, |n, _| 3 + uneven(n), seen), (0, 0), "{game:?}");
            // One tick more on the ground, as somebody's jump right after the hit could look.
            assert_eq!(hits(game, |n, ground| 2 + i32::from(ground) + spread(n, 1), seen), (0, 0), "{game:?}");
        }
    }
}

#[test]
fn pushes_now_and_then() {
    for game in [Game::V1_8_9, Game::V26_4_1] {
        // Software holds back two of three on the ground.
        let held = |n: i32, _: bool| if [0, 2].contains(&(n % 6)) { 7 } else { 1 };
        let found = held_back(game, held, None);
        assert!(found >= 3, "{game:?}: {found}");
        // A connection so slow that the push of one hit comes with the next one, or right after it.
        assert_eq!([9, 10, 11, 12].map(|late| one_or_two(game, late)), [0; 4], "{game:?}");
        // One that holds up everything for a moment now and then, not only the pushes.
        let everything = |i: i64| (6 - i % 90).max(0);
        assert_eq!(held_back(game, |_, _| 1, Some(everything)), 0, "{game:?}");
    }
}

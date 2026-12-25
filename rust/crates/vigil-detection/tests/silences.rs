//! Software that holds back everything its owner sends leaves one silence after the other (FakeLag, "Freezes again and again"). Connections that break
//! and computers that hang do not.

mod common;

use common::sim::World;
use vigil_detection::body::{self, HurtBy};
use vigil_detection::engine::Engine;
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_testgen::sim::{Sim, setup_local, v3};

/// What somebody does while nothing arrives.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// Around Vigil's own player, whom they can hit.
    Around,
    /// Straight on, there and back.
    Along,
    /// Hardly from the spot, but looking around.
    Fidgets,
    /// Only turns now and then.
    Turns,
    Stands,
}

/// Who else is there to be seen.
#[derive(Clone, Copy, PartialEq)]
enum Others {
    Nobody,
    WalkOn,
    /// Whenever nothing comes from the one, nothing comes from them.
    PauseToo,
}

#[derive(Clone, Copy)]
struct Scene {
    game: Game,
    way: Way,
    others: Others,
    hits: bool,
    /// So many ticks at the most does their computer make up for when it goes on.
    makes_up: i32,
}

impl Scene {
    fn new(game: Game, way: Way) -> Scene {
        Scene { game, way, others: Others::WalkOn, hits: false, makes_up: i32::MAX }
    }

    /// How often the silences of a minute were found, and how often there was an alert; `arrives`: whether something comes in a tick.
    fn play(&self, arrives: impl Fn(i32) -> bool) -> (i32, i32) {
        let mut w = World::with(Engine::of(self.game));
        let combat = if self.game == Game::V1_8_9 { Combat::OneEight } else { Combat::Modern };
        w.engine.set_rules(Rules { game: self.game, trial_alerts: true, combat });
        let mut local = Sim::new(1, "Observer");
        setup_local(&mut local);
        local.set_pos(v3(0.0, 64.0, 0.0));
        let me = w.add(local);
        let who = w.add(Sim::new(2, "Sender"));
        let other = (self.others != Others::Nobody).then(|| w.add(Sim::new(3, "Other")));
        let (mut lived, mut last, mut hit) = (0, 0, -100);
        for t in 0..1200 {
            let comes = arrives(t);
            w[me].tick_animations();
            w[who].tick_animations();
            if comes {
                lived += (t - last).min(self.makes_up);
                last = t;
                let way = 0.24 * f64::from(lived);
                let to = match self.way {
                    Way::Around => v3(2.6 * (way / 2.6).cos(), 64.0, 2.6 * (way / 2.6).sin()),
                    Way::Along => v3((way % 80.0 - 40.0).abs() - 20.0, 64.0, 12.0),
                    Way::Fidgets => v3(2.6 + 0.3 * f64::from(lived % 3), 64.0, 0.0),
                    Way::Turns | Way::Stands => v3(2.6, 64.0, 0.0),
                };
                w[who].set_pos(to);
                if self.way == Way::Around {
                    w.look_at(who, me);
                }
                if matches!(self.way, Way::Fidgets | Way::Turns) {
                    w[who].f.yaw += 9.0;
                }
                if self.hits && t - hit >= 11 {
                    hit = t;
                    w[who].swing();
                    w[me].hurt();
                }
            }
            if let Some(other) = other.filter(|_| comes || self.others != Others::PauseToo) {
                let a = f64::from(t) * 0.05;
                w[other].set_pos(v3(20.0 + 4.0 * a.cos(), 64.0, 4.0 * a.sin()));
            }
            let hurt_by = if (0..3).contains(&(t - hit)) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            if self.game != Game::V1_8_9 {
                w.engine.set_bodies(vec![(1, body::Body { hurt_by, ..body::of_1_8_9(&w[me].f) })]);
            }
            w.frame();
        }
        (w.indicator_count(who, "fakelag", "silence"), w.detections(who, "fakelag"))
    }
}

const GAMES: [Game; 2] = [Game::V1_8_9, Game::V26_4_1];

#[test]
fn silence_after_silence() {
    for game in GAMES {
        // Everything comes every 13 ticks in a fight, and every three seconds elsewhere.
        let fight = Scene { hits: true, ..Scene::new(game, Way::Around) };
        let (found, alerts) = fight.play(|t| t % 13 == 0);
        assert!(found >= 5 && alerts >= 1, "{game:?} in a fight: {found} {alerts}");
        let (found, alerts) = Scene::new(game, Way::Along).play(|t| t % 60 < 2);
        assert!(found >= 5 && alerts >= 1, "{game:?} on the way: {found} {alerts}");
        // Also for as many packets each time, which are not always as many ticks.
        let (found, _) = fight.play(|t| [0, 13, 28, 41, 53].contains(&(t % 67)));
        assert!(found >= 5, "{game:?} not always as long: {found}");
    }
}

#[test]
fn regular_silences() {
    for game in GAMES {
        // Hardly from the spot and without a hit: every two seconds, and every 8 to 10 ticks.
        let spot = Scene::new(game, Way::Fidgets);
        let (long, short) = (|t: i32| t % 43 == 0, |t: i32| [0, 8, 17, 25].contains(&(t % 35)));
        assert!(spot.play(long).0 >= 2, "{game:?}: long ones");
        assert!(spot.play(short).0 >= 3, "{game:?}: short ones");
        // Who only turns, or only hits, with each of them.
        for way in [Way::Turns, Way::Stands] {
            for hits in [false, true] {
                let honest = Scene { hits, ..Scene::new(game, way) };
                if way == Way::Stands || !hits {
                    assert_eq!((honest.play(long), honest.play(short)), ((0, 0), (0, 0)), "{game:?}, hits {hits}");
                }
            }
        }
        // Vigil's own connection, chunks as networks for phones have them, and breaks that are now shorter and now longer.
        for others in [Others::Nobody, Others::PauseToo] {
            assert_eq!(Scene { others, ..spot }.play(short), (0, 0), "{game:?}: nothing came from anybody");
        }
        for way in [Way::Fidgets, Way::Around] {
            let scene = Scene::new(game, way);
            assert_eq!(scene.play(|t| t % 6 == 0), (0, 0), "{game:?}: 300 ms");
            assert_eq!(scene.play(|t| [0, 6, 13].contains(&(t % 19))), (0, 0), "{game:?}: 320 ms");
            assert_eq!(scene.play(|t| [0, 6, 20, 28, 45, 52, 63].contains(&(t % 74))), (0, 0), "{game:?}: breaks");
        }
    }
}

#[test]
fn honest_silences() {
    for game in GAMES {
        for way in [Way::Around, Way::Along] {
            for hits in [false, true] {
                let honest = Scene { hits, ..Scene::new(game, way) };
                let quiet = |what: &str, arrives: &dyn Fn(i32) -> bool| {
                    assert_eq!(honest.play(arrives), (0, 0), "{game:?}, hits {hits}: {what}");
                };
                quiet("no silence", &|_| true);
                quiet("one moment", &|t| !(300..340).contains(&t));
                quiet("breaks, and it works again in between", &|t| t % 50 >= 30);
                quiet("breaks, and it works for half a second", &|t| t % 40 >= 30);
                quiet("four in a row", &|t| t % 300 >= 160 || t % 40 == 0);
                // Breaks of very different lengths right after each other.
                let ends = [11, 57, 70, 118, 131, 143, 200, 214, 290];
                quiet("breaks as they come", &|t| ends.contains(&(t % 291)));
            }
        }
        // A computer that hangs makes up for half a second, and its owner hits nobody.
        for way in [Way::Around, Way::Along] {
            for picture in [12, 15, 20, 40] {
                let slow = Scene { makes_up: 10, ..Scene::new(game, way) };
                // (A minute in which all pictures are equally late is suspicious, but no alert.)
                assert_eq!(slow.play(|t| t % picture == 0).1, 0, "{game:?}: a picture in {picture} ticks");
                let late = |t: i32| [0, 1, 3, 4].contains(&(t % (6 * picture) / picture)) && t % picture == 0;
                assert_eq!(slow.play(late), (0, 0), "{game:?}: a picture in {picture} ticks, or later");
            }
        }
        // It was the server, or this computer's own connection.
        for others in [Others::Nobody, Others::PauseToo] {
            let all = Scene { others, ..Scene::new(game, Way::Along) };
            assert_eq!(all.play(|t| t % 60 < 2), (0, 0), "{game:?}: nothing came from anybody");
        }
        // Who stands there and hits whenever their sword is ready, and who only stands there.
        for hits in [false, true] {
            let stands = Scene { hits, ..Scene::new(game, Way::Stands) };
            assert_eq!(stands.play(|t| t % 13 == 0), (0, 0), "{game:?}: standing, hits {hits}");
        }
    }
}

/// Somebody runs along and is hit every eleven ticks while nothing comes from them for three seconds, once in twenty. A hit throws them up, and back in 1.8.9:
/// in their own game at once (`blinks`: only what they send waits), or when their connection works again.
fn hit_in_a_silence(game: Game, blinks: bool) -> i32 {
    let mut w = World::with(Engine::of(game));
    let combat = if game == Game::V1_8_9 { Combat::OneEight } else { Combat::Modern };
    w.engine.set_rules(Rules { game, trial_alerts: true, combat });
    let mut local = Sim::new(1, "Observer");
    setup_local(&mut local);
    local.set_pos(v3(0.0, 64.0, 0.0));
    w.add(local);
    let who = w.add(Sim::new(2, "Sender"));
    let other = w.add(Sim::new(3, "Other"));
    let (mut at, mut motion, mut told) = (v3(4.0, 64.0, 4.0), v3(0.0, 0.0, 0.0), false);
    for t in 0..2400 {
        let silent = (0..60).contains(&(t % 400)) && t >= 400;
        // (The last hit lands a while before the end, and the next long after it.)
        let hit = silent && t % 400 % 11 == 5 && t % 400 < 45;
        w[who].tick_animations();
        if hit {
            w[who].hurt();
            told = true;
        }
        if told && (blinks || !silent) {
            (motion, told) = (v3(if game == Game::V1_8_9 { -0.5 } else { 0.5 }, 0.36, 0.0), false);
        }
        let ground = at.y <= 64.0 && motion.y <= 0.0;
        motion = if ground { v3(0.2, 0.0, 0.0) } else { motion };
        at = at + motion;
        at.y = at.y.max(64.0);
        motion = v3(motion.x * 0.91, (motion.y - 0.08) * 0.98, 0.0);
        if !silent {
            w[who].set_pos(at);
            w[who].f.on_ground = ground;
        }
        let a = f64::from(t) * 0.05;
        w[other].set_pos(at + v3(4.0 * a.cos(), 64.0 - at.y, 6.0 + 4.0 * a.sin()));
        w.frame();
    }
    w.indicator_count(who, "fakelag", "aware")
}

#[test]
fn hits_that_somebody_knew_of() {
    for game in GAMES {
        let found = hit_in_a_silence(game, true);
        assert!(found >= 3, "{game:?}: {found}");
        assert_eq!(hit_in_a_silence(game, false), 0, "{game:?}: a connection that was gone");
    }
}

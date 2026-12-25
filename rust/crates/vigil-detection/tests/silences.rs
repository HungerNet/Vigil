//! Software that holds back everything its owner sends leaves one silence after the other (FakeLag, "Silence after silence"). Connections that break
//! and computers that hang do not.

mod common;

use common::sim::World;
use vigil_detection::body::{self, HurtBy};
use vigil_detection::engine::Engine;
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_testgen::sim::{Sim, setup_local, v3};

/// What somebody does while nothing arrives.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Around Vigil's own player, whom they can hit.
    Around,
    /// Straight on, there and back.
    Along,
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
                    Way::Stands => v3(2.6, 64.0, 0.0),
                };
                w[who].set_pos(to);
                if self.way == Way::Around {
                    w.look_at(who, me);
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
                assert_eq!(slow.play(|t| t % picture == 0), (0, 0), "{game:?}: a picture in {picture} ticks");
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

//! Properties of the Rust engine itself: determinism, independence of two
//! engines, and robustness on hostile input. Parity with the C++ engine is proven separately and
//! exhaustively by `tools/ci/engine_parity.py` (corpus × 416 configurations, generated scenarios).

use std::path::{Path, PathBuf};

use vigil_detection::body::{self, Body};
use vigil_detection::engine::Engine;
use vigil_detection::parity::{Out, dump_engine};
use vigil_detection::replay::{How, replay_trace};
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_formats::config::{EngineConfig, ParamType};
use vigil_formats::trace::{self, GameContext, PlayerFrame, Trace, WorldFrame};

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests")
}

fn golden() -> Vec<WorldFrame> {
    trace::read(&std::fs::read(tests_dir().join("traces/golden-arena.vtrace")).unwrap()).unwrap().frames
}

fn state(e: &Engine) -> Vec<u8> {
    let mut o = Out::default();
    dump_engine(e, &mut o);
    o.s
}

fn replay(frames: &[WorldFrame], config: Option<&EngineConfig>) -> Engine {
    let mut e = Engine::new();
    if let Some(c) = config {
        assert!(e.set_config(c));
    }
    e.reset_session(frames[0].time_ms);
    for f in frames {
        e.on_frame(f);
    }
    e
}

/// A tiny deterministic generator (xorshift64*), so the tests need no dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn the_same_frames_give_the_same_state() {
    let frames = golden();
    let a = replay(&frames, None);
    let b = replay(&frames, None);
    assert_eq!(state(&a), state(&b));
    assert!(a.session().total_detections() > 0, "the golden trace has detections");
}

#[test]
fn two_engines_share_nothing() {
    // Two engines with different configurations, fed frame by frame in alternation, end in exactly
    // the states they reach alone.
    let frames = golden();
    let probe = Engine::new();
    let mut strict = EngineConfig::defaults(probe.schema());
    for c in probe.checks() {
        for p in &c.base.presets {
            strict.values[p.param as usize] = p.strict;
        }
    }
    let solo_default = state(&replay(&frames, None));
    let solo_strict = state(&replay(&frames, Some(&strict)));
    assert_ne!(solo_default, solo_strict, "the configurations must matter for this test to mean anything");
    let (mut a, mut b) = (Engine::new(), Engine::new());
    assert!(b.set_config(&strict));
    a.reset_session(frames[0].time_ms);
    b.reset_session(frames[0].time_ms);
    for f in &frames {
        a.on_frame(f);
        b.on_frame(f);
    }
    assert_eq!(state(&a), solo_default);
    assert_eq!(state(&b), solo_strict);
}

/// The golden trace's cheaters, as if the game were a 1.21.11, where every check is in beta.
#[test]
fn a_check_on_trial_collects_evidence_and_accuses_nobody() {
    let frames = golden();
    let run = |rules: Rules| {
        let mut e = Engine::new();
        e.set_rules(rules);
        e.reset_session(frames[0].time_ms);
        for f in &frames {
            e.on_frame(f);
        }
        e
    };
    // (How often differs a little: in newer versions the checks ask whether it can have been the connection.)
    let found = |e: &Engine| -> Vec<Vec<bool>> {
        e.session().players().iter().map(|p| p.checks.iter().map(|c| c.evidence > 0).collect()).collect()
    };
    let accused = |e: &Engine| -> Vec<Vec<bool>> {
        e.session().players().iter().map(|p| p.checks.iter().map(|c| c.detections > 0).collect()).collect()
    };

    let old = run(Rules::default());
    let trial = run(Rules { game: Game::V1_21_11, ..Rules::default() });
    assert_eq!(found(&trial), found(&old), "what the checks find is kept");
    assert!(found(&trial).iter().flatten().any(|x| *x));
    assert_eq!((trial.session().total_detections(), trial.alert_seq()), (0, 0));
    for p in trial.session().players() {
        assert_eq!((p.suspicion, p.peak_suspicion, p.top_check()), (0.0, 0.0, -1));
    }

    // Who asks for these alerts gets what 1.8.9 gives.
    let asked = run(Rules { game: Game::V1_21_11, trial_alerts: true, ..Rules::default() });
    assert!(asked.session().total_detections() > 0);
    assert_eq!(accused(&asked), accused(&old));

    // Where attacks are followed by a pause, clicks are not judged; everything else is.
    let modern = run(Rules { game: Game::V1_21_11, trial_alerts: false, combat: Combat::Modern });
    let clicks = modern.checks().iter().position(|c| c.base.id == "autoclicker").unwrap();
    let by_check = |e: &Engine, i: usize| found(e).iter().any(|p| p[i]);
    for i in 0..modern.checks().len() {
        assert_eq!(by_check(&modern, i), i != clicks && by_check(&old, i));
    }
}

/// Two players on flat ground: `me` stands, `other` does what `play` says for each tick. The engine reads it from a trace file, as it
/// would a user's recording.
fn duel(game: Game, ticks: i64, play: impl Fn(i64, &mut PlayerFrame, &mut Body)) -> Engine {
    let mut trace = Trace::default();
    if game != Game::V1_8_9 {
        trace.header.game = game.version().into();
    }
    let someone = |id: i32, name: &str| PlayerFrame {
        entity_id: id,
        uuid: format!("{id}{id}{id}{id}-uuid").into_bytes(),
        name: name.into(),
        on_ground: true,
        server_position: true,
        tab_known: true,
        tab_listed: true,
        health: 20.0,
        block_below: 1,
        ping_ms: 30,
        move_speed_attribute: 0.1,
        potions_known: true,
        ..PlayerFrame::default()
    };
    for tick in 1..=ticks {
        let me = PlayerFrame { is_local: true, ..someone(1, "Me") };
        let mut other = PlayerFrame { pos: [0.0, 0.0, 10.0], ..someone(2, "Other") };
        let mut body = body::of_1_8_9(&other);
        play(tick, &mut other, &mut body);
        let mut victim = PlayerFrame { pos: [0.0, 0.0, 0.0], ..someone(3, "Victim") };
        // Hurt for a moment after every swing of the other one.
        victim.hurt_time = if other.swing_in_progress { 10 - other.swing_progress } else { 0 };
        trace.bodies.push(vec![(2, body)]);
        trace.frames.push(WorldFrame {
            tick,
            time_ms: 1000.0 + tick as f64 * 50.0,
            context: GameContext::InGame,
            players: vec![me, other, victim],
            ..WorldFrame::default()
        });
    }
    let read = trace::read(&trace::write(&trace)).expect("it reads back");
    assert_eq!(read, trace);
    let mut e = Engine::new();
    replay_trace(&mut e, &read, How { trial_alerts: true, ..How::default() }).expect("a game it knows");
    e
}

/// What a check has against `Other`: the evidence of each of its indicators.
fn against_other(e: &Engine, check: &str) -> Vec<(&'static str, i32)> {
    let c = e.check_by_id(check).unwrap();
    let r = e.session().players().iter().find(|p| p.name == b"Other").expect("seen");
    let counts = &r.checks[c.base.index as usize].indicator_counts;
    let found = c.base.indicators.iter().zip(counts).filter(|(_, n)| **n > 0);
    found.map(|(i, n)| (i.id, *n)).collect()
}

/// An elytra is faster than any legs, and carries on until its wearer has landed and slowed down.
#[test]
fn what_an_elytra_does_is_not_speed() {
    let flight = |with_elytra: bool| {
        duel(Game::V1_21_11, 140, |tick, p, body| {
            // It glides down for five seconds at 1 block a tick, lands, and slides to a stop.
            let t = tick as f64;
            let gliding = tick <= 100;
            p.pos = [0.0, if gliding { 40.0 - t * 0.3 } else { 10.0 }, 10.0 + if gliding { t } else { 100.0 }];
            p.on_ground = !gliding;
            body.launched = with_elytra && gliding;
        })
    };
    assert_eq!(against_other(&flight(true), "speed"), []);
    assert!(!against_other(&flight(false), "speed").is_empty(), "the same without an elytra is a cheat");
}

/// A sword's reach is 3 blocks; a longer weapon moves the check's limits with it.
#[test]
fn each_weapon_has_its_own_reach() {
    let fight = |distance: f64, reach: f64| {
        duel(Game::V1_21_11, 400, move |tick, p, body| {
            // The eyes to the nearest point of the victim's box: `distance`.
            p.pos[2] = distance + 0.3 + 0.1;
            p.yaw = 180.0;
            p.held_item = 276;
            p.swing_in_progress = tick % 20 < 6 && tick > 40;
            p.swing_progress = (tick % 20) as i32;
            body.reach = reach;
        })
    };
    let kinds = |e: &Engine| against_other(e, "reach").iter().map(|(id, _)| *id).collect::<Vec<_>>();
    assert_eq!(kinds(&fight(2.9, 3.0)), Vec::<&str>::new());
    assert_eq!(kinds(&fight(4.2, 3.0)), ["distance", "consistency"]);
    assert_eq!(kinds(&fight(4.2, 4.5)), Vec::<&str>::new(), "a spear reaches that far");
    assert_eq!(kinds(&fight(5.2, 4.5)), ["distance", "consistency"]);
}

/// In 1.21.11 players keep sprinting while they eat, some items hardly slow, and most still do.
#[test]
fn using_an_item_slows_as_much_as_the_item_says() {
    let eat = |game: Game, speed: f64, use_speed: f64| {
        let e = duel(game, 120, move |tick, p, body| {
            p.pos[2] = 10.0 + (tick as f64) * speed;
            p.using_item = tick > 20;
            p.held_item = 322;
            p.sprinting = true;
            p.sprint_modifier = true;
            p.move_speed_attribute = 0.13;
            body.use_speed = use_speed;
        });
        against_other(&e, "noslow").iter().map(|(id, _)| *id).collect::<Vec<_>>()
    };
    assert_eq!(eat(Game::V1_8_9, 0.06, 0.2), ["sprint"]);
    let run = |speed, use_speed| eat(Game::V1_21_11, speed, use_speed);
    assert_eq!(run(0.06, 0.2), Vec::<&str>::new(), "sprinting while eating is allowed here");
    assert_eq!(run(0.28, 0.2), ["speed"]);
    assert_eq!(run(0.28, 1.0), Vec::<&str>::new(), "a spear is held at full speed");
}

#[test]
fn a_trace_of_an_unknown_game_is_refused() {
    let mut trace = Trace { frames: golden(), ..Trace::default() };
    assert!(replay_trace(&mut Engine::new(), &trace, How::default()).is_ok());
    trace.header.game = b"1.99".to_vec();
    assert!(replay_trace(&mut Engine::new(), &trace, How::default()).is_err());
}

/// The settings of whoever recorded it count from the frame on in which they were changed, and only if they are asked for.
#[test]
fn a_trace_is_judged_with_its_own_settings() {
    let mut trace = Trace { frames: golden(), ..Trace::default() };
    let found = |trace: &Trace, recorded_settings: bool| {
        let o = replay_trace(&mut Engine::new(), trace, How { recorded_settings, ..How::default() }).expect("replayed");
        o.players.values().map(|p| p.evidence.values().sum::<i32>()).sum::<i32>()
    };
    let all = found(&trace, false);
    assert!(all > 0 && found(&trace, true) == all);
    let monitoring = |v: f64| vec![(b"general.monitoring".to_vec(), v), (b"gone.setting".to_vec(), 1.0)];
    trace.settings = vec![(0, monitoring(0.0))];
    assert_eq!((found(&trace, true), found(&trace, false)), (0, all));
    trace.settings.push((300, monitoring(1.0)));
    let half = found(&trace, true);
    assert!(0 < half && half < all, "{half} of {all}");
}

#[test]
fn a_configuration_of_another_shape_is_refused() {
    let mut e = Engine::new();
    let wrong = EngineConfig { values: vec![1.0; 3] };
    assert!(!e.set_config(&wrong));
    assert_eq!(e.config(), &EngineConfig::defaults(e.schema()));
}

fn hostile_number(r: &mut Rng) -> f64 {
    match r.below(10) {
        0 => f64::NAN,
        1 => f64::INFINITY,
        2 => f64::NEG_INFINITY,
        3 => 1e300,
        4 => -1e300,
        5 => 0.0,
        6 => -0.0,
        7 => f64::MIN_POSITIVE,
        _ => (r.unit() - 0.5) * 1e6,
    }
}

fn mutate_player(p: &mut PlayerFrame, r: &mut Rng) {
    match r.below(16) {
        0 => p.pos = [hostile_number(r), hostile_number(r), hostile_number(r)],
        1 => p.yaw = hostile_number(r) as f32,
        2 => p.pitch = hostile_number(r) as f32,
        3 => p.entity_id = [i32::MIN, i32::MAX, -1, 0, 7][r.below(5) as usize],
        4 => p.held_item = [i32::MIN, i32::MAX, 276, 1, 261][r.below(5) as usize],
        5 => p.hurt_time = [i32::MIN, i32::MAX, 10, 9][r.below(4) as usize],
        6 => p.swing_progress = [i32::MIN, i32::MAX, 0, 5][r.below(4) as usize],
        7 => p.ping_ms = [i32::MIN, i32::MAX, -1, 5000][r.below(4) as usize],
        8 => p.health = hostile_number(r) as f32,
        9 => p.move_speed_attribute = hostile_number(r),
        10 => p.potions.speed = [i32::MIN, i32::MAX, 1000][r.below(3) as usize],
        11 => p.uuid = (0..r.below(80)).map(|_| r.next() as u8).collect(),
        12 => p.name = (0..r.below(600)).map(|_| r.next() as u8).collect(),
        13 => p.block_above_head = [i32::MIN, i32::MAX, 1][r.below(3) as usize],
        14 => p.wall_mask = r.next() as u8,
        _ => {
            p.on_ground = !p.on_ground;
            p.swing_in_progress = !p.swing_in_progress;
            p.blocking = !p.blocking;
            p.using_item = !p.using_item;
        }
    }
}

#[test]
fn hostile_frames_never_panic() {
    let base = golden();
    let mut r = Rng(0x5EED_0000_2026_1127);
    let mut runs = 0;
    for round in 0..24 {
        let mut frames = base[..200 + (round * 17) % 400].to_vec();
        for f in &mut frames {
            match r.below(40) {
                0 => f.tick = [i64::MIN, i64::MAX, 0, -5][r.below(4) as usize],
                1 => f.time_ms = hostile_number(&mut r),
                2 => f.skipped_ticks = [i32::MIN, i32::MAX, 9][r.below(3) as usize],
                3 => f.world_changed = true,
                4 => f.context = [GameContext::Unknown, GameContext::Lobby, GameContext::Replay][r.below(3) as usize],
                5 => f.chat.push(b"VICTORY!".to_vec()),
                6 => {
                    if let Some(p) = f.players.first().cloned() {
                        f.players.push(p);
                    }
                }
                _ => {}
            }
            for p in &mut f.players {
                if r.below(8) == 0 {
                    mutate_player(p, &mut r);
                }
            }
        }
        let mut e = Engine::new();
        // Configurations outside every declared range, too.
        let mut c = EngineConfig::defaults(e.schema());
        for _ in 0..r.below(40) {
            let i = r.below(c.values.len() as u64) as usize;
            c.values[i] = match e.schema().params[i].ty {
                ParamType::Bool => (r.below(2)) as f64,
                _ => [0.0, -1.0, 1e9, -1e9, 1.0, 2.0, 0.5][r.below(7) as usize],
            };
        }
        assert!(e.set_config(&c));
        e.reset_session(frames[0].time_ms);
        for f in &frames {
            e.on_frame(f);
        }
        let _ = state(&e);
        runs += 1;
    }
    assert_eq!(runs, 24);
}

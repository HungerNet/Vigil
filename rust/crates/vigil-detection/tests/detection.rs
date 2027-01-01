//! The C++ suite `detection`, mirrored test for test: synthetic traces built
//! from vanilla 1.8.9 movement physics drive the real engine exactly as the game adapter does;
//! legitimate behavior stays quiet, cheating behavior produces detections. Each test carries its
//! C++ name and counts its expectations like `EXPECT`; the scenarios draw the same random numbers
//! (tests/common/rng.rs) and so produce the same frames.
//!
//! `json & settings` mirrors its JSON half; the settings-registry half (step snapping, clamping and
//! persistence of a free-standing setting) is the runtime's registry.

// The expectations are written as the C++ tests write them (`airTicks + 1 >= 11`).
#![allow(clippy::int_plus_one)]

#[macro_use]
mod common;

use common::sim::World;
use common::{Expect, TempFile};
use vigil_detection::body::{self, Below, Body, Crystal, HurtBy, Mining, Totems};
use vigil_detection::cpp;
use vigil_detection::engine::Engine;
use vigil_detection::evidence::{ConfidenceModel, ConfidenceParams};
use vigil_detection::marks::Marks;
use vigil_detection::matchtracker::{GamePhase, MatchTracker, game_phase_name, matches_game_end};
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_detection::session::TimelineKind;
use vigil_detection::types::{GameContext, PlayerFrame, Vec3, mc};
use vigil_formats::json::{self, Value};
use vigil_testgen::registry::Registry;
use vigil_testgen::rng::{Discrete, Mt19937, UniformReal};
use vigil_testgen::sim::{PI, Sim, low_hop_step, setup_local, v3};

fn fwd_of(yaw: f64) -> Vec3 {
    let rad = yaw * PI / 180.0;
    Vec3::new(-rad.sin(), 0.0, rad.cos())
}

fn observer(w: &mut World) -> usize {
    let mut local = Sim::new(1, "Observer");
    setup_local(&mut local);
    w.add(local)
}

/// The low hop written out where the C++ test writes it inline (identical to `lowHopStep`).
fn low_hop_inline(c: &mut Sim) {
    low_hop_step(c);
}

/// Sneaking on a cushion lifts a player a quarter of a block for three ticks, on the spot. The same low hops across the ground are not that.
#[test]
fn a_low_hop_on_the_spot_is_no_bhop() {
    let found = |ahead: f64| {
        let mut w = World::new();
        observer(&mut w);
        let who = w.add(Sim::new(2, "Sitter"));
        let mut z = 0.0;
        for t in 0..400 {
            let up = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.42, 0.42, 0.25][t % 10];
            z += ahead;
            w[who].set_pos(v3(0.0, 64.0 + up, z));
            w[who].f.on_ground = up == 0.0;
            w.frame();
        }
        w.indicator_count(who, "bhop", "short_air")
    };
    assert_eq!(found(0.0), 0);
    assert_eq!(found(0.04), 0, "a nudge is not a hop");
    assert!(found(0.25) >= 3);
}

#[test]
fn physics_baseline() {
    let mut x = Expect::new("physics baseline");
    let mut s = Sim::new(1, "Baseline");
    let mut counting = false;
    let mut ticks = 0;
    // Warm up sprinting.
    for _ in 0..40 {
        s.step(1.0, false);
    }
    let start = s.f.pos[2];
    let mut air = 0;
    for _ in 0..200 {
        let was_ground = s.f.on_ground;
        s.step(1.0, true);
        if was_ground && !s.f.on_ground {
            counting = true;
            air = 0;
        }
        if counting && !s.f.on_ground {
            air += 1;
        }
        if counting && s.f.on_ground && !was_ground {
            counting = false;
        }
        ticks += 1;
    }
    let _ = air;
    let avg = (s.f.pos[2] - start) / f64::from(ticks);
    expect!(
        x,
        (avg - mc::SPRINT_JUMP_AVERAGE).abs() < 0.03,
        "sprint-jump average {avg:.4} b/t (expected ~{:.4})",
        mc::SPRINT_JUMP_AVERAGE
    );
    // Air time of a flat jump.
    let mut j = Sim::new(2, "Jump");
    for _ in 0..10 {
        j.step(1.0, false);
    }
    j.step(1.0, true);
    let mut air_ticks = 0;
    while !j.f.on_ground && air_ticks < 40 {
        j.step(1.0, false);
        air_ticks += 1;
    }
    expect!(x, air_ticks + 1 >= 11 && air_ticks + 1 <= 13, "flat jump air ticks = {}", air_ticks + 1);
    x.finish();
}

#[test]
fn json_settings() {
    let mut x = Expect::new("json & settings");
    let mut v = Value::object();
    v.set("name", Value::str(b"Vigil \"quoted\" \xE2\x80\xA2"));
    v.set("n", Value::Number(3.25));
    let mut arr = Value::array();
    arr.push(Value::Bool(true));
    arr.push(Value::Null);
    v.set("arr", arr);
    let text = json::write(&v, 2);
    let back = json::parse(&text);
    expect!(x, back.is_ok(), "parse failed");
    let back = back.unwrap_or_default();
    expect!(x, back.get("name").as_bytes() == v.get("name").as_bytes(), "string roundtrip");
    expect!(x, (back.get("n").as_number() - 3.25).abs() < 1e-9, "number roundtrip");
    expect!(x, back.get("arr").size() == 2 && back.get("arr").at(0).as_bool(), "array roundtrip");
    expect!(x, json::parse(b"{\"a\": [1, 2,}").is_err(), "malformed input rejected");
    // The settings half (Setting::set snapping and clamping, Settings::save / load) is host code.
    x.finish();
}

#[test]
fn confidence_model() {
    let mut x = Expect::new("confidence model");
    let p =
        ConfidenceParams { half_life_sec: 10.0, min_evidence: 3, alert_threshold: 50.0, ..ConfidenceParams::default() };
    let mut m = ConfidenceModel::default();
    m.add(0.0, 1.0, 1.0, 0, &p);
    expect!(x, (m.value() - 25.0).abs() < 0.01, "first evidence {:.2}", m.value());
    m.add(0.0, 1.0, 1.0, 0, &p);
    m.add(0.0, 1.0, 1.0, 0, &p);
    expect!(x, m.value() > 50.0 && m.can_detect(0.0, &p), "after three: {:.2}", m.value());
    m.decay_to(10000.0, p.half_life_sec);
    let after = m.value();
    m.decay_to(20000.0, p.half_life_sec);
    expect!(x, (m.value() - after * 0.5).abs() < 0.05, "half-life decay {after:.2} -> {:.2}", m.value());
    let mut single = ConfidenceModel::default();
    let strong = p;
    single.add(0.0, 4.0, 1.0, 0, &strong);
    expect!(x, !single.can_detect(0.0, &strong), "single strong observation must not detect ({:.1})", single.value());
    x.finish();
}

/// Balanced presets equal the defaults after the registry's snapping (registry stand-in).
#[test]
fn presets_keep_defaults() {
    let mut x = Expect::new("presets keep defaults");
    let e = Engine::new();
    let mut s = Registry::register(e.schema());
    for c in e.checks() {
        expect!(x, s.preset_of(&c.base) == 1, "{} preset should default to Balanced", c.base.id);
        s.apply_preset(&c.base, 1);
        let prefix = c.base.settings_prefix();
        for (i, p) in e.schema().params.iter().enumerate() {
            if !p.key.starts_with(prefix.as_bytes()) {
                continue;
            }
            if c.base.is_preset_controlled(i as i32) {
                expect!(x, s.is_default(i), "{}: Balanced value differs from default", String::from_utf8_lossy(&p.key));
            }
        }
    }
    x.finish();
}

#[test]
fn legit_movement_is_quiet() {
    let mut x = Expect::new("legit movement is quiet");
    let mut w = World::new();
    observer(&mut w);
    let runner = w.add(Sim::new(2, "Sprinter"));
    let mut rng = Mt19937::new(7);
    let turn = UniformReal::new(-6.0, 6.0);
    for _ in 0..20 * 120 {
        // two minutes of sprint-jumping with turns
        w[runner].move_yaw += turn.sample(&mut rng);
        w[runner].f.yaw = w[runner].move_yaw as f32;
        w[runner].step(1.0, true);
        w.frame();
    }
    expect!(
        x,
        w.detections(runner, "bhop") == 0,
        "bhop detections={} evidence={}",
        w.detections(runner, "bhop"),
        w.evidence(runner, "bhop")
    );
    expect!(
        x,
        w.detections(runner, "speed") == 0,
        "speed detections={} evidence={}",
        w.detections(runner, "speed"),
        w.evidence(runner, "speed")
    );
    expect!(x, w.total_detections(runner) == 0, "total detections={}", w.total_detections(runner));
    expect!(x, w.evidence(runner, "bhop") <= 1, "bhop evidence={}", w.evidence(runner, "bhop"));
    x.finish();
}

#[test]
fn speed_potion_legit() {
    let mut x = Expect::new("speed potion legit");
    let mut w = World::new();
    observer(&mut w);
    let mut r = Sim::new(2, "Potion");
    r.f.potions.speed = 1; // Speed II
    let runner = w.add(r);
    for _ in 0..20 * 60 {
        // Speed II scales ground acceleration by 1.4.
        let fwd = fwd_of(w[runner].move_yaw);
        if w[runner].f.on_ground {
            w[runner].motion = w[runner].motion + fwd * (0.13 * 0.4);
        }
        w[runner].step(1.0, true);
        w.frame();
    }
    expect!(x, w.detections(runner, "speed") == 0, "speed detections with Speed II={}", w.detections(runner, "speed"));
    expect!(x, w.detections(runner, "bhop") == 0, "bhop detections with Speed II={}", w.detections(runner, "bhop"));
    x.finish();
}

/// Speed II drunk while already in view: the effect list is stale, the attribute and particles
/// are current.
fn run_stale_speed_potion(attribute: bool, particles: bool, check: &str) -> i32 {
    let mut w = World::new();
    observer(&mut w);
    let mut r = Sim::new(2, "StalePotion");
    r.f.potions.speed = -1; // what the client believes
    r.f.potion_particles = particles;
    if attribute {
        r.f.move_speed_attribute = 0.1 * 1.3 * 1.4; // sprinting with Speed II
        r.f.sprint_modifier = true;
    }
    let runner = w.add(r);
    for _ in 0..20 * 60 {
        let fwd = fwd_of(w[runner].move_yaw);
        if w[runner].f.on_ground {
            w[runner].motion = w[runner].motion + fwd * (0.13 * 0.4);
        }
        w[runner].step(1.0, false);
        w.frame();
    }
    w.evidence(runner, check)
}

#[test]
fn stale_potion_uses_movement_attribute() {
    let mut x = Expect::new("stale potion uses movement attribute");
    expect!(
        x,
        run_stale_speed_potion(false, false, "speed") > 0,
        "sanity: Speed II movement with no modifier data should exceed the unmodified limit"
    );
    expect!(x, run_stale_speed_potion(true, false, "speed") == 0, "speed evidence with the movement attribute present");
    expect!(
        x,
        run_stale_speed_potion(false, true, "speed") == 0,
        "speed evidence with potion particles but a stale effect list"
    );
    x.finish();
}

/// Sprint-jumping under a two-block ceiling.
fn run_head_hitter(ceiling_visible: bool) -> (i32, i32) {
    let mut w = World::new();
    observer(&mut w);
    let mut r = Sim::new(2, "HeadHitter");
    r.ceiling_y = r.ground_y + 2.0;
    r.f.block_above_head = if ceiling_visible { 1 } else { 0 };
    let runner = w.add(r);
    for _ in 0..20 * 60 {
        w[runner].step(1.0, true);
        w.frame();
    }
    (w.evidence(runner, "speed"), w.evidence(runner, "bhop"))
}

#[test]
fn head_hitter_jumping_is_quiet() {
    let mut x = Expect::new("head-hitter jumping is quiet");
    let (speed, _) = run_head_hitter(false);
    expect!(
        x,
        speed > 0,
        "sanity: head-hitter speed without a visible ceiling should look like speed (evidence={speed})"
    );
    let (speed, bhop) = run_head_hitter(true);
    expect!(x, speed == 0, "speed evidence under a ceiling={speed}");
    expect!(x, bhop == 0, "bhop evidence under a ceiling={bhop}");
    x.finish();
}

#[test]
fn cheat_bhop_lowhop() {
    let mut x = Expect::new("cheat bhop / lowhop");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "LowHopper"));
    // Low hops (motionY 0.25) with speed held at 0.55 b/tick.
    for _ in 0..20 * 40 {
        low_hop_inline(&mut w[cheat]);
        w.frame();
    }
    expect!(
        x,
        w.detections(cheat, "bhop") >= 1,
        "bhop detections={} evidence={} short={} chain={}",
        w.detections(cheat, "bhop"),
        w.evidence(cheat, "bhop"),
        w.indicator_count(cheat, "bhop", "short_air"),
        w.indicator_count(cheat, "bhop", "hop_speed")
    );
    expect!(
        x,
        w.detections(cheat, "speed") >= 1,
        "speed detections={} evidence={}",
        w.detections(cheat, "speed"),
        w.evidence(cheat, "speed")
    );
    x.finish();
}

/// Ten jumps in running on flat ground of which others see nothing before the tick `from`; how often that looks too short. (The first, right after they
/// appeared, does not count.)
fn jumps_seen_from(game: Game, from: usize, heights: &[f64]) -> i32 {
    let mut w = World::with(Engine::of(game));
    w.engine.set_rules(Rules { game, ..Rules::default() });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Jumper"));
    for n in 0..10 {
        for t in 0..40 {
            if t >= from {
                let height = heights.get(t).copied().unwrap_or(0.0);
                w[who].set_pos(v3(f64::from(n * 40 + t as i32) * 0.2, 64.0 + height, 0.0));
                w[who].f.on_ground = height == 0.0;
            }
            w.frame();
        }
    }
    w.indicator_count(who, "bhop", "short_air")
}

#[test]
fn a_jump_that_was_seen_late() {
    let jump = [0.0, 0.42, 0.7532, 1.0013, 1.1661, 1.2492, 1.2522, 1.1768, 1.0244, 0.7967, 0.4952, 0.1213];
    let low = [0.0, 0.25, 0.42, 0.51, 0.51, 0.43, 0.27, 0.05];
    let pulled_down = [0.0, 0.42, 0.3, 0.1];
    for game in [Game::V1_21_11, Game::V26_4_1] {
        for from in 0..10 {
            assert_eq!(jumps_seen_from(game, from, &jump), 0, "{from}");
        }
        for from in 0..3 {
            assert_eq!(jumps_seen_from(game, from, &low), 9, "a low hop is short however it is seen");
        }
        assert_eq!(jumps_seen_from(game, 0, &pulled_down), 9);
    }
    assert!(jumps_seen_from(Game::V1_8_9, 5, &jump) > 0, "1.8.9 judges as it always did");
}

#[test]
fn air_strafe() {
    let mut x = Expect::new("air strafe");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "Strafer"));
    for _ in 0..40 {
        w[cheat].step(1.0, false);
        w.frame();
    }
    for _ in 0..12 {
        w[cheat].step(1.0, true); // takeoff
        w.frame();
        // In the air, rotate velocity 90° over the jump while keeping its magnitude.
        while !w[cheat].f.on_ground {
            let c = &mut w[cheat];
            let speed = cpp::max(0.30, c.motion.horizontal_length());
            c.move_yaw += 9.0;
            let rad = c.move_yaw * PI / 180.0;
            c.motion.x = -rad.sin() * speed;
            c.motion.z = rad.cos() * speed;
            c.step(0.0, false);
            w.frame();
        }
        for _ in 0..2 {
            w[cheat].step(1.0, false);
            w.frame();
        }
    }
    expect!(
        x,
        w.indicator_count(cheat, "bhop", "air_strafe") >= 3,
        "air strafe evidence={}",
        w.indicator_count(cheat, "bhop", "air_strafe")
    );
    expect!(x, w.detections(cheat, "bhop") >= 1, "bhop detections={}", w.detections(cheat, "bhop"));
    x.finish();
}

/// Legit duel: the attacker faces the victim and hits every 12 ticks.
#[allow(clippy::too_many_arguments)]
fn run_duel(
    w: &mut World,
    attacker: usize,
    victim: usize,
    distance: f64,
    hits: i32,
    aim_away: bool,
    victim_anti_kb: bool,
    legit_kb: bool,
) {
    for _ in 0..hits {
        for t in 0..12 {
            // Keep distance: the victim stands at `distance` blocks along +Z.
            if t == 0 {
                let a = w[attacker].pos();
                let gy = w[victim].ground_y;
                w[victim].set_pos(v3(a.x, gy, a.z + distance));
                w[victim].f.on_ground = true;
                w[victim].motion = Vec3::default();
            }
            w.look_at(attacker, victim);
            if aim_away {
                w[attacker].f.yaw += 180.0f32;
            }
            if t == 0 {
                w[attacker].swing();
            }
            if t == 1 {
                let v = &mut w[victim];
                v.hurt();
                if !victim_anti_kb && legit_kb {
                    v.motion.y = 0.3608;
                    v.motion.z += 0.4;
                    v.f.on_ground = false;
                    v.f.pos[1] += 0.0001;
                }
            }
            w[attacker].tick_animations();
            // Victim physics (no input).
            let v = &mut w[victim];
            if !v.f.on_ground || v.motion.horizontal_length() > 0.0 {
                v.set_pos(v.pos() + Vec3::new(v.motion.x, v.motion.y, v.motion.z));
                v.motion.x *= if v.f.on_ground { 0.546 } else { 0.91 };
                v.motion.z *= if v.f.on_ground { 0.546 } else { 0.91 };
                if v.f.pos[1] <= v.ground_y {
                    v.f.pos[1] = v.ground_y;
                    v.motion.y = 0.0;
                    v.f.on_ground = true;
                } else {
                    v.f.on_ground = false;
                    v.motion.y = (v.motion.y - 0.08) * 0.98;
                }
            }
            if v.f.hurt_time > 0 {
                v.f.hurt_time -= 1;
            }
            // Small idle sway so the victim always has position updates.
            v.f.pos[0] += if t % 2 == 0 { 0.04 } else { -0.04 };
            w.frame();
        }
    }
}

fn duel_world(a_name: &str, v_name: &str, a_at_origin: bool) -> (World, usize, usize) {
    let mut w = World::new();
    observer(&mut w);
    let mut a = Sim::new(2, a_name);
    if a_at_origin {
        a.f.pos = [0.0, 64.0, 0.0];
    }
    let a = w.add(a);
    let v = w.add(Sim::new(3, v_name));
    for _ in 0..30 {
        w.frame();
    }
    (w, a, v)
}

#[test]
fn old_killaura_bug_regression() {
    // A player swinging at the air in front of an observer must produce no KillAura evidence.
    let mut x = Expect::new("old KillAura bug regression");
    let mut w = World::new();
    let mut local = Sim::new(1, "Observer");
    local.f.is_local = true;
    local.f.pos = [0.0, 64.0, 0.0];
    let local = w.add(local);
    let mut s = Sim::new(2, "AirSwinger");
    s.f.pos = [0.0, 64.0, 2.5];
    let swinger = w.add(s);
    for i in 0..400 {
        w.look_at(local, swinger);
        if i % 4 == 0 {
            w[swinger].swing();
        }
        w[swinger].tick_animations();
        w.frame();
    }
    expect!(x, w.evidence(swinger, "killaura") == 0, "killaura evidence={}", w.evidence(swinger, "killaura"));
    x.finish();
}

#[test]
fn legit_duel_is_quiet() {
    let mut x = Expect::new("legit duel is quiet");
    let (mut w, a, v) = duel_world("Fighter", "Target", true);
    run_duel(&mut w, a, v, 2.6, 25, false, false, true);
    expect!(x, w.evidence(a, "killaura") == 0, "killaura evidence={}", w.evidence(a, "killaura"));
    expect!(x, w.evidence(a, "reach") == 0, "reach evidence={}", w.evidence(a, "reach"));
    expect!(x, w.evidence(v, "velocity") == 0, "velocity evidence on legit victim={}", w.evidence(v, "velocity"));
    x.finish();
}

#[test]
fn killaura_outside_view() {
    let mut x = Expect::new("killaura outside view");
    let (mut w, a, v) = duel_world("Aura", "Victim", false);
    run_duel(&mut w, a, v, 2.6, 8, true, false, true);
    expect!(
        x,
        w.indicator_count(a, "killaura", "outside_view") >= 6,
        "outside view evidence={}",
        w.indicator_count(a, "killaura", "outside_view")
    );
    expect!(x, w.detections(a, "killaura") >= 1, "killaura detections={}", w.detections(a, "killaura"));
    x.finish();
}

#[test]
fn killaura_multi_target() {
    let mut x = Expect::new("killaura multi-target");
    let mut w = World::new();
    observer(&mut w);
    let mut a = Sim::new(2, "MultiAura");
    a.f.pos = [0.0, 64.0, 0.0];
    let mut v1 = Sim::new(3, "Left");
    v1.f.pos = [-2.2, 64.0, 0.5];
    let mut v2 = Sim::new(4, "Right");
    v2.f.pos = [2.2, 64.0, 0.5];
    let a = w.add(a);
    let v1 = w.add(v1);
    let v2 = w.add(v2);
    for _ in 0..30 {
        w.frame();
    }
    for _ in 0..8 {
        for t in 0..12 {
            w.look_at(a, if t < 6 { v1 } else { v2 });
            if t == 0 {
                w[a].swing();
            }
            if t == 1 {
                w[v1].hurt();
                w[v2].hurt();
            }
            w[a].tick_animations();
            for v in [v1, v2] {
                if w[v].f.hurt_time > 0 {
                    w[v].f.hurt_time -= 1;
                }
            }
            w[v1].f.pos[2] += if t % 2 != 0 { 0.03 } else { -0.03 };
            w[v2].f.pos[2] += if t % 2 != 0 { -0.03 } else { 0.03 };
            w.frame();
        }
    }
    expect!(
        x,
        w.indicator_count(a, "killaura", "multi_target") >= 5,
        "multi-target evidence={}",
        w.indicator_count(a, "killaura", "multi_target")
    );
    expect!(x, w.detections(a, "killaura") >= 1, "killaura detections={}", w.detections(a, "killaura"));
    x.finish();
}

#[test]
fn reach() {
    let mut x = Expect::new("reach");
    let (mut w, a, v) = duel_world("LongArm", "Victim", false);
    run_duel(&mut w, a, v, 4.3, 10, false, false, false); // feet 4.3 apart → ~3.9 to the hitbox
    expect!(
        x,
        w.indicator_count(a, "reach", "distance") >= 8,
        "reach evidence={}",
        w.indicator_count(a, "reach", "distance")
    );
    expect!(x, w.detections(a, "reach") >= 1, "reach detections={}", w.detections(a, "reach"));
    x.finish();
}

/// Out of a long fall or thrown up by Wind Burst, nobody knows how far away the two were: a smash says nothing about reach, the same hit without one does.
#[test]
fn a_smash_from_far_away_is_not_judged() {
    let found = |smashed: bool| {
        let mut w = World::with(Engine::of(Game::V26_4_1));
        w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
        observer(&mut w);
        let (who, other) = (w.add(Sim::new(2, "Smasher")), w.add(Sim::new(3, "Target")));
        w[other].set_pos(v3(0.0, 64.0, 5.0));
        w[who].f.held_item = body::MACE;
        for t in 0..400 {
            let since = t % 40 - 15;
            w[other].f.hurt_time = if (0..10).contains(&since) { 10 - since } else { 0 };
            let hurt_by = if (0..3).contains(&since) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            let hit = Body { hurt_by, smashed: smashed && hurt_by != HurtBy::Unsaid, ..body::of_1_8_9(&w[other].f) };
            w.engine.set_bodies(vec![(3, hit)]);
            w.frame();
        }
        w.indicator_count(who, "reach", "distance")
    };
    assert_eq!(found(true), 0);
    assert!(found(false) >= 5);
}

/// A little too far, hit after hit: no single one of them says much. The attacker sees the victim four ticks late, and their view shows it. It does
/// not where the victim only comes and goes in front of them: then nobody knows how far away they were for the attacker.
#[test]
fn a_little_reach_again_and_again() {
    let found = |feet_apart: f64, hits: i32, sideways: bool| {
        let (mut w, a, v) = duel_world("LongArm", "Victim", false);
        let start = w[a].pos();
        let there = |t: i32| {
            let by = 1.2 * (f64::from(t) * 0.35).sin();
            let (x, z) = if sideways { (by, 0.0) } else { (0.0, by) };
            v3(start.x + x, start.y, start.z + feet_apart + z)
        };
        for t in 0..12 * hits {
            w[v].set_pos(there(t - 4));
            w.look_at(a, v);
            w[a].f.yaw += if t % 2 == 0 { 2.0 } else { -2.0 };
            w[v].set_pos(there(t));
            match t % 12 {
                0 => w[a].swing(),
                1 => w[v].hurt(),
                _ => w[v].f.hurt_time = (w[v].f.hurt_time - 1).max(0),
            }
            w[a].tick_animations();
            w.frame();
        }
        (w.indicator_count(a, "reach", "distance"), w.indicator_count(a, "reach", "long"))
    };
    assert_eq!(found(3.35, 60, true), (0, 0), "2.95 blocks");
    let (single, again) = found(3.65, 60, true);
    assert!(single == 0 && again >= 3, "3.25 blocks: {single} {again}");
    assert_eq!(found(3.65, 19, true).1, 0, "too few hits to say so");
    assert_eq!(found(3.65, 60, false).1, 0, "nobody knows the delay");
}

/// Whoever looks at somebody's feet has a longer way to them than to the nearest point of their hitbox. Only with the Beta switch.
#[test]
fn a_little_reach_along_the_view() {
    let found = |feet_apart: f64, trial_alerts: bool| {
        let (mut w, a, v) = duel_world("LongArm", "Victim", false);
        w.engine.set_rules(Rules { trial_alerts, ..Rules::default() });
        let start = w[a].pos();
        let there = |t: i32| v3(start.x + 1.2 * (f64::from(t) * 0.35).sin(), start.y, start.z + feet_apart);
        for t in 0..12 * 60 {
            w[v].set_pos(there(t - 4));
            w.look_at(a, v);
            w[a].f.yaw += if t % 2 == 0 { 1.0 } else { -1.0 };
            w[a].f.pitch = 24.0;
            w[v].set_pos(there(t));
            match t % 12 {
                0 => w[a].swing(),
                1 => w[v].hurt(),
                _ => w[v].f.hurt_time = (w[v].f.hurt_time - 1).max(0),
            }
            w[a].tick_animations();
            w.frame();
        }
        (w.indicator_count(a, "reach", "long"), w.indicator_count(a, "reach", "sight"))
    };
    let (nearest, along) = found(3.38, true);
    assert!(nearest == 0 && along >= 3, "3.0 blocks to the hitbox, 3.3 along the view: {nearest} {along}");
    assert_eq!(found(3.38, false), (0, 0), "without the switch");
    assert_eq!(found(3.1, true), (0, 0), "as far as the game allows");
}

/// The view leaves the opponent for the moment of a hit, so that the knockback goes sideways. One look away is nothing.
#[test]
fn a_view_that_flicks_away_with_the_hit() {
    let found = |degrees: f32, every: i32, back: bool| {
        let (mut w, a, v) = duel_world("Flicker", "Victim", false);
        let mut turned = 0.0;
        for t in 0..12 * 40 {
            w.look_at(a, v);
            let (hit, of) = (t / 12, t % 12);
            match of {
                0 => w[a].swing(),
                1 => w[v].hurt(),
                _ => w[v].f.hurt_time = (w[v].f.hurt_time - 1).max(0),
            }
            turned = if of == 1 && hit % every == 0 {
                degrees
            } else if back || of == 0 {
                0.0
            } else {
                turned
            };
            w[a].f.yaw += turned;
            w[a].tick_animations();
            w.frame();
        }
        w.evidence(a, "hitflick")
    };
    assert!(found(90.0, 1, true) >= 5 && found(40.0, 2, true) >= 3);
    assert_eq!(found(90.0, 5, true), 0, "now and then");
    assert_eq!(found(20.0, 1, true), 0, "a hand that shakes");
    assert_eq!(found(90.0, 1, false), 0, "turned away after the hit, and stayed so");
}

/// Whoever moves faster than 1.2 blocks a tick is shown too far from where they are: how far away they were hit is not known then.
#[test]
fn a_reach_to_somebody_very_fast_is_not_judged() {
    let found = |speed: f64| {
        let (mut w, a, v) = duel_world("LongArm", "Flung", false);
        let start = w[a].pos();
        for t in 0..240 {
            let along = v3(start.x + speed * f64::from(t), start.y, start.z);
            w[a].set_pos(along);
            w[v].set_pos(v3(along.x, along.y, along.z + 4.3));
            w.look_at(a, v);
            match t % 12 {
                0 => w[a].swing(),
                1 => w[v].hurt(),
                _ => w[v].f.hurt_time = (w[v].f.hurt_time - 1).max(0),
            }
            w[a].tick_animations();
            w.frame();
        }
        w.evidence(a, "reach")
    };
    let (known, unknown) = (found(1.15), found(1.25));
    assert!(known >= 8 && unknown == 0, "{known} {unknown}");
}

#[test]
fn velocity() {
    let mut x = Expect::new("velocity");
    let (mut w, a, v) = duel_world("Hitter", "NoKb", false);
    run_duel(&mut w, a, v, 2.6, 8, false, true, true);
    expect!(
        x,
        w.indicator_count(v, "velocity", "vertical") >= 5,
        "vertical evidence={}",
        w.indicator_count(v, "velocity", "vertical")
    );
    expect!(x, w.detections(v, "velocity") >= 1, "velocity detections={}", w.detections(v, "velocity"));
    x.finish();
}

/// Somebody who runs at their opponent jumps in the very tick in which a hit pushes them (a "jump reset"), as a player did it in a match
/// (1.21.11): the tick of the hit is the fourth. Most of the push is gone, and it is no cheat. Who runs on instead, as if nothing had
/// hit them, is still found.
#[test]
fn velocity_knows_a_jump_reset() {
    let attacker = [v3(2.058, 1.024, 1.028), v3(2.295, 1.0, 0.682), v3(2.629, 0.922, 0.195), v3(2.752, 0.536, 0.016)];
    let by_hand = [
        v3(0.79, 0.0, 2.628),
        v3(0.947, 0.0, 2.391),
        v3(0.923, 0.42, 2.417),
        v3(0.925, 0.753, 2.411),
        v3(0.943, 1.001, 2.385),
        v3(0.976, 1.166, 2.343),
        v3(1.022, 1.249, 2.285),
        v3(1.081, 1.252, 2.212),
        v3(1.15, 1.177, 2.126),
        v3(1.229, 1.024, 2.029),
        v3(1.301, 0.797, 1.94),
        v3(1.367, 0.495, 1.859),
        v3(1.426, 0.121, 1.785),
        v3(1.48, 0.0, 1.718),
    ];
    // (Positions are told in steps of 4096 to a block, and the height tells a jump.)
    let jump = [0.42, 0.7532, 1.0013, 1.1661, 1.2492, 1.2522, 1.1768, 1.0244, 0.7967, 0.4952, 0.1212, 0.0];
    let hits = |cancels: bool| {
        let (mut w, a, v) = duel_world("Hitter", "Jumper", false);
        w.engine.set_rules(Rules { game: Game::V1_21_11, trial_alerts: true, combat: Combat::Modern });
        w[v].f.ping_ms = 15;
        w[v].steps = 4096.0;
        for _ in 0..8 {
            let run = by_hand[1] - by_hand[0];
            let (from, start) = (w[v].pos(), by_hand[0] - run * 4.0);
            for t in -70..14 {
                let place = match t {
                    // (They walk back to where it begins.)
                    ..=-31 => from + (start - from) * (f64::from(t + 71) / 41.0),
                    -30..0 => by_hand[0] + run * f64::from(t.max(-4)),
                    0 | 1 => by_hand[t as usize],
                    // (Without a push they run on, and stay on the ground.)
                    _ if cancels => by_hand[1] + run * f64::from(t - 1),
                    _ => by_hand[t as usize],
                };
                let up = if t < 2 || cancels { 0.0 } else { jump[t as usize - 2] };
                w[v].set_pos(v3(place.x, 64.0 + up, place.z));
                w[v].f.on_ground = up == 0.0;
                w[v].f.sprinting = true;
                let stands = attacker[(t / 2).clamp(0, 3) as usize];
                w[a].set_pos(v3(stands.x, 64.0, stands.z));
                w.look_at(a, v);
                if t == 1 {
                    w[a].swing();
                }
                w[a].tick_animations();
                if t == 2 {
                    w[v].hurt();
                } else {
                    w[v].f.hurt_time = (w[v].f.hurt_time - 1).max(0);
                }
                let hurt_by = if (2..5).contains(&t) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
                w.engine.set_bodies(vec![(3, Body { hurt_by, ..body::of_1_8_9(&w[v].f) })]);
                w.frame();
            }
        }
        (w.evidence(v, "velocity"), w.detections(v, "velocity"))
    };
    assert_eq!(hits(false), (0, 0), "by hand");
    let (found, alerts) = hits(true);
    assert!(found >= 6 && alerts > 0, "software: {found} {alerts}");
}

/// Running adds to a push only after the whole pause between attacks, where there is one. Nobody sees whether it was over: then less is expected.
#[test]
fn velocity_expects_no_running_push_where_attacks_have_a_pause() {
    let expected = |combat| {
        let (mut w, a, v) = duel_world("Hitter", "NoKb", false);
        w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat });
        w[a].f.sprinting = true;
        run_duel(&mut w, a, v, 2.6, 8, false, true, true);
        let found = &w.rec(v).expect("known").evidence;
        let value = found.iter().flat_map(|e| &e.values).find(|x| x.name == b"Vanilla push");
        value.expect("not pushed").value
    };
    let (old, new) = (expected(Combat::OneEight), expected(Combat::Modern));
    assert!((0.4..0.8 * old).contains(&new), "{old} {new}");
}

/// A server that takes the push away takes it from everybody. Then nobody is accused of it, and otherwise only who stands still alone.
#[test]
fn velocity_compares_with_the_others() {
    let found = |game, still: [bool; 4]| {
        let (mut w, a, first) = duel_world("Hitter", "First", false);
        w.engine.set_rules(Rules { game, trial_alerts: true, combat: Combat::OneEight });
        let place = w[first].pos();
        let mut all = vec![first];
        for (i, name) in ["Second", "Third", "Fourth"].iter().enumerate() {
            let one = w.add(Sim::new(20 + i as i32, name));
            w[one].set_pos(place);
            all.push(one);
        }
        for _ in 0..3 {
            for (v, still) in all.iter().zip(still) {
                run_duel(&mut w, a, *v, 2.6, 3, false, still, true);
            }
        }
        let count = |v: &usize| w.evidence(*v, "velocity");
        all.iter().map(count).collect::<Vec<_>>()
    };
    for game in [Game::V1_8_9, Game::V26_4_1] {
        let one = found(game, [false, false, true, false]);
        assert!(one[2] >= 5 && one[0] + one[1] + one[3] == 0, "{game:?} {one:?}");
    }
    let all: i32 = found(Game::V26_4_1, [true; 4]).iter().sum();
    let old: i32 = found(Game::V1_8_9, [true; 4]).iter().sum();
    assert!(old >= 40 && all <= old / 3, "{all} of {old}: only until enough of them were hit");
}

/// A server that makes people faster makes everybody faster. Then nobody is accused of it, and otherwise only who is fast alone.
#[test]
fn speed_compares_with_the_others() {
    let found = |game, fast: [bool; 5]| {
        let mut w = World::new();
        observer(&mut w);
        w.engine.set_rules(Rules { game, trial_alerts: true, combat: Combat::OneEight });
        let all: Vec<usize> = (0..5)
            .map(|i| {
                let mut one = Sim::new(20 + i, &format!("Runner{i}"));
                one.f.pos = [f64::from(i) * 30.0, 64.0, 0.0];
                w.add(one)
            })
            .collect();
        for _ in 0..20 * 60 {
            for (runner, fast) in all.iter().zip(fast) {
                // Twice the push of a step, but nothing that the game shows says so.
                if fast && w[*runner].f.on_ground {
                    let ahead = fwd_of(w[*runner].move_yaw);
                    w[*runner].motion = w[*runner].motion + ahead * 0.13;
                }
                w[*runner].step(1.0, true);
            }
            w.frame();
        }
        all.iter().map(|r| w.evidence(*r, "speed") + w.evidence(*r, "bhop")).collect::<Vec<_>>()
    };
    for game in [Game::V1_8_9, Game::V26_4_1] {
        let one = found(game, [false, true, false, false, false]);
        assert!(one[1] >= 20 && one.iter().sum::<i32>() == one[1], "{game:?} {one:?}");
        let two = found(game, [false, true, false, true, false]);
        assert!(two[1] >= 20 && two[3] >= 20, "two of five are not what is usual: {game:?} {two:?}");
    }
    let (old, new) = (found(Game::V1_8_9, [true; 5]), found(Game::V26_4_1, [true; 5]));
    assert!(old.iter().all(|n| *n >= 20) && new.iter().all(|n| *n <= 7), "{old:?} {new:?}");
}

#[test]
fn autoclicker() {
    let mut x = Expect::new("autoclicker");
    let mut w = World::new();
    let mut local = Sim::new(1, "Observer");
    setup_local(&mut local);
    let at = |id: i32, name: &str, p: [f64; 3]| {
        let mut s = Sim::new(id, name);
        s.f.pos = p;
        s
    };
    // A legitimate fighter hitting once per hurt cycle (exactly every 12 ticks) is combat rhythm,
    // not clicking: it must never count as autoclicking.
    let comboer = w.add(at(7, "Comboer", [52.0, 64.0, 3.0]));
    w.add(local);
    let bot = w.add(at(2, "Clicker", [0.0, 64.0, 0.0]));
    let human = w.add(at(3, "Human", [50.0, 64.0, 0.0]));
    let floor_setter = w.add(at(4, "Floor", [100.0, 64.0, 0.0]));
    w.add(at(5, "Dummy", [0.0, 64.0, 3.0]));
    w.add(at(6, "Dummy2", [50.0, 64.0, 3.0]));
    let mut rng = Mt19937::new(3);
    let human_intervals = Discrete::new(&[0.0, 0.0, 0.0, 2.0, 5.0, 4.0, 2.0, 1.0]); // 3..7 ticks
    let mut next_human = 4;
    for i in 0..20 * 30 {
        if i % 4 == 0 {
            w[bot].swing();
        }
        if i % 12 == 0 {
            w[comboer].swing();
        }
        next_human -= 1;
        if next_human <= 0 {
            w[human].swing();
            next_human = human_intervals.sample(&mut rng);
            if next_human < 3 {
                next_human = 3;
            }
        }
        if i % 3 == 0 && i < 60 {
            w[floor_setter].swing(); // establishes a relay floor of 3 ticks
        }
        w[bot].f.held_item = 276;
        w[human].f.held_item = 276;
        w.frame();
        for s in [bot, human, floor_setter, comboer] {
            w[s].tick_animations();
        }
    }
    expect!(
        x,
        w.evidence(comboer, "autoclicker") == 0,
        "12-tick combo rhythm produced autoclicker evidence={}",
        w.evidence(comboer, "autoclicker")
    );
    expect!(x, w.evidence(bot, "autoclicker") >= 3, "bot autoclicker evidence={}", w.evidence(bot, "autoclicker"));
    expect!(
        x,
        w.detections(bot, "autoclicker") >= 1,
        "bot autoclicker detections={}",
        w.detections(bot, "autoclicker")
    );
    expect!(
        x,
        w.detections(human, "autoclicker") == 0,
        "human autoclicker detections={} evidence={}",
        w.detections(human, "autoclicker"),
        w.evidence(human, "autoclicker")
    );
    x.finish();
}

/// Even clicking is judged where every click hits fully, and not where each attack is followed by a pause.
#[test]
fn autoclicker_goes_by_the_servers_combat() {
    for (game, combat, runs) in [
        (Game::V1_8_9, Combat::OneEight, true),
        (Game::V26_4_1, Combat::OneEight, true),
        (Game::V26_4_1, Combat::Modern, false),
    ] {
        let mut w = World::new();
        w.engine.set_rules(Rules { game, trial_alerts: true, combat });
        observer(&mut w);
        let bot = w.add(Sim::new(2, "Clicker"));
        let (other, quick) = (w.add(Sim::new(3, "Dummy")), w.add(Sim::new(4, "Quick")));
        w[other].set_pos(v3(0.0, 64.0, 3.0));
        w[quick].set_pos(v3(100.0, 64.0, 0.0));
        for i in 0..20 * 30 {
            if i % 4 == 0 {
                w[bot].swing();
            }
            if i % 3 == 0 && i < 60 {
                w[quick].swing(); // the server passes on a swing every 3 ticks
            }
            w.frame();
            w[bot].tick_animations();
            w[quick].tick_animations();
        }
        assert_eq!(w.evidence(bot, "autoclicker") >= 3, runs, "{game:?} {combat:?}");
        assert_eq!(w.evidence(bot, "autoclicker") > 0, runs, "{game:?} {combat:?}");
    }
}

/// Somebody is saved by the totem in the other hand once every three seconds, and the next one is there `refill` ticks later. `health` is what
/// they have then; `hurt`: they are, when the hand becomes empty.
fn totems(refill: &[i32], ping: i32, health: f32, hurt: bool) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Saved"));
    w[who].f.ping_ms = ping;
    for refill in refill {
        for t in 0..60 {
            let gone = t - 30;
            w[who].f.hurt_time = if hurt && (0..10).contains(&gone) { 10 - gone } else { 0 };
            w[who].f.health = if gone < 0 { 20.0 } else { health };
            let empty = (0..*refill).contains(&gone);
            let totems = Totems { main_hand: false, off_hand: !empty, off_hand_empty: empty };
            let body = Body { totems, ..body::of_1_8_9(&w[who].f) };
            w.engine.set_bodies(vec![(2, body)]);
            w.frame();
        }
    }
    w.evidence(who, "autototem")
}

#[test]
fn autototem() {
    // Software: as soon as the connection allows, every time.
    assert_eq!(totems(&[1, 2, 1, 1, 2, 1], 0, 1.0, true), 4, "each one from the third on");
    assert!(totems(&[4, 5, 4, 5, 4, 5], 140, 1.0, true) >= 3, "a slow connection is no hiding place");
    // People: slower, and seldom twice alike. Somebody who expects it is fast once.
    assert_eq!(totems(&[6, 9, 7, 14, 8, 6], 0, 1.0, true), 0);
    assert_eq!(totems(&[7, 1, 9, 6, 2, 8], 0, 1.0, true), 0);
    assert_eq!(totems(&[9, 8, 10, 9, 8, 9], 140, 1.0, true), 0);
    // Slow enough for a person, but always after the same time.
    let alike = [12, 12, 12, 15, 12, 12, 17, 12, 12, 17, 12, 12, 12, 12];
    assert!(totems(&alike, 100, 1.0, true) >= 3);
    assert_eq!(totems(&[12, 15, 11, 14, 12, 18, 13, 12, 16, 11, 12, 14, 13, 12], 100, 1.0, true), 0);
    assert_eq!(totems(&[12, 12, 13, 12, 14, 12], 100, 1.0, true), 0, "too few of them");
    // Most of them in the very tick of the quickest one: a hand is never at its limit so often.
    assert!(totems(&[9, 9, 9, 10, 9, 9], 100, 1.0, true) > 0);
    assert_eq!(totems(&[9, 11, 10, 9, 12, 10, 9, 11], 100, 1.0, true), 0);
    // A totem that is only put away and taken again saved nobody.
    assert_eq!(totems(&[1; 6], 0, 1.0, false), 0, "not hurt");
    assert_eq!(totems(&[1; 6], 0, 18.0, true), 0, "in good health");
    assert_eq!(totems(&[1; 6], 0, -1.0, true), 0, "the health is hidden");
}

/// The same with a totem in each hand: the one in the main hand is used up first, and the next one is there after so many ticks.
#[test]
fn a_totem_in_each_hand() {
    let main_hand = |refill: &[i32]| {
        let mut w = modern_world();
        observer(&mut w);
        let who = w.add(Sim::new(2, "Saved"));
        for refill in refill {
            for t in 0..40 {
                let gone = t - 20;
                let empty = (0..*refill).contains(&gone);
                w[who].f.hurt_time = if (0..10).contains(&gone) { 10 - gone } else { 0 };
                w[who].f.health = if gone < 0 { 20.0 } else { 1.0 };
                w[who].f.held_item = if empty { -1 } else { 257 };
                let totems = Totems { main_hand: !empty, off_hand: true, off_hand_empty: false };
                w.engine.set_bodies(vec![(2, Body { totems, ..body::of_1_8_9(&w[who].f) })]);
                w.frame();
            }
        }
        w.evidence(who, "autototem")
    };
    assert!(main_hand(&[3, 3, 2, 2, 2, 3, 2, 2]) >= 5, "software");
    assert_eq!(main_hand(&[7, 5, 9, 2, 6, 8, 11, 5]), 0, "a practised hand");
}

/// Swapped to the main hand and back while hurt: the other hand is empty in between.
#[test]
fn a_totem_that_changes_hands_is_not_used_up() {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Swapper"));
    (w[who].f.health, w[who].f.hurt_time) = (1.0, 5);
    for t in 0..200 {
        let off = t % 4 < 2;
        let totems = Totems { main_hand: !off, off_hand: off, off_hand_empty: !off };
        let body = Body { totems, ..body::of_1_8_9(&w[who].f) };
        w.engine.set_bodies(vec![(2, body)]);
        w.frame();
    }
    assert_eq!(w.evidence(who, "autototem"), 0);
}

/// Somebody whose feet are at `y(tick)` and who goes on by `ahead` blocks a tick: how often each way of flying was noticed. `more` changes the
/// rest of what is known about them.
fn flies(
    ahead: f64,
    y: impl Fn(i32) -> f64,
    below: Below,
    more: impl Fn(i32, &mut PlayerFrame, &mut Body),
) -> [i32; 3] {
    // On a computer that is too slow as well, where Vigil sees every second tick.
    let found = [1, 2].map(|sees_one_in| flies_seen(sees_one_in, ahead, &y, below, &more));
    std::array::from_fn(|i| found[0][i] + found[1][i])
}

fn flies_seen(
    sees_one_in: i64,
    ahead: f64,
    y: &impl Fn(i32) -> f64,
    below: Below,
    more: &impl Fn(i32, &mut PlayerFrame, &mut Body),
) -> [i32; 3] {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.sees_one_in = sees_one_in;
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Flier"));
    for t in 0..240 {
        // They come into sight on the ground.
        let (up, below) = if t < 100 { (64.0, Below::Something) } else { (y(t - 100), below) };
        let mut body = Body { below, ..body::of_1_8_9(&w[who].f) };
        w[who].set_pos(v3(0.0, up, f64::from(t) * ahead));
        w[who].f.on_ground = t < 100;
        if t >= 100 {
            more(t - 100, &mut w[who].f, &mut body);
        }
        w.engine.set_bodies(vec![(2, body)]);
        w.frame();
    }
    ["hover", "water", "climb"].map(|i| w.indicator_count(who, "fly", i))
}

#[test]
fn fly() {
    let same = |_: i32, _: &mut PlayerFrame, _: &mut Body| {};
    let [hover, water, climb] = flies(0.3, |_| 66.0, Below::Nothing, same);
    assert!(hover >= 3 && water == 0 && climb == 0, "{hover} {water} {climb}");
    let [hover, water, climb] = flies(0.25, |t| 64.95 + if t % 4 < 2 { 0.0 } else { 0.1 }, Below::Liquid, same);
    assert!(hover == 0 && water >= 3 && climb == 0, "{hover} {water} {climb}");
    let [hover, water, climb] = flies(0.0, |t| 64.0 + 0.2 * f64::from(t), Below::Nothing, same);
    assert!(hover == 0 && water == 0 && climb >= 3, "{hover} {water} {climb}");

    // Nobody who falls, jumps, glides, or whom something carries.
    let clean = |what: &str, found: [i32; 3]| assert_eq!(found, [0; 3], "{what}");
    let thrown = |up: f64, drag: f64, pull: f64| {
        move |t: i32| {
            let (mut y, mut speed) = (64.0, up);
            for _ in 0..t {
                y += speed;
                speed = (speed - pull) * drag;
            }
            y
        }
    };
    clean("a long fall", flies(0.3, |t| thrown(0.42, 0.98, 0.08)(t) + 200.0, Below::Nothing, same));
    clean("thrown up by a wind charge", flies(0.3, thrown(1.6, 0.98, 0.08), Below::Nothing, same));
    clean("a slow fall", flies(0.3, |t| thrown(0.42, 0.98, 0.01)(t) + 200.0, Below::Nothing, same));
    clean("a jump over water", flies(0.3, |t| thrown(0.42, 0.98, 0.08)(t % 12), Below::Liquid, same));
    clean("on a boat", flies(0.1, |_| 65.34, Below::Liquid, same));
    clean("a connection that hangs", flies(0.0, |_| 66.0, Below::Nothing, same));
    clean("a bridge", flies(0.3, |_| 66.0, Below::Something, same));
    clean("creative mode", flies(0.3, |_| 66.0, Below::Nothing, |_, _, b| b.may_fly = true));
    // (240 ticks in all, of which the last 140 in the air.)
    clean(
        "the end of it",
        flies(0.3, |t| 66.0 - 0.6 * f64::from((t - 100).max(0)), Below::Nothing, |t, _, b| b.may_fly = t < 90),
    );
    clean("an elytra", flies(0.3, |_| 66.0, Below::Nothing, |_, _, b| b.launched = true));
    clean("a ladder", flies(0.0, |t| 64.0 + 0.12 * f64::from(t), Below::Nothing, |_, f, _| f.on_ladder = true));
    clean("levitation", flies(0.0, |t| 64.0 + 0.1 * f64::from(t), Below::Nothing, |_, f, _| f.potion_particles = true));
    clean("swimming", flies(0.2, |_| 64.9, Below::Liquid, |t, f, _| f.in_water = t % 5 == 0));
}

/// Somebody hits with a mace every two seconds, four blocks away, and looks this far past the target (degrees) in the n-th fall, so many ticks
/// after the hit. The mace is in the hand for the hit only. Vigil sees one tick of so many.
fn smashes(times: i32, combat: Combat, sees_one_in: i64, past: &impl Fn(i32, i32) -> f32) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat });
    observer(&mut w);
    w.sees_one_in = sees_one_in;
    let (who, other) = (w.add(Sim::new(2, "Smasher")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 4.0));
    w[who].f.pitch = 10.0;
    for n in 0..times {
        for t in 0..40 {
            let since = t - 15;
            w[who].f.yaw = past(n, since);
            w[who].f.held_item = if since == 0 { body::MACE } else { 276 };
            w[other].f.hurt_time = if (0..10).contains(&since) { 10 - since } else { 0 };
            let hurt_by = if (0..3).contains(&since) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            let hit = Body { hurt_by, smashed: hurt_by != HurtBy::Unsaid, ..body::of_1_8_9(&w[other].f) };
            w.engine.set_bodies(vec![(3, hit)]);
            w.frame();
        }
    }
    w.evidence(who, "automace")
}

#[test]
fn automace() {
    let modern = Combat::Modern;
    // Software: the view stands still and is on the target in one turn, right before the hit. Not at every one, as measured.
    let jumps = |n: i32, since: i32| if since < -2 && n % 3 != 1 { 40.0 } else { 0.0 };
    assert!(smashes(18, modern, 1, &jumps) >= 5);
    assert_eq!(smashes(4, modern, 1, &jumps), 0, "too few to say anything");
    assert_eq!(smashes(18, Combat::OneEight, 1, &jumps), 0, "there are no maces there");
    // The hit is told of at once, the turn before it a little later.
    let late = |_: i32, since: i32| if since < 2 { 40.0 } else { 0.0 };
    assert!(smashes(18, modern, 1, &late) >= 5);
    // By hand: in small steps, or early on the way down; and now and then in one. That the mace is there only for the hit says nothing.
    let follows = |n: i32, since: i32| (-6 * (since + 1)).clamp(0, 30 + n) as f32;
    assert_eq!(smashes(24, modern, 1, &follows), 0);
    assert_eq!(smashes(24, modern, 1, &|_, since| if since < -8 { 40.0 } else { 0.0 }), 0);
    assert_eq!(smashes(24, modern, 1, &|n, since| if n % 9 == 0 { jumps(0, since) } else { follows(n, since) }), 0);
    // A jump that ends beside the target aims at nobody.
    assert_eq!(smashes(24, modern, 1, &|_, since| if since < -2 { 60.0 } else { 25.0 }), 0);
    // Nobody is accused of what Vigil did not see itself.
    assert_eq!(smashes(24, modern, 2, &jumps), 0);
}

/// Somebody has a wind charge in the hand and takes this instead for so many ticks each time, swinging as they do.
fn lunges(with: i32, each: &[i64], swings: bool) -> i32 {
    lunges_of(false, with, each, swings)
}

fn lunges_of(oneself: bool, with: i32, each: &[i64], swings: bool) -> i32 {
    swaps("lungeswap", oneself, with, each, swings, usize::MAX)
}

/// The same with a new world after so many of them, in which everybody is again.
fn swaps(check: &str, oneself: bool, with: i32, each: &[i64], swings: bool, a_match: usize) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    let who = if oneself { observer(&mut w) } else { w.add(Sim::new(2, "Swapper")) };
    if !oneself {
        observer(&mut w);
    }
    for (n, ticks) in each.iter().enumerate() {
        w.world_changed = n > 0 && n % a_match == 0;
        for (held, ticks, swing) in [(332, 20, false), (with, *ticks, swings), (332, 5, swings && oneself)] {
            for tick in 0..ticks {
                w[who].f.held_item = held;
                // (One's own swing begins the tick after what it was made with.)
                w[who].f.swing_in_progress = swing && !(oneself && held == with && tick == 0);
                w.frame();
            }
        }
    }
    w.evidence(who, check)
}

#[test]
fn a_mace_for_equally_long() {
    use body::MACE;
    let times = |each: &[i64]| swaps("automace", false, MACE, each, true, usize::MAX);
    // Somebody fights by hand with every trick (measured), then the same person with software.
    let person = [
        7, 14, 8, 9, 10, 1, 9, 8, 8, 11, 8, 9, 10, 11, 7, 7, 8, 10, 7, 8, 10, 5, 6, 7, 8, 8, 4, 5, 7, 7, 3, 4, 8, 8,
        12, 7, 6, 5, 5, 8, 5, 7, 10, 6, 6, 7, 3,
    ];
    let software =
        [5, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2, 3, 3, 3, 3, 3];
    assert_eq!(times(&person), 0);
    assert!(times(&software) >= 4);
    assert_eq!(times(&software[..9]), 0, "too few to say anything");
    // A quick hand, however quick; one that is quick to the tick for a while; and one that fights with the mace.
    let quick: Vec<i64> = (0..80).map(|n| [2, 3, 2, 1, 3, 2, 4, 2, 3, 3][n % 10]).collect();
    assert_eq!(times(&quick), 0);
    assert_eq!(times(&[1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1]), 0);
    assert!(times(&[1; 30]) >= 3, "nobody's hand is as even as that, however quick");
    assert_eq!(times(&[8; 40]), 0);
    assert_eq!(swaps("automace", false, MACE, &software, false, usize::MAX), 0, "it hits nobody");
    // In short matches one after the other; one's own hand as well.
    for oneself in [false, true] {
        assert!(swaps("automace", oneself, MACE, &software, true, 3) >= 4, "{oneself}");
        assert_eq!(swaps("automace", oneself, MACE, &person, true, 3), 0, "{oneself}");
    }
    assert!(swaps("lungeswap", false, body::SPEAR, &[1; 30], true, 3) >= 3);
}

/// One's own mace on a server that does not tell the ping: the news of the hit comes this many ticks after it, the turn is right before it.
fn own_smashes(late: i32, turns: bool) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    let who = observer(&mut w);
    let other = w.add(Sim::new(3, "Target"));
    w[other].set_pos(v3(0.0, 64.0, 4.0));
    w[who].set_pos(v3(0.0, 64.0, 0.0));
    w[who].f.pitch = 10.0;
    w[who].f.ping_ms = -1;
    for n in 0..18 {
        for t in 0..40 {
            let (hit, news) = (t - 15, t - 15 - late);
            // (In steps it is on the target long before.)
            w[who].f.yaw =
                if turns { if hit < -1 { 40.0 } else { 0.0 } } else { (-6 * (hit + 1)).clamp(0, 30 + n) as f32 };
            w[who].f.held_item = if (0..2).contains(&hit) { body::MACE } else { 276 };
            w[other].f.hurt_time = if (0..10).contains(&news) { 10 - news } else { 0 };
            let hurt_by = if (0..3).contains(&news) { HurtBy::Melee(1) } else { HurtBy::Unsaid };
            let hurt = Body { hurt_by, smashed: hurt_by != HurtBy::Unsaid, ..body::of_1_8_9(&w[other].f) };
            w.engine.set_bodies(vec![(3, hurt)]);
            w.frame();
        }
    }
    w.indicator_count(who, "automace", "jump")
}

#[test]
fn automace_without_a_ping() {
    for late in [0, 2, 4, 6] {
        assert!(own_smashes(late, true) >= 5, "{late}");
        assert_eq!(own_smashes(late, false), 0, "{late}");
    }
}

/// Bounces across the world with a mace or wind charges: up at `up` blocks a tick and forward at `ahead`, every so many ticks.
fn thrown_about(up: f64, ahead: f64, every: i32) -> i32 {
    beside_a_mace(up, ahead, every, 0)
}

/// The same, beside somebody who strikes from the air with this in the hand each time.
fn beside_a_mace(up: f64, ahead: f64, every: i32, held: i32) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Bouncer"));
    let other = w.add(Sim::new(3, "Smasher"));
    let (mut x, mut y, mut vy) = (0.0, 64.0, 0.0);
    for t in 0..900 {
        if y <= 64.0 && t % every == 0 {
            vy = up;
        }
        y = f64::max(64.0, y + vy);
        let ground = y <= 64.0;
        vy = if ground { 0.0 } else { (vy - 0.08) * 0.98 };
        x = (x + if ground { 0.0 } else { ahead }) % 40.0;
        w[who].set_pos(v3(x, y, 6.0));
        w[who].f.on_ground = ground;
        w[other].set_pos(v3(x, 66.0, 8.0));
        (w[other].f.on_ground, w[other].f.held_item) = (false, held);
        w[other].tick_animations();
        if t % every == 0 && held != 0 {
            w[other].swing();
        }
        w.frame();
    }
    w.evidence(who, "speed") + w.evidence(who, "bhop")
}

#[test]
fn a_wind_charge_is_neither_speed_nor_bhop() {
    assert_eq!(thrown_about(1.2, 0.6, 30), 0);
    assert!(thrown_about(0.42, 0.6, 12) > 3, "with a jump it is");
    assert_eq!(beside_a_mace(0.42, 0.6, 12, 285), 0, "a mace beside them lifts them no higher than a jump");
    assert!(beside_a_mace(0.42, 0.6, 12, 276) > 3, "a sword does not");
}

#[test]
fn spears_for_equally_long() {
    use body::{MACE, SPEAR};
    // Software: one tick, nearly every time.
    let software: Vec<i64> = (0..30).map(|n| if n % 7 == 3 { 2 } else { 1 }).collect();
    assert!(lunges(SPEAR, &software, true) >= 3);
    assert_eq!(lunges(SPEAR, &software[..6], true), 0, "too few to say anything");
    // By hand: quick, but not always equally quick; or evenly, but for longer.
    let person: Vec<i64> = [2, 3, 1, 4, 2, 3, 5, 2, 7, 3, 1, 2].iter().copied().cycle().take(60).collect();
    assert_eq!(lunges(SPEAR, &person, true), 0);
    assert_eq!(lunges(SPEAR, &[9; 30], true), 0);
    // Practiced players hold it for the same few ticks very often. (Three here: whoever swings at once and is done after two is another rule's.)
    let practiced: Vec<i64> = (0..60).map(|n| if n % 12 < 9 { 3 } else { 4 + n % 3 }).collect();
    assert_eq!(lunges(SPEAR, &practiced, true), 0);
    assert_eq!(lunges(SPEAR, &[[3; 12].as_slice(), &[4, 5, 6, 4, 5]].concat(), true), 0);
    assert!(lunges(SPEAR, &[3; 40], true) >= 3);
    // Scrolled past, without a lunge; and a mace that is there only for the hit is a good way to fight.
    assert_eq!(lunges(SPEAR, &software, false), 0);
    assert_eq!(lunges(MACE, &software, true), 0);
    // One's own hand is judged like everybody's. (Recorded with a cheat client: one tick at 80 of 80 lunges.)
    assert!(lunges_of(true, SPEAR, &[1; 30], true) >= 3);
    assert_eq!(lunges_of(true, SPEAR, &person, true), 0);
}

/// Between their lunges they keep the spear for longer and go on to the mace: that says nothing about the others, which software did. (As recorded.)
#[test]
fn spears_that_stay_out_do_not_hide_the_others() {
    use body::{MACE, SPEAR, WIND_CHARGE};
    let found = |quick: &[i64]| {
        let mut w = World::with(Engine::of(Game::V26_4_1));
        w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
        let who = w.add(Sim::new(2, "Swapper"));
        observer(&mut w);
        for (n, ticks) in quick.iter().enumerate() {
            let slow = [(SPEAR, 12 + n as i64 % 7, true), (MACE, 9, false), (WIND_CHARGE, 9, false)];
            let quick = [(WIND_CHARGE, 9, false), (SPEAR, *ticks, true), (WIND_CHARGE, 9, false)];
            for (held, ticks, swings) in quick.iter().chain(&slow) {
                for tick in 0..*ticks {
                    w[who].f.held_item = *held;
                    w[who].f.swing_in_progress = *swings && (*ticks == 1 || tick > 0);
                    w.frame();
                }
            }
        }
        (w.indicator_count(who, "lungeswap", "alike"), w.detections(who, "lungeswap"))
    };
    let (seen, alerts) = found(&[1; 14]);
    assert!(seen >= 3 && alerts >= 1, "{seen} {alerts}");
    let by_hand: Vec<i64> = [2, 3, 1, 2, 4, 2, 1, 3, 2].repeat(5);
    assert_eq!(found(&by_hand), (0, 0));
}

/// Somebody who hits a player beside them with this in the hand, after these pauses.
fn hits_after(held: i32, combat: Combat, beside: f64, pauses: &[i32]) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat });
    observer(&mut w);
    let (who, other) = (w.add(Sim::new(2, "Hitter")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, beside));
    w[who].f.held_item = held;
    for pause in pauses {
        w[who].swing();
        for _ in 0..*pause {
            w[who].tick_animations();
            w.frame();
        }
    }
    w.evidence(who, "triggerbot")
}

#[test]
fn hits_in_the_rhythm_of_a_machine() {
    const SWORD: i32 = 276;
    let hits = |pauses: &[i32]| hits_after(SWORD, Combat::Modern, 2.5, pauses);
    // A cheat client: 13 ticks at 46 of 46; and as another player may see it, with a tick more or less now and then.
    assert!(hits(&[13; 40]) >= 3);
    let relayed: Vec<i32> = (0..60).map(|n| if n % 9 == 4 { 12 } else { 13 }).collect();
    assert!(hits(&relayed) >= 3);
    assert_eq!(hits(&[13; 12]), 0, "too few to say anything");
    // As soon as the weapon has recovered, seen through a connection: never a tick more beside it.
    let near: Vec<i32> = [13, 13, 14, 13, 12, 13, 14, 12].repeat(9);
    assert!(hits(&near) >= 3);
    // Players: about as soon as the sword is ready; the pauses of the most even one that was recorded.
    let person: Vec<i32> = [12, 13, 12, 14, 12, 15, 13, 12, 11, 13, 12, 17, 12, 14].repeat(8);
    assert_eq!(hits(&person), 0);
    // Clicking as fast as it goes, with nobody near, with a tool, or where nobody waits for a weapon.
    assert_eq!(hits(&[7; 60]), 0);
    assert_eq!(hits_after(SWORD, Combat::Modern, 9.0, &[13; 40]), 0);
    assert_eq!(hits_after(278, Combat::Modern, 2.5, &[13; 40]), 0);
    assert_eq!(hits_after(SWORD, Combat::OneEight, 2.5, &[13; 40]), 0);
}

/// Somebody who catches pearls: with this in the hand before and after, the pearl and the wind charge for so many ticks each.
fn catches(oneself: bool, with: i32, each: &[(i64, i64)]) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    let who = if oneself { observer(&mut w) } else { w.add(Sim::new(2, "Catcher")) };
    if !oneself {
        observer(&mut w);
    }
    for (pearl, charge) in each {
        for (held, ticks) in [(with, 30), (368, *pearl), (332, *charge), (with, 1)] {
            for _ in 0..ticks {
                w[who].f.held_item = held;
                w.frame();
            }
        }
    }
    w.evidence(who, "autopearlcatch")
}

#[test]
fn pearls_caught_within_a_tick() {
    const SWORD: i32 = 276;
    const CHARGE: i32 = 332;
    for oneself in [false, true] {
        // A cheat client at once, with a wait before the wind charge, and with the wind charge in the hand all along.
        assert!(catches(oneself, SWORD, &[(1, 1); 12]) >= 3);
        assert!(catches(oneself, SWORD, &[(5, 1), (4, 1), (5, 2), (6, 1)].repeat(4)) >= 3);
        assert!(catches(oneself, CHARGE, &[(1, 0); 12]) >= 3);
        assert_eq!(catches(oneself, SWORD, &[(1, 1); 4]), 0, "too few to say anything");
        // By hand: fast, now and then that fast, or with the wind charge kept.
        let person = [(3, 4), (2, 3), (1, 5), (4, 2), (3, 3), (5, 1), (2, 6), (3, 2)].repeat(6);
        assert_eq!(catches(oneself, SWORD, &person), 0);
        assert_eq!(catches(oneself, CHARGE, &[(3, 0), (4, 0), (1, 0), (3, 0), (5, 0)].repeat(8)), 0);
    }
    // Any other thing that is there for a tick is none of this check's business.
    assert_eq!(catches(false, SWORD, &[(1, 0); 12]), 0);
}

/// Somebody with a sword takes another's shield down with an axe, which is in the hand from the tick before on, for so many ticks.
fn shields(held: &[i32], back: i32, shape: &impl Fn(i32, &mut PlayerFrame, &mut PlayerFrame)) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let (who, other) = (w.add(Sim::new(2, "Breaker")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 2.5));
    w[other].f.yaw = 180.0;
    for held in held {
        for t in -60..50 {
            let (mut a, mut b) = (w[who].f.clone(), w[other].f.clone());
            a.held_item = match t {
                _ if t < -1 => 276,
                _ if t < held - 1 => body::AXE,
                _ => back,
            };
            b.blocking = t < 0;
            shape(t, &mut a, &mut b);
            (w[who].f, w[other].f) = (a, b);
            w.frame();
        }
    }
    w.evidence(who, "shieldbreaker")
}

#[test]
fn an_axe_for_equally_long_at_every_shield() {
    let same = |_: i32, _: &mut PlayerFrame, _: &mut PlayerFrame| {};
    // Software: two ticks, every time, or nearly.
    assert_eq!(shields(&[2; 7], 276, &same), 0, "too few to say anything");
    assert_eq!(shields(&[2; 14], 276, &same), 3);
    assert_eq!(shields(&[3, 2, 2, 2, 2, 2, 2, 2, 2, 2], 276, &same), 1);
    // A quick hand (played with the times of one), and one that is quicker than any that was measured: neither says anything.
    assert_eq!(shields(&[7, 5, 5, 4, 6, 5, 4, 5, 3, 5, 4, 5, 2, 4, 3, 6], 276, &same), 0);
    assert_eq!(shields(&[2, 1, 2, 3, 1, 2, 2, 1, 3, 2, 1, 2, 4, 2, 1, 2, 3, 1], 276, &same), 0);
    // No shield was up, or it was not against them; or a mace followed, which is AutoMace.
    assert_eq!(shields(&[2; 12], 276, &|_, _, b| b.blocking = false), 0);
    assert_eq!(shields(&[2; 12], 276, &|_, _, b| b.yaw = 0.0), 0);
    assert_eq!(shields(&[2; 12], body::MACE, &same), 0);
}

/// Somebody throws potions. Of each: for how many ticks it is in the hand for all to see, and how many ticks later the sword is back (0: the
/// next potion follows from the empty hand).
fn potions(throws: &[(i32, i32)]) -> i32 {
    let mut w = World::with(Engine::of(Game::V1_8_9));
    observer(&mut w);
    let who = w.add(Sim::new(2, "Thrower"));
    for (seen, back) in throws {
        for t in -20..if *back == 0 { 3 } else { 20 } {
            if *back != 0 || t >= -seen {
                w[who].f.held_item = match t {
                    _ if t < -seen || (t >= *back && *back != 0) => 276,
                    _ if t < 0 => body::POTION,
                    _ => body::NOTHING,
                };
            }
            if t == 0 {
                w.engine.set_bodies(vec![(2, Body { threw: true, ..body::of_1_8_9(&w[who].f) })]);
            }
            if *back != 0 || t >= -seen {
                w.frame();
            }
        }
    }
    w.evidence(who, "throwpot")
}

#[test]
fn potions_that_nobody_sees_in_the_hand() {
    // Software, with a second one now and then: nobody ever sees the potion.
    assert_eq!(potions(&[(0, 3); 11]), 0, "too few to say anything");
    assert_eq!(potions(&[(0, 3); 20]), 3);
    // (As in a recording of one.)
    let one = [(0, 3), (0, 0), (0, 3), (0, 3), (0, 3), (0, 3), (0, 3), (0, 2), (0, 3), (0, 0), (0, 3), (0, 3)];
    assert_eq!(potions(&one.repeat(3)), 6);
    // By hand: normally, fast, and faster than any that was measured.
    let hand = [(1, 4), (1, 3), (2, 3), (1, 5), (1, 2), (3, 4)];
    assert_eq!(potions(&hand.repeat(5)), 0);
    let fast = [(0, 3), (1, 2), (0, 2), (0, 3), (0, 4), (1, 3), (0, 2), (0, 3), (0, 2), (1, 2)];
    assert_eq!(potions(&fast.repeat(4)), 0);
    // Hardly ever seen in the hand, but the sword is back as unevenly as with a hand (as in a recording of one).
    let uneven = [(0, 2), (0, 3), (0, 3), (0, 2), (0, 3), (0, 3), (0, 4), (0, 3), (0, 2)];
    assert_eq!(potions(&uneven.repeat(5)), 0);
    // One of twelve was seen.
    let mut one = vec![(0, 3); 22];
    (one[5], one[15]) = ((1, 3), (1, 3));
    assert_eq!(potions(&one), 0);
}

/// Somebody takes another's shield down with an axe and hurts them with a mace so many ticks later, each time as `after` says. The game says
/// nothing of that hit; the victim's health falls. `shape` changes what is seen: the ticks since the shield went down, attacker, victim.
fn stun_slams(after: &[i32], sees_one_in: i64, shape: &impl Fn(i32, &mut PlayerFrame, &mut PlayerFrame)) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    w.sees_one_in = sees_one_in;
    let (who, other) = (w.add(Sim::new(2, "Smasher")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 2.5));
    for after in after {
        for t in 0..60 {
            let since = t - 30;
            let (mut a, mut b) = (w[who].f.clone(), w[other].f.clone());
            a.held_item = if (*after..after + 12).contains(&since) { body::MACE } else { body::AXE };
            b.blocking = (-20..0).contains(&since);
            b.yaw = 180.0;
            b.health = if since >= *after { 12.0 } else { 20.0 };
            shape(since, &mut a, &mut b);
            (w[who].f, w[other].f) = (a, b);
            w.frame();
        }
    }
    w.indicator_count(who, "automace", "stun")
}

#[test]
fn stun_slam() {
    let nothing = |_: i32, _: &mut PlayerFrame, _: &mut PlayerFrame| {};
    // Software: within the tick of the axe, or the next one.
    assert_eq!(stun_slams(&[0; 6], 1, &nothing), 4, "each one from the third on");
    // A quick hand has the mace there in the next tick now and then, or a few times in a row, but not always.
    assert_eq!(stun_slams(&[1; 7], 1, &nothing), 0);
    assert_eq!(stun_slams(&[1, 1, 1, 3, 1, 1, 1, 3, 1, 1], 1, &nothing), 0);
    assert_eq!(stun_slams(&[1; 10], 1, &nothing), 3);
    // By hand, and a slow connection now and then.
    assert_eq!(stun_slams(&[2; 6], 1, &nothing), 0);
    assert_eq!(stun_slams(&[3, 0, 4, 2, 1, 5], 1, &nothing), 0);
    // The shield did not stand between them, or was only being raised.
    assert_eq!(stun_slams(&[0; 6], 1, &|_, _, b| b.yaw = 0.0), 0, "they looked away");
    assert_eq!(stun_slams(&[0; 6], 1, &|since, _, b| b.blocking &= since > -2), 0);
    assert_eq!(stun_slams(&[0; 6], 1, &|_, _, b| b.pos[2] = 9.0), 0, "far away");
    // Somebody else's axe, or somebody else's blow; or nobody was hurt; or the server hides everybody's health.
    assert_eq!(stun_slams(&[0; 6], 1, &|_, a, _| a.held_item = body::MACE), 0);
    assert_eq!(stun_slams(&[0; 6], 1, &|_, a, _| a.held_item = body::AXE), 0);
    assert_eq!(stun_slams(&[0; 6], 1, &|_, _, b| b.health = 20.0), 0);
    assert_eq!(stun_slams(&[0; 6], 1, &|_, _, b| b.health = -1.0), 0);
    // Nobody is accused of what Vigil did not see itself.
    assert_eq!(stun_slams(&[0; 6], 2, &nothing), 0);
}

/// Somebody takes an axe and then a mace, each for so many ticks, and has the former item back. Once a minute, as in a real fight. What is said of
/// it, and how many alerts there are.
fn chains(oneself: bool, times: &[(i32, i32)]) -> (i32, i32) {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    let who = if oneself {
        observer(&mut w)
    } else {
        observer(&mut w);
        w.add(Sim::new(2, "Smasher"))
    };
    for (axe, mace) in times {
        for t in 0..1200 {
            let f = &mut w[who].f;
            f.held_item = match t - 600 {
                n if (0..*axe).contains(&n) => body::AXE,
                n if (*axe..axe + mace).contains(&n) => body::MACE,
                _ => body::WIND_CHARGE,
            };
            f.swing_in_progress = (600..606).contains(&t);
            w.frame();
        }
    }
    (w.indicator_count(who, "automace", "chain"), w.detections(who, "automace"))
}

#[test]
fn an_axe_and_a_mace_for_equally_long() {
    // Software, once a minute: it is said from the sixth on, and there is an alert soon after.
    for oneself in [false, true] {
        assert_eq!(chains(oneself, &[(1, 3); 5]).0, 0, "too few to say anything");
        let (said, alerts) = chains(oneself, &[(1, 3); 10]);
        assert_eq!(said, 5);
        assert!(alerts > 0);
    }
    assert!(chains(false, &[(1, 1); 12]).0 >= 3);
    // A very quick hand (as in a recording of one), and the same for longer.
    let quick = [(1, 1), (1, 1), (1, 1), (3, 1), (1, 4)];
    assert_eq!(chains(false, &quick.repeat(5)).0, 0);
    // A hand that takes its time, however evenly.
    assert_eq!(chains(false, &[(6, 3); 14]).0, 0);
}

/// The alert says what players call it, and why; one for something else of the same check does not.
#[test]
fn an_alert_for_stun_slams_says_so() {
    let titles = |times: &[(i32, i32)]| {
        let mut all = Vec::new();
        let mut w = World::with(Engine::of(Game::V26_4_1));
        w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
        observer(&mut w);
        let who = w.add(Sim::new(2, "Smasher"));
        for (axe, mace) in times {
            for t in 0..400 {
                w[who].f.held_item = match t - 200 {
                    n if (0..*axe).contains(&n) => body::AXE,
                    n if (*axe..axe + mace).contains(&n) => body::MACE,
                    _ => body::WIND_CHARGE,
                };
                w[who].f.swing_in_progress = (200..206).contains(&t);
                w.frame();
            }
        }
        for a in w.engine.alerts() {
            all.push((
                String::from_utf8_lossy(&a.title).into_owned(),
                String::from_utf8_lossy(&a.summary).into_owned(),
            ));
        }
        let told = w.rec(who).expect("seen").detections.iter().map(|d| String::from_utf8_lossy(d.title()).into_owned());
        assert_eq!(told.collect::<Vec<_>>(), all.iter().map(|a| a.0.clone()).collect::<Vec<_>>());
        all
    };
    let slams = titles(&[(1, 3); 24]);
    assert!(!slams.is_empty());
    for (title, why) in slams {
        assert_eq!(title, "AutoMace (StunSlam)");
        assert_eq!(why, "Axe for 50 ms, then the mace for 150 ms, again and again");
    }
    let maces = titles(&[(0, 3); 34]);
    assert!(!maces.is_empty() && maces.iter().all(|a| a.0 == "AutoMace"), "{maces:?}");
}

/// Between two matches is a lobby full of others, and nobody knows anything of them: what is known of somebody is still there after it.
#[test]
fn a_full_lobby_does_not_make_vigil_forget() {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    let who = observer(&mut w);
    let mut crowd: Vec<Sim> = (0..200).map(|n| Sim::new(100 + n, &format!("Lobby{n}"))).collect();
    for a_match in 0..8 {
        for lobby in [true, false] {
            w.world_changed = a_match > 0 || !lobby;
            // (They are in the lobby only.)
            if lobby {
                w.sims.append(&mut crowd);
            } else {
                crowd = w.sims.split_off(1);
            }
            for t in 0..40 {
                w[who].f.held_item = match t - 20 {
                    0 if !lobby => body::AXE,
                    1..=3 if !lobby => body::MACE,
                    _ => body::WIND_CHARGE,
                };
                w[who].f.swing_in_progress = (20..26).contains(&t);
                w.frame();
            }
        }
    }
    assert_eq!(w.indicator_count(who, "automace", "chain"), 3);
}

/// Nor does a new number for the same player, with no new world.
#[test]
fn a_player_who_comes_back_with_another_number_is_the_same() {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Smasher"));
    for n in 0..8 {
        w[who].f.entity_id = 2 + n / 3;
        for t in 0..40 {
            w[who].f.held_item = match t - 20 {
                0 => body::AXE,
                1..=3 => body::MACE,
                _ => body::WIND_CHARGE,
            };
            w[who].f.swing_in_progress = (20..26).contains(&t);
            w.frame();
        }
    }
    assert_eq!(w.indicator_count(who, "automace", "chain"), 3);
}

/// What the own hands do is seen at once, what the server says of it only later.
#[test]
fn an_own_stun_slam_whose_news_come_late() {
    let slams = |late: i32, ping: i32| {
        let mut w = World::with(Engine::of(Game::V26_4_1));
        w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
        let who = observer(&mut w);
        let other = w.add(Sim::new(3, "Target"));
        w[other].set_pos(v3(0.0, 64.0, 2.5));
        w[who].set_pos(v3(0.0, 64.0, 0.0));
        w[who].f.ping_ms = ping;
        for _ in 0..10 {
            for t in 0..60 {
                let since = t - 30;
                w[who].f.held_item = match since {
                    -1 => body::AXE,
                    0..=2 => body::MACE,
                    _ => body::WIND_CHARGE,
                };
                let b = &mut w[other].f;
                b.blocking = (-20..late).contains(&since);
                b.yaw = 180.0;
                b.health = if since > late { 12.0 } else { 20.0 };
                w.frame();
            }
        }
        w.indicator_count(who, "automace", "stun")
    };
    assert_eq!(slams(0, 0), 3);
    assert_eq!(slams(2, 110), 3);
    assert_eq!(slams(3, -1), 3, "the server does not tell the ping");
    assert_eq!(slams(6, 50), 0, "somebody else's");
}

/// Somebody runs on the ground at 0.28 blocks a tick, looking down, and a hand with a block swings every 7 ticks. What is below them is as
/// `below(tick)` says. How often that was a fast bridge, and how often there was an alert.
fn places_on_the_run(game: Game, below: fn(i32) -> Below) -> (i32, i32) {
    let mut w = World::with(Engine::of(game));
    w.engine.set_rules(Rules { game, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Builder"));
    w[who].f.held_item = 35;
    for t in 0..400 {
        let one = &mut w[who];
        if t >= 100 && t % 7 == 0 {
            one.swing();
        }
        one.tick_animations();
        one.set_pos(v3(0.5, 64.0, 0.28 * f64::from(t)));
        one.f.on_ground = true;
        one.f.pitch = 70.0;
        if game != Game::V1_8_9 {
            w.engine.set_bodies(vec![(2, Body { below: below(t), ..body::of_1_8_9(&w[who].f) })]);
        }
        w.frame();
    }
    (w.indicator_count(who, "flatscaff", "fast_bridge"), w.detections(who, "flatscaff"))
}

/// Filling a layer of a beacon's base, or laying a floor, looks like a fast bridge in everything but what is under it.
#[test]
fn a_bridge_is_over_nothing() {
    for game in [Game::V1_21_11, Game::V26_4_1] {
        let (found, alerts) = places_on_the_run(game, |_| Below::NewBridge);
        assert!(found >= 8 && alerts > 0, "{game:?}: {found} {alerts}");
        // Now and then others see them beside it, or on a block that was there.
        let (found, alerts) = places_on_the_run(game, |t| if t % 7 < 2 { Below::Nothing } else { Below::NewBridge });
        assert!(found >= 8 && alerts > 0, "{game:?}: {found} {alerts}");
        assert_eq!(places_on_the_run(game, |_| Below::Something), (0, 0), "a floor");
        let a_gap = |t: i32| if t % 40 < 7 { Below::NewBridge } else { Below::Something };
        assert_eq!(places_on_the_run(game, a_gap), (0, 0), "two blocks over a gap in it");
    }
    assert!(places_on_the_run(Game::V1_8_9, |_| Below::Something).1 > 0, "1.8.9 does not tell what is under them");
}

/// Somebody breaks one block after another, each within six ticks, turned this far away from it. `block` changes what is shown of each tick.
fn breaks(turned: f32, block: &impl Fn(i32, i32, &mut Mining, &mut PlayerFrame)) -> [i32; 2] {
    breaks_in(6, turned, block)
}

fn breaks_in(ticks: i32, turned: f32, block: &impl Fn(i32, i32, &mut Mining, &mut PlayerFrame)) -> [i32; 2] {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::OneEight });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Digger"));
    w[who].set_pos(v3(0.5, 64.0, 0.5));
    (w[who].f.yaw, w[who].f.pitch) = (turned, 35.0);
    (0..100).for_each(|_| w.frame());
    for n in 0..4 {
        for t in 0..40 {
            // Two blocks ahead (south) on the ground: 40 degrees below the eyes.
            let mut mining = Mining { at: [0, 64, 2], stage: (t * 10 / ticks).min(9) as u8, enclosed: false };
            (w[who].f.yaw, w[who].f.pitch) = (turned, 35.0);
            block(n, t, &mut mining, &mut w[who].f);
            let mining = (t < ticks).then_some(mining);
            w.engine.set_bodies(vec![(2, Body { mining, ..body::of_1_8_9(&w[who].f) })]);
            w.frame();
        }
    }
    ["elsewhere", "through"].map(|i| w.indicator_count(who, "nuker", i))
}

#[test]
fn nuker() {
    let nothing = |_: i32, _: i32, _: &mut Mining, _: &mut PlayerFrame| {};
    // By hand: looking at it, a little past it as others see it, or away as soon as it is broken.
    assert_eq!(breaks(0.0, &nothing), [0, 0]);
    assert_eq!(breaks(40.0, &nothing), [0, 0]);
    assert_eq!(breaks(180.0, &|_, t, _, f| f.yaw = if t < 4 { 0.0 } else { 180.0 }), [0, 0]);
    // Standing on it, whichever way they turn.
    assert_eq!(breaks(180.0, &|_, _, m, _| m.at = [0, 63, 0]), [0, 0], "at their feet, looking down");
    // Somebody covers it while it is being broken; the news travels a little.
    assert_eq!(breaks(0.0, &|_, t, m, _| m.enclosed = t >= 2), [0, 0]);
    // Software.
    assert_eq!(breaks(180.0, &nothing), [4, 0]);
    assert_eq!(breaks(90.0, &nothing), [4, 0]);
    assert_eq!(breaks(0.0, &|_, _, m, _| m.enclosed = true), [0, 4], "it looks at what it breaks, and nobody could");
    // One that stays as it is says nothing: somebody went away from it, and the game still shows it.
    assert_eq!(breaks(180.0, &|_, _, m, _| m.stage = 4), [0, 0]);
    // The server was told of the end too early and goes on alone, from the beginning, while they turn away or are far away.
    let again = |t: i32| if t < 16 { t / 4 } else { (t - 16).min(9) } as u8;
    let alone = |_: i32, t: i32, m: &mut Mining, f: &mut PlayerFrame| {
        (m.stage, f.yaw) = (again(t), if t < 8 { 0.0 } else { 180.0 });
    };
    assert_eq!(breaks_in(30, 180.0, &alone), [0, 0]);
    assert_eq!(breaks(180.0, &|_, _, m, _| m.at[2] = 20), [0, 0], "out of everybody's reach");
    // A connection that hangs: the block begins, is finished by the server alone, and they have turned to the next one, all at once. Others see
    // where they looked before it and after it.
    for leaps in 0..3 {
        let hangs = |_: i32, t: i32, m: &mut Mining, f: &mut PlayerFrame| {
            m.stage = [2, 4, 5, 6, 8, 9][t.min(5) as usize];
            f.yaw = if (leaps..20).contains(&t) { -130.0 } else { 130.0 };
        };
        assert_eq!(breaks(180.0, &hangs), [0, 0], "the turn comes {leaps} ticks later");
    }
    // Software whose owner looks around meanwhile, and one that turns far long after it began and again before the next one.
    assert_eq!(breaks_in(12, 180.0, &|_, t, _, f| f.yaw = 180.0 + 5.0 * t.min(40 - t) as f32), [4, 0]);
    assert_eq!(breaks_in(12, 180.0, &|_, t, _, f| f.yaw = if (5..30).contains(&t) { 250.0 } else { 180.0 }), [4, 0]);
    // Software that begins anew does not look at it either.
    assert_eq!(breaks_in(30, 180.0, &|_, t, m, _| m.stage = again(t)), [8, 0]);
}

/// Somebody hits another every two seconds and is `height(tick since the hit)` above the ground around it; a third player stands or hops beside
/// them in the same way as `other` says. Everybody whom somebody hits is hit critically, by `everybody` else as well.
fn critical_hits(height: fn(i32) -> f64, other: fn(i32) -> f64, marks: bool, sees_one_in: i64) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::OneEight });
    observer(&mut w);
    w.sees_one_in = sees_one_in;
    let (who, target) = (w.add(Sim::new(2, "Hitter")), w.add(Sim::new(3, "Target")));
    let beside = w.add(Sim::new(4, "Beside"));
    w[target].set_pos(v3(0.0, 64.0, 2.5));
    (0..100).for_each(|_| w.frame());
    for _ in 0..6 {
        for t in 0..40 {
            let since = t - 20;
            // (The server tells of others every second tick.)
            let told = since & !1;
            w[who].set_pos(v3(0.0, 64.0 + height(told), 0.0));
            w[beside].set_pos(v3(2.0, 64.0 + other(told), 2.5));
            w[target].f.hurt_time = if (0..10).contains(&since) { 10 - since } else { 0 };
            let hurt_by = if (0..3).contains(&since) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            let critical = marks && (0..3).contains(&since);
            w.engine.set_bodies(vec![(3, Body { hurt_by, critical, ..body::of_1_8_9(&w[target].f) })]);
            w.frame();
        }
    }
    w.evidence(who, "criticals")
}

#[test]
fn criticals() {
    let still = |_: i32| 0.0;
    // A jump, whose fall begins two ticks before the hit.
    let jump = |t: i32| {
        [0.42, 0.75, 1.0, 1.17, 1.25, 1.25, 1.18, 1.02, 0.79, 0.49, 0.12].get((t + 8) as usize).copied().unwrap_or(0.0)
    };
    // Off a low step, and hit in the first tick of the fall.
    let step = |t: i32| if t < 0 { 0.5 } else { 0.0 };
    // Under a block right above the head.
    let low = |t: i32| if (-2..0).contains(&t) { 0.12 } else { 0.0 };
    assert_eq!(critical_hits(still, still, true, 1), 6, "software");
    assert_eq!(critical_hits(|t| if t == 0 { 0.001 } else { 0.0 }, still, true, 1), 6, "a hop that nobody makes");
    for seen in [1, 2] {
        assert_eq!(critical_hits(jump, still, true, seen), 0);
        assert_eq!(critical_hits(step, still, true, seen), 0);
        assert_eq!(critical_hits(low, still, true, 1), 0);
        assert_eq!(critical_hits(still, still, false, seen), 0, "not critical");
        assert_eq!(critical_hits(still, jump, true, seen), 0, "it may have been the other one's");
    }
    assert_eq!(critical_hits(still, still, true, 4), 0, "not enough was seen");
}

/// Six times somebody runs in a circle with nobody near for a quarter of a minute, and then as long around an opponent; at the end once more
/// alone. `held` says whether their position is held back, by which of the times it is, whether they fight, and the tick; `all` whether everybody's is. With `rests` they really stand still meanwhile.
fn lags(held: impl Fn(i32, bool, i32) -> bool, all: bool, rests: bool, sees_one_in: i64) -> i32 {
    lags_among(2, held, all, rests, sees_one_in)
}

/// With so many players besides Vigil's own; it is the opponent itself with one.
fn lags_among(others: i32, held: impl Fn(i32, bool, i32) -> bool, all: bool, rests: bool, sees_one_in: i64) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::OneEight });
    let me = observer(&mut w);
    w.sees_one_in = sees_one_in;
    let who = w.add(Sim::new(2, "Runner"));
    let other = if others > 1 { w.add(Sim::new(3, "Opponent")) } else { me };
    for half in 0..13 {
        let fights = half % 2 == 1;
        let mut rested = 0;
        for t in 0..300 {
            let hold = held(half / 2, fights, t);
            rested += i32::from(hold && rests);
            let angle = |radius: f64| f64::from((t - rested) & !1) * 0.25 / radius;
            if !hold {
                let a = angle(4.0);
                w[who].set_pos(v3(4.0 * a.cos(), 64.0, 4.0 * a.sin()));
            }
            if !(hold && all) {
                let (a, far) = (angle(1.5), if fights { 0.0 } else { 30.0 });
                w[other].set_pos(v3(far + 1.5 * a.cos(), 64.0, 1.5 * a.sin()));
            }
            w.frame();
        }
    }
    w.evidence(who, "fakelag")
}

#[test]
fn fakelag() {
    let often = |t: i32| t % 25 < 7;
    for seen in [1, 2] {
        let found = lags(|_, fights, t| fights && often(t), false, false, seen);
        assert_eq!(found, 5, "every fight from the second on");
        let duel = |held: fn(i32, bool, i32) -> bool| lags_among(1, held, false, false, seen);
        assert_eq!(duel(|_, fights, t| fights && t % 25 < 7), 5, "nobody else is there");
        assert_eq!(duel(|_, _, t| t % 25 < 7), 0);
        assert_eq!(lags(|_, _, t| often(t), false, false, seen), 0, "a bad connection has it everywhere");
        assert_eq!(lags(|_, _, _| false, false, false, seen), 0);
        assert_eq!(lags(|_, fights, t| fights && t % 250 < 7, false, false, seen), 0, "now and then says nothing");
        assert_eq!(
            lags(|_, fights, t| fights && often(t), true, false, seen),
            0,
            "it was the server, or this computer"
        );
        assert_eq!(lags(|_, fights, t| fights && often(t), false, true, seen), 0, "they stop, and go on from there");
        // Too few in each fight to say anything, but it is like that in every one, and never elsewhere.
        assert_eq!(lags(|_, fights, t| fights && t % 75 < 7, false, false, seen), 4, "from the third fight on");
        assert_eq!(lags(|n, fights, t| fights && n % 2 == 0 && t % 75 < 7, false, false, seen), 0, "every other fight");
        assert_eq!(lags(|_, _, t| t % 75 < 7, false, false, seen), 0);
        // A connection that gets bad, during a fight or between two, and one that is bad for a while.
        assert_eq!(lags(|n, fights, t| (n > 2 || n == 2 && fights) && often(t), false, false, seen), 0);
        assert_eq!(lags(|n, _, t| n > 2 && often(t), false, false, seen), 0);
        assert_eq!(lags(|n, fights, t| (n == 1 && fights || n == 2 || n == 4) && often(t), false, false, seen), 0);
        assert_eq!(lags(|n, fights, t| n == 3 && fights && often(t), false, false, seen), 0, "one fight");
    }
}

/// Cut off for four seconds twice in a quarter of a minute.
#[test]
fn cut_off_for_long() {
    let long = |t: i32| (40..120).contains(&(t % 150));
    for seen in [1, 2] {
        assert_eq!(lags(|_, fights, t| fights && long(t), false, false, seen), 4, "from the third fight on");
        assert_eq!(lags(|_, _, t| long(t), false, false, seen), 0, "a connection breaks off everywhere");
        assert_eq!(lags(|_, fights, t| !fights && long(t), false, false, seen), 0);
        assert_eq!(lags(|_, fights, t| fights && long(t), true, false, seen), 0, "everybody's");
        assert_eq!(lags(|_, fights, t| fights && long(t), false, true, seen), 0, "they stop, and go on from there");
        assert_eq!(lags(|n, fights, t| n < 2 && fights && long(t), false, false, seen), 0, "two fights");
        assert_eq!(lags(|n, fights, t| (fights || n % 2 == 0) && long(t), false, false, seen), 0, "often alone too");
    }
}

/// Somebody blows up a crystal two blocks ahead every second, so many ticks after it was set down, turned this far away from it. `ping` says
/// what the server tells of their connection at each tick, `show` changes what others see. How often: not looked at, and before it was seen.
fn crystals(turned: f32, ticks: i32, ping: fn(i32) -> i32, show: &dyn Fn(i32, i32, &mut PlayerFrame)) -> [i32; 2] {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Bomber"));
    w[who].set_pos(v3(0.5, 64.0, 0.5));
    (w[who].f.yaw, w[who].f.pitch) = (turned, 20.0);
    for t in 0..800 {
        w[who].f.ping_ms = ping(t - 800);
        w.frame();
    }
    for n in 0..8 {
        for t in 0..20 {
            w[who].f.ping_ms = ping(n * 20 + t);
            (w[who].f.yaw, w[who].f.pitch) = (turned, 20.0);
            w[who].f.swing_in_progress = (10..16).contains(&t);
            w[who].f.swing_progress = if (10..16).contains(&t) { t - 10 } else { 0 };
            show(n, t, &mut w[who].f);
            let blew_up = (t == 11).then_some(Crystal { at: [0, 64, 3], ticks });
            w.engine.set_bodies(vec![(2, Body { blew_up, ..body::of_1_8_9(&w[who].f) })]);
            w.frame();
        }
    }
    ["elsewhere", "early"].map(|i| w.indicator_count(who, "crystalaura", i))
}

#[test]
fn crystalaura() {
    let same = |_: i32, _: i32, _: &mut PlayerFrame| {};
    // People: they look at it, or a little past it as others see it, or away as soon as it is gone.
    assert_eq!(crystals(0.0, 5, |_| 40, &same), [0, 0]);
    assert_eq!(crystals(45.0, 5, |_| 40, &same), [0, 0]);
    let turns = |_: i32, t: i32, f: &mut PlayerFrame| f.yaw = if t < 8 { 0.0 } else { 180.0 };
    assert_eq!(crystals(180.0, 5, |_| 40, &turns), [0, 0]);
    let now_and_then = |n: i32, _: i32, f: &mut PlayerFrame| f.yaw = if n % 3 == 0 { 180.0 } else { 0.0 };
    assert_eq!(crystals(0.0, 5, |_| 40, &now_and_then), [0, 0], "one of three");
    // As fast as their connection lets them, with the ticks that Vigil's own may take away or add.
    assert_eq!(crystals(0.0, 4, |_| 200, &same), [0, 0]);
    assert_eq!(crystals(0.0, 3, |_| 200, &same), [0, 0]);
    assert_eq!(crystals(0.0, 1, |_| 60, &same), [0, 0]);
    // The number of a connection that was bad for a while comes down slowly, and one that nobody knows says nothing.
    assert_eq!(crystals(0.0, 1, |t| if t < -300 { 50 } else { 400 }, &same), [0, 0]);
    assert_eq!(crystals(0.0, 1, |t| if t < 0 { -1 } else { 400 }, &same), [0, 0]);
    assert_eq!(crystals(0.0, 1, |_| -1, &same), [0, 0]);
    // Shot with an arrow: no hand swings, or it is far away.
    assert_eq!(crystals(180.0, 5, |_| 40, &|_, _, f| f.swing_in_progress = false), [0, 0]);
    assert_eq!(crystals(180.0, 5, |_| 40, &|_, _, f| f.pos = [0.5, 64.0, -6.0]), [0, 0]);
    // Software.
    assert_eq!(crystals(180.0, 5, |_| 40, &same), [5, 0], "each one from the fourth on");
    assert_eq!(crystals(0.0, 0, |_| 200, &same), [0, 5]);
    assert_eq!(crystals(90.0, 1, |_| 300, &same), [5, 5]);
}

/// Somebody blows up one crystal after the other: how long each is there, and how many ticks after the last it goes. How often it was found to be
/// too even.
fn rows_of_crystals(row: &[(i32, i32)]) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Bomber"));
    w[who].set_pos(v3(0.5, 64.0, 0.5));
    for _ in 0..100 {
        w.frame();
    }
    for &(ticks, after) in row {
        for t in 1..=after {
            let since = t - after + 2;
            (w[who].f.swing_in_progress, w[who].f.swing_progress) = (since >= 0, since.max(0));
            let blew_up = (t == after).then_some(Crystal { at: [0, 64, 3], ticks });
            w.engine.set_bodies(vec![(2, Body { blew_up, ..body::of_1_8_9(&w[who].f) })]);
            w.frame();
        }
    }
    w.indicator_count(who, "crystalaura", "rhythm")
}

#[test]
fn one_crystal_like_the_other() {
    assert!(rows_of_crystals(&[(3, 11); 20]) >= 1);
    // A practiced hand: nearly as fast, but now a tick sooner and now two later.
    let by_hand = [(3, 11), (4, 13), (3, 10), (5, 12), (3, 14), (4, 11), (3, 12), (6, 16), (4, 11), (3, 13)];
    assert_eq!(rows_of_crystals(&by_hand.repeat(4)), 0);
}

/// Somebody blows up crystals around them and turns to each. `aim` says how far up or down they look (degrees), by which crystal it is, and by what
/// would be exactly at the top of its block. How often that was too even.
fn crystals_around(aim: impl Fn(i32, f64) -> f64, turns: bool) -> i32 {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Bomber"));
    w[who].set_pos(v3(0.5, 64.0, 0.5));
    for _ in 0..100 {
        w.frame();
    }
    let around = [(3, 0), (0, 3), (-2, 2), (2, -2), (-3, 0), (2, 2), (0, -3), (-2, -2)];
    for n in 0..24 {
        let (x, z) = if turns { around[(n * 5 % 8) as usize] } else { (3, 0) };
        let (dx, dz) = (f64::from(x), f64::from(z));
        let exact = 0.62f64.atan2(dx.hypot(dz)).to_degrees();
        let steps = |a: f64| ((a * 256.0 / 360.0).floor() * 360.0 / 256.0) as f32;
        let after = 11 + n * 7 % 5;
        for t in 1..=after {
            let since = t - after + 2;
            (w[who].f.swing_in_progress, w[who].f.swing_progress) = (since >= 0, since.max(0));
            (w[who].f.yaw, w[who].f.pitch) = (steps((-dx).atan2(dz).to_degrees()), steps(aim(n, exact)));
            let blew_up = (t == after).then_some(Crystal { at: [x, 65, z], ticks: 3 + n % 3 });
            w.engine.set_bodies(vec![(2, Body { blew_up, ..body::of_1_8_9(&w[who].f) })]);
            w.frame();
        }
    }
    w.indicator_count(who, "crystalaura", "height")
}

#[test]
fn every_crystal_at_the_same_height() {
    assert_eq!(crystals_around(|_, exact| exact, true), 4, "software");
    assert_eq!(crystals_around(|_, exact| exact, false), 0, "they need not turn");
    // A steady hand: a few degrees up or down with each turn.
    let hand = [0.0, 3.1, -1.8, 4.9, 1.2, -3.6, 6.0, 0.4, -5.2, 2.3, 7.4];
    assert_eq!(crystals_around(|n, exact| exact + hand[(n % 11) as usize], true), 0);
    // Two of three as exactly as software.
    assert_eq!(crystals_around(|n, exact| exact + if n % 3 == 0 { 4.0 } else { 0.0 }, true), 0);
}

fn modern_world() -> World {
    let mut w = World::with(Engine::of(Game::V26_4_1));
    w.engine.set_rules(Rules { game: Game::V26_4_1, trial_alerts: true, combat: Combat::Modern });
    w
}

/// Somebody who has these things in the hand, one after the other, each for so many ticks, over and over; with `swings` they use each of them.
fn in_the_hand(rounds: &[&[(i32, i32)]], check: &str) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let who = w.add(Sim::new(2, "Swapper"));
    for round in rounds {
        for (n, (held, ticks)) in round.iter().enumerate() {
            for t in 0..*ticks {
                w[who].f.held_item = *held;
                (w[who].f.swing_in_progress, w[who].f.swing_progress) = (n > 0 && t < 6, t);
                w.frame();
            }
        }
    }
    w.evidence(who, check)
}

const A_SWORD: i32 = 276;

#[test]
fn anchors_faster_than_hands() {
    let anchor =
        |first, between, glow| [(A_SWORD, 30), (body::ANCHOR, first), (A_SWORD, between), (body::GLOWSTONE, glow)];
    let (fast, fastest) = (anchor(1, 1, 1), anchor(2, 0, 1));
    assert!(in_the_hand(&[&fast[..], &fastest[..]].repeat(6), "autoanchor") >= 3);
    assert_eq!(in_the_hand(&[&fast[..]; 3], "autoanchor"), 0, "too few to say anything");
    // Quick hands, which are that quick now and then.
    let hands = [anchor(3, 0, 3), anchor(4, 0, 2), anchor(2, 0, 2), anchor(5, 0, 4), anchor(3, 0, 2), anchor(2, 0, 5)];
    let hands: Vec<&[(i32, i32)]> = hands.iter().map(|x| &x[..]).collect();
    assert_eq!(in_the_hand(&hands.repeat(8), "autoanchor"), 0);
    // Any other block is a bridge.
    assert_eq!(in_the_hand(&[&[(A_SWORD, 30), (1, 1), (A_SWORD, 1), (1, 1)][..]; 12], "autoanchor"), 0);
}

#[test]
fn a_mace_for_equally_long_at_every_hit() {
    let hit = |held| [(A_SWORD, 13), (body::MACE, held)];
    let same = hit(2);
    assert!(in_the_hand(&[&same[..]; 24], "breachswap") >= 3);
    let hands: Vec<_> = [2, 1, 3, 2, 4, 1, 2, 3, 5, 2, 1, 3].map(hit).to_vec();
    let hands: Vec<&[(i32, i32)]> = hands.iter().map(|x| &x[..]).collect();
    assert_eq!(in_the_hand(&hands.repeat(4), "breachswap"), 0, "quick hands");
}

/// Hits on somebody at 0° whose owner looks at the first angle before it, at the second for the hit and at the third afterwards.
fn glances(views: &[(f32, f32, f32)]) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let (who, other) = (w.add(Sim::new(2, "Glancer")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 2.5));
    w[who].f.held_item = A_SWORD;
    for (before, onto, after) in views {
        for t in 0..24 {
            w[who].f.yaw = match t {
                0..=10 => *before,
                11..=13 => *onto,
                _ => *after,
            };
            (w[who].f.swing_in_progress, w[who].f.swing_progress) = ((10..14).contains(&t), t - 10);
            w[other].f.hurt_time = if (10..20).contains(&t) { 20 - t } else { 0 };
            let hurt_by = if (10..13).contains(&t) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            w.engine.set_bodies(vec![(3, Body { hurt_by, ..body::of_1_8_9(&w[other].f) })]);
            w.frame();
        }
    }
    let back =
        |x: &&vigil_detection::evidence::Evidence| String::from_utf8_lossy(&x.summary).contains("for the hit only");
    w.engine.session().players().iter().flat_map(|p| p.evidence.iter()).filter(back).count() as i32
}

#[test]
fn a_view_that_is_on_them_for_the_hit_only() {
    assert!(glances(&[(30.0, 0.0, 30.0), (-25.0, 1.0, -25.0), (40.0, -1.0, 40.0)].repeat(6)) >= 3, "software");
    // A hand flicks onto somebody and stays, or goes on, or ends near where it began; now and then right there.
    let hand = [
        (30.0, 0.0, 0.0),
        (-28.0, 2.0, 25.0),
        (35.0, 1.0, 28.0),
        (-24.0, 0.0, -31.0),
        (3.0, 0.0, 3.0),
        (30.0, 0.0, 22.0),
    ];
    assert_eq!(glances(&hand.repeat(6)), 0);
    let once = [&hand[..], &hand[..], &[(30.0, 0.0, 30.0)][..]].concat();
    assert_eq!(glances(&once.repeat(3)), 0, "one of thirteen");
}

/// Hits from two and a half blocks away that aim so far beside the middle of the other one (degrees).
fn hits_beside(held: i32, aims: &[f32]) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let (who, other) = (w.add(Sim::new(2, "Hitter")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 2.5));
    w[who].f.held_item = held;
    for aim in aims {
        for t in 0..24 {
            w[who].f.yaw = *aim;
            (w[who].f.swing_in_progress, w[who].f.swing_progress) = ((10..14).contains(&t), t - 10);
            w[other].f.hurt_time = if (10..20).contains(&t) { 20 - t } else { 0 };
            let hurt_by = if (10..13).contains(&t) { HurtBy::Melee(2) } else { HurtBy::Unsaid };
            w.engine.set_bodies(vec![(3, Body { hurt_by, ..body::of_1_8_9(&w[other].f) })]);
            w.frame();
        }
    }
    w.evidence(who, "hitboxes")
}

#[test]
fn hits_beside_the_body() {
    let wide = [0.0, 22.0, 3.0, -24.0, 2.0, 20.0, -5.0, 23.0];
    assert!(hits_beside(A_SWORD, &wide.repeat(5)) >= 3);
    // Good and bad aim that the game lets hit, and now and then a mistake of a connection.
    assert_eq!(hits_beside(A_SWORD, &[0.0, 6.0, -5.0, 3.0, -7.0].repeat(8)), 0);
    assert_eq!(hits_beside(A_SWORD, &[0.0, 6.0, -5.0, 3.0, -7.0, 2.0, 4.0, 1.0, 0.0, 22.0].repeat(5)), 0);
    // What was thrown hits wherever they look.
    assert_eq!(hits_beside(332, &wide.repeat(5)), 0);
}

/// Somebody sets down a block, a crystal on it and blows it up, so many ticks after they had the block.
fn whole_goes(goes: &[i32]) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let who = w.add(Sim::new(2, "Bomber"));
    w[who].set_pos(v3(0.5, 64.0, 0.5));
    for go in goes {
        for t in -20..=*go {
            w[who].f.held_item = if t < 0 {
                A_SWORD
            } else if t < (*go / 2).max(1) {
                1
            } else {
                258
            };
            (w[who].f.swing_in_progress, w[who].f.swing_progress) = (t >= 0, t.max(0));
            let blew_up = (t == *go).then_some(Crystal { at: [0, 65, 2], ticks: 2 });
            w.engine.set_bodies(vec![(2, Body { blew_up, ..body::of_1_8_9(&w[who].f) })]);
            w.frame();
        }
    }
    w.indicator_count(who, "crystalaura", "go")
}

#[test]
fn block_crystal_and_explosion_at_once() {
    assert!(whole_goes(&[3; 14]) >= 4);
    assert_eq!(whole_goes(&[3; 3]), 0, "too few to say anything");
    assert_eq!(whole_goes(&[9, 7, 11, 6, 8, 4, 10, 7, 12, 5, 8].repeat(4)), 0, "quick hands");
}

/// Somebody takes the axe so many ticks after a shield is seen to be up.
fn axes_for_shields(after: &[i32]) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let (who, other) = (w.add(Sim::new(2, "Breaker")), w.add(Sim::new(3, "Target")));
    w[other].set_pos(v3(0.0, 64.0, 2.5));
    for after in after {
        for t in -30..60 {
            w[who].f.held_item = if (*after..*after + 9).contains(&t) { body::AXE } else { A_SWORD };
            w[other].f.blocking = (0..30).contains(&t);
            w.frame();
        }
    }
    w.indicator_count(who, "shieldbreaker", "knew")
}

#[test]
fn an_axe_that_knows_of_the_shield() {
    assert!(axes_for_shields(&[-2, -2, -1, -2, -2, -1, -2, -2, -2, -1, -2, -2]) >= 3, "software");
    assert_eq!(axes_for_shields(&[2, 0, 4, 1, -1, 6, 3, 1, 0, 2, 5, 1, 3, -1, 2, 4]), 0, "quick hands");
    assert_eq!(axes_for_shields(&[-12; 16]), 0, "an axe that was there before");
}

/// Somebody looks up for the pearl and back: how far each step goes, up and down (degrees), and where they look again afterwards.
fn views_of_catches(step: f32, back_to: &[f32]) -> i32 {
    let mut w = modern_world();
    observer(&mut w);
    let who = w.add(Sim::new(2, "Catcher"));
    let mut pitch = 10.0f32;
    for back_to in back_to {
        for t in 0..60 {
            let to = match t {
                _ if t < 30 => 10.0,
                _ if t < 39 => -90.0,
                _ => *back_to,
            };
            pitch += (to - pitch).clamp(-step, step);
            w[who].f.pitch = pitch;
            w[who].f.held_item = match t {
                _ if t < 31 => A_SWORD,
                _ if t < 35 => 368,
                _ if t < 38 => 332,
                _ => A_SWORD,
            };
            w.frame();
        }
    }
    w.indicator_count(who, "autopearlcatch", "view")
}

#[test]
fn a_view_that_jumps_up_for_a_pearl() {
    assert!(views_of_catches(180.0, &[10.0; 8]) >= 3, "software");
    assert_eq!(views_of_catches(20.0, &[10.0; 8]), 0, "turned by hand");
    assert_eq!(views_of_catches(180.0, &[13.0, 24.0, -3.0, 15.0, 6.0, 31.0, 11.0, -8.0]), 0, "it ends elsewhere");
}

/// 1.8.9 has the checks that it always had, with the same numbers in both.
#[test]
fn newer_versions_have_checks_of_their_own_behind_the_others() {
    let ids = |e: &Engine| e.checks().iter().map(|c| c.base.id).collect::<Vec<_>>();
    let (old, new) = (ids(&Engine::of(Game::V1_8_9)), ids(&Engine::of(Game::V1_21_11)));
    // Those that came later are behind them in 1.8.9 as well.
    assert_eq!(old[11..], ["fakelag", "nuker", "safewalk", "throwpot", "hitflick"]);
    assert_eq!(
        (&new[..11], &new[11..]),
        (
            &old[..11],
            &[
                "autototem",
                "fly",
                "automace",
                "nuker",
                "criticals",
                "fakelag",
                "crystalaura",
                "safewalk",
                "shieldbreaker",
                "lungeswap",
                "autopearlcatch",
                "triggerbot",
                "hitboxes",
                "breachswap",
                "autoanchor",
                "hitflick"
            ][..]
        )
    );
}

#[test]
fn noslow() {
    let mut x = Expect::new("noslow");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "NoSlower"));
    let mut l = Sim::new(3, "Eater");
    l.f.pos = [40.0, 64.0, 0.0];
    let legit = w.add(l);
    for i in 0..20 * 40 {
        let eating = (i % 60) > 10;
        for s in [cheat, legit] {
            w[s].f.held_item = 322;
            w[s].f.using_item = eating;
        }
        w[cheat].step_s(1.0, false, true); // keeps sprinting at full speed
        w[legit].step_s(if eating { 0.2 } else { 1.0 }, false, !eating);
        w.frame();
    }
    expect!(
        x,
        w.detections(cheat, "noslow") >= 1,
        "noslow detections={} evidence={}",
        w.detections(cheat, "noslow"),
        w.evidence(cheat, "noslow")
    );
    expect!(
        x,
        w.detections(legit, "noslow") == 0,
        "legit noslow detections={} evidence={}",
        w.detections(legit, "noslow"),
        w.evidence(legit, "noslow")
    );
    x.finish();
}

/// The victim's knockback reaches the observer only after their latency.
fn run_latency_velocity(relay_delay: i32, ping_ms: i32, anti_kb: bool) -> (i32, i32) {
    let mut w = World::new();
    observer(&mut w);
    let a = w.add(Sim::new(2, "Hitter"));
    let mut vs = Sim::new(3, "HighPing");
    vs.delay = relay_delay;
    vs.f.ping_ms = ping_ms;
    vs.f.pos = [0.0, 64.0, 2.6];
    let v = w.add(vs);
    for _ in 0..30 {
        w.frame();
    }
    for _ in 0..12 {
        for t in 0..30 {
            if t == 0 {
                let p = w[v].pos();
                w[a].set_pos(v3(p.x, 64.0, p.z - 2.6));
            }
            w.look_at(a, v);
            if t == 0 {
                w[a].swing();
            }
            if t == 1 {
                let vv = &mut w[v];
                vv.hurt();
                if !anti_kb {
                    vv.motion.y = 0.3608;
                    vv.motion.z += 0.4;
                    vv.f.on_ground = false;
                    vv.f.pos[1] += 0.0001;
                }
            }
            w[a].tick_animations();
            let vv = &mut w[v];
            if !vv.f.on_ground || vv.motion.horizontal_length() > 0.0 {
                vv.set_pos(vv.pos() + vv.motion);
                vv.motion.x *= if vv.f.on_ground { 0.546 } else { 0.91 };
                vv.motion.z *= if vv.f.on_ground { 0.546 } else { 0.91 };
                if vv.f.pos[1] <= vv.ground_y {
                    vv.f.pos[1] = vv.ground_y;
                    vv.motion.y = 0.0;
                    vv.f.on_ground = true;
                } else {
                    vv.f.on_ground = false;
                    vv.motion.y = (vv.motion.y - 0.08) * 0.98;
                }
            }
            if vv.f.hurt_time > 0 {
                vv.f.hurt_time -= 1;
            }
            vv.f.pos[0] += if t % 2 == 0 { 0.04 } else { -0.04 };
            w.frame();
        }
    }
    (w.evidence(v, "velocity"), w.detections(v, "velocity"))
}

#[test]
fn velocity_waits_for_the_victims_latency() {
    let mut x = Expect::new("velocity waits for the victim's latency");
    expect!(x, run_latency_velocity(7, 250, false).0 == 0, "legit 250 ms victim produced velocity evidence");
    expect!(x, run_latency_velocity(6, -1, false).0 == 0, "legit victim with unknown ping produced velocity evidence");
    let (cheat, det) = run_latency_velocity(7, 250, true);
    expect!(
        x,
        cheat >= 5 && det >= 1,
        "anti-knockback behind 250 ms is still detected (evidence={cheat} detections={det})"
    );
    x.finish();
}

/// Somebody runs at their attacker, sprinting, and is hit; `pushed`: the hit reaches them, as in vanilla, a few ticks later. Before the hit
/// they stand still for `stands` ticks.
fn run_into_hits(game: Game, pushed: bool, stands: i32, sees_one_in: i64) -> (i32, i32) {
    let mut w = World::new();
    w.sees_one_in = sees_one_in;
    w.engine.set_rules(Rules { game, trial_alerts: true, ..Rules::default() });
    observer(&mut w);
    let a = w.add(Sim::new(2, "Hitter"));
    let v = w.add(Sim::new(3, "Runner"));
    let near = 5.4 - 0.28 * f64::from(stands);
    w[a].set_pos(v3(0.0, 64.0, -near));
    for _ in 0..12 {
        for t in 0..40 {
            // The attacker waits for the runner, and afterwards goes ahead of them again.
            if t >= 25 {
                let (ahead, from) = (w[v].pos().z - near, w[a].pos().z);
                w[a].set_pos(v3(0.0, 64.0, from + (ahead - from).clamp(-0.9, 0.9)));
            }
            w.look_at(a, v);
            if t == 10 {
                w[a].swing();
            }
            w[a].tick_animations();
            let vv = &mut w[v];
            if t == 11 {
                vv.hurt();
            }
            if t == 17 && pushed {
                vv.motion.y = 0.4;
                vv.motion.z = 0.4;
                vv.f.on_ground = false;
            }
            if vv.f.on_ground {
                vv.motion.z = if t < stands { 0.0 } else { -0.28 };
            }
            vv.set_pos(vv.pos() + vv.motion);
            if !vv.f.on_ground {
                vv.motion.z = vv.motion.z * 0.91 - 0.026;
                vv.motion.y = (vv.motion.y - 0.08) * 0.98;
                if vv.f.pos[1] <= vv.ground_y {
                    vv.f.pos[1] = vv.ground_y;
                    vv.motion.y = 0.0;
                    vv.f.on_ground = true;
                }
            }
            if vv.f.hurt_time > 0 {
                vv.f.hurt_time -= 1;
            }
            w.frame();
        }
    }
    (w.indicator_count(v, "velocity", "horizontal"), w.indicator_count(v, "velocity", "vertical"))
}

/// Somebody who turns by 90° onto their victim with each hit, and away again; the turn is seen `late` ticks after the hit.
fn snap_onto_hits(game: Game, late: i32, sees_one_in: i64) -> (i32, i32) {
    let (mut w, a, v) = duel_world("Snapper", "Victim", false);
    w.sees_one_in = sees_one_in;
    w.engine.set_rules(Rules { game, trial_alerts: true, ..Rules::default() });
    let place = w[v].pos();
    w[a].set_pos(place + v3(0.0, 0.0, -2.5));
    for i in 0..14 * 12 {
        let t = i % 14;
        if t == late {
            w.look_at(a, v);
        } else if t == 9 {
            w[a].f.yaw += 90.0;
        }
        if t == 0 {
            w[a].swing();
            w[v].hurt();
        }
        w[a].tick_animations();
        let vv = &mut w[v];
        if vv.f.hurt_time > 0 {
            vv.f.hurt_time -= 1;
        }
        w.frame();
    }
    (w.indicator_count(a, "killaura", "snap"), w.indicator_count(a, "killaura", "outside_view"))
}

/// As in [`snap_onto_hits`], with the turn seen three ticks after the hit. Nothing is heard of them for `pause` ticks before it; it comes with a
/// step of so many blocks to them or away. Otherwise they walk a little.
fn snap_after_a_pause(pause: i32, step: f64) -> i32 {
    let (mut w, a, v) = duel_world("Laggy", "Victim", false);
    w.engine.set_rules(Rules { game: Game::V1_21_11, trial_alerts: true, ..Rules::default() });
    let middle = w[v].pos();
    let mut z = step / 2.0;
    for i in 3..14 * 12 {
        let since = (i - 3) % 14;
        if since == 0 {
            z = if z > 0.0 { -step / 2.0 } else { step / 2.0 };
            w[a].set_pos(middle + v3(0.0, 0.0, z - 2.5));
            w.look_at(a, v);
        } else if since <= 13 - pause {
            z += 0.01 * z.signum();
            w[a].set_pos(middle + v3(0.0, 0.0, z - 2.5));
            w[a].f.yaw += if since == 6 { 90.0 } else { 0.0 };
        }
        if since == 11 {
            w[a].swing();
            w[v].hurt();
        }
        w[a].tick_animations();
        let vv = &mut w[v];
        if vv.f.hurt_time > 0 {
            vv.f.hurt_time -= 1;
        }
        w.frame();
    }
    w.indicator_count(a, "killaura", "snap")
}

/// Hits outside the view of somebody whose opponent goes round them, 7° a tick. `looks`: where they look, from the tick and where the
/// opponent stood so many ticks ago (degrees).
fn turns_after(looks: fn(i32, &dyn Fn(i32) -> f32) -> f32) -> i32 {
    let (mut w, a, v) = duel_world("Laggy", "Victim", false);
    w.engine.set_rules(Rules { game: Game::V1_21_11, trial_alerts: true, ..Rules::default() });
    let middle = w[a].pos();
    // (To and fro, as people do.)
    let way = |t: i32| f64::from(if t / 60 % 2 == 0 { t % 60 } else { 60 - t % 60 } * 7).to_radians();
    for t in 40..600 {
        w[v].set_pos(middle + v3(-way(t).sin() * 2.4, 0.0, way(t).cos() * 2.4));
        w[a].f.yaw = looks(t, &|ago| way(t - ago).to_degrees() as f32);
        w[a].f.pitch = 10.0;
        // (Once they have been seen for long enough.)
        if t > 80 && t % 12 == 0 {
            w[a].swing();
            w[v].hurt();
        }
        w[a].tick_animations();
        let vv = &mut w[v];
        if vv.f.hurt_time > 0 {
            vv.f.hurt_time -= 1;
        }
        w.frame();
    }
    w.indicator_count(a, "killaura", "outside_view")
}

#[test]
fn an_evenly_slow_connection_looks_where_the_opponent_was() {
    for looks in [
        |_, was: &dyn Fn(i32) -> f32| was(0),
        |_, was: &dyn Fn(i32) -> f32| was(12),
        |_, was: &dyn Fn(i32) -> f32| was(20),
    ] {
        assert_eq!(turns_after(looks), 0);
    }
    // By hand it is not exact, and not always equally late.
    assert_eq!(turns_after(|t, was| was(13 + t / 5 % 3) + (t % 7) as f32 - 3.0), 0);
    let elsewhere = turns_after(|_, was| was(0) + 140.0);
    assert!(elsewhere >= 20, "looks away all the time: {elsewhere}");
    let rests = turns_after(|_, _| -120.0);
    assert!(rests >= 20, "does not turn at all: {rests}");
    let turns = turns_after(|t, _| (t * 11) as f32);
    assert!(turns >= 10, "turns by themselves: {turns}");
}

#[test]
fn a_turn_after_a_pause_of_the_connection() {
    assert_eq!(snap_after_a_pause(7, 0.8), 0, "everything comes at once");
    let quick = snap_after_a_pause(1, 0.8);
    assert!(quick >= 4, "no pause: {quick}");
    let stands = snap_after_a_pause(7, 0.1);
    assert!(stands >= 4, "somebody who stood still was not held up: {stands}");
}

#[test]
fn a_turn_that_is_seen_after_its_hit() {
    let old = snap_onto_hits(Game::V1_8_9, 0, 1);
    assert!(old.0 >= 4 && old.1 == 0, "1.8.9: {old:?}");
    let before = snap_onto_hits(Game::V1_21_11, 0, 1);
    assert!(before == (0, 0), "seen with the hit, so made before it: {before:?}");
    for late in 1..=4 {
        let found = snap_onto_hits(Game::V1_21_11, late, 1);
        assert!(found.0 >= 4 && found.1 == 0, "{late} ticks late: {found:?}");
    }
}

#[test]
fn a_push_counts_from_where_a_runner_turned_round() {
    for game in [Game::V1_8_9, Game::V1_21_11] {
        let honest = run_into_hits(game, true, 0, 1);
        assert!(honest == (0, 0), "{game:?}, somebody honest who runs into a hit: {honest:?}");
        let cheat = run_into_hits(game, false, 0, 1);
        assert!(cheat.0 >= 5 && cheat.1 >= 5, "{game:?}, somebody whom no hit moves: {cheat:?}");
        // They have just landed, and run on before the hit reaches them.
        let honest = run_into_hits(game, true, 11, 1);
        assert!(honest == (0, 0), "{game:?}, somebody honest who begins to run after a hit: {honest:?}");
        let cheat = run_into_hits(game, false, 11, 1);
        assert!(cheat.0 >= 5 && cheat.1 >= 5, "{game:?}, somebody whom no hit moves, and who stood before: {cheat:?}");
    }
}

#[test]
fn a_computer_that_is_too_slow_for_every_tick() {
    for one_in in [2, 3] {
        let honest = run_into_hits(Game::V1_21_11, true, 0, one_in);
        assert!(honest == (0, 0), "one tick in {one_in}: somebody honest who runs into a hit: {honest:?}");
        let cheat = run_into_hits(Game::V1_21_11, false, 0, one_in);
        assert!(cheat.0 >= 5 && cheat.1 >= 5, "one tick in {one_in}: somebody whom no hit moves: {cheat:?}");
    }
    let slow_turn = snap_onto_hits(Game::V1_21_11, 3, 3);
    assert!(slow_turn.0 == 0, "how fast it was is not known: {slow_turn:?}");
    let found = snap_onto_hits(Game::V1_21_11, 4, 2);
    assert!(found.0 >= 4, "one tick in 2: {found:?}");
}

#[test]
fn speed_ignores_lag_catch_ups() {
    let mut x = Expect::new("speed ignores lag catch-ups");
    let mut w = World::new();
    observer(&mut w);
    let mut r = Sim::new(2, "Laggy");
    r.cadence = 2;
    let mut c = Sim::new(3, "LaggyCheat");
    c.f.pos = [60.0, 64.0, 0.0];
    c.cadence = 2;
    let runner = w.add(r);
    let cheat = w.add(c);
    let mut rng = Mt19937::new(11);
    let turn = UniformReal::new(-4.0, 4.0);
    for i in 0..20 * 90 {
        // 10-tick connection hiccups: the catch-up (~3.5 blocks) is too small to be a teleport.
        let lag = (i % 80) >= 70;
        w[runner].freeze = lag;
        w[cheat].freeze = lag;
        w[runner].move_yaw += turn.sample(&mut rng);
        w[runner].step(1.0, true);
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    expect!(
        x,
        w.evidence(runner, "speed") == 0,
        "legit runner with lag catch-ups: speed evidence={}",
        w.evidence(runner, "speed")
    );
    expect!(
        x,
        w.evidence(runner, "bhop") == 0,
        "legit runner with lag catch-ups: bhop evidence={}",
        w.evidence(runner, "bhop")
    );
    expect!(
        x,
        w.detections(cheat, "speed") >= 1,
        "speed cheat with the same lag is still detected (evidence={})",
        w.evidence(cheat, "speed")
    );
    x.finish();
}

#[test]
fn speed_effect_that_just_ended() {
    let mut x = Expect::new("speed effect that just ended");
    let mut w = World::new();
    observer(&mut w);
    let runner = w.add(Sim::new(2, "Expiring"));
    for i in 0..20 * 90 {
        let potion = (i % 300) < 220;
        let r = &mut w[runner];
        r.f.move_speed_attribute = if potion { 0.1 * 1.3 * 1.4 } else { 0.1 * 1.3 };
        r.f.sprint_modifier = true;
        let fwd = fwd_of(r.move_yaw);
        if potion && r.f.on_ground {
            r.motion = r.motion + fwd * (0.13 * 0.4);
        }
        r.step(1.0, false);
        w.frame();
    }
    expect!(
        x,
        w.evidence(runner, "speed") == 0,
        "speed evidence after Speed II expired={}",
        w.evidence(runner, "speed")
    );
    expect!(x, w.evidence(runner, "bhop") == 0, "bhop evidence after Speed II expired={}", w.evidence(runner, "bhop"));
    x.finish();
}

#[test]
fn wall_collision_is_not_air_strafe() {
    let mut x = Expect::new("wall collision is not air strafe");
    let mut w = World::new();
    observer(&mut w);
    let mut r = Sim::new(2, "WallJumper");
    r.move_yaw = 45.0; // −X, +Z
    let runner = w.add(r);
    for _ in 0..20 * 60 {
        let r = &mut w[runner];
        if r.f.on_ground {
            r.f.pos[0] = -1.2; // back off the wall before each jump
        }
        r.step(1.0, true);
        if r.f.pos[0] < -3.0 {
            r.f.pos[0] = -3.0;
            r.motion.x = 0.0;
        }
        w.frame();
    }
    expect!(
        x,
        w.indicator_count(runner, "bhop", "air_strafe") == 0,
        "wall collision read as air strafe ({})",
        w.indicator_count(runner, "bhop", "air_strafe")
    );
    expect!(
        x,
        w.indicator_count(runner, "bhop", "air_accel") == 0,
        "wall collision read as air acceleration ({})",
        w.indicator_count(runner, "bhop", "air_accel")
    );
    x.finish();
}

#[test]
fn server_stall() {
    let mut x = Expect::new("server stall");
    let mut w = World::new();
    observer(&mut w);
    let mut runners = Vec::new();
    for i in 0..4 {
        let mut r = Sim::new(10 + i, &format!("Runner{i}"));
        r.f.pos = [f64::from(i) * 20.0, 64.0, 0.0];
        r.cadence = 2;
        runners.push(w.add(r));
    }
    for i in 0..20 * 60 {
        let stall = (i % 90) >= 82;
        for &r in &runners {
            w[r].freeze = stall;
            w[r].move_yaw += 1.5;
            w[r].step(1.0, true);
        }
        w.frame();
    }
    let speed: i32 = runners.iter().map(|&r| w.evidence(r, "speed") + w.evidence(r, "bhop")).sum();
    expect!(x, speed == 0, "server stalls produced movement evidence={speed}");
    expect!(x, w.engine.stats().stalls >= 5, "stalls detected={}", w.engine.stats().stalls);
    x.finish();
}

#[test]
fn noslow_ignores_lag_catch_ups() {
    let mut x = Expect::new("noslow ignores lag catch-ups");
    let mut w = World::new();
    observer(&mut w);
    let mut e = Sim::new(2, "LaggyEater");
    e.cadence = 2;
    let eater = w.add(e);
    for i in 0..20 * 60 {
        let eating = (i % 60) > 10;
        let e = &mut w[eater];
        e.f.held_item = 322;
        e.f.using_item = eating;
        e.freeze = (i % 60) >= 30 && (i % 60) < 42;
        e.step_s(if eating { 0.2 } else { 1.0 }, false, !eating);
        w.frame();
    }
    expect!(
        x,
        w.evidence(eater, "noslow") == 0,
        "noslow evidence from lag while eating={}",
        w.evidence(eater, "noslow")
    );
    x.finish();
}

#[test]
fn match_tracker_phases() {
    let mut x = Expect::new("match tracker phases");
    let mut m = MatchTracker::default();
    let none: Vec<Vec<u8>> = Vec::new();
    m.on_frame(GameContext::Lobby, &none, 0.0);
    expect!(x, m.phase() == GamePhase::Lobby, "lobby");
    m.on_world_changed();
    let u = m.on_frame(GameContext::Pregame, &none, 100.0);
    expect!(x, m.phase() == GamePhase::Queue && u.scene_changed, "queue in a new world");
    let queue_scene = m.scene();
    let u = m.on_frame(GameContext::Unknown, &none, 150.0);
    expect!(x, m.phase() == GamePhase::Queue && !u.scene_changed, "scoreboard flicker holds the phase");
    let u = m.on_frame(GameContext::InGame, &none, 200.0);
    expect!(
        x,
        m.phase() == GamePhase::Match && u.match_started && m.scene() == queue_scene + 1,
        "queue → match starts a match"
    );
    expect!(x, m.queue_scene() == queue_scene, "the queue belongs to this match");
    let u = m.on_frame(GameContext::InGame, &[b"[MVP+] Someone: winner: me lol".to_vec()], 300.0);
    expect!(x, m.phase() == GamePhase::Match && !u.match_ended, "player chat does not end the match");
    let u = m.on_frame(GameContext::InGame, &[b"                  1st Killer - Kestrel - 7".to_vec()], 400.0);
    expect!(x, m.phase() == GamePhase::PostGame && u.match_ended, "end announcement → post-game");
    let u = m.on_frame(GameContext::InGame, &none, 500.0);
    expect!(x, m.phase() == GamePhase::PostGame && !u.match_started, "post-game holds");
    m.on_world_changed();
    let u = m.on_frame(GameContext::Lobby, &none, 600.0);
    expect!(
        x,
        m.phase() == GamePhase::Lobby && u.scene_changed && !u.match_ended,
        "new world after post-game: one end only"
    );
    m.on_world_changed();
    let u = m.on_frame(GameContext::InGame, &none, 700.0);
    expect!(x, u.match_started && m.queue_scene() == -1, "rejoin straight into a game starts a match without a queue");
    expect!(
        x,
        matches_game_end(b"Reward Summary") && !matches_game_end(b"Kestrel: reward summary pls"),
        "end trigger matching"
    );
    expect!(
        x,
        matches_game_end(b"[MVP+] Kestrel WINNER! Morrow") && !matches_game_end(b"[MVP+] Kestrel: WINNER!"),
        "the first line of a duel's end"
    );
    expect!(
        x,
        matches_game_end(
            "\u{2014}\u{2014}\n\u{2694} Match Complete \u{2694}\n\nKestrel won the round! (0 - 2)".as_bytes()
        ) && matches_game_end(b"Duel Results")
            && !matches_game_end(b"Kestrel won the round! (0 - 1)")
            && !matches_game_end(b"Kestrel  match complete"),
        "a duel's end where chat has no colon"
    );
    x.finish();
}

fn suspicion_of(w: &World, s: usize) -> f32 {
    w.rec(s).map_or(-1.0, |r| r.suspicion)
}

#[test]
fn post_game_is_not_judged() {
    let mut x = Expect::new("post-game is not judged");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "Celebrating"));
    for _ in 0..20 * 20 {
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    let before = w.evidence(cheat, "bhop") + w.evidence(cheat, "speed");
    expect!(x, before > 0, "sanity: the low hop produces evidence during the match ({before})");
    w.chat.push(b"                  1st Killer - Celebrating - 9".to_vec());
    for _ in 0..20 * 20 {
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    let after = w.evidence(cheat, "bhop") + w.evidence(cheat, "speed");
    expect!(
        x,
        w.engine.phase() == GamePhase::PostGame,
        "phase after the end announcement = {}",
        game_phase_name(w.engine.phase())
    );
    expect!(x, after == before, "post-game movement was judged ({before} → {after})");
    x.finish();
}

/// Confidence holds while a player is out of view and resumes when they return.
#[test]
fn confidence_holds_while_away() {
    let mut x = Expect::new("confidence holds while away");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "Wanderer"));
    for _ in 0..20 * 15 {
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    w.hidden.push(cheat);
    for _ in 0..20 * 3 {
        w.frame(); // leaves view (dropped after 2 s)
    }
    let left = suspicion_of(&w, cheat);
    for _ in 0..20 * 120 {
        w.frame(); // two minutes away
    }
    w.hidden.clear();
    w[cheat].f.pos = [0.0, 64.0, 0.0];
    w.frame();
    let back = suspicion_of(&w, cheat);
    expect!(x, left > 30.0, "sanity: suspicion before leaving {left:.1}");
    expect!(x, (back - left).abs() < 1.5, "suspicion collapsed or grew while away ({left:.1} → {back:.1})");
    x.finish();
}

/// A new game halves carried confidence and empties the evidence gate.
#[test]
fn carry_over_to_the_next_game() {
    let mut x = Expect::new("carry-over to the next game");
    let mut w = World::new();
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "Returning"));
    for _ in 0..20 * 15 {
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    let first = suspicion_of(&w, cheat);
    w.world_changed = true;
    w[cheat].f.pos = [0.0, 64.0, 0.0];
    w[cheat].motion = Vec3::default();
    w[cheat].f.on_ground = true;
    w.frame();
    let carried = suspicion_of(&w, cheat);
    let r = w.rec(cheat);
    expect!(x, r.is_some_and(|r| w.engine.in_this_game(r)), "the player is in this game after reappearing");
    let noted = r.is_some_and(|r| r.timeline.iter().any(|e| e.kind == TimelineKind::Carried));
    expect!(x, noted, "carry-over is noted on the timeline");
    // Two models combine: halving each lowers the combined value by at least a third.
    expect!(
        x,
        first > 30.0 && carried < first * 0.8 && carried > 0.0,
        "carried suspicion {carried:.1} from {first:.1}"
    );
    x.finish();
}

/// In the queue, players are recorded (they are your opponents) but not judged.
#[test]
fn queue_records_without_judging() {
    let mut x = Expect::new("queue records without judging");
    let mut w = World::new();
    w.context = GameContext::Pregame;
    observer(&mut w);
    let cheat = w.add(Sim::new(2, "Waiting"));
    for _ in 0..20 * 20 {
        low_hop_step(&mut w[cheat]);
        w.frame();
    }
    expect!(x, w.rec(cheat).is_some_and(|r| r.participant), "queue players are recorded as participants");
    expect!(x, w.evidence(cheat, "bhop") + w.evidence(cheat, "speed") == 0, "queue players are not judged by default");
    x.finish();
}

/// NPCs, bots and duplicates never reach records, checks or the roster.
#[test]
fn npc_and_bot_classification() {
    let mut x = Expect::new("NPC and bot classification");
    let mut w = World::new();
    observer(&mut w);
    let mut npc = Sim::new(2, "Shopkeeper");
    npc.f.uuid = b"3c4d5e6f-1a2b-2c3d-8e9f-0a1b2c3d4e5f".to_vec(); // version 2
    let mut prop = Sim::new(3, "Quest_Giver");
    prop.f.tab_known = true;
    prop.f.tab_listed = false; // unlisted and never moves
    let mut mirror = Sim::new(4, "Observer"); // the "your profile" NPC
    mirror.f.uuid = b"00000000-0000-4000-8000-999999999999".to_vec();
    let mut bot = Sim::new(5, "Wd_Bot");
    bot.f.tab_known = true;
    bot.f.invisible = true; // hidden and unlisted
    let mut real = Sim::new(6, "Listed");
    real.f.tab_known = true;
    real.f.tab_listed = true;
    let mut nick = Sim::new(7, "Nicked");
    nick.f.uuid = b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b".to_vec(); // version 1 (Hypixel nick)
    nick.f.tab_known = true;
    nick.f.tab_listed = true;
    let mut walker = Sim::new(8, "NotInTab");
    walker.f.tab_known = true; // unlisted but visibly playing
    let bad_name = Sim::new(9, "[NPC] Bob");
    let mut ids = Vec::new();
    for mut s in [npc, prop, mirror, bot, real, nick, walker, bad_name] {
        s.f.pos = [f64::from(s.f.entity_id) * 6.0, 64.0, 30.0];
        ids.push(w.add(s));
    }
    let [npc, prop, mirror, bot, real, nick, walker, bad_name] = ids[..] else { unreachable!() };
    for _ in 0..120 {
        w[walker].move_yaw += 3.0;
        w[walker].step(1.0, false);
        w[bot].move_yaw -= 7.0;
        w[bot].step(1.0, true);
        w.frame();
    }
    expect!(x, w.rec(npc).is_none(), "v2 NPC was recorded");
    expect!(x, w.rec(prop).is_none(), "unlisted prop was recorded");
    expect!(x, w.rec(mirror).is_none(), "an entity using your name was recorded");
    expect!(x, w.rec(bot).is_none(), "hidden unlisted bot was recorded");
    expect!(x, w.rec(bad_name).is_none(), "an invalid player name was recorded");
    expect!(x, w.rec(real).is_some(), "listed player missing");
    expect!(x, w.rec(nick).is_some(), "nicked (v1) player missing");
    expect!(x, w.rec(walker).is_some(), "unlisted but active player missing after the grace period");
    expect!(x, w.engine.filtered().len() == 5, "filtered entities = {}", w.engine.filtered().len());
    x.finish();
}

#[test]
fn duplicates_and_name_collisions() {
    let mut x = Expect::new("duplicates and name collisions");
    let mut w = World::new();
    observer(&mut w);
    let a = Sim::new(2, "Twin");
    let mut b = Sim::new(3, "Twin");
    b.f.uuid = a.f.uuid.clone(); // the same player on two entities (respawn overlap, replay copy)
    b.f.pos = [0.5, 64.0, 0.5];
    let mut real = Sim::new(4, "Kestrel");
    real.f.tab_known = true;
    real.f.tab_listed = true;
    let mut imposter = Sim::new(5, "Kestrel");
    imposter.f.uuid = b"00000000-0000-4000-8000-777777777777".to_vec();
    imposter.f.tab_known = true; // unlisted, wearing a listed player's name
    real.f.pos = [20.0, 64.0, 0.0];
    imposter.f.pos = [24.0, 64.0, 0.0];
    let a = w.add(a);
    w.add(b);
    let real = w.add(real);
    let imposter = w.add(imposter);
    let frames = 200;
    for _ in 0..frames {
        w[a].move_yaw += 2.0;
        w[a].step(1.0, false);
        w[real].step(0.3, false);
        w.frame();
    }
    let r = w.rec(a);
    expect!(
        x,
        r.is_some_and(|r| (r.stats.ticks_observed - frames).abs() <= 2),
        "duplicate entities double-counted ({} ticks for {frames} frames)",
        r.map_or(-1, |r| r.stats.ticks_observed)
    );
    expect!(
        x,
        w.rec(real).is_some() && w.rec(imposter).is_none(),
        "name collision: the listed player is kept, the unlisted twin is not"
    );
    x.finish();
}

#[test]
fn a_summary_has_every_player_of_one_name() {
    let mut w = World::new();
    observer(&mut w);
    let twins = [(2, "00000000-0000-4000-8000-000000000001", 0.0), (3, "00000000-0000-4000-8000-000000000002", 20.0)]
        .map(|(id, uuid, x)| {
            let mut twin = Sim::new(id, "Twin");
            twin.f.uuid = uuid.as_bytes().to_vec();
            (twin.f.tab_known, twin.f.tab_listed) = (true, true);
            twin.f.pos = [x, 64.0, 0.0];
            w.add(twin)
        });
    for _ in 0..200 {
        for twin in twins {
            w[twin].step(0.3, false);
        }
        w.frame();
    }
    let keys = twins.map(|twin| w.rec(twin).expect("a player of their own").key.clone());
    let summary = vigil_detection::replay::summarize(&w.engine, 200);
    let named: Vec<&Vec<u8>> = summary.players.keys().filter(|name| name.starts_with(b"Twin")).collect();
    assert_eq!(named.len(), 2, "{named:?}");
    assert_eq!(named[0], b"Twin");
    assert!(keys.iter().any(|key| *named[1] == [b"Twin (", key.as_slice(), b")"].concat()), "{named:?}");
}

#[test]
fn marks() {
    let mut x = Expect::new("marks");
    let tmp = TempFile::new("vigil_test_marks.json");
    {
        let mut m = Marks::default();
        m.set_path(&tmp.path);
        expect!(x, !m.watched(b"k1") && !m.confirmed(b"k1"), "empty store");
        m.set_watch(b"k1", b"Kestrel", true);
        m.confirm(b"k2", b"Vale", vec![b"KillAura".to_vec(), b"Reach".to_vec()], -1.0);
        expect!(x, m.watched(b"k1") && !m.confirmed(b"k1"), "watch");
        expect!(x, m.confirmed(b"k2") && m.watched(b"k2"), "confirming also watches");
        m.unconfirm(b"k2");
        expect!(x, !m.confirmed(b"k2") && m.watched(b"k2"), "removing a confirmation keeps the player watched");
        m.confirm(b"k2", b"Vale", vec![b"KillAura".to_vec()], -1.0);
    }
    let mut back = Marks::default();
    back.set_path(&tmp.path);
    let k2 = back.find(b"k2");
    expect!(
        x,
        back.watched(b"k1") && k2.is_some_and(|k| k.confirmed && k.name == b"Vale" && k.reasons.len() == 1),
        "marks persist"
    );
    expect!(x, back.all().first().is_some_and(|m| m.key == b"k2"), "confirmed players list first");
    back.set_watch(b"k1", b"Kestrel", false);
    expect!(x, back.find(b"k1").is_none(), "unwatching an unconfirmed player removes the mark");
    x.finish();
}

/// Connections: one that holds back each packet for another time, one that breaks off every three seconds, one that fills up and empties.
const BAD: [fn(i64) -> i64; 3] =
    [|t| t * 7919 % 13 * 8 / 12, |t| (14 - t % 60).max(0), |t| if t % 80 < 40 { t % 80 / 4 } else { 20 - t % 80 / 4 }];
const GOOD: fn(i64) -> i64 = |_| 1;

/// A world of 1.21.11 with an observer in it.
fn newer_world() -> World {
    let mut w = World::with(Engine::of(Game::V1_21_11));
    w.engine.set_rules(Rules { game: Game::V1_21_11, trial_alerts: true, ..Rules::default() });
    observer(&mut w);
    w
}

/// Evidence of (Speed, BHop, NoSlow) against somebody who runs and jumps, `faster` than anybody can, and who eats every third second.
fn runs(late: fn(i64) -> i64, faster: f64, slowed: bool) -> [i32; 3] {
    let mut w = newer_world();
    let r = w.add(Sim::new(2, "Runner"));
    w.connect(r, late);
    for i in 0..20 * 120 {
        let eats = i % 120 >= 80;
        w[r].f.held_item = if eats { 322 } else { 0 };
        w[r].f.using_item = eats;
        w[r].move_yaw += 1.5;
        let before = w[r].pos();
        w[r].step_s(if eats && slowed { 0.2 } else { 1.0 }, !eats, !eats || !slowed);
        if faster > 1.0 && !eats {
            let way = w[r].pos() - before;
            w[r].set_pos(before + Vec3::new(way.x * faster, way.y, way.z * faster));
        }
        w.frame();
    }
    ["speed", "bhop", "noslow"].map(|c| w.evidence(r, c))
}

#[test]
fn a_bad_connection_is_no_speed() {
    for (n, late) in BAD.into_iter().chain([GOOD]).enumerate() {
        assert_eq!(runs(late, 1.0, true), [0; 3], "somebody honest, connection {n}");
        let fast = runs(late, 1.5, true);
        assert!(fast[0] >= 8, "somebody who is faster, connection {n}: {fast:?}");
        let eats = runs(late, 1.0, false);
        assert!(eats[2] >= 8, "somebody whom nothing slows down, connection {n}: {eats:?}");
    }
}

/// Evidence of Velocity against somebody who is hit every second, eight times in a row. `late`: after how many ticks each hit is seen to push
/// them, unless it does not.
fn pushed_late(late: impl Fn(i64) -> Option<i64>) -> i32 {
    let mut w = newer_world();
    let a = w.add(Sim::new(2, "Hitter"));
    let v = w.add(Sim::new(3, "Victim"));
    w[v].cadence = 2;
    for fight in 0..6 {
        for t in 0..200 {
            let (hit, since) = (t / 20, t % 20);
            let p = w[v].pos();
            w[a].set_pos(v3(p.x, 64.0, p.z - 2.6));
            w.look_at(a, v);
            if hit < 8 && since == 0 {
                w[a].swing();
            }
            if hit < 8 && since == 1 {
                w[v].hurt();
            }
            w[a].tick_animations();
            let push = (0..8).any(|h| late(fight * 8 + h).is_some_and(|l| t == h * 20 + 1 + l));
            let vv = &mut w[v];
            if push {
                vv.motion = v3(0.0, 0.4, 0.4);
            }
            if vv.f.on_ground && !push {
                vv.motion.z = -0.1;
            }
            vv.f.on_ground &= !push;
            vv.set_pos(vv.pos() + vv.motion);
            if !vv.f.on_ground {
                vv.motion.z *= 0.91;
                vv.motion.y = (vv.motion.y - 0.08) * 0.98;
                if vv.f.pos[1] <= vv.ground_y {
                    vv.f.pos[1] = vv.ground_y;
                    vv.motion.y = 0.0;
                    vv.f.on_ground = true;
                }
            }
            vv.f.hurt_time = (vv.f.hurt_time - 1).max(0);
            w.frame();
        }
    }
    w.evidence(v, "velocity")
}

/// Somebody with this ping, as the server tells it now and then, is hit every three seconds, and each hit pushes them so many ticks later. How
/// often that did not go together.
fn pushed_later_than_their_ping(ping: fn(i64) -> i32, late: fn(i64) -> i64) -> i32 {
    let mut w = newer_world();
    let a = w.add(Sim::new(2, "Hitter"));
    let v = w.add(Sim::new(3, "Victim"));
    for hit in 0..40 {
        for t in 0..60 {
            let p = w[v].pos();
            w[a].set_pos(v3(p.x, 64.0, p.z - 2.6));
            w.look_at(a, v);
            if t == 9 {
                w[a].swing();
            }
            if t == 10 {
                w[v].hurt();
            }
            w[a].tick_animations();
            let vv = &mut w[v];
            vv.f.ping_ms = ping(hit);
            if t == 10 + late(hit) {
                // (As it goes on after the first tick: that alone could be a jump.)
                vv.motion = v3(0.0, 0.36, 0.4);
                vv.f.on_ground = false;
            }
            if vv.f.on_ground {
                vv.motion.z = if hit % 2 == 0 { -0.1 } else { 0.1 };
            }
            if vv.f.on_ground {
                vv.motion.z = -0.1;
            }
            vv.set_pos(vv.pos() + vv.motion);
            if !vv.f.on_ground {
                vv.motion = v3(0.0, (vv.motion.y - 0.08) * 0.98, vv.motion.z * 0.91);
                if vv.f.pos[1] <= vv.ground_y {
                    vv.f.pos[1] = vv.ground_y;
                    vv.motion = v3(0.0, 0.0, 0.0);
                    vv.f.on_ground = true;
                }
            }
            vv.f.hurt_time = (vv.f.hurt_time - 1).max(0);
            w.frame();
        }
    }
    w.indicator_count(v, "fakelag", "ping")
}

#[test]
fn a_push_that_does_not_fit_the_ping() {
    let near = |n: i64| 40 + (n / 10 * 7 % 20) as i32;
    assert!(pushed_later_than_their_ping(near, |n| 7 + n % 2) >= 1, "KnockbackDelay with 350 ms and more");
    assert_eq!(pushed_later_than_their_ping(near, |n| 1 + n % 3), 0, "a good connection");
    assert_eq!(pushed_later_than_their_ping(|n| 330 + (n / 10 * 7 % 40) as i32, |n| 7 + n % 2), 0, "a slow one");
    assert_eq!(pushed_later_than_their_ping(near, |n| if n % 4 == 0 { 9 } else { 2 }), 0, "a bad one");
    assert_eq!(pushed_later_than_their_ping(|_| 1, |n| 7 + n % 2), 0, "a server that hides it, as Hypixel does");
}

#[test]
fn a_push_that_comes_late() {
    assert_eq!(pushed_late(|_| Some(2)), 0, "a good connection");
    assert_eq!(pushed_late(|n| Some(1 + n * 5 % 23)), 0, "one that holds up some of the pushes");
    let never = pushed_late(|_| None);
    assert!(never >= 40, "somebody whom no hit moves: {never}");
    let some = pushed_late(|n| (n % 3 != 1).then_some(2));
    assert!(some >= 8, "somebody whom every third hit does not move: {some}");
}

/// Evidence of AutoBlock against somebody who hits every twelve ticks and is seen to block from `from` to `to` ticks after each hit.
fn blocks(ping: i32, from: i32, to: i32) -> i32 {
    blocks_with(ping, from, to, |_| 276)
}

/// The same with this in the hand, so many ticks after each hit.
fn blocks_with(ping: i32, from: i32, to: i32, item: fn(i32) -> i32) -> i32 {
    let mut w = newer_world();
    let b = w.add(Sim::new(2, "Blocker"));
    w[b].f.ping_ms = ping;
    for t in 0..20 * 30 {
        let since = t % 12;
        w[b].f.held_item = item(since);
        if since == 0 {
            w[b].swing();
        }
        w[b].f.blocking = (from..=to).contains(&since) || (from..=to).contains(&(since + 12));
        w[b].step(1.0, false);
        w.frame();
    }
    w.evidence(b, "autoblock")
}

#[test]
fn a_block_that_the_server_ended_too_late() {
    assert_eq!(blocks(50, 3, 8), 0, "somebody who lets go before each hit");
    let always = blocks(50, 0, 12);
    assert!(always >= 40, "somebody who never lets go: {always}");
    // The server heard of their last block that it was over, but not of this one, and they hit.
    assert_eq!(blocks(400, 5, 13), 0, "their own game knows that too late");
    let known = blocks(50, 5, 13);
    assert!(known >= 40, "it does not take that long on a good connection: {known}");
}

#[test]
fn a_shield_stays_up_beside_an_axe_or_a_mace() {
    use vigil_detection::body::{AXE, MACE, NOTHING, SPEAR};
    let up: [fn(i32) -> i32; 3] = [|_| AXE, |_| MACE, |_| SPEAR];
    for (n, item) in up.into_iter().enumerate() {
        assert!(blocks_with(50, 0, 12, item) >= 40, "never lets go, {n}");
        assert_eq!(blocks_with(50, 3, 8, item), 0, "lets go before each hit, {n}");
    }
    // What is dropped swings the arm too; that the hand is empty is seen at once or a tick later.
    assert_eq!(blocks_with(50, 0, 12, |t| if t < 6 { NOTHING } else { AXE }), 0, "dropped");
    assert_eq!(blocks_with(50, 0, 12, |t| if (1..6).contains(&t) { NOTHING } else { AXE }), 0, "dropped, seen later");
    assert_eq!(blocks_with(50, 0, 12, |_| 322), 0, "something that is no weapon");
}

/// Somebody holds their sword up a hundred times, a second apart, each time for so many ticks; `cut` says which of these blocks a hit ends. How
/// often they were found to be equally long.
fn held_up(game: Game, ticks: &mut dyn FnMut(i32) -> i32, cut: fn(i32) -> bool) -> i32 {
    let mut w = World::with(Engine::of(game));
    let combat = if game == Game::V1_8_9 { Combat::OneEight } else { Combat::Modern };
    w.engine.set_rules(Rules { game, trial_alerts: true, combat });
    observer(&mut w);
    let who = w.add(Sim::new(2, "Blocker"));
    w[who].f.held_item = 276;
    for n in 0..100 {
        let held = ticks(n);
        for t in 0..20 {
            w[who].f.blocking = (4..4 + held).contains(&t);
            if cut(n) && t == 3 + held {
                w[who].hurt();
            }
            w[who].step(1.0, false);
            w.frame();
        }
    }
    w.indicator_count(who, "autoblock", "length")
}

#[test]
fn every_block_equally_long() {
    let never = |_: i32| false;
    // BlockHit with "Predict": four ticks, but for the blocks that end with a hit.
    assert!(held_up(Game::V1_8_9, &mut |_| 4, never) >= 10);
    assert!(held_up(Game::V1_8_9, &mut |n| if n % 3 == 0 { 3 } else { 4 }, |n| n % 3 == 0) >= 8);
    assert_eq!(held_up(Game::V26_4_1, &mut |_| 4, never), 0, "a shield is another matter");
    // A mere click is as long as the last one.
    assert_eq!(held_up(Game::V1_8_9, &mut |_| 1, never), 0);
    assert_eq!(held_up(Game::V1_8_9, &mut |_| 2, never), 0);
    // The steadiest hands: off by a fiftieth of a second, and the ticks fall anywhere.
    for seed in 0..20 {
        for usual in [170.0, 200.0, 225.0, 250.0] {
            let mut dice = Mt19937::new(seed);
            let mut by_hand = |_: i32| {
                let bell = (0..12).map(|_| dice.canonical()).sum::<f64>() - 6.0;
                (dice.canonical() + (usual + 20.0 * bell) / 50.0) as i32
            };
            assert_eq!(held_up(Game::V1_8_9, &mut by_hand, never), 0, "{usual} {seed}");
        }
    }
}

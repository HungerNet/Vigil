//! The C++ `tests/scenarios.h` and `tests/corpus.h`: deterministic frame sequences that together exercise every
//! check, every game phase and every engine parameter. Frames depend only on the simulator
//! ([`crate::sim`]), never on the engine that listens. Statement for statement: the order of the
//! simulator's steps and of the random draws is part of the output.

use vigil_detection::types::{GameContext, Vec3, WorldFrame};

use crate::rng::{Discrete, Mt19937, UniformReal};
use crate::sim::{FrameWorld, PI, Sim, low_hop, setup_local, v3};

/// `scenarioCorpus`: every corpus scenario, in its fixed order.
pub fn scenario_corpus() -> Vec<(&'static str, Vec<WorldFrame>)> {
    vec![
        ("golden-arena", golden_arena()),
        ("phases-and-roles", phases_and_roles()),
        ("duels", duels()),
        ("multi-target", multi_target()),
        ("clickers", clickers()),
        ("movement", movement()),
        ("blocks-and-bridges", blocks_and_bridges()),
    ]
}

fn sim_at(id: i32, name: &str, pos: [f64; 3]) -> Sim {
    let mut s = Sim::new(id, name);
    s.f.pos = pos;
    s
}

/// The far-away observer most scenarios have.
fn observer() -> Sim {
    let mut s = Sim::new(1, "Observer");
    setup_local(&mut s);
    s
}

fn add_all<const N: usize>(w: &mut FrameWorld, sims: [Sim; N]) -> [usize; N] {
    sims.map(|s| w.add(s))
}

/// One tick of the victim's knockback and friction, shared by the corpus' duels and the generator's.
pub fn knocked(vic: &mut Sim) {
    if !vic.f.on_ground || vic.motion.horizontal_length() > 0.0 {
        vic.set_pos(vic.pos() + vic.motion);
        let friction = if vic.f.on_ground { 0.546 } else { 0.91 };
        vic.motion.x *= friction;
        vic.motion.z *= friction;
        if vic.f.pos[1] <= vic.ground_y {
            vic.f.pos[1] = vic.ground_y;
            vic.motion.y = 0.0;
            vic.f.on_ground = true;
        } else {
            vic.f.on_ground = false;
            vic.motion.y = (vic.motion.y - 0.08) * 0.98;
        }
    }
    calm(vic);
}

/// `if (hurtTime > 0) --hurtTime`.
pub fn calm(s: &mut Sim) {
    if s.f.hurt_time > 0 {
        s.f.hurt_time -= 1;
    }
}

/// 30 seconds of a Bed Wars match seen by a stationary observer: a legitimate sprinter (quiet), a
/// low hopper at 0.55 b/tick (Speed and BHop evidence), a walker hidden for 5 s, and a game-end
/// announcement near the end. `tests/traces/golden-arena.vtrace` is this scenario as C++ generates
/// it; the Rust simulator must produce the same frames.
pub fn golden_arena() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let sims = [
        observer(),
        sim_at(2, "Sprinter", [0.0, 64.0, 0.0]),
        sim_at(3, "LowHopper", [20.0, 64.0, 0.0]),
        sim_at(4, "Walker", [-20.0, 64.0, 0.0]),
    ];
    let [_, runner, cheat, walker] = add_all(&mut w, sims.map(|s| listed(s, 60)));
    let mut rng = Mt19937::new(20_261_126);
    let turn = UniformReal::new(-6.0, 6.0);
    let total = 20 * 30;
    for i in 0..total {
        w[runner].move_yaw += turn.sample(&mut rng);
        w[runner].f.yaw = w[runner].move_yaw as f32;
        w[runner].step(1.0, true);
        low_hop(&mut w[cheat], 0.55);
        w[walker].move_yaw += 4.0;
        w[walker].step_s(0.6, false, false);
        if i == 300 {
            w.hidden.push(walker);
        }
        if i == 400 {
            w.hidden.clear();
        }
        if i == total - 60 {
            w.chat.push(b"                                  1st Killer - Sprinter - 4".to_vec());
        }
        frames.push(w.frame());
    }
    frames
}

fn listed(mut s: Sim, ping: i32) -> Sim {
    s.f.tab_known = true;
    s.f.tab_listed = true;
    s.f.ping_ms = ping;
    s
}

/// Phases and roles: the same low-hop cheat seen in a lobby, a queue, a match and a replay, by a
/// teammate and by the local player, with ice, a knockback launch, a lag freeze and a teleport.
fn phases_and_roles() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let mut local = sim_at(1, "Observer", [0.0, 64.0, -30.0]);
    local.f.is_local = true;
    let mut mate = sim_at(3, "Mate", [-10.0, 64.0, 0.0]);
    mate.f.is_teammate = true;
    let sims = [local, sim_at(2, "Hopper", [10.0, 64.0, 0.0]), mate, sim_at(4, "Runner", [30.0, 64.0, 0.0])];
    let [local, cheat, mate, runner] = add_all(&mut w, sims.map(|s| listed(s, 80)));
    let mut rng = Mt19937::new(42);
    let turn = UniformReal::new(-5.0, 5.0);
    for ctx in [GameContext::Lobby, GameContext::Pregame, GameContext::InGame, GameContext::Replay] {
        w.context = ctx;
        if ctx == GameContext::Replay {
            w.world_changed = true;
        }
        for k in 0..260 {
            low_hop(&mut w[cheat], 0.55);
            low_hop(&mut w[mate], 0.5);
            low_hop(&mut w[local], 0.5);
            let r = &mut w[runner];
            r.move_yaw += turn.sample(&mut rng);
            r.f.yaw = r.move_yaw as f32;
            r.step(1.0, true);
            // Ice for a moment, then a knockback launch, a lag freeze and a teleport.
            let c = &mut w[cheat];
            c.f.block_below = if (60..80).contains(&k) { 79 } else { 2 };
            if k == 120 {
                c.hurt();
                c.set_pos(c.pos() + v3(0.0, 0.0, 1.6));
            }
            c.delay = 1;
            c.freeze = (150..158).contains(&k);
            if k == 200 {
                c.set_pos(c.pos() + v3(0.0, 0.0, 12.0));
            }
            frames.push(w.frame());
        }
    }
    frames
}

/// One duel pair driven like the detection suite's runDuel: the attacker hits every 12 ticks.
struct Duel {
    attacker: usize,
    victim: usize,
    distance: f64,
    aim_away: bool,
    victim_anti_kb: bool,
    legit_kb: bool,
    /// Ticks between the swing and the victim's hurt animation.
    hurt_delay: i32,
}

impl Duel {
    fn tick(&self, w: &mut FrameWorld, t: i32) {
        let at = w[self.attacker].pos();
        let vic = &mut w[self.victim];
        if t == 0 {
            vic.f.pos = [at.x, vic.ground_y, at.z + self.distance];
            vic.f.on_ground = true;
            vic.motion = Vec3::default();
        }
        w.look_at(self.attacker, self.victim);
        let att = &mut w[self.attacker];
        if self.aim_away {
            att.f.yaw += 180.0;
        }
        if t == 0 {
            att.swing();
        }
        att.tick_animations();
        let vic = &mut w[self.victim];
        if t == self.hurt_delay {
            vic.hurt();
            if !self.victim_anti_kb && self.legit_kb {
                launch(vic);
            }
        }
        knocked(vic);
        vic.f.pos[0] += if t % 2 == 0 { 0.04 } else { -0.04 };
    }
}

/// A vanilla knockback starts.
pub fn launch(vic: &mut Sim) {
    vic.motion.y = 0.3608;
    vic.motion.z += 0.4;
    vic.f.on_ground = false;
    vic.f.pos[1] += 0.0001;
}

/// Duels side by side (far apart): aim away (KillAura), long reach (Reach), no knockback
/// (Velocity), a legitimate fight, a hit from the edge of the candidate range, a hurt animation two
/// ticks after the swing (attribution window), and a crowded hit with two swinging candidates.
fn duels() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let sims = [
        observer(),
        sim_at(2, "Aura", [0.0, 64.0, 0.0]),
        sim_at(3, "AuraVictim", [0.0, 64.0, 2.6]),
        sim_at(4, "LongArm", [100.0, 64.0, 0.0]),
        sim_at(5, "ArmVictim", [100.0, 64.0, 4.3]),
        sim_at(6, "Hitter", [200.0, 64.0, 0.0]),
        sim_at(7, "NoKb", [200.0, 64.0, 2.6]),
        sim_at(8, "Fighter", [300.0, 64.0, 0.0]),
        sim_at(9, "Target", [300.0, 64.0, 2.6]),
        sim_at(10, "EdgeArm", [400.0, 64.0, 0.0]),
        sim_at(11, "EdgeVictim", [400.0, 64.0, 5.8]),
        sim_at(12, "LateHitter", [500.0, 64.0, 0.0]),
        sim_at(13, "LateVictim", [500.0, 64.0, 2.6]),
        sim_at(14, "CrowdAura", [600.0, 64.0, 0.0]),
        sim_at(15, "CrowdSwinger", [601.5, 64.0, 4.6]),
        sim_at(16, "CrowdVictim", [600.0, 64.0, 2.6]),
    ];
    let [_, aura, v1, arm, v2, hitter, nokb, fighter, target, edge, v3, late, v4, crowd_away, crowd_other, v5] =
        add_all(&mut w, sims);
    let duel = |attacker, victim, distance, aim_away, victim_anti_kb, legit_kb, hurt_delay| Duel {
        attacker,
        victim,
        distance,
        aim_away,
        victim_anti_kb,
        legit_kb,
        hurt_delay,
    };
    let pairs = [
        duel(aura, v1, 2.6, true, false, true, 1),
        duel(arm, v2, 4.3, false, false, false, 1),
        duel(hitter, nokb, 2.6, false, true, true, 1),
        duel(fighter, target, 2.6, false, false, true, 1),
        duel(edge, v3, 5.8, false, false, false, 1),
        duel(late, v4, 2.6, false, false, true, 2),
        duel(crowd_away, v5, 2.6, true, false, true, 1),
    ];
    for _ in 0..30 {
        frames.push(w.frame());
    }
    for _ in 0..24 {
        for t in 0..12 {
            for d in &pairs {
                d.tick(&mut w, t);
            }
            // A second player swings at the crowd victim at the same moment: the hit is ambiguous.
            w.look_at(crowd_other, v5);
            if t == 0 {
                w[crowd_other].swing();
            }
            w[crowd_other].tick_animations();
            frames.push(w.frame());
        }
    }
    frames
}

/// KillAura multi-targeting plus snaps: one attacker alternating between two victims.
fn multi_target() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let sims = [
        observer(),
        sim_at(2, "MultiAura", [0.0, 64.0, 0.0]),
        sim_at(3, "Left", [-2.2, 64.0, 0.5]),
        sim_at(4, "Right", [2.2, 64.0, 0.5]),
        // Robotic tracking: aim locked onto a victim circling the attacker at 5° per tick.
        sim_at(5, "Tracker", [100.0, 64.0, 0.0]),
        sim_at(6, "Circler", [100.0, 64.0, 3.0]),
        // Multi-targeting with a gap: two victims on opposite sides hit three ticks apart.
        sim_at(7, "Splitter", [200.0, 64.0, 0.0]),
        sim_at(8, "FarLeft", [197.8, 64.0, 0.5]),
        sim_at(9, "FarRight", [202.2, 64.0, 0.5]),
    ];
    let [_, a, v1, v2, tracker, circler, splitter, left, right] = add_all(&mut w, sims);
    let mut angle: f64 = 0.0;
    for _ in 0..30 {
        frames.push(w.frame());
    }
    for _ in 0..14 {
        for t in 0..12 {
            w.look_at(splitter, if t < 3 { left } else { right });
            if t == 0 || t == 3 {
                w[splitter].swing();
            }
            if t == 1 {
                w[left].hurt();
            }
            if t == 4 {
                w[right].hurt();
            }
            w[splitter].tick_animations();
            let sway = if t % 2 != 0 { 0.03 } else { -0.03 };
            for s in [left, right] {
                calm(&mut w[s]);
                w[s].f.pos[2] += sway;
            }
            angle += 5.0;
            let rad = angle * PI / 180.0;
            w[circler].f.pos = [100.0 + 3.0 * rad.sin(), 64.0, 3.0 * rad.cos()];
            w.look_at(tracker, circler);
            if t == 0 {
                w[tracker].swing();
            }
            if t == 1 {
                w[circler].hurt();
            }
            w[tracker].tick_animations();
            calm(&mut w[circler]);
            w.look_at(a, if t < 6 { v1 } else { v2 });
            if t == 0 {
                w[a].swing();
            }
            if t == 1 {
                w[v1].hurt();
                w[v2].hurt();
            }
            w[a].tick_animations();
            calm(&mut w[v1]);
            calm(&mut w[v2]);
            w[v1].f.pos[2] += sway;
            w[v2].f.pos[2] += -sway;
            frames.push(w.frame());
        }
    }
    frames
}

/// Click timing: a machine clicker, a human, a relay-floor setter and a 12-tick comboer.
fn clickers() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let sims = [
        sim_at(7, "Comboer", [52.0, 64.0, 3.0]),
        observer(),
        sim_at(2, "Clicker", [0.0, 64.0, 0.0]),
        sim_at(3, "Human", [50.0, 64.0, 0.0]),
        sim_at(4, "Floor", [100.0, 64.0, 0.0]),
        sim_at(5, "Dummy", [0.0, 64.0, 3.0]),
        sim_at(6, "Dummy2", [50.0, 64.0, 3.0]),
        sim_at(8, "FastClicker", [150.0, 64.0, 0.0]),
        sim_at(9, "Dummy3", [150.0, 64.0, 3.0]),
        // A machine clicker with nobody near (only judged when combat-only is off), and one clicking
        // every 7 ticks next to a dummy (outside the default clicking regime of 6).
        sim_at(10, "AirClicker", [250.0, 64.0, 0.0]),
        sim_at(11, "SlowClicker", [300.0, 64.0, 0.0]),
        sim_at(12, "Dummy4", [300.0, 64.0, 3.0]),
    ];
    let [comboer, _, bot, human, floor_setter, _, _, fast, _, lonely, slow, _] = add_all(&mut w, sims);
    let mut rng = Mt19937::new(3);
    let human_intervals = Discrete::new(&[0.0, 0.0, 0.0, 2.0, 5.0, 4.0, 2.0, 1.0]);
    let mut next_human = 4;
    let mut jitter_count = 0;
    let mut next_jitter = 0;
    for i in 0..20 * 40 {
        if i % 4 == 0 {
            w[bot].swing();
        }
        if i % 12 == 0 {
            w[comboer].swing();
        }
        // Nearly constant timing that never runs 20 identical intervals: 18 × 4 ticks, then 5
        // (timing consistency without a streak).
        if i == next_jitter {
            w[fast].swing();
            jitter_count += 1;
            next_jitter = i + if jitter_count % 19 == 0 { 5 } else { 4 };
        }
        next_human -= 1;
        if next_human <= 0 {
            w[human].swing();
            next_human = human_intervals.sample(&mut rng).max(3);
        }
        if i % 3 == 0 && i < 60 {
            w[floor_setter].swing();
        }
        if i % 4 == 0 {
            w[lonely].swing();
        }
        if i % 7 == 0 {
            w[slow].swing();
        }
        frames.push(w.frame());
        for s in [bot, human, floor_setter, comboer, fast, lonely, slow] {
            w[s].tick_animations();
        }
    }
    frames
}

/// Turns the airborne velocity by 9° at `speed` and drifts: the air strafer's tick.
pub fn strafe_air(s: &mut Sim) {
    let speed = s.motion.horizontal_length().max(0.30);
    s.move_yaw += 9.0;
    let rad = s.move_yaw * PI / 180.0;
    s.motion.x = -rad.sin() * speed;
    s.motion.z = rad.cos() * speed;
}

/// Movement under item use (NoSlow) and mid-air turns (BHop air strafe / acceleration).
fn movement() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let sims = [
        observer(),
        sim_at(2, "NoSlower", [0.0, 64.0, 0.0]),
        sim_at(3, "Eater", [40.0, 64.0, 0.0]),
        sim_at(4, "Strafer", [80.0, 64.0, 0.0]),
        sim_at(5, "Glider", [120.0, 64.0, 0.0]),
        sim_at(6, "Booster", [160.0, 64.0, 0.0]),
        sim_at(7, "Spammer", [-60.0, 64.0, 0.0]),
        sim_at(8, "SpamTarget", [-60.0, 64.0, 3.0]),
    ];
    let [_, cheat, legit, strafer, glider, booster, spam, _] = add_all(&mut w, sims);
    let (mut strafing, mut ground_run) = (false, 0);
    let (mut boosting, mut boost_run) = (false, 0);
    for i in 0..20 * 45 {
        let eating = (i % 60) > 10;
        for s in [cheat, legit] {
            w[s].f.held_item = 322;
            w[s].f.using_item = eating;
        }
        w[cheat].step_s(1.0, false, true);
        w[legit].step_s(if eating { 0.2 } else { 1.0 }, false, !eating);
        // Strafer: run up, jump, rotate velocity while airborne, land, repeat.
        let s = &mut w[strafer];
        if !strafing {
            s.step(1.0, ground_run >= 8);
            ground_run += 1;
            if !s.f.on_ground {
                strafing = true;
                ground_run = 0;
            }
        } else {
            strafe_air(s);
            s.step(0.0, false);
            strafing = !s.f.on_ground;
        }
        // Booster: accelerates straight ahead while airborne (BHop air acceleration).
        let b = &mut w[booster];
        if !boosting {
            b.step(1.0, boost_run >= 8);
            boost_run += 1;
            if !b.f.on_ground {
                boosting = true;
                boost_run = 0;
            }
        } else {
            b.motion.z += 0.06;
            b.step(0.0, false);
            boosting = !b.f.on_ground;
        }
        // Glider: ground speed far beyond sprinting, with a short burst every 7.5 s (Speed ground
        // and burst indicators).
        let forward = if (i % 150) >= 140 {
            1.6
        } else if (i / 100) % 2 != 0 {
            0.6
        } else {
            0.33
        };
        let g = &mut w[glider];
        g.set_pos(g.pos() + v3(0.0, 0.0, forward));
        g.f.on_ground = true;
        g.f.sprinting = true;
        // Spammer: a new swing on 20 of every 21 ticks (the animation restarts each tick), next to a
        // target: beyond the rate ceiling.
        let s = &mut w[spam];
        s.f.held_item = 276;
        s.f.swing_in_progress = true;
        s.f.swing_progress = 20 - (i % 21);
        frames.push(w.frame());
    }
    frames
}

/// Three placements per jump, on these airborne ticks.
fn places(air: i32) -> bool {
    matches!(air, 1 | 5 | 9)
}

/// Blocking and bridging: AutoBlock, Scaffold (Flat), Scaffold (Keep-Y) and LegitScaff (eagle).
fn blocks_and_bridges() -> Vec<WorldFrame> {
    let mut frames = Vec::new();
    let mut w = FrameWorld::new();
    let bridger = |id, name, x, pitch| {
        let mut s = sim_at(id, name, [x, 64.0, 0.0]);
        s.f.held_item = 1; // stone
        s.f.pitch = pitch;
        s
    };
    let sims = [
        observer(),
        sim_at(2, "Blocker", [0.0, 64.0, 0.0]),
        sim_at(3, "BlockDummy", [0.0, 64.0, 2.5]),
        bridger(4, "FlatBridger", 60.0, 80.0),
        bridger(5, "KeepYBridger", 120.0, 70.0),
        bridger(6, "Eagle", 180.0, 80.0),
        bridger(7, "SlowBridger", 240.0, 80.0),
        bridger(8, "StairBridger", 300.0, 70.0),
    ];
    let [_, blocker, dummy, flat, keepy, eagle, legit_bridger, stairs] = add_all(&mut w, sims);
    let (mut keepy_air, mut stairs_air) = (0, 0);
    for i in 0..20 * 45 {
        // AutoBlock: sword raised continuously, swinging every 5 ticks.
        w.look_at(blocker, dummy);
        let b = &mut w[blocker];
        b.f.held_item = 276;
        b.f.using_item = (i % 100) < 90;
        b.f.blocking = b.f.using_item;
        if i % 5 == 0 {
            b.swing();
        }
        b.tick_animations();
        // Flat scaffold: sprinting forward on the ground while placing every 7 ticks, looking 70°
        // down (inside the default look-down angle of 65°, outside a stricter one).
        let f = &mut w[flat];
        if i % 7 == 0 {
            f.swing();
        }
        f.step_s(1.0, false, true);
        f.f.pitch = 70.0;
        // Keep-Y on rising ground: each jump lands a quarter block higher than it took off.
        let s = &mut w[stairs];
        if s.f.on_ground {
            stairs_air = 0;
            s.ground_y += 0.25;
        } else {
            stairs_air += 1;
        }
        if !s.f.on_ground && places(stairs_air) {
            s.swing();
        }
        s.step_s(1.0, true, true);
        s.f.pitch = 70.0;
        // Keep-Y: sprint-jumps with three placements per jump, landing level.
        let k = &mut w[keepy];
        keepy_air = if k.f.on_ground { 0 } else { keepy_air + 1 };
        if !k.f.on_ground && places(keepy_air) {
            k.swing();
        }
        k.step_s(1.0, true, true);
        k.f.pitch = 70.0;
        // Eagle: walking backwards slowly, a one-tick sneak tap exactly every 8 ticks at a placement.
        let e = &mut w[eagle];
        e.move_yaw = 180.0;
        e.f.sneaking = (i % 8) == 0;
        if i % 8 == 0 {
            e.swing();
        }
        e.step_s(0.4, false, false);
        e.f.pitch = 78.0;
        // Legitimate sneak-bridging: long, irregular sneaks.
        let l = &mut w[legit_bridger];
        l.move_yaw = 180.0;
        l.f.sneaking = (i % 13) < 6;
        if i % 13 == 0 {
            l.swing();
        }
        l.step_s(0.3, false, false);
        l.f.pitch = 78.0;
        frames.push(w.frame());
    }
    frames
}

//! The C++ `tests/generator.h`: random sessions for differential testing. Each scenario is a pure function of
//! (seed, index): a frame sequence built with the simulator, the configuration snapshots the engine
//! receives and an optional marks file. Nothing here depends on the engine that later replays the
//! frames.
//!
//! A scenario mixes, per player and re-drawn every few seconds: legitimate movement, low hops, ground
//! glides and bursts, air strafes and acceleration, item use (legit and NoSlow), block-hitting, machine,
//! human and jittered clicking, flat, Keep-Y, eagle and legitimate bridging, duels (reach, aim,
//! knockback), multi-targeting and robotic tracking; plus potions, movement attributes, surfaces,
//! liquids, ladders, cobwebs, riding, ceilings, walls, burning, death, invisibility, knockback launches,
//! teleports, relay delay and cadence, lag freezes, frame drops and tick gaps; identities (invalid names,
//! NPC UUIDs, missing UUIDs, duplicate entities, name collisions, unlisted entities, entity id reuse,
//! players leaving and returning); phases, marks, and random configurations changed mid-session.
//!
//! Every draw keeps its place: where MSVC evaluates call arguments right to left, the later argument is
//! drawn first here, and the comment says so.

use vigil_detection::types::{GameContext, Vec3, WorldFrame};
use vigil_formats::config::{EngineConfig, ParamType, Schema};

use crate::corpus::{calm, knocked, launch, strafe_air};
use crate::rng::Mt19937_64;
use crate::sim::{PI, Sim, low_hop, v3};

/// `GeneratedScenario`.
#[derive(Debug, Default)]
pub struct Scenario {
    pub name: String,
    pub frames: Vec<WorldFrame>,
    /// Configuration snapshots and the frame before which each reaches the engine (-1 = before the
    /// session starts).
    pub configs: Vec<(i64, EngineConfig)>,
    /// `history/marks.json` contents (empty = no marks).
    pub marks: Vec<u8>,
}

/// Scenario `index` of the generated set `seed`.
pub fn generated_scenario(seed: u64, index: i32, schema: &Schema) -> Scenario {
    Generator::new(seed, index, schema).run()
}

/// `uuidFor`.
pub fn uuid_for(n: i32, version: i32) -> Vec<u8> {
    format!("00000000-0000-{version}000-8000-{n:012}").into_bytes()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behavior {
    Idle,
    Walk,
    Sprint,
    LowHop,
    Glide,
    Strafe,
    Boost,
    EatLegit,
    EatCheat,
    BlockHit,
    MachineClick,
    HumanClick,
    JitterClick,
    FlatBridge,
    KeepY,
    Eagle,
    SlowBridge,
    DuelAttacker,
    DuelVictim,
    Tracker,
    Circled,
    BowUser,
    MultiAura,
    Spam,
}

use Behavior as B;

const BEHAVIORS: [Behavior; 24] = [
    B::Idle,
    B::Walk,
    B::Sprint,
    B::LowHop,
    B::Glide,
    B::Strafe,
    B::Boost,
    B::EatLegit,
    B::EatCheat,
    B::BlockHit,
    B::MachineClick,
    B::HumanClick,
    B::JitterClick,
    B::FlatBridge,
    B::KeepY,
    B::Eagle,
    B::SlowBridge,
    B::DuelAttacker,
    B::DuelVictim,
    B::Tracker,
    B::Circled,
    B::BowUser,
    B::MultiAura,
    B::Spam,
];

#[derive(Clone, Debug)]
struct Actor {
    sim: Sim,
    behavior: Behavior,
    /// The frame at which the behavior is re-drawn.
    until: i32,
    /// Duel or tracking partner (index), -1 = none.
    partner: i32,
    /// Per-behavior counter.
    phase: i32,
    click_every: i32,
    speed: f64,
    duel_distance: f64,
    aim_away: bool,
    anti_kb: bool,
    legit_kb: bool,
    hurt_delay: i32,
    hidden: bool,
    hidden_until: i32,
    gone: bool,
    unlisted_until: i32,
    never_listed: bool,
    angle: f64,
    /// Multi-aura: the second victim. Jitter clicker: its clicks.
    second: i32,
    /// Rotations as a client sees them between packets (interpolated, not on the 360/256 grid).
    /// Differences of grid values are exact in float; these are not, so they exercise every
    /// float/double promotion of rotation arithmetic (P3A falsification F18).
    raw_rotation: bool,
}

impl Actor {
    fn new(sim: Sim) -> Actor {
        Actor {
            sim,
            behavior: B::Idle,
            until: 0,
            partner: -1,
            phase: 0,
            click_every: 4,
            speed: 0.5,
            duel_distance: 2.6,
            aim_away: false,
            anti_kb: false,
            legit_kb: true,
            hurt_delay: 1,
            hidden: false,
            hidden_until: -1,
            gone: false,
            unlisted_until: -1,
            never_listed: false,
            angle: 0.0,
            second: -1,
            raw_rotation: false,
        }
    }
}

const NAMES: [&str; 20] = [
    "Kestrel", "Vale", "Orrin", "Lumen", "Brisk", "Tamsin", "Quill", "Harrow", "Sable", "Ember", "Corvid", "Juniper",
    "Wren", "Talon", "Mire", "Falk", "Odessa", "Pike", "Rook", "Sorrel",
];
const ATTRIBUTES: [f64; 5] = [0.1, 0.13, 0.12, 0.15, 0.2];
/// Ice, packed ice, slime, soul sand, water.
const SURFACES: [i32; 5] = [79, 174, 165, 88, 9];
const ANNOUNCEMENTS: [&str; 5] =
    ["                  1st Killer - Someone - 7", "Reward Summary", "VICTORY!", "Winner: Team Red", "GAME OVER!"];

struct Generator<'a> {
    rng: Mt19937_64,
    schema: &'a Schema,
    out: Scenario,
    index: i32,
    actors: Vec<Actor>,
    tick: i64,
    jitter: f64,
    context: GameContext,
    chat: Vec<Vec<u8>>,
    world_changed: bool,
    frame: i32,
    stall_left: i32,
}

impl Generator<'_> {
    fn new(seed: u64, index: i32, schema: &Schema) -> Generator<'_> {
        let s = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((index as u64).wrapping_mul(0xD1B5_4A32_D192_ED03))
            .wrapping_add(1);
        Generator {
            rng: Mt19937_64::new(s),
            schema,
            out: Scenario { name: format!("gen-{index:05}"), ..Scenario::default() },
            index,
            actors: Vec::new(),
            tick: 1000,
            jitter: 0.0,
            context: GameContext::InGame,
            chat: Vec::new(),
            world_changed: false,
            frame: 0,
            stall_left: 0,
        }
    }

    fn run(mut self) -> Scenario {
        let kind = self.uni(0, 199);
        if kind == 0 {
            self.churn();
        } else {
            // `session(uni(frames), uni(players))`: the players are drawn first. A marathon (history
            // compaction, caps) or an ordinary session.
            let (players, frames) =
                if kind <= 4 { (self.uni(2, 4), self.uni(7000, 8200)) } else { (self.uni(2, 9), self.uni(150, 650)) };
            self.session(frames, players);
        }
        self.configs();
        self.out
    }

    fn uni(&mut self, lo: i32, hi: i32) -> i32 {
        self.rng.int(lo, hi)
    }
    fn real(&mut self, lo: f64, hi: f64) -> f64 {
        self.rng.real(lo, hi)
    }
    fn chance(&mut self, p: f64) -> bool {
        self.rng.real(0.0, 1.0) < p
    }
    /// An index of `actors` from `lo` on.
    fn pick_actor(&mut self, lo: i32) -> usize {
        let last = self.actors.len() as i32 - 1;
        self.uni(lo, last) as usize
    }

    fn player_name(&mut self, i: i32) -> Vec<u8> {
        let mut n = NAMES[((self.index * 7 + i * 3) % 20) as usize].to_string();
        if self.chance(0.5) {
            n += &self.uni(1, 99).to_string();
        }
        n.into_bytes()
    }

    // ── Identity ─────────────────────────────────────────────────────────────────────────────
    fn make_actors(&mut self, n: i32, local: bool) {
        self.actors.clear();
        let ping = if self.chance(0.3) { -1 } else { self.uni(20, 300) };
        for i in 0..=n {
            if i == 0 && !local {
                continue;
            }
            let id = if self.chance(0.1) { self.uni(1000, 2_000_000) } else { i + 1 };
            // `Sim(chance(0.02) ? -id : id, name)`: the name is drawn first.
            let name = if i == 0 { b"Observer".to_vec() } else { self.player_name(i) };
            let mut s = Sim::new(if self.chance(0.02) { -id } else { id }, "");
            s.f.name = name;
            s.f.uuid = uuid_for(self.index * 100 + i, 4);
            if i == 0 {
                s.f.is_local = true;
                s.f.pos = [self.real(-50.0, 50.0), 64.0, self.real(-50.0, 50.0)];
            } else {
                s.f.pos = [f64::from(i) * 40.0 + self.real(-5.0, 5.0), 64.0, self.real(-5.0, 5.0)];
                let r = self.real(0.0, 1.0);
                if r < 0.04 {
                    s.f.uuid = uuid_for(self.index * 100 + i, 2); // server NPC
                } else if r < 0.08 {
                    s.f.uuid.clear(); // unknown UUID
                } else if r < 0.12 {
                    s.f.uuid = uuid_for(self.index * 100 + i, 1); // nick
                }
                if self.chance(0.04) {
                    s.f.name = [b"[NPC] ".as_slice(), &s.f.name].concat();
                } else if self.chance(0.03) {
                    s.f.name = format!("#{id}").into_bytes();
                }
                if self.chance(0.15) {
                    s.f.is_teammate = true;
                }
                if self.chance(0.03) {
                    s.f.invisible = true;
                }
            }
            let mut a = Actor::new(s);
            a.raw_rotation = self.chance(0.35);
            a.sim.f.tab_known = self.chance(0.85);
            a.sim.f.tab_listed = true;
            if i > 0 && self.chance(0.06) {
                a.never_listed = true;
            } else if i > 0 && self.chance(0.08) {
                a.unlisted_until = self.uni(10, 90);
            }
            a.sim.f.ping_ms = if self.chance(0.2) { self.uni(20, 400) } else { ping };
            a.sim.delay = if self.chance(0.5) { 0 } else { self.uni(1, 3) };
            a.sim.cadence = if self.chance(0.6) { 1 } else { self.uni(2, 3) };
            let f = &mut a.sim.f;
            f.potions_known = self.chance(0.85);
            f.potions.speed = if self.chance(0.12) { self.uni(0, 1) } else { -1 };
            f.potions.jump_boost = if self.chance(0.05) { 0 } else { -1 };
            f.potions.count = i32::from(f.potions.speed >= 0) + i32::from(f.potions.jump_boost >= 0);
            f.potion_particles = f.potions.count > 0 || self.chance(0.05);
            if self.chance(0.5) {
                f.move_speed_attribute = ATTRIBUTES[self.uni(0, 4) as usize];
            }
            self.actors.push(a);
        }
        // Shared identities: a duplicate entity for one player, a name collision, the local name.
        let m = self.actors.len();
        if m >= 3 && self.chance(0.06) {
            let i = self.pick_actor(1);
            let mut copy = self.actors[i].clone();
            copy.sim.f.entity_id += 500;
            copy.sim.f.pos[0] += 0.5;
            self.actors.push(copy);
        }
        if m >= 3 && self.chance(0.06) {
            let a = self.uni(1, m as i32 - 1) as usize;
            let b = self.uni(1, m as i32 - 1) as usize;
            if a != b {
                self.actors[b].sim.f.name = self.actors[a].sim.f.name.clone();
                if self.chance(0.5) {
                    self.actors[b].never_listed = true;
                }
            }
        }
        if local && m >= 2 && self.chance(0.03) {
            self.actors[1].sim.f.name = self.actors[0].sim.f.name.to_ascii_uppercase();
        }
    }

    // ── Behaviors ────────────────────────────────────────────────────────────────────────────
    fn partner_for(&mut self, me: usize) -> i32 {
        if self.actors.len() < 2 {
            return -1;
        }
        for _ in 0..6 {
            let p = self.pick_actor(0);
            if p != me && self.actors[p].behavior != B::DuelAttacker {
                return p as i32;
            }
        }
        -1
    }

    fn draw(&mut self, i: usize) {
        let until = self.frame + self.uni(60, 300);
        let mut behavior = BEHAVIORS[self.uni(0, 23) as usize];
        if matches!(behavior, B::DuelVictim | B::Circled) {
            behavior = B::Sprint;
        }
        let speed = self.real(0.3, 0.7);
        let click_every = self.uni(2, 7);
        let move_yaw = self.real(-180.0, 180.0);
        let pitch = self.real(-20.0, 30.0) as f32;
        let a = &mut self.actors[i];
        a.until = until;
        a.phase = 0;
        a.behavior = behavior;
        a.speed = speed;
        a.click_every = click_every;
        a.sim.move_yaw = move_yaw;
        a.sim.f.held_item = 276;
        a.sim.f.using_item = false;
        a.sim.f.blocking = false;
        a.sim.f.sneaking = false;
        a.sim.f.pitch = pitch;
        a.sim.ground_y = a.sim.f.pos[1].floor();
        if matches!(behavior, B::MachineClick | B::HumanClick | B::JitterClick | B::Spam | B::MultiAura) {
            // Clicking is judged in combat only: stay next to someone.
            let partner = self.partner_for(i);
            self.actors[i].partner = partner;
            if behavior == B::MultiAura {
                let second = self.partner_for(i);
                self.actors[i].second = second;
                if second < 0 || second == partner {
                    self.actors[i].behavior = B::MachineClick;
                }
            }
            if partner < 0 {
                self.actors[i].behavior = B::Walk; // nobody to stand next to
            }
            self.actors[i].click_every =
                if self.actors[i].behavior == B::MultiAura { self.uni(1, 4) } else { self.uni(2, 7) };
        }
        let behavior = self.actors[i].behavior;
        if matches!(behavior, B::DuelAttacker | B::Tracker) {
            let partner = self.partner_for(i);
            self.actors[i].partner = partner;
            if partner < 0 {
                self.actors[i].behavior = B::Walk;
            } else {
                let p = &mut self.actors[partner as usize];
                p.behavior = if behavior == B::DuelAttacker { B::DuelVictim } else { B::Circled };
                p.until = until;
                p.partner = i as i32;
                let distance = if self.chance(0.3) { self.real(3.2, 5.6) } else { self.real(1.8, 3.0) };
                let aim_away = self.chance(0.25);
                let anti_kb = self.chance(0.25);
                let legit_kb = self.chance(0.7);
                let hurt_delay = self.uni(0, 3);
                let click_every = self.uni(9, 14);
                let a = &mut self.actors[i];
                a.duel_distance = distance;
                a.aim_away = aim_away;
                a.anti_kb = anti_kb;
                a.legit_kb = legit_kb;
                a.hurt_delay = hurt_delay;
                a.click_every = click_every;
            }
        }
        match self.actors[i].behavior {
            B::FlatBridge | B::KeepY | B::Eagle | B::SlowBridge => {
                let pitch = self.real(60.0, 85.0) as f32;
                self.actors[i].sim.f.held_item = 1;
                self.actors[i].sim.f.pitch = pitch;
            }
            B::EatLegit | B::EatCheat => {
                self.actors[i].sim.f.held_item = if self.chance(0.7) { 322 } else { 373 };
            }
            B::BowUser => self.actors[i].sim.f.held_item = 261,
            _ => {}
        }
    }

    fn act(&mut self, i: usize) {
        let k = self.actors[i].phase;
        self.actors[i].phase += 1;
        let behavior = self.actors[i].behavior;
        // The behaviors that draw, or that move someone else, first.
        match behavior {
            B::Idle => {
                let turn = self.real(-3.0, 3.0);
                let s = &mut self.actors[i].sim;
                s.f.yaw = (f64::from(s.f.yaw) + turn) as f32;
                s.tick_animations();
                return;
            }
            B::Walk => {
                let turn = self.real(-8.0, 8.0);
                let a = &mut self.actors[i];
                a.sim.move_yaw += turn;
                a.sim.f.yaw = a.sim.move_yaw as f32;
                a.sim.step_s(a.speed, false, false);
                return;
            }
            B::Sprint => {
                let turn = self.real(-6.0, 6.0);
                let jump = self.chance(0.9);
                let s = &mut self.actors[i].sim;
                s.move_yaw += turn;
                s.f.yaw = s.move_yaw as f32;
                s.step(1.0, jump);
                return;
            }
            B::MachineClick | B::HumanClick | B::JitterClick => {
                let every = self.actors[i].click_every;
                let swing = match behavior {
                    B::MachineClick => k % every == 0,
                    B::HumanClick => self.chance(1.0 / f64::from(every)),
                    _ => {
                        // Nearly constant timing that never runs 20 identical intervals: 18 equal
                        // intervals, then one a tick longer (timing consistency without a streak).
                        let a = &mut self.actors[i];
                        let due = k == 0 || f64::from(k) >= a.angle;
                        if due {
                            a.second += 1;
                            a.angle = f64::from(k + every + i32::from(a.second % 19 == 0));
                        }
                        due
                    }
                };
                if swing {
                    self.actors[i].sim.swing();
                }
                self.follow(i);
                self.actors[i].sim.tick_animations();
                return;
            }
            B::Spam => {
                // A new swing on 20 of every 21 ticks (the animation restarts): beyond the rate ceiling.
                let f = &mut self.actors[i].sim.f;
                f.held_item = 276;
                f.swing_in_progress = true;
                f.swing_progress = 20 - (k % 21);
                self.follow(i);
                return;
            }
            B::MultiAura => return self.multi_aura(i, k),
            B::FlatBridge => {
                let swing = k % self.uni(5, 8) == 0;
                let s = &mut self.actors[i].sim;
                if swing {
                    s.swing();
                }
                s.step_s(1.0, false, true);
                return;
            }
            B::DuelAttacker => return self.duel(i, k),
            B::Tracker => return self.track(i, k),
            _ => {}
        }
        let a = &mut self.actors[i];
        let s = &mut a.sim;
        match behavior {
            B::LowHop => low_hop(s, a.speed + 0.1),
            B::Glide => {
                let rad = s.move_yaw * PI / 180.0;
                let v = if (k % 150) >= 140 { 1.6 } else { a.speed };
                s.set_pos(s.pos() + v3(-rad.sin() * v, 0.0, rad.cos() * v));
                s.f.on_ground = true;
                s.f.sprinting = true;
                s.tick_animations();
            }
            B::Strafe | B::Boost if s.f.on_ground => s.step(1.0, k % 10 >= 8),
            B::Strafe => {
                strafe_air(s);
                s.step(0.0, false);
            }
            B::Boost => {
                s.motion.z += 0.06;
                s.step(0.0, false);
            }
            B::EatLegit | B::EatCheat => {
                let eating = (k % 60) > 10;
                s.f.using_item = eating;
                if behavior == B::EatCheat {
                    s.step_s(1.0, false, true);
                } else {
                    s.step_s(if eating { 0.2 } else { 1.0 }, false, !eating);
                }
            }
            B::BlockHit => {
                s.f.held_item = 276;
                s.f.using_item = (k % 100) < 90;
                s.f.blocking = s.f.using_item;
                if k % a.click_every == 0 {
                    s.swing();
                }
                s.tick_animations();
            }
            B::KeepY => {
                if !s.f.on_ground && k % 4 == 1 {
                    s.swing();
                }
                s.step_s(1.0, true, true);
            }
            B::Eagle => {
                s.move_yaw = 180.0;
                s.f.sneaking = (k % 8) == 0;
                if k % 8 == 0 {
                    s.swing();
                }
                s.step_s(0.4, false, false);
            }
            B::SlowBridge => {
                s.move_yaw = 180.0;
                s.f.sneaking = (k % 13) < 6;
                if k % 13 == 0 {
                    s.swing();
                }
                s.step_s(0.3, false, false);
            }
            B::BowUser => {
                if k % 20 == 0 {
                    s.swing();
                }
                s.step_s(0.5, false, false);
            }
            // DuelVictim, Circled: moved by the partner.
            _ => {}
        }
    }

    fn duel(&mut self, i: usize, k: i32) {
        let v = self.actors[i].partner as usize;
        let t = k % self.actors[i].click_every;
        if t == 0 {
            let at = self.actors[i].sim.pos();
            let z = at.z + self.actors[i].duel_distance;
            let vic = &mut self.actors[v].sim;
            vic.f.pos = [at.x, vic.ground_y, z];
            vic.f.on_ground = true;
            vic.motion = Vec3::default();
        }
        let at = self.actors[v].sim.pos();
        let a = &mut self.actors[i];
        a.sim.look_at_pos(at);
        if a.aim_away {
            a.sim.f.yaw += 180.0;
        }
        if t == 0 {
            a.sim.swing();
        }
        a.sim.tick_animations();
        let (hurt, knock) = (t == a.hurt_delay, !a.anti_kb && a.legit_kb);
        let vic = &mut self.actors[v].sim;
        if hurt {
            vic.hurt();
            if knock {
                launch(vic);
            }
        }
        knocked(vic);
        vic.f.pos[0] += if k % 2 == 0 { 0.04 } else { -0.04 };
    }

    /// Stays within reach of the partner.
    fn follow(&mut self, i: usize) {
        let p = self.actors[i].partner;
        if p < 0 || p >= self.actors.len() as i32 {
            return;
        }
        let at = self.actors[p as usize].sim.pos();
        let s = &mut self.actors[i].sim;
        s.f.pos = [at.x + 1.8, at.y, at.z + 1.2];
        s.f.on_ground = true;
        s.look_at_pos(at);
    }

    /// Two victims on opposite sides, hit a few ticks apart (KillAura multi-target and snaps).
    fn multi_aura(&mut self, i: usize, k: i32) {
        let (v1, v2) = (self.actors[i].partner as usize, self.actors[i].second as usize);
        let t = k % 12;
        if t == 0 {
            let at = self.actors[i].sim.pos();
            for (v, side) in [(v1, -2.2), (v2, 2.2)] {
                let s = &mut self.actors[v].sim;
                s.f.pos = [at.x + side, s.ground_y, at.z + 0.5];
                s.f.on_ground = true;
            }
        }
        let every = self.actors[i].click_every;
        let at = self.actors[if t < every { v1 } else { v2 }].sim.pos();
        let s = &mut self.actors[i].sim;
        s.look_at_pos(at);
        if t == 0 || t == every {
            s.swing();
        }
        if t == 1 {
            self.actors[v1].sim.hurt();
        }
        if t == every + 1 {
            self.actors[v2].sim.hurt();
        }
        self.actors[i].sim.tick_animations();
        let sway = if t % 2 != 0 { 0.03 } else { -0.03 };
        self.actors[v1].sim.f.pos[2] += sway;
        self.actors[v2].sim.f.pos[2] += -sway;
    }

    fn track(&mut self, i: usize, k: i32) {
        let c = self.actors[i].partner as usize;
        let step = if self.actors[i].duel_distance > 3.0 { 7.0 } else { 5.0 };
        let at = self.actors[i].sim.pos();
        let circled = &mut self.actors[c];
        circled.angle += step;
        let rad = circled.angle * PI / 180.0;
        circled.sim.f.pos = [at.x + 3.0 * rad.sin(), circled.sim.ground_y, at.z + 3.0 * rad.cos()];
        let target = circled.sim.pos();
        let s = &mut self.actors[i].sim;
        s.look_at_pos(target);
        if k % 12 == 0 {
            s.swing();
        }
        s.tick_animations();
        let circled = &mut self.actors[c].sim;
        if k % 12 == 1 {
            circled.hurt();
        }
        calm(circled);
    }

    /// `window`: a flag that switches on with one probability and off with another.
    fn window(&mut self, flag: bool, start: f64, stop: f64) -> bool {
        if flag { !self.chance(stop) } else { self.chance(start) }
    }

    /// Random situations layered over the behavior.
    fn events(&mut self, i: usize) {
        self.actors[i].sim.f.block_below = 2;
        if self.chance(0.004) {
            let d = v3(self.real(-2.0, 2.0), 0.2, self.real(-2.0, 2.0));
            let mask = self.uni(0, 255) as u8;
            let s = &mut self.actors[i].sim;
            s.hurt();
            s.set_pos(s.pos() + d);
            s.f.wall_mask = mask;
            s.f.wall_near = mask != 0;
        }
        if self.chance(0.002) {
            let d = v3(self.real(-15.0, 15.0), 0.0, self.real(-15.0, 15.0)); // teleport
            let s = &mut self.actors[i].sim;
            s.set_pos(s.pos() + d);
        }
        if self.chance(0.01) {
            self.actors[i].sim.freeze = !self.actors[i].sim.freeze;
        }
        if self.actors[i].sim.freeze && self.chance(0.15) {
            self.actors[i].sim.freeze = false;
        }
        macro_rules! window {
            ($flag:ident, $start:expr, $stop:expr) => {
                self.actors[i].sim.f.$flag = self.window(self.actors[i].sim.f.$flag, $start, $stop)
            };
        }
        window!(in_water, 0.002, 0.08);
        window!(on_ladder, 0.002, 0.15);
        window!(in_web, 0.001, 0.2);
        window!(riding, 0.001, 0.05);
        window!(burning, 0.002, 0.1);
        let sneaks = if matches!(self.actors[i].behavior, B::Eagle | B::SlowBridge) { 0.0 } else { 0.003 };
        window!(sneaking, sneaks, 0.2);
        if self.chance(0.003) {
            self.actors[i].sim.f.block_below = SURFACES[self.uni(0, 4) as usize];
        }
        if self.chance(0.002) {
            let s = &mut self.actors[i].sim;
            s.ceiling_y = s.ground_y + 2.0;
            s.f.block_above_head = 1;
        } else if self.actors[i].sim.ceiling_y > 0.0 && self.chance(0.05) {
            let s = &mut self.actors[i].sim;
            s.ceiling_y = 0.0;
            s.f.block_above_head = 0;
        }
        if self.chance(0.0015) {
            let f = &mut self.actors[i].sim.f;
            f.dead = true;
            f.health = 0.0;
        } else if self.actors[i].sim.f.dead && self.chance(0.2) {
            let f = &mut self.actors[i].sim.f;
            f.dead = false;
            f.health = 20.0;
        }
        if self.actors[i].sim.f.potions_known && self.chance(0.002) {
            self.actors[i].sim.f.potions.speed =
                if self.actors[i].sim.f.potions.speed >= 0 { -1 } else { self.uni(0, 2) };
        }
        let f = &mut self.actors[i].sim.f;
        f.sprint_modifier = f.sprinting && f.move_speed_attribute > 0.0;
    }

    fn visibility(&mut self, i: usize) {
        if self.actors[i].gone {
            return;
        }
        let local = self.actors[i].sim.f.is_local;
        if self.actors[i].hidden && self.frame >= self.actors[i].hidden_until {
            self.actors[i].hidden = false;
        }
        if !self.actors[i].hidden && !local && self.chance(0.002) {
            self.actors[i].hidden = true;
            let ticks = if self.chance(0.6) { self.uni(5, 35) } else { self.uni(41, 90) };
            self.actors[i].hidden_until = self.frame + ticks;
        }
        if !local && self.chance(0.0004) {
            self.actors[i].gone = true;
        }
        // Entity id reuse: the same entity id now carries another player.
        if !local && self.chance(0.0008) {
            self.actors[i].sim.f.uuid = uuid_for(self.index * 100 + 50 + self.uni(0, 49), 4);
            let n = self.uni(20, 40);
            self.actors[i].sim.f.name = self.player_name(n);
        }
        let a = &mut self.actors[i];
        a.sim.f.tab_listed = !a.never_listed && self.frame >= a.unlisted_until;
    }

    fn emit_frame(&mut self) {
        self.tick += 1;
        let mut w = WorldFrame { tick: self.tick, ..WorldFrame::default() };
        if self.chance(0.004) {
            self.tick += i64::from(self.uni(1, 4)); // tick gap
        }
        let jitter = self.jitter;
        w.time_ms = self.tick as f64 * 50.0 + if jitter != 0.0 { self.real(-jitter, jitter) } else { 0.0 };
        w.skipped_ticks = if self.chance(0.01) { self.uni(1, 8) } else { 0 };
        w.context = self.context;
        if self.context == GameContext::InGame {
            w.context_detail = b"Bed Wars".to_vec();
        }
        w.chat = std::mem::take(&mut self.chat);
        w.world_changed = std::mem::take(&mut self.world_changed);
        for i in 0..self.actors.len() {
            if self.actors[i].hidden || self.actors[i].gone {
                continue;
            }
            let mut pf = self.actors[i].sim.relay_frame();
            if self.actors[i].raw_rotation {
                let (yaw, pitch) = (f64::from(self.actors[i].sim.f.yaw), f64::from(self.actors[i].sim.f.pitch));
                pf.yaw = (yaw + self.real(-0.7, 0.7)) as f32;
                pf.pitch = vigil_detection::cpp::clamp(pitch + self.real(-0.7, 0.7), -90.0, 90.0) as f32;
            }
            w.players.push(pf);
        }
        self.out.frames.push(w);
    }

    fn session(&mut self, frames: i32, players: i32) {
        let local = self.chance(0.85);
        self.make_actors(players, local);
        self.jitter = if self.chance(0.3) { self.real(0.5, 4.0) } else { 0.0 };
        self.tick = i64::from(if self.chance(0.1) { self.uni(0, 50) } else { 1000 + self.uni(0, 100_000) });
        let mut segment_end = 0;
        self.frame = 0;
        while self.frame < frames {
            if self.frame >= segment_end {
                let next = match self.uni(0, 9) {
                    0..5 => GameContext::InGame,
                    5..7 => GameContext::Pregame,
                    7 => GameContext::Lobby,
                    8 => GameContext::Replay,
                    _ => GameContext::Unknown,
                };
                segment_end =
                    self.frame + if next == GameContext::Unknown { self.uni(1, 3) } else { self.uni(40, 320) };
                if self.frame > 0 && self.chance(0.3) {
                    self.world_changed = true;
                }
                self.context = next;
            }
            if self.context == GameContext::InGame && self.chance(0.003) {
                let line = ANNOUNCEMENTS[self.uni(0, 4) as usize];
                self.chat.push(line.as_bytes().to_vec());
            }
            if self.chance(0.004) {
                self.chat.push(b"[MVP+] Someone: winner: me lol".to_vec());
            }
            for i in 0..self.actors.len() {
                if self.frame >= self.actors[i].until {
                    self.draw(i);
                }
            }
            for i in 0..self.actors.len() {
                self.act(i);
                self.events(i);
                self.visibility(i);
            }
            // A server stall: nobody's position arrives for a moment, then everyone catches up.
            if self.stall_left == 0 && self.chance(0.003) {
                self.stall_left = self.uni(4, 12);
            }
            if self.stall_left > 0 {
                self.stall_left -= 1;
                for a in &mut self.actors {
                    a.sim.freeze = self.stall_left > 0;
                }
            }
            self.emit_frame();
            self.frame += 1;
        }
        self.marks();
    }

    /// Hundreds of players passing through many short games: the session grows past 400 records and
    /// earlier scenes are pruned.
    fn churn(&mut self) {
        self.context = GameContext::InGame;
        for frame in 0..1400 {
            self.frame = frame;
            if frame % 60 == 0 {
                self.actors.clear();
                self.world_changed = frame > 0;
                self.context = if frame % 120 == 0 { GameContext::InGame } else { GameContext::Pregame };
                for i in 0..40 {
                    let n = frame / 60 * 40 + i;
                    let mut s = Sim::new(i + 1, &format!("P{n}"));
                    s.f.uuid = uuid_for(900_000 + n, 4);
                    s.f.pos = [f64::from(i) * 5.0, 64.0, 0.0];
                    s.f.tab_known = true;
                    s.f.tab_listed = true;
                    let mut a = Actor::new(s);
                    a.behavior = if i % 7 == 0 { B::LowHop } else { B::Walk };
                    a.until = 1 << 30;
                    self.actors.push(a);
                }
            }
            for i in 0..self.actors.len() {
                self.act(i);
            }
            self.emit_frame();
        }
    }

    fn marks(&mut self) {
        if !self.chance(0.3) || self.actors.len() < 2 {
            return;
        }
        let mut players: Vec<u8> = Vec::new();
        let mut add = |key: Vec<u8>, name: &[u8], watch: bool, confirmed: bool, exempt: bool| {
            if !players.is_empty() {
                players.push(b',');
            }
            for part in [b"\"".as_slice(), &key, b"\":{\"name\":\"", name] {
                players.extend_from_slice(part);
            }
            players.extend_from_slice(
                format!(
                    "\",\"watch\":{watch},\"confirmed\":{confirmed},\"exempt\":{exempt},\
                     \"added\":1764201600000,\"updated\":1764201600000,\"reasons\":[]}}"
                )
                .as_bytes(),
            );
        };
        for _ in 0..self.rng.int(1, 3) {
            let f = &self.actors[self.rng.int(0, self.actors.len() as i32 - 1) as usize].sim.f;
            let name = &f.name;
            if name.is_empty() || name.iter().any(|c| matches!(c, b'"' | b'\\')) {
                continue;
            }
            let r = self.rng.real(0.0, 1.0);
            let own = if f.uuid.is_empty() { [b"name:".as_slice(), name].concat() } else { f.uuid.clone() };
            let user = [b"user:".as_slice(), &name.to_ascii_lowercase()].concat();
            if r < 0.4 {
                add(own, name, false, false, true);
            } else if r < 0.7 {
                add(user, name, false, false, true); // added by name, exempt: binds when seen
            } else if r < 0.85 {
                add(user, name, true, false, false);
            } else {
                add(own, name, true, true, false);
            }
        }
        if !players.is_empty() {
            self.out.marks = [b"{\"format\":2,\"players\":{".as_slice(), &players, b"}}"].concat();
        }
    }

    // ── Configurations ───────────────────────────────────────────────────────────────────────
    fn perturb(&mut self, c: &mut EngineConfig, count: i32) {
        let schema = self.schema;
        for _ in 0..count {
            let id = self.uni(0, schema.params.len() as i32 - 1) as usize;
            let p = &schema.params[id];
            c.values[id] = match p.ty {
                ParamType::Bool => toggled(c.values[id]),
                ParamType::Choice => f64::from(self.uni(0, p.choices.len() as i32 - 1)),
                ParamType::Int => f64::from(self.uni(p.min as i32, p.max as i32)),
                ParamType::Float if p.step > 0.0 => {
                    let steps = ((p.max - p.min) / p.step + 1e-9).floor() as i32;
                    p.min + f64::from(self.uni(0, steps)) * p.step
                }
                ParamType::Float => self.real(p.min, p.max),
            };
        }
    }

    fn configs(&mut self) {
        let schema = self.schema;
        let set = |c: &mut EngineConfig, key: &str, v: f64| {
            if let Some(id) = schema.find(key.as_bytes()) {
                c.values[id] = v;
            }
        };
        let mut c = EngineConfig::defaults(schema);
        let mut any = false;
        if self.chance(0.7) {
            let n = self.uni(0, 12);
            self.perturb(&mut c, n);
            any = true;
        }
        if self.chance(0.35) {
            // Debug output exercises every debug line's formatting.
            for check in ["killaura", "reach", "autoclicker", "velocity", "bhop", "keepy", "legitscaff"] {
                if self.chance(0.6) {
                    set(&mut c, &format!("checks.{check}.debug"), 1.0);
                }
            }
            any = true;
        }
        if self.chance(0.15) {
            set(&mut c, "general.runIn.lobby", 1.0);
            set(&mut c, "general.runIn.pregame", 1.0);
            any = true;
        }
        if self.chance(0.1) {
            set(&mut c, "general.analyzeSelf", 1.0);
            set(&mut c, "exempt.teammates", 0.0);
            any = true;
        }
        if self.chance(0.03) {
            set(&mut c, "general.monitoring", 0.0);
            any = true;
        }
        if any || self.chance(0.5) {
            self.out.configs.push((-1, c.clone()));
        }
        let changes = if self.chance(0.35) { self.uni(1, 3) } else { 0 };
        let total = self.out.frames.len() as i32;
        if total > 2 {
            for _ in 0..changes {
                let at = self.uni(1, total - 1);
                if self.chance(0.25) {
                    let on = schema.find(b"general.monitoring").expect("a parameter of every engine");
                    c.values[on] = toggled(c.values[on]);
                } else {
                    let n = self.uni(1, 6);
                    self.perturb(&mut c, n);
                }
                self.out.configs.push((i64::from(at), c.clone()));
            }
        }
        self.out.configs.sort_by_key(|c| c.0); // stable, as std::stable_sort
    }
}

/// A Bool parameter's other value.
pub fn toggled(v: f64) -> f64 {
    if v != 0.0 { 0.0 } else { 1.0 }
}

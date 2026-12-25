//! `checks/velocity.cpp` — players who do not move when hit (anti-knockback).

use super::flight::{self, Kept, Step};
use super::prelude::*;
use crate::crowd::Moved;
use crate::rules::{Combat, Game};
use crate::types::octant_of;

#[derive(Clone)]
struct Pending {
    hit_tick: Tick,
    pos0: Vec3,
    pre_velocity: Vec3,
    dir: Vec3,
    ceiling: bool,
    walls: u8,
    attacker: Text,
    sprint_hit: bool,
    delay: i32,
    ping: i32,
}

/// Somebody who stood on the ground was hit: the way through the air that follows.
struct Flight {
    hurt: Tick,
    y0: f64,
    /// The last position that arrived, and when.
    at: (Vec3, Tick),
    /// The first step up, and what of it was left in the next.
    first: Option<Step>,
    peak: f64,
    walls: u8,
    judged: bool,
}

#[derive(Default)]
struct VelocityState {
    pending: Vec<Pending>,
    flight: Option<Flight>,
}

const UNKNOWN_PING_DELAY: i32 = 6;
const MAX_DELAY: i32 = 12;
/// Others who are lifted (blocks) and pushed (part of what Minecraft would) at least so far are treated as in Minecraft. People run against a
/// push, so half of it is much.
const USUAL_RISE: f64 = 0.4;
const USUAL_PUSH: f64 = 0.5;
/// So long after a hit the push must have arrived (ticks): a connection of about half a second.
const ARRIVES: Tick = 14;
/// Less than this nobody can tell (blocks).
const LITTLE: f64 = 0.15;
/// Positions come every second tick; behind a longer pause nobody knows what was left out.
const PAUSE: Tick = 4;
/// Who was slower than this (blocks a tick) when their positions stopped coming stood still from then on: that is why none came.
const STANDS: f64 = 0.1;

fn response_delay(ping_ms: i32) -> i32 {
    if ping_ms < 0 {
        return UNKNOWN_PING_DELAY;
    }
    cpp::clamp(cpp::to_int((f64::from(ping_ms) / 50.0).ceil()) + 3, 3, MAX_DELAY)
}

/// How fast somebody was on their way (blocks a tick) before the pause that ends with the position of this tick.
fn before_the_pause(t: &PlayerTrack) -> f64 {
    let last = t.update_tick_at(1);
    (2..t.size()).find(|&k| t.update_tick_at(k) != last).map_or(0.0, |k| {
        (pos(t.back(1)) - pos(t.back(k))).horizontal_length() / (last - t.update_tick_at(k)).max(1) as f64
    })
}

fn expected_push(game: Game, along: f64, sprint_hit: bool, ticks: i32) -> f64 {
    let mut v = if game == Game::V1_8_9 {
        0.5 * along + 0.4 + if sprint_hit { 0.5 } else { 0.0 }
    } else if sprint_hit {
        // The server knows nothing of how the victim runs. It pushes them twice: by 0.4, then by 0.5 with half of the first left.
        0.7
    } else {
        0.4
    };
    let mut d = 0.0;
    for n in 0..ticks {
        d += v;
        // They leave the ground with the first step, which still has the ground's friction.
        let slows =
            if n == 0 && game != Game::V1_8_9 { mc::AIR_FRICTION * mc::GROUND_SLIPPERINESS } else { mc::AIR_FRICTION };
        v = v * slows - mc::AIR_CONTROL_SPRINT;
    }
    cpp::max(0.0, d)
}

#[derive(Debug, Default)]
struct Velocity {
    i_vert: i32,
    i_horiz: i32,
    eval_ticks: ParamId,
    min_rise: ParamId,
    min_push: ParamId,
    /// What the C++ engine did not look at.
    newer: bool,
    i_cut: i32,
    min_kept: ParamId,
}

pub fn make(newer: bool) -> Check {
    let mut b = CheckBase::new(
        "velocity",
        "Velocity",
        CheckCategory::Combat,
        "Reduced or cancelled knockback",
        "Knockback lifts a grounded player about 0.4 blocks per tick and pushes them away from the attacker. Vigil waits for the victim's response to arrive (their ping plus the server's relay) and compares the rise and push with vanilla physics. Hits that may not be melee, and victims who are burning, against a wall, under a ceiling, in water, cobwebs or on ladders, are skipped.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 45.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Velocity { newer, ..Velocity::default() }))
}

impl CheckImpl for Velocity {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(VelocityState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions", "Hurt animations", "Player latency"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_vert = r.indicator(
            "vertical",
            "Vertical knockback",
            "The victim barely rose after a hit that lifts any grounded player.",
            1.5,
        );
        self.i_horiz =
            r.indicator("horizontal", "Horizontal knockback", "The victim was not pushed away from the attacker.", 1.0);
        self.eval_ticks = r.int(
            "evalTicks",
            "Observation window",
            5,
            range(3.0, 10.0, 1.0, 0, "ticks"),
            "How many ticks of the victim's response are observed, after their latency.",
        );
        self.min_rise = r.float(
            "minRise",
            "Minimum rise",
            0.12,
            range(0.02, 0.4, 0.01, 2, "blocks"),
            "A grounded victim rising less than this after a hit counts as evidence. Vanilla knockback rises over 0.6 blocks.",
        );
        r.preset(self.min_rise, 0.07, 0.12, 0.18);
        self.min_push = r.float(
            "minPush",
            "Minimum push",
            0.15,
            range(0.02, 0.6, 0.01, 2, "blocks"),
            "Displacement away from the attacker below which the push counts as cancelled.",
        );
        r.preset(self.min_push, 0.08, 0.15, 0.22);
        if !self.newer {
            return;
        }
        self.i_cut = r.indicator(
            "cut",
            "Push cut short",
            "The push began as usual and then stopped in the air, where no key can stop it.",
            1.2,
        );
        self.min_kept = r.float(
            "minKept",
            "Least that is left",
            50.0,
            range(10.0, 90.0, 5.0, 0, "%"),
            "How much of a push must be left after its first moment, of the least that Minecraft leaves to somebody who steers against it and hits back.",
        );
        r.preset(self.min_kept, 35.0, 50.0, 60.0);
    }

    fn on_hit_taken(
        &self,
        ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        attacker: &PlayerTrack,
        victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        let st = state::<VelocityState>(s);
        if ev.candidates != 1 || !ev.victim_on_ground {
            return;
        }
        if ev.reach > 3.6 || ev.aim_outside > 15.0 {
            return;
        }
        let ex = ctx.exemptions(victim);
        if ex.liquid || ex.web || ex.climbing || ex.riding || ex.teleport || ex.dead || ex.fresh || ex.stall {
            return;
        }
        let k = victim.back_to(ctx.game(), ev.tick);
        if !victim.has(k + 1) {
            return;
        }
        let at_hit = victim.back(cpp::max(0, k));
        if at_hit.burning || victim.back(k + 1).burning {
            return;
        }
        st.pending.push(Pending {
            hit_tick: ev.tick,
            pos0: pos(victim.back(k + 1)),
            pre_velocity: victim.velocity_fresh(k + 1, 4).horizontal(),
            dir: ev.knockback_dir,
            ceiling: mc::is_solidish(at_hit.block_above_head),
            walls: at_hit.wall_mask,
            attacker: attacker.name().to_vec(),
            // Where a pause follows each attack, running adds to the push only after the whole pause, which nobody else can see.
            sprint_hit: ev.attacker_sprinting && ctx.combat() == Combat::OneEight,
            ping: at_hit.ping_ms,
            delay: response_delay(at_hit.ping_ms),
        });
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<VelocityState>(s);
        if self.newer {
            self.fly(ctx, t, &mut st.flight);
        }
        if st.pending.is_empty() {
            return;
        }
        let now = ctx.tick();
        let window = ctx.config().i(self.eval_ticks);
        let mut i = 0;
        while i < st.pending.len() {
            let p = &st.pending[i];
            if now - p.hit_tick < Tick::from(p.delay + window) {
                i += 1;
                continue;
            }
            let p = st.pending.remove(i);
            self.evaluate(ctx, t, &p);
        }
    }
}

impl Velocity {
    /// Follows somebody through the air after a hit: how the push begins is the server's doing, how it goes on is Minecraft's.
    fn fly(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, flight: &mut Option<Flight>) {
        let now = ctx.tick();
        let here = pos(t.cur());
        if t.hurt_started() {
            let before = t.back(1);
            // (A second hit pushes them again: what is left of the first is nothing that anybody can tell.)
            *flight = (t.has(1) && before.on_ground && !before.burning && !before.riding).then(|| Flight {
                hurt: now,
                y0: 0.0,
                at: (pos(before), t.update_tick_at(1)),
                first: None,
                peak: 0.0,
                walls: 0,
                judged: false,
            });
        }
        let Some(f) = flight.as_mut() else { return };
        let ex = ctx.exemptions(t);
        if now - f.hurt > ARRIVES + 12
            || ex.liquid
            || ex.web
            || ex.climbing
            || ex.riding
            || ex.teleport
            || ex.dead
            || ex.stall
            || mc::is_solidish(t.cur().block_above_head)
        {
            *flight = None;
            return;
        }
        f.walls |= t.cur().wall_mask;
        if !t.position_updated() {
            return;
        }
        let step = Step { way: here - f.at.0, ticks: (now - f.at.1) as i32 };
        f.at = (here, now);
        let Some(first) = f.first else {
            if step.way.y > 0.2 && !t.cur().on_ground {
                if now - f.hurt > ARRIVES {
                    *flight = None;
                } else {
                    // (Between the hit and the push they can have come to stand elsewhere.)
                    (f.y0, f.peak) = (here.y - step.way.y, step.way.y);
                    // (Who ran when their positions stopped coming went on running until the push: nobody can tell how much of this step was
                    // the push.)
                    f.judged = step.ticks > flight::MOST && before_the_pause(t) > STANDS;
                    f.first = Some(step);
                }
            }
            return;
        };
        f.peak = cpp::max(f.peak, here.y - f.y0);
        if Tick::from(step.ticks) > PAUSE {
            *flight = None;
            return;
        }
        let limit = ctx.config().value(self.min_kept) / 100.0;
        if !f.judged && !t.cur().on_ground {
            f.judged = true;
            let hits = (0..=step.ticks + 2).any(|k| t.back(k).swing_in_progress);
            let dir = first.way.horizontal();
            let oct = octant_of(dir.x, dir.z);
            let blocking = ((1u32 << oct) | (1u32 << ((oct + 1) & 7)) | (1u32 << ((oct + 7) & 7))) as u8;
            if let Some(Kept { along: kept, anywhere, least }) = flight::kept(first, step, hits)
                && least >= LITTLE
            {
                if ctx.debug_enabled() {
                    ctx.debug(t, fmt!("push of %.2f kept %.2f of at least %.2f", dir.horizontal_length(), kept, least));
                }
                // (Who goes on as far as that, but on another way, was not stopped: the first step held some way of their own.)
                if kept < limit && anywhere < 1.0 && f.walls & blocking == 0 {
                    let left = step.way.dot(&dir) / dir.horizontal_length();
                    ctx.emit(
                        t,
                        self.i_cut,
                        cpp::clamp(1.0 - kept, 0.5, 1.0) as f32,
                        fmt!("The push stopped after %.2f blocks", dir.horizontal_length()),
                        fmt!(
                            "A hit moved %s by %.2f blocks, and then by only %.2f more in the next %d ticks, in the air. Whoever steers against it with all their might is still carried on by at least %.2f.",
                            t.name(),
                            dir.horizontal_length(),
                            cpp::max(0.0, left),
                            step.ticks,
                            least
                        ),
                        vec![
                            V::limited("Carried on", cpp::max(0.0, left), "blocks", least * limit),
                            V::expected("The least in Minecraft", least, "blocks"),
                            V::plain("First moment of the push", dir.horizontal_length(), "blocks"),
                        ],
                        none(),
                    );
                    *flight = None;
                    return;
                }
            }
        }
        // Down again where they were: how high they came is settled.
        if t.cur().on_ground {
            let settled = here.y <= f.y0 + 0.02;
            if let Some(peak) = flight::peak(first.way.y)
                && settled
                && f.peak < peak * limit
            {
                ctx.emit(
                    t,
                    self.i_cut,
                    cpp::clamp(1.0 - f.peak / peak, 0.5, 1.0) as f32,
                    fmt!("Fell back after rising %.2f blocks", f.peak),
                    fmt!(
                        "A hit lifted %s by %.2f blocks in its first moment. From there Minecraft carries everybody to at least %.2f; they came down again at %.2f, with nothing above them.",
                        t.name(),
                        first.way.y,
                        peak,
                        f.peak
                    ),
                    vec![
                        V::limited("Highest point", f.peak, "blocks", peak * limit),
                        V::expected("In Minecraft", peak, "blocks"),
                    ],
                    none(),
                );
            }
            *flight = None;
        }
    }

    fn evaluate(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, p: &Pending) {
        let cfg = ctx.config();
        let now = ctx.tick();
        let observed = (now - p.hit_tick) as i32;
        let k_hit = if ctx.game() == Game::V1_8_9 { observed } else { t.back_to(ctx.game(), p.hit_tick) };
        if !t.has(k_hit + 1) {
            return;
        }
        let ex = ctx.exemptions(t);
        if ex.liquid || ex.web || ex.climbing || ex.teleport || ex.riding || ex.stall {
            return;
        }

        // Data from after the earliest possible response, without a lag gap.
        let mut late_updates = 0;
        for k in 0..k_hit {
            if t.update_tick_at(k) > p.hit_tick + Tick::from(p.delay) - 1
                && (k == 0 || t.update_tick_at(k) != t.update_tick_at(k - 1))
            {
                late_updates += 1;
            }
        }
        let gap = t.max_update_gap(k_hit);
        let quality = t.data_quality(k_hit);
        let (mut max_rise, mut push) = (-1e9, -1e9);
        // Who runs at the attacker, or begins to after the hit, does so until it reaches them, and that way is not the push's: it counts
        // from where they turned round. (The C++ engine measured from the hit.)
        let turns = ctx.careful();
        let mut nearest = 0.0;
        let mut k = k_hit - 1;
        while k >= 0 {
            let bp = pos(t.back(k));
            max_rise = cpp::max(max_rise, bp.y - p.pos0.y);
            let away = (bp - p.pos0).horizontal().dot(&p.dir);
            if turns {
                nearest = cpp::min(nearest, away);
            }
            push = cpp::max(push, away - nearest);
            k -= 1;
        }
        let expected =
            expected_push(ctx.game(), p.pre_velocity.dot(&p.dir), p.sprint_hit, cpp::clamp(observed - p.delay, 1, 6));
        let ping_text = if p.ping >= 0 { fmt!("%d ms", p.ping) } else { text("unknown") };

        if ctx.debug_enabled() {
            let line = fmt!(
                "kb from %s rise=%.3f push=%.3f expected=%.3f delay=%d late=%d gap=%d q=%.2f ceiling=%d walls=%02x",
                &p.attacker,
                max_rise,
                push,
                expected,
                p.delay,
                late_updates,
                gap,
                quality,
                p.ceiling,
                u64::from(p.walls)
            );
            ctx.debug(t, line);
        }
        if late_updates < 2 || gap > 5 || quality < 0.4 {
            return;
        }

        // Where a hit usually does less to the others as well, it is the server's doing, and less is asked of this player too.
        let (mut min_rise, mut min_push) = (cfg.value(self.min_rise), cfg.value(self.min_push));
        if ctx.game() != Game::V1_8_9 {
            let moved = Moved { rise: max_rise, push: cpp::max(0.0, push) / cpp::max(expected, 0.1) };
            if let Some(usual) = ctx.compared(t, moved) {
                min_rise *= cpp::clamp(usual.rise / USUAL_RISE, 0.0, 1.0);
                min_push *= cpp::clamp(usual.push / USUAL_PUSH, 0.0, 1.0);
            }
        }
        if !p.ceiling && cpp::max(0.0, max_rise) < min_rise {
            let sev = cpp::clamp(1.0 - cpp::max(0.0, max_rise) / min_rise * 0.6, 0.4, 1.0) as f32
                * (0.6f32 + 0.4f32 * quality);
            ctx.emit(
                t,
                self.i_vert,
                sev,
                fmt!("Rose %.2f blocks after %s's hit", cpp::max(0.0, max_rise), &p.attacker),
                fmt!(
                    "Knockback lifts a grounded player over 0.6 blocks. %s rose %.2f within %d ticks of the response arriving (ping %s), with nothing above them.",
                    t.name(),
                    cpp::max(0.0, max_rise),
                    observed - p.delay,
                    &ping_text
                ),
                vec![
                    V::limited("Rise after hit", cpp::max(0.0, max_rise), "blocks", min_rise),
                    V::plain("Push away from attacker", cpp::max(0.0, push), "blocks"),
                    V::plain("Response window", f64::from(observed), "ticks"),
                    V::plain("Victim ping", f64::from(cpp::max(0, p.ping)), "ms"),
                    V::plain("Data quality", f64::from(quality) * 100.0, "%"),
                ],
                p.attacker.clone(),
            );
        }
        // A wall in the push direction (or either neighbouring direction) stops the push.
        let oct = octant_of(p.dir.x, p.dir.z);
        let blocking = ((1u32 << oct) | (1u32 << ((oct + 1) & 7)) | (1u32 << ((oct + 7) & 7))) as u8;
        if (p.walls & blocking) == 0
            && p.dir.horizontal_length() > 0.5
            && expected >= 0.3
            && cpp::max(0.0, push) < min_push
        {
            let sev = cpp::clamp(1.0 - cpp::max(0.0, push) / expected, 0.35, 1.0) as f32 * (0.6f32 + 0.4f32 * quality);
            ctx.emit(
                t,
                self.i_horiz,
                sev,
                fmt!("Pushed %.2f blocks by %s's hit", cpp::max(0.0, push), &p.attacker),
                fmt!(
                    "This hit should push %s about %.2f blocks away; they moved %.2f, with no wall behind them.",
                    t.name(),
                    expected,
                    cpp::max(0.0, push)
                ),
                vec![
                    V::limited("Push away from attacker", cpp::max(0.0, push), "blocks", min_push),
                    V::expected("Vanilla push", expected, "blocks"),
                    V::plain("Rise after hit", cpp::max(0.0, max_rise), "blocks"),
                    V::plain("Victim ping", f64::from(cpp::max(0, p.ping)), "ms"),
                    V::plain("Data quality", f64::from(quality) * 100.0, "%"),
                ],
                p.attacker.clone(),
            );
        }
    }
}

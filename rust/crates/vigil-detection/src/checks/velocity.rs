//! `checks/velocity.cpp` — players who do not move when hit (anti-knockback).

use super::flight::{self, Kept, Step};
use super::prelude::*;
use crate::body::HurtBy;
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
    /// Newer than 1.8.9: whether that was looked at how soon they fell.
    fell: bool,
    /// The way that leads away from who hit, where that is known.
    away: Option<Vec3>,
    /// How they moved in the last step before the push (blocks a tick).
    run: Vec3,
    /// How far away their nearest opponent was in every tick of it (blocks).
    opponent: Vec<f64>,
}

/// What was seen of the push of a hit, and the least that it must be.
#[derive(Clone)]
struct Seen {
    rise: f64,
    push: f64,
    expected: f64,
    observed: i32,
    quality: f32,
    min_rise: f64,
    min_push: f64,
    /// It should have lifted them, and moved them away.
    lifts: bool,
    moves: bool,
}

#[derive(Default)]
struct VelocityState {
    pending: Vec<Pending>,
    /// Hits that moved them too little, as long as the push can still come.
    held: VecDeque<(Pending, Seen)>,
    /// How long after a hit they were lifted, the last times (ticks).
    answers: VecDeque<Tick>,
    /// When that was last.
    lifted: Tick,
    flight: Option<Flight>,
    /// Which of the last pushes that could be judged were cut short.
    cuts: VecDeque<bool>,
    /// Newer than 1.8.9: after which of them they fell sooner than any push lets somebody fall.
    falls: VecDeque<bool>,
}

const UNKNOWN_PING_DELAY: i32 = 6;
const MAX_DELAY: i32 = 12;
/// Others who are lifted (blocks) and pushed (part of what Minecraft would) at least so far are treated as in Minecraft. People run against a
/// push, so half of it is much.
const USUAL_RISE: f64 = 0.4;
const USUAL_PUSH: f64 = 0.5;
/// So long after a hit the push must have arrived (ticks): a connection of about half a second.
const ARRIVES: Tick = 14;
/// So long a push can take to be seen on a bad connection, which holds back both ways (ticks).
const LATEST: Tick = 30;
/// So many of the last pushes are remembered.
const ANSWERS: usize = 9;
/// A push that comes later than it should lifts them so far (blocks) and turns them so much (blocks a tick).
const LATE_LIFT: f64 = 0.2;
const LATE_TURN: f64 = 0.1;
/// And it carries them away from whoever hit (blocks a tick), which a jump of somebody who runs at them does not.
const LATE_AWAY: f64 = 0.1;
/// So long after the first step up the server can still take somebody to be in the air who has landed, and then it does not lift them (ticks).
const HOP: Tick = 8;
/// And so long after they came down again.
const JUST_LANDED: Tick = 2;
/// Less than this nobody can tell (blocks).
const LITTLE: f64 = 0.15;
/// Positions come every second tick; behind a longer pause nobody knows what was left out.
const PAUSE: Tick = 4;
/// Nobody hits somebody who is farther away than this (blocks, from middle to middle, with what a connection adds).
const OWN_HIT: f64 = 4.2;
/// Who came less than this part of the way up fell back too early. (Several positions that come at once can hide the highest one.)
const RISEN: f64 = 0.5;
/// What a push that was cut short says in 1.8.9, of what it says in new versions, which tell exactly where everybody is.
const ROUGHLY: f64 = 0.6;
/// Of so many pushes, so many that were cut short are no accident.
const PUSHES: usize = 12;
const AGAIN: usize = 3;
/// Newer than 1.8.9: who is lower than this below the lowest that is possible fell too soon (blocks).
const TOO_LOW: f64 = 0.03;
/// Who was slower than this (blocks a tick) when their positions stopped coming stood still from then on: that is why none came.
const STANDS: f64 = 0.1;

/// Newer than 1.8.9, the least that is left of a push for who jumps in the moment in which it comes (a "jump reset"): it goes through four pieces
/// of netherite; they take a step against it, as far as somebody who sprints gets on the ground in a tick, and a jump while sprinting throws them
/// forward (blocks a tick).
const LEAST_PUSH: f64 = 0.4 * 0.6;
const STEP: f64 = 0.1274;
const LEAP: f64 = 0.2;
/// So fast somebody sprints (blocks a tick), and so much may be missing for what is rounded.
const SPRINT: f64 = 0.2873;
const ABOUT: f64 = 0.03;

/// So long before and after a hit a raised shield can have taken it (ticks).
const SHIELD: i32 = 3;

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
    i_cut: i32,
    min_kept: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "velocity",
        "Velocity",
        CheckCategory::Combat,
        "Reduced or cancelled knockback",
        "Knockback lifts a grounded player about 0.4 blocks per tick and pushes them away from the attacker. Vigil waits for the victim's response to arrive (their ping plus the server's relay) and compares the rise and push with vanilla physics. Hits that may not be melee, and victims who are burning, against a wall, under a ceiling, in water, cobwebs, or on ladders, are skipped.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 45.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Velocity::default()))
}

impl CheckImpl for Velocity {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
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
        self.i_cut = r.indicator(
            "cut",
            "Push cut short",
            "The push began as usual and then stopped in the air, where no key can stop it.",
            2.0,
        );
        self.min_kept = r.float(
            "minLeft",
            "Least that is left",
            85.0,
            range(10.0, 95.0, 5.0, 0, "%"),
            "How much of a push must be left after its first moment, of the least that Minecraft leaves to somebody who steers against it and hits back.",
        );
        r.preset(self.min_kept, 70.0, 85.0, 90.0);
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
        // A shield takes the push with the hit. It works a moment after it is raised, and an axe takes it down: nobody else sees exactly when.
        if ctx.combat() == Combat::Modern && shielded(victim, ctx.tick() - ev.tick) {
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
        self.fly(ctx, t, &mut st.flight, &mut st.cuts, &mut st.falls, st.lifted);
        let now = ctx.tick();
        if t.position_updated()
            && t.back(1).on_ground
            && t.cur().pos[1] - t.back(1).pos[1] > LATE_LIFT
            && let Some(late) = after_a_hit(t, 0)
        {
            st.answers.push_back(late);
            st.lifted = now;
            while st.answers.len() > ANSWERS {
                st.answers.pop_front();
            }
        }
        while st.held.front().is_some_and(|x| now - x.0.hit_tick >= LATEST) {
            let Some((p, seen)) = st.held.pop_front() else { break };
            if !came_late(ctx.game(), t, &p, &st.answers) {
                self.accuse(ctx, t, &p, &seen);
            }
        }
        if st.pending.is_empty() {
            return;
        }
        let window = ctx.config().i(self.eval_ticks);
        let mut i = 0;
        while i < st.pending.len() {
            let p = &st.pending[i];
            if now - p.hit_tick < Tick::from(p.delay + window) {
                i += 1;
                continue;
            }
            let p = st.pending.remove(i);
            let Some(seen) = self.evaluate(ctx, t, &p) else { continue };
            st.held.push_back((p, seen));
        }
    }
}

/// Newer than 1.8.9: the way that leads away from who has just hit them.
fn away(ctx: &Ctx<'_>, t: &PlayerTrack) -> Option<Vec3> {
    let HurtBy::Melee(id) = t.body(0).hurt_by else { return None };
    let who = ctx.track(id).filter(|_| ctx.game() != Game::V1_8_9)?;
    Some((pos(t.cur()) - pos(who.cur())).horizontal())
}

/// Whether they used something or held up a shield at any time around a hit so many ticks ago.
fn shielded(t: &PlayerTrack, ago: Tick) -> bool {
    let ago = cpp::to_int(ago as f64);
    (cpp::max(0, ago - SHIELD)..=ago + SHIELD).filter(|&k| t.has(k)).any(|k| t.back(k).using_item || t.back(k).blocking)
}

/// Whether they had just been in the air when they were hit: the server can still take them to be there. (Who was thrown up is there for eleven
/// ticks: what counts then is when they came down, and that news takes its time.)
fn hopped(game: Game, t: &PlayerTrack, hit: Tick) -> bool {
    let news = JUST_LANDED + Tick::from(cpp::clamp(t.cur().ping_ms, 0, 400)) / 50;
    game != Game::V1_8_9
        && t.air_segments().iter().any(|air| {
            air.takeoff_tick < hit
                && ((hit - HOP..=hit).contains(&air.takeoff_tick) || (hit - news..=hit + 1).contains(&air.land_tick))
        })
}

/// Whether somebody's hurt began in frame `k`.
fn hurt_in(t: &PlayerTrack, k: i32) -> bool {
    t.has(k + 1) && t.back(k).hurt_time > t.back(k + 1).hurt_time
}

/// Every step of theirs, the oldest first: when it arrived, how far it led and how many ticks it took.
fn steps(t: &PlayerTrack) -> Vec<(i32, Vec3, f64)> {
    let arrived = |k: i32| t.update_tick_at(k) == t.tick_at(k) && t.update_tick_at(k + 1) != t.tick_at(k);
    let took = |k: i32| (t.update_tick_at(k) - t.update_tick_at(k + 1)).max(1) as f64;
    let way = |k: i32| pos(t.back(k)) - pos(t.back(k + 1));
    (0..t.size() - 1).rev().filter(|&k| arrived(k)).map(|k| (k, way(k), took(k))).collect()
}

/// How long after the last hit before it somebody was lifted (ticks) who is seen to be lifted in frame `k`.
fn after_a_hit(t: &PlayerTrack, k: i32) -> Option<Tick> {
    let hurt = (k..t.size() - 1).find(|&h| hurt_in(t, h))?;
    Some(t.tick_at(k) - t.tick_at(hurt)).filter(|&late| late <= ARRIVES)
}

/// Whether the push of a hit was seen after all, later than it should. Where most pushes come just as long after a hit, one that comes as long
/// after another hit is that one's.
fn came_late(game: Game, t: &PlayerTrack, p: &Pending, answers: &VecDeque<Tick>) -> bool {
    let mut usual: Vec<Tick> = answers.iter().copied().collect();
    usual.sort_unstable();
    let middle = usual.get(usual.len() / 2).copied().unwrap_or(0);
    let like_it = |late: Tick| (late - middle).abs() <= 1;
    let steady = usual.len() >= 3 && usual.iter().filter(|&&x| like_it(x)).count() * 3 >= usual.len() * 2;
    steps(t).windows(2).any(|w| {
        let (before, (k, way, _)) = (w[0], w[1]);
        let along = |x: (i32, Vec3, f64)| x.1.dot(&p.dir) / x.2;
        // (Its first step can hold a tick from before it, and then it is the second that turns them more.)
        let anothers = || {
            after_a_hit(t, k)
                .is_some_and(|late| t.tick_at(k) - late > p.hit_tick + 1 && (like_it(late) || like_it(late - 2)))
        };
        t.tick_at(k) > p.hit_tick
            && way.y > LATE_LIFT
            && along(w[1]) - along(before) > LATE_TURN
            && (game != Game::V1_8_9 || along(w[1]) > LATE_AWAY)
            && !(steady && anothers())
    })
}

/// Newer than 1.8.9: whether somebody jumped just when the push came, and went no farther against it than that explains. The jump takes the place
/// of the lift and its leap forward most of the push, which is no cheat: players do it on purpose. (Positions tell the two apart: a jump lifts by
/// 0.42, and a push by 0.4 at the most.)
fn reset_by_a_jump(t: &PlayerTrack, p: &Pending) -> bool {
    let Some((k, way, took)) = steps(t).into_iter().find(|x| t.tick_at(x.0) >= p.hit_tick && x.1.y > LATE_LIFT) else {
        return false;
    };
    let took = cpp::to_int(took);
    let Some(up) = flight::jumped_for(way.y, took) else { return false };
    let sprints = (k..=k + 2).any(|k| t.has(k) && t.back(k).sprinting);
    // (The step can begin with ticks in which they still ran at whoever hit them.)
    let mut least = -SPRINT * f64::from(took - up);
    let mut v = LEAST_PUSH - STEP - if sprints { LEAP } else { 0.0 };
    for n in 0..up {
        least += v;
        v = v * if n == 0 { mc::AIR_FRICTION * mc::GROUND_SLIPPERINESS } else { mc::AIR_FRICTION }
            - mc::AIR_CONTROL_SPRINT;
    }
    way.dot(&p.dir) >= least - ABOUT
}

impl Velocity {
    /// Follows somebody through the air after a hit: how the push begins is the server's doing, how it goes on is Minecraft's.
    fn fly(
        &self,
        ctx: &mut Ctx<'_>,
        t: &PlayerTrack,
        flight: &mut Option<Flight>,
        cuts: &mut VecDeque<bool>,
        falls: &mut VecDeque<bool>,
        lifted: Tick,
    ) {
        let now = ctx.tick();
        let here = pos(t.cur());
        if t.hurt_started() {
            let before = t.back(1);
            // (Newer than 1.8.9: what an earlier hit did can still be on its way.)
            let last = (1..t.size() - 1).find(|&k| hurt_in(t, k)).map_or(now - 2 * LATEST, |k| t.tick_at(k));
            let open = ctx.game() != Game::V1_8_9
                && lifted <= last
                && now - last <= Tick::from(2 * response_delay(t.cur().ping_ms));
            *flight = (t.has(1) && !open && before.on_ground && !before.burning && !before.riding).then(|| Flight {
                hurt: now,
                y0: 0.0,
                at: (pos(before), t.update_tick_at(1)),
                first: None,
                peak: 0.0,
                walls: 0,
                judged: false,
                fell: false,
                away: away(ctx, t),
                run: Vec3::default(),
                opponent: Vec::new(),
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
        f.opponent.push(ex.nearest_opponent);
        if !t.position_updated() {
            return;
        }
        // Newer than 1.8.9: where a connection holds things up, the push of an earlier hit can still come, and what they did before it comes at
        // once with it.
        if ctx.game() != Game::V1_8_9 && t.held_up(f.hurt - LATEST, now) {
            *flight = None;
            return;
        }
        let step = Step { way: here - f.at.0, ticks: (now - f.at.1) as i32 };
        f.at = (here, now);
        let Some(first) = f.first else {
            if step.way.y > 0.2 && !t.cur().on_ground {
                // (Newer than 1.8.9: who still comes nearer to whoever hit them has not been pushed yet.)
                // (What comes with the news of the hit was on its way before it: that was a jump.)
                let jump = ctx.game() != Game::V1_8_9 && flight::is_jump(step.way.y);
                if jump
                    || now == f.hurt
                    || now - f.hurt > ARRIVES
                    || f.away.is_some_and(|away| step.way.dot(&away) < 0.0)
                {
                    *flight = None;
                } else {
                    // (Between the hit and the push they can have come to stand elsewhere.)
                    (f.y0, f.peak) = (here.y - step.way.y, step.way.y);
                    // (Who ran when their positions stopped coming went on running until the push: nobody can tell how much of this step was
                    // the push.)
                    f.judged = step.ticks > flight::MOST && before_the_pause(t) > STANDS;
                    f.first = Some(step);
                }
            } else {
                f.run = step.way.horizontal() * (1.0 / f64::from(step.ticks.max(1)));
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
            // (Whoever hits somebody slows down. For that somebody must be near enough, and their opponent has just been left behind.)
            let swings = (0..=step.ticks + 2).any(|k| t.back(k).swing_in_progress);
            let hits =
                swings && f.opponent.iter().rev().take((first.ticks + step.ticks + 1) as usize).any(|&x| x <= OWN_HIT);
            let dir = first.way.horizontal();
            let oct = octant_of(dir.x, dir.z);
            let blocking = ((1u32 << oct) | (1u32 << ((oct + 1) & 7)) | (1u32 << ((oct + 7) & 7))) as u8;
            if let Some(Kept { along: kept, anywhere, least }) = flight::kept(first, step, hits, f.run)
                && least >= LITTLE
            {
                if ctx.debug_enabled() {
                    ctx.debug(t, fmt!("push of %.2f kept %.2f of at least %.2f", dir.horizontal_length(), kept, least));
                }
                // (Who goes on as far as that, but on another way, was not stopped: the first step held some way of their own.)
                let cut = kept < limit && anywhere < 1.0 && f.walls & blocking == 0;
                cuts.push_back(cut);
                while cuts.len() > PUSHES {
                    cuts.pop_front();
                }
                if cut {
                    // (One push that is a little short can be a mistake of the connection. The same again soon is not.)
                    let again = if cuts.iter().filter(|&&x| x).count() >= AGAIN { 1.0 } else { 0.5 };
                    let sure = if ctx.game() == Game::V1_8_9 { ROUGHLY } else { 1.0 };
                    let left = step.way.dot(&dir) / dir.horizontal_length();
                    ctx.emit(
                        t,
                        self.i_cut,
                        (cpp::clamp(1.0 - kept, again, 1.0) * sure) as f32,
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
        if ctx.game() != Game::V1_8_9 {
            if !f.fell {
                f.fell = true;
                self.fell(ctx, t, first, step, falls);
            }
            if t.cur().on_ground {
                *flight = None;
            }
            return;
        }
        // Down again where they were: how high they came is settled.
        if t.cur().on_ground {
            let settled = here.y <= f.y0 + 0.02;
            if let Some(peak) = flight::peak(first.way.y)
                && settled
                && f.peak < peak * RISEN
            {
                ctx.emit(
                    t,
                    self.i_cut,
                    (cpp::clamp(1.0 - f.peak / peak, 0.5, 1.0) * ROUGHLY) as f32,
                    fmt!("Fell back after rising %.2f blocks", f.peak),
                    fmt!(
                        "A hit lifted %s by %.2f blocks in its first moment. From there Minecraft carries everybody to at least %.2f; they came down again at %.2f, with nothing above them.",
                        t.name(),
                        first.way.y,
                        peak,
                        f.peak
                    ),
                    vec![
                        V::limited("Highest point", f.peak, "blocks", peak * RISEN),
                        V::expected("In Minecraft", peak, "blocks"),
                    ],
                    none(),
                );
            }
            *flight = None;
        }
    }

    /// Whether somebody fell sooner after a push than any push lets them. One such step can hold a tick more than it seems to; but not most of them.
    fn fell(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, first: Step, then: Step, falls: &mut VecDeque<bool>) {
        if first.ticks > flight::MOST || then.ticks > flight::MOST {
            return;
        }
        let Some(lowest) = flight::lowest(first, then.ticks) else { return };
        let low = then.way.y < lowest - TOO_LOW;
        falls.push_back(low);
        while falls.len() > PUSHES {
            falls.pop_front();
        }
        let (all, such) = (falls.len(), falls.iter().filter(|x| **x).count());
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "rose %.3f, then %.3f, at least %.3f: %d of %d",
                    first.way.y,
                    then.way.y,
                    lowest,
                    such as i32,
                    all as i32
                ),
            );
        }
        if !low || such < AGAIN || such * 2 < all {
            return;
        }
        ctx.emit(
            t,
            self.i_cut,
            ROUGHLY as f32,
            fmt!("Fell too soon after rising %.2f blocks", first.way.y),
            fmt!(
                "A hit lifted %s by %.2f blocks, and in the next %d ticks they came down by %.2f. No push in Minecraft lets anybody fall so soon, also through netherite. It was so after %d of their last %d pushes.",
                t.name(),
                first.way.y,
                then.ticks,
                -then.way.y,
                such as i32,
                all as i32
            ),
            vec![
                V::limited("Then", then.way.y, "blocks", lowest),
                V::plain("After so many pushes", such as f64, ""),
            ],
            none(),
        );
    }

    /// What a hit did to them, where that was too little.
    fn evaluate(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, p: &Pending) -> Option<Seen> {
        let cfg = ctx.config();
        let now = ctx.tick();
        let observed = (now - p.hit_tick) as i32;
        let k_hit = if ctx.game() == Game::V1_8_9 { observed } else { t.back_to(ctx.game(), p.hit_tick) };
        if !t.has(k_hit + 1) {
            return None;
        }
        let ex = ctx.exemptions(t);
        if ex.liquid || ex.web || ex.climbing || ex.teleport || ex.riding || ex.stall {
            return None;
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
        // from where they turned round.
        let mut nearest = 0.0;
        // (Newer than 1.8.9: the tick of the hit itself, too.)
        let mut k = if ctx.game() == Game::V1_8_9 { k_hit - 1 } else { k_hit };
        while k >= 0 {
            let bp = pos(t.back(k));
            max_rise = cpp::max(max_rise, bp.y - p.pos0.y);
            let away = (bp - p.pos0).horizontal().dot(&p.dir);
            nearest = cpp::min(nearest, away);
            push = cpp::max(push, away - nearest);
            k -= 1;
        }
        let expected =
            expected_push(ctx.game(), p.pre_velocity.dot(&p.dir), p.sprint_hit, cpp::clamp(observed - p.delay, 1, 6));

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
            return None;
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
        // A wall in the push direction (or either neighbouring direction) stops the push.
        let oct = octant_of(p.dir.x, p.dir.z);
        let blocking = ((1u32 << oct) | (1u32 << ((oct + 1) & 7)) | (1u32 << ((oct + 7) & 7))) as u8;
        let lifts = !p.ceiling && cpp::max(0.0, max_rise) < min_rise && !hopped(ctx.game(), t, p.hit_tick);
        let moves = (p.walls & blocking) == 0
            && p.dir.horizontal_length() > 0.5
            && expected >= 0.3
            && cpp::max(0.0, push) < min_push
            && !(ctx.game() != Game::V1_8_9 && reset_by_a_jump(t, p));
        let seen = Seen { rise: max_rise, push, expected, observed, quality, min_rise, min_push, lifts, moves };
        (lifts || moves).then_some(seen)
    }

    fn accuse(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, p: &Pending, seen: &Seen) {
        let &Seen { rise: max_rise, push, expected, observed, quality, min_rise, min_push, lifts, moves } = seen;
        let ping_text = if p.ping >= 0 { fmt!("%d ms", p.ping) } else { text("unknown") };
        if lifts {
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
        if moves {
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

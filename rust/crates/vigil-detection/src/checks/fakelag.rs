//! Movements that are held back and then come all at once, in fights and nowhere else.

use super::latency::{
    Answer, Answers, Late, answer, answer_in_air, chance_of, chance_of_both, chance_of_higher, in_the_air, rushed,
};
use super::memory::{LONG, Stretches, forget, remember};
use super::prelude::*;
use crate::combat;

/// So near is somebody whom they fight (blocks).
const NEAR: f64 = 6.0;
/// The way before a pause that says how fast they were (ticks).
const BEFORE: i32 = 8;
/// Slower than this nobody's pause is told from standing still, and no jump ahead is seen (blocks a tick, blocks).
const SLOW: f64 = 0.12;
const SHORT: f64 = 0.8;
/// Faster than this it was a teleport, not a way that they went meanwhile.
const FAST: f64 = 1.2;
/// Honest connections do it this often for each tick on the move, at the least: 0.0003 were seen in a match with 26 players.
const USUAL: f64 = 0.002;
/// Honest players jump ahead so often for each tick near an opponent, at the least: 0.005 were seen in two matches of 1.8.9.
const RUSHES: f64 = 0.005;
/// So long on the move away from everybody a fight is over, and enough is known of their connection right before or after it (ticks).
const AROUND: i32 = 160;
/// What is longer ago than about this says nothing about now (ticks on the move).
const REMEMBERED: i32 = 1200;
/// Shorter than this it was no fight (ticks on the move).
const A_FIGHT: i32 = 60;
/// Fights that are remembered.
const FIGHTS: usize = 6;
/// So long after a hit its push is looked for, and so many late ones make a habit.
const ANSWERED: Tick = 14;
const LATE: i32 = 3;
/// So often a push comes late over any connection, and so often it seems to come at once over a slow one, at the least.
const LATE_BY_CHANCE: f64 = 0.05;
const QUICK_BY_CHANCE: f64 = 0.03;
/// So often a push takes another time than usual over a connection that loses nothing.
const ASTRAY_BY_CHANCE: f64 = 0.1;
/// So many pushes on the ground and in the air are remembered and are needed of each, and so much later must those on the ground be (ticks).
const OF_EACH: usize = 14;
const ENOUGH: usize = 5;
const LATER: f64 = 1.75;
/// Hits and jumps ahead that are remembered (ticks on the watch, and hits), and how many jumps with a hit make a habit.
const HITS: usize = 60;
const WITH_HITS: i32 = 4;
/// Hits into the past are looked for so far back (ticks), among so many hits, and so many of them make a habit.
const PAST: i32 = 14;
const LAST_HITS: usize = 40;
const INTO_THE_PAST: i32 = 3;
/// A silence is this long at least (ticks), at most so many positions come between two of a row, and so many make one.
const SILENCE: i32 = 20;
const BETWEEN: i32 = 4;
const IN_A_ROW: i32 = 5;

/// Ticks on the move, and pauses in them.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Time {
    moved: i32,
    held: i32,
}

impl Time {
    fn add(&mut self, more: Time) {
        self.moved += more.moved;
        self.held += more.held;
    }
}

/// A connection changes, so every fight is compared with the time right before it and right after it, and not with a whole match.
#[derive(Default)]
struct FakeLagState {
    before: Time,
    fight: Time,
    after: Time,
    /// Whether the last fights stood out.
    stood_out: VecDeque<bool>,
    /// Hits on them whose push has not been looked for, with the way that leads away from who hit.
    taken: VecDeque<(Tick, Vec3)>,
    answers: Answers,
    /// How long the pushes took that reached them on the ground, and in the air.
    ground: VecDeque<i32>,
    air: VecDeque<i32>,
    /// Their own hits, and whether they jumped ahead in the same moment; and every such jump near an opponent.
    given: VecDeque<(Tick, bool)>,
    rushes: VecDeque<Tick>,
    /// The ticks near an opponent.
    near: Stretches,
    /// How many ticks back their last hits landed.
    past: VecDeque<i32>,
    /// Long silences in a row, each with all of the way at its end, and the positions that came since the last one.
    silences: i32,
    since: i32,
}

impl FakeLagState {
    /// Notes some time on the move. The fight, and what was around it, once that is known.
    fn note(&mut self, near: bool, time: Time) -> Option<(Time, Time)> {
        if near {
            if self.after.moved >= AROUND {
                (self.before, self.fight) = (self.after, Time::default());
            } else {
                // (Only a moment away: that belongs to what is usual around this fight.)
                self.before.add(self.after);
            }
            self.after = Time::default();
            self.fight.add(time);
            return None;
        }
        let known = self.after.moved >= AROUND;
        self.after.add(time);
        if known || self.after.moved < AROUND {
            if self.after.moved > REMEMBERED {
                self.after = Time { moved: self.after.moved / 2, held: self.after.held / 2 };
            }
            return None;
        }
        let mut around = self.before;
        around.add(self.after);
        (self.fight.moved >= A_FIGHT && self.before.moved >= AROUND).then_some((self.fight, around))
    }
}

#[derive(Debug, Default)]
struct FakeLag {
    i_fights: i32,
    i_push: i32,
    i_ground: i32,
    i_hits: i32,
    i_past: i32,
    i_silence: i32,
    late: ParamId,
    past: ParamId,
    pause: ParamId,
    chance: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "fakelag",
        "FakeLag",
        CheckCategory::Combat,
        "Stands still and jumps ahead, but only in fights",
        "Software holds back what its owner does and sends it all at once, so that nobody hits them where they are. A bad connection looks the same, but it does not know when somebody fights. Vigil counts such jumps in every fight, and compares them with the time right before and after it.",
    );
    b.def_alert = 80.0;
    b.def_half_life = 300.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(FakeLag::default()))
}

/// How likely at least `n` pauses are where `expected` are usual (Poisson).
fn chance(n: i32, expected: f64) -> f64 {
    let (mut one, mut fewer) = ((-expected).exp(), 0.0);
    for k in 0..n {
        fewer += one;
        one *= expected / f64::from(k + 1);
    }
    (1.0 - fewer).max(0.0)
}

/// Whether everybody else who was on the move stood still with this one: then it was the server, or this computer, that paused. (With nobody
/// else in sight that is open; but such pauses come in fights as often as elsewhere.)
fn all_paused(ctx: &Ctx<'_>, t: &PlayerTrack, from: Tick, to: Tick) -> bool {
    let moved = |o: &PlayerTrack, when: std::ops::Range<Tick>| {
        (0..=40).any(|k| o.has(k) && when.contains(&o.update_tick_at(k)) && o.update_tick_at(k) > o.first_tick())
    };
    let others = ctx.everybody().filter(|o| o.entity_id() != t.entity_id() && !o.is_empty() && !o.cur().is_local);
    let mut on_the_move = others.filter(|o| moved(o, from - 4..from + 1)).peekable();
    on_the_move.peek().is_some() && !on_the_move.any(|o| moved(o, from + 1..to - 1))
}

impl CheckImpl for FakeLag {
    fn create_state(&self) -> Box<dyn Any> {
        Box::new(FakeLagState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_fights = r.indicator(
            "fights",
            "Only in fights",
            "Stood still and then was where they would have been, fight after fight, and hardly ever right before and after.",
            1.0,
        );
        self.pause = r.int(
            "minPause",
            "Shortest pause",
            5,
            range(4.0, 12.0, 1.0, 0, "ticks"),
            "Somebody on the move whose position does not change for this long was held back. Positions usually come every second tick.",
        );
        r.preset(self.pause, 7.0, 5.0, 4.0);
        self.i_push = r.indicator(
            "push",
            "Late pushes",
            "Some hits push them at once and others much later, while their own movements arrive without a pause.",
            1.8,
        );
        self.i_ground = r.indicator(
            "ground",
            "Pushed later on the ground",
            "Hits on the ground push them clearly later than hits in the air. A connection knows nothing of the ground.",
            2.0,
        );
        self.i_hits = r.indicator(
            "hits",
            "Arrives with the hit",
            "Jumps ahead in the very moment in which one of their hits lands, again and again.",
            1.3,
        );
        self.late = r.int(
            "minLate",
            "Late push",
            4,
            range(3.0, 10.0, 1.0, 0, "ticks"),
            "How much later than usual a push must reach them to count. Usual is what most of their last hits took, so the distance to the server plays no part.",
        );
        r.preset(self.late, 5.0, 4.0, 3.0);
        self.i_silence = r.indicator(
            "silence",
            "Silence after silence",
            "Nothing arrives for a second or longer, then the whole way at once, and right after it the next silence begins.",
            1.0,
        );
        self.i_past = r.indicator(
            "past",
            "Hits into the past",
            "Hits land where somebody was long ago, and their own connection is not slow enough for that.",
            1.0,
        );
        self.past = r.int(
            "minPast",
            "Hit into the past",
            5,
            range(3.0, 10.0, 1.0, 0, "ticks"),
            "How much longer ago than their connection explains somebody must have been within reach. How slow it is shows in how soon hits push them.",
        );
        r.preset(self.past, 6.0, 5.0, 4.0);
        self.chance = r.float_in(
            "maxChance",
            "Chance",
            0.2,
            range(0.05, 2.0, 0.05, 2, "%"),
            "How likely so many pauses in a fight may be, going by their connection right before and after it.",
            "Detection",
            true,
        );
    }

    fn on_hit_taken(&self, _: &mut Ctx<'_>, ev: &CombatEvent, _: &PlayerTrack, _: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
        if ev.candidates == 1 && ev.knockback_dir.horizontal_length() > 0.5 {
            st.taken.push_back((ev.tick, ev.knockback_dir));
        }
    }

    fn on_combat(&self, ctx: &mut Ctx<'_>, ev: &CombatEvent, a: &PlayerTrack, v: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
        if ev.candidates == 1 {
            self.hit(ctx, ev.tick, a, st);
            self.past(ctx, ev.tick, a, v, st);
        }
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
        self.pushes(ctx, t, st);
        self.near(ctx, t, st);
        if !t.position_updated() || !t.has(2) {
            return;
        }
        let ex = ctx.exemptions(t);
        if ex.teleport || ex.riding || ex.launched || ex.flying || ex.fresh || ex.dead || ex.stall || t.body(0).may_fly
        {
            return;
        }
        let (now, last) = (t.update_tick_at(0), t.update_tick_at(1));
        let pause = (now - last) as i32;
        let jump = (pos(t.cur()) - pos(t.back(1))).horizontal_length();
        if pause < 1 || jump / f64::from(pause) > FAST {
            return;
        }
        self.silences(ctx, t, pause, jump, last, now, st);
        let near = ex.nearest_opponent <= NEAR;
        let least = ctx.config().i(self.pause);
        let time = if pause < least {
            Time { moved: if jump / f64::from(pause) > SLOW { pause } else { 0 }, held: 0 }
        } else {
            let Some(k) = t.exactly_at(last).filter(|k| t.has(k + BEFORE)) else { return };
            let before = (pos(t.back(k)) - pos(t.back(k + BEFORE))).horizontal_length()
                / (t.tick_at(k) - t.tick_at(k + BEFORE)).max(1) as f64;
            let went_on = jump > SHORT && jump > 0.7 * before * f64::from(pause);
            if before < SLOW || !went_on || all_paused(ctx, t, last, now) {
                return;
            }
            Time { moved: pause, held: 1 }
        };
        let Some((fight, around)) = st.note(near, time) else { return };
        let usual = (f64::from(around.held + 1) / f64::from(around.moved)).max(USUAL);
        let likely = chance(fight.held, usual * f64::from(fight.moved));
        let limit = ctx.config().value(self.chance) / 100.0;
        st.stood_out.push_back(likely <= limit);
        while st.stood_out.len() > FIGHTS {
            st.stood_out.pop_front();
        }
        let (all, such) = (st.stood_out.len(), st.stood_out.iter().filter(|x| **x).count());
        if ctx.debug_enabled() && fight.held + around.held > 0 {
            ctx.debug(
                t,
                fmt!(
                    "held back %d times in %d ticks of a fight, %d times in %d around it, chance %.4f; %d of %d fights",
                    fight.held,
                    fight.moved,
                    around.held,
                    around.moved,
                    likely,
                    such as i32,
                    all as i32
                ),
            );
        }
        if likely > limit || such < 2 || such * 2 < all {
            return;
        }
        let a_minute = |x: Time| f64::from(x.held) * 1200.0 / f64::from(x.moved.max(1));
        ctx.emit(
            t,
            self.i_fights,
            if likely < limit / 50.0 { 0.9 } else { 0.6 },
            fmt!("Stood still and jumped ahead %d times in a fight", fight.held),
            fmt!(
                "That was within %d s on the move near opponents; within %d s right before and after it happened %d times. It was like that in %d of their last %d fights. A bad connection does it in both places.",
                fight.moved / 20,
                around.moved / 20,
                around.held,
                such as i32,
                all as i32
            ),
            vec![
                V::plain("In the fight", a_minute(fight), "a minute"),
                V::plain("Before and after", a_minute(around), "a minute"),
            ],
            none(),
        );
    }
}

impl FakeLag {
    /// Counts long silences that follow each other. A connection that comes back after one stays for a while.
    #[allow(clippy::too_many_arguments)]
    fn silences(
        &self,
        ctx: &mut Ctx<'_>,
        t: &PlayerTrack,
        pause: i32,
        jump: f64,
        last: Tick,
        now: Tick,
        st: &mut FakeLagState,
    ) {
        if pause < SILENCE {
            st.since += 1;
            if st.since > BETWEEN {
                st.silences = 0;
            }
            return;
        }
        st.since = 0;
        if jump < SHORT || all_paused(ctx, t, last, now) {
            st.silences = 0;
            return;
        }
        st.silences += 1;
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("silent for %d ticks, then %.1f blocks at once, %d in a row", pause, jump, st.silences));
        }
        if st.silences < IN_A_ROW {
            return;
        }
        ctx.emit(
            t,
            self.i_silence,
            0.7,
            fmt!("%d silences in a row, the last of %.1f s", st.silences, f64::from(pause) / 20.0),
            fmt!(
                "Again and again nothing arrives from them for a second or longer, and then %.1f blocks at once. In between at most %d positions came. After a real break a connection works again for a while.",
                jump,
                BETWEEN
            ),
            vec![
                V::plain("Silent for", f64::from(pause) / 20.0, "s"),
                V::plain("Then at once", jump, "blocks"),
                V::plain("In a row", f64::from(st.silences), ""),
            ],
            none(),
        );
    }

    /// Looks how long the hits on them took to push them.
    fn pushes(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(t);
        if ex.stall || ex.teleport || ex.riding || ex.dead || ex.liquid || ex.web || ex.climbing || ex.fresh {
            st.taken.clear();
            return;
        }
        let now = ctx.tick();
        while let Some(&(hit, dir)) = st.taken.front() {
            // (What comes after the next hit is the next hit's.)
            let until = st.taken.get(1).map_or(hit + ANSWERED, |&(next, _)| next.min(hit + ANSWERED));
            if now < until {
                break;
            }
            st.taken.pop_front();
            let air = in_the_air(t, hit);
            if air == Some(true) {
                if let Some(late) = answer_in_air(t, hit, dir, until) {
                    st.air.push_back(late);
                    self.on_the_ground(ctx, t, st);
                }
            }
            let Some((late, steady)) = answer(t, hit, dir, until) else { continue };
            // (Who stands still sends nothing, and the first step after that says little.)
            if steady && air == Some(false) {
                st.ground.push_back(late);
                self.on_the_ground(ctx, t, st);
            }
            let more = ctx.config().i(self.late);
            let paused = t.max_update_gap((now - hit) as i32) >= ctx.config().i(self.pause);
            let found = st.answers.note(Answer { late, in_the_air: air == Some(true), paused }, more);
            if ctx.debug_enabled() {
                ctx.debug(t, fmt!("a hit pushed them after %d ticks, steady: %d", late, i32::from(steady)));
            }
            let Some(Late { times, quick, usual, apart, such, all, paused, astray }) = found else { continue };
            if !steady || !apart || times < LATE || quick < LATE {
                continue;
            }
            // A connection that loses something delays all that comes after it, and it does so in both directions: their own movements then pause
            // after hits about as often as the pushes come late. And over a slow one, where all of them are late, a few seem to be quick: a jump at
            // the right moment does, and the late push of the hit before. But then the others take nearly the same time.
            let pauses = f64::from(paused) / f64::from(all);
            let slow_line = chance_of(quick, all, (pauses / 4.0).max(QUICK_BY_CHANCE));
            let uneven = chance_of(astray, all - quick, ASTRAY_BY_CHANCE + pauses);
            let slow_line = slow_line.min(chance_of_both(slow_line, uneven));
            let likely = chance_of(such, all, pauses.max(LATE_BY_CHANCE)).max(slow_line);
            if ctx.debug_enabled() {
                ctx.debug(
                    t,
                    fmt!("%d of the last %d pushes came late, %d pauses, chance %.5f", such, all, paused, likely),
                );
            }
            if likely > ctx.config().value(self.chance) / 100.0 {
                continue;
            }
            ctx.emit(
                t,
                self.i_push,
                cpp::clamp(0.4 + 0.1 * f64::from(late - usual), 0.5, 1.0) as f32,
                fmt!("Pushed %d ms after a hit, usually after %d ms", late * 50, usual * 50),
                fmt!(
                    "%d of their last hits pushed them at once, %d others much later, while their own movements arrived without a pause. A slow connection delays both.",
                    quick,
                    such
                ),
                vec![
                    V::limited("Pushed after", f64::from(late * 50), "ms", f64::from((usual + more) * 50)),
                    V::plain("Usually", f64::from(usual * 50), "ms"),
                    V::plain("Late ones lately", f64::from(such), "hits"),
                ],
                none(),
            );
        }
    }

    /// Whether hits on the ground push them later than hits in the air. A connection knows nothing of the ground.
    fn on_the_ground(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        for one in [&mut st.ground, &mut st.air] {
            while one.len() > OF_EACH {
                one.pop_front();
            }
        }
        if st.ground.len() < ENOUGH || st.air.len() < ENOUGH {
            return;
        }
        let middle = |all: &VecDeque<i32>| {
            let mut sorted: Vec<i32> = all.iter().copied().collect();
            sorted.sort_unstable();
            f64::from(sorted[(sorted.len() - 1) / 2] + sorted[sorted.len() / 2]) / 2.0
        };
        let (ground, air) = (middle(&st.ground), middle(&st.air));
        let likely = chance_of_higher(st.ground.make_contiguous(), st.air.make_contiguous());
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "pushed after %.1f ticks on the ground (%d), %.1f in the air (%d), chance %.5f",
                    ground,
                    st.ground.len() as i32,
                    air,
                    st.air.len() as i32,
                    likely
                ),
            );
        }
        if ground - air < LATER || likely > ctx.config().value(self.chance) / 400.0 {
            return;
        }
        ctx.emit(
            t,
            self.i_ground,
            cpp::clamp(0.6 + 0.1 * (ground - air), 0.8, 1.0) as f32,
            fmt!("Pushed %.0f ms after hits on the ground, %.0f ms in the air", ground * 50.0, air * 50.0),
            fmt!(
                "Their last %d pushes on the ground came later than their last %d in the air. A connection delays both alike; software that holds pushes back does not.",
                st.ground.len() as i32,
                st.air.len() as i32
            ),
            vec![
                V::limited("On the ground", ground * 50.0, "ms", (air + LATER) * 50.0),
                V::plain("In the air", air * 50.0, "ms"),
                V::plain("Likely by chance", likely * 100.0, "%"),
            ],
            none(),
        );
        // The next time goes by other hits.
        for one in [&mut st.ground, &mut st.air] {
            while one.len() > ENOUGH - 2 {
                one.pop_front();
            }
        }
    }

    /// Remembers when they were near an opponent, and when they jumped ahead there.
    fn near(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(t);
        if ex.nearest_opponent > NEAR || ex.teleport || ex.fresh || ex.stall || ex.riding || ex.launched {
            return;
        }
        st.near.remember(ctx.tick());
        if t.position_updated() && rushed(t, ctx.tick()) {
            remember(&mut st.rushes, ctx.tick(), LONG);
        }
    }

    /// One of their hits landed: whether everything that was held back came with it.
    fn hit(&self, ctx: &mut Ctx<'_>, tick: Tick, a: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(a);
        if ex.teleport || ex.stall || ex.riding || ex.launched || ex.fresh {
            return;
        }
        let with = rushed(a, tick) || rushed(a, tick + 1);
        st.given.push_back((tick, with));
        while st.given.len() > HITS || st.given.front().is_some_and(|x| x.0 < tick - LONG) {
            st.given.pop_front();
        }
        let since = st.given.front().map_or(tick, |x| x.0);
        st.near.forget(since);
        forget(&mut st.rushes, since);
        if !with {
            return;
        }
        let hits = st.given.len() as i32;
        let such = st.given.iter().filter(|x| x.1).count() as i32;
        // How many it would be if these jumps came whenever they like: each hit has two ticks.
        let others = (st.rushes.len() as i32 - such).max(0) + 1;
        let usual = (f64::from(others) / st.near.ticks().max(200.0)).max(RUSHES);
        let likely = chance(such, usual * 2.0 * f64::from(hits));
        let limit = ctx.config().value(self.chance) / 100.0;
        if ctx.debug_enabled() {
            ctx.debug(
                a,
                fmt!("jumped ahead with %d of %d hits, %d times without, chance %.5f", such, hits, others - 1, likely),
            );
        }
        if such < WITH_HITS || likely > limit {
            return;
        }
        ctx.emit(
            a,
            self.i_hits,
            if likely < limit / 50.0 { 0.9 } else { 0.6 },
            fmt!("Jumped ahead with %d of their last %d hits", such, hits),
            fmt!(
                "Each time their movements came late, and all of them at once in the very moment in which they hit somebody. A bad connection does not know when they hit: %d other jumps came in between.",
                others - 1
            ),
            vec![
                V::plain("With a hit", f64::from(such), "times"),
                V::plain("Their hits", f64::from(hits), ""),
                V::plain("Without one", f64::from(others - 1), "times"),
            ],
            none(),
        );
    }
}

impl FakeLag {
    /// One of their hits landed: how long ago the victim was where it could.
    fn past(&self, ctx: &mut Ctx<'_>, tick: Tick, a: &PlayerTrack, v: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(a);
        // (How slow this computer's own connection is nobody knows, and it adds to how late its own player is hit.)
        if ex.teleport || ex.stall || ex.riding || ctx.exemptions(v).teleport || v.cur().is_local || a.cur().is_local {
            return;
        }
        let Some(back) = combat::ticks_back(a, v, ctx.game(), tick, PAST) else { return };
        st.past.push_back(back);
        while st.past.len() > LAST_HITS {
            st.past.pop_front();
        }
        let Some(usual) = st.answers.usual() else { return };
        let limit = usual + ctx.config().i(self.past);
        let such = st.past.iter().filter(|&&x| x >= limit).count() as i32;
        if ctx.debug_enabled() {
            ctx.debug(a, fmt!("hit %d ticks into the past, pushed after %d, %d such hits", back, usual, such));
        }
        if back < limit || such < INTO_THE_PAST {
            return;
        }
        ctx.emit(
            a,
            self.i_past,
            cpp::clamp(0.5 + 0.1 * f64::from(back - limit), 0.5, 1.0) as f32,
            fmt!("Hit %s where they were %d ms ago", v.name(), back * 50),
            fmt!(
                "%d of their last %d hits landed that far in the past. A slow connection does that too, but theirs is not: hits push them after %d ms.",
                such,
                st.past.len() as i32,
                usual * 50
            ),
            vec![
                V::limited("Last within reach", f64::from(back * 50), "ms ago", f64::from(limit * 50)),
                V::plain("Hits push them after", f64::from(usual * 50), "ms"),
                V::plain("Such hits lately", f64::from(such), "hits"),
            ],
            v.name().to_vec(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_remembered_does_not_grow_with_the_match() {
        let of = |ticks: Tick| {
            let fight = crate::checks::memory::tests::an_endless_fight(ticks);
            let st: &FakeLagState = fight.remembered(3, "fakelag");
            (st.near.ticks(), st.near.kept(), st.rushes.len())
        };
        let (near, stretches, rushes) = of(LONG);
        assert!(near > 0.9 * LONG as f64 && stretches < 5 && rushes > 400, "{near} {stretches} {rushes}");
        let (longer, stretches, after) = of(3 * LONG);
        assert!(longer <= LONG as f64 + 1.0 && stretches < 5 && after <= rushes + 5, "{longer} {stretches} {after}");
    }

    #[test]
    fn how_likely_so_many_are() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-4, "{a} {b}");
        near(chance(0, 1.0), 1.0);
        near(chance(1, 1.0), 0.632_12);
        near(chance(4, 1.0), 0.018_99);
        near(chance(6, 12.0), 0.979_66);
        near(chance(9, 0.0), 0.0);
    }

    #[test]
    fn a_fight_is_compared_with_what_is_around_it() {
        let time = |moved: i32, held: i32| Time { moved, held };
        let mut st = FakeLagState::default();
        assert_eq!(st.note(true, time(300, 9)), None);
        assert_eq!(st.note(false, time(200, 0)), None, "nothing is known of the time before it");
        assert_eq!(st.note(true, time(100, 4)), None);
        assert_eq!(st.note(false, time(50, 1)), None, "a moment away");
        assert_eq!(st.note(true, time(100, 5)), None);
        assert_eq!(st.note(false, time(159, 0)), None);
        assert_eq!(st.note(false, time(1, 1)), Some((time(200, 9), time(410, 2))));
        assert_eq!(st.note(false, time(500, 0)), None, "once for each fight");
        assert_eq!(st.note(true, time(20, 3)), None);
        assert_eq!(st.note(false, time(300, 0)), None, "too short for a fight");
    }
}

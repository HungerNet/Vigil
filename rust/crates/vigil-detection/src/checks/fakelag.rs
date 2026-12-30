//! Movements that are held back and then come all at once, in fights and nowhere else.

use super::latency::{
    Answer, Answers, Late, answer, answer_in_air, chance_of, chance_of_both, chance_of_higher, in_the_air, rushed,
};
use super::memory::{LONG, Stretches, forget, remember};
use super::prelude::*;
use super::silence::{Silence, Silences, hurt_at};
use crate::combat;
use crate::rules::Game;

/// So near is somebody whom they fight (blocks).
const NEAR: f64 = 6.0;
/// So many silences make a row, and so long altogether (ticks). In so many of them something else must have come from the server, so many must have
/// brought them further than a computer that hangs does, or so many and every second must have ended with one of their hits.
const IN_A_ROW: usize = 5;
const ALTOGETHER: i32 = 100;
const KNOWN: usize = 2;
const TOO_FAR: usize = 2;
const WITH_THE_END: usize = 4;
/// Without that they must be regular: so many, so long altogether, and in so many of them something else must have come from the server. (In a duel
/// that is little, but nothing at all does while Vigil's own connection pauses.)
const REGULAR: usize = 7;
const REGULAR_ALTOGETHER: i32 = 160;
const REGULAR_KNOWN: usize = 3;
/// A silence says something on its own from this length on (ticks). Hits on them that long before its end reach their game before it, if anything
/// does, and so long after it the push of a hit is waited for that reached it late (at the least, and at the most).
const LONG_SILENCE: i32 = 30;
const SWALLOWED: Tick = 6;
const WAITS: (Tick, Tick) = (10, 30);
/// So many steps must be seen in that time.
const MOVES: usize = 3;
/// So much faster or slower from one step to the next (blocks a tick), or up by so much (blocks), nobody goes on their own but with a jump.
const PUSHED: f64 = 0.22;
const LIFTED: f64 = 0.2;
const RISEN: f64 = 0.1;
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
/// Fights that are remembered, and how many it takes at the least to judge them together.
const FIGHTS: usize = 6;
const TOGETHER: usize = 3;
/// Whoever is cut off for as long as `LONG_SILENCE` is so just as often with nobody near. So many fights are remembered for this, no fight counts for
/// more than so many of them, and so many it takes.
const FIGHTS_WITH_LONG: usize = 10;
const LONG_IN_ONE: i32 = 2;
const LONG_ONES: i32 = 5;
/// So far they were moved by something else (blocks): a warp, or a pearl.
const WARPED: f64 = 7.0;
/// Together they must be less likely than one alone by so much: they are looked at after every fight.
const STRICTER: f64 = 20.0;
/// So long after a hit its push is looked for, and so many late ones make a habit.
const ANSWERED: Tick = 14;
/// So long a connection must have been even (ticks). Longer than this would leave out most of a fight over an ordinary one, which loses something
/// every few seconds.
const LATELY: Tick = 40;
const LATE: i32 = 3;
/// So often a push comes late over any connection, and so often it seems to come at once over a slow one, at the least.
const LATE_BY_CHANCE: f64 = 0.05;
const QUICK_BY_CHANCE: f64 = 0.03;
/// So often a push takes another time than usual over a connection that loses nothing.
const ASTRAY_BY_CHANCE: f64 = 0.1;
/// So many quick ones must be surely those of their own hits. (One can be a jump at the right moment.)
const ITS_OWN: i32 = 2;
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
/// Hits that are nearly as far back (by so many ticks) say it by their number: honest ones are this rare, at the most (2 of 100 were seen).
const NEARLY: i32 = 2;
const HONEST_PAST: f64 = 0.04;

/// The own player's hits show how long their way there and back is: before each of them was a swing of the own hand, that long ago (up to so many
/// ticks). So many of the last hits are remembered, so many are needed, and so many of them must fit.
const ANSWERS_WITHIN: i32 = 14;
const OWN_HITS: usize = 24;
const OWN_HITS_NEEDED: usize = 8;
const FIT: f64 = 0.9;

/// Pushes are compared with the ping that the server tells: so many of them, so long (ticks) from the first to the last, so many of ten must be so
/// much later (ms). A ping follows a connection that became slower within a minute, and hardly any push is later than it by more than 100 ms.
const WITH_PING: usize = 8;
const PINGS_KNOWN: usize = 16;
const FOR_LONG: Tick = 1200;
const MOST_OF_TEN: usize = 9;
const LATER_THAN_PING: i32 = 200;
/// So many of them must be new each time.
const NEW_WITH_PING: usize = 4;

/// Ticks on the move, and pauses in them.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Time {
    moved: i32,
    held: i32,
    /// Those that were longer than anybody stands still for, wherever they were afterwards.
    long: i32,
}

impl Time {
    fn add(&mut self, more: Time) {
        self.moved += more.moved;
        self.held += more.held;
        self.long += more.long;
    }
}

/// What came of a fight: whether it stood out, how often they were held back, and how often anybody with their connection would have been.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fight {
    stood_out: bool,
    held: i32,
    usual: f64,
}

/// How likely all of the last fights together are. Nothing (1) unless it was in more than one of them, and in most: whose connection breaks off
/// once has many pauses in one fight.
fn together(fights: &VecDeque<Fight>) -> f64 {
    let such = fights.iter().filter(|x| x.held > 0 && f64::from(x.held) > 2.0 * x.usual).count();
    if such < TOGETHER || such * 4 < fights.len() * 3 {
        return 1.0;
    }
    // (No fight counts for more than the others have: one bad moment is one moment.)
    let mut held: Vec<i32> = fights.iter().map(|x| x.held).collect();
    held.sort_unstable();
    let most = held[held.len() / 2];
    chance(held.iter().map(|x| (*x).min(most)).sum(), fights.iter().map(|x| x.usual).sum())
}

/// A connection changes, so every fight is compared with the time right before it and right after it, and not with a whole match.
#[derive(Default)]
struct FakeLagState {
    before: Time,
    fight: Time,
    after: Time,
    /// The last fights.
    fights: VecDeque<Fight>,
    /// The last fights, each with the time before it.
    with_long: VecDeque<(Time, Time)>,
    /// Whether somebody was near when they last took a step.
    was_near: bool,
    /// Hits on them whose push has not been looked for, with the way that leads away from who hit.
    taken: VecDeque<(Tick, Vec3)>,
    /// The last hit whose push was not seen before the next one came.
    owed: Option<Tick>,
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
    /// For each of the own player's last hits on them: how long before it the own hand had swung (a bit for each tick).
    own_hits: VecDeque<u32>,
    /// The last pushes: when, how long after the hit (ms), and the highest ping the server told lately; how many are new, and what it told.
    with_ping: VecDeque<(Tick, i32, i32)>,
    new_with_ping: usize,
    pings: VecDeque<(Tick, i32)>,
    silences: Silences,
    /// A long one in which they were hit, so often, until it is known whether these hits still push them.
    swallowed: Option<(Silence, usize)>,
    /// The same with shorter ones.
    regular: Option<Silences>,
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
                let half = |x: i32| x / 2;
                self.after = Time {
                    moved: half(self.after.moved),
                    held: half(self.after.held),
                    long: half(self.after.long + 1),
                };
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
    i_deaf: i32,
    i_ping: i32,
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

/// Whether something else came from the server while nothing came from this one: then it was not Vigil's own connection that paused.
fn others_went_on(ctx: &Ctx<'_>, t: &PlayerTrack, s: &Silence) -> bool {
    let inside = |x: Tick| x > s.from + 2 && x < s.to - 1;
    let back = (t.tick_at(0) - s.from) as i32;
    ctx.everybody().any(|o| {
        let moves = o.entity_id() != t.entity_id() && !o.cur().is_local;
        (0..back).take_while(|&k| o.has(k + 1)).any(|k| {
            let moved = moves && inside(o.update_tick_at(k)) && o.update_tick_at(k) > o.first_tick();
            moved || inside(o.tick_at(k)) && hurt_at(o, k)
        })
    })
}

/// How long the own player's hits take there and back (ticks): so long before nearly all of them their hand swung. Who clicks all the time has
/// several such times; it is the longest that counts, for nobody shall be suspected for somebody else's connection.
fn own_delay(hits: &VecDeque<u32>) -> Option<i32> {
    if hits.len() < OWN_HITS_NEEDED {
        return None;
    }
    // (Give or take a tick: the server and this computer count theirs apart from each other.)
    let near = |ago: i32| 0b111u32 << ago >> 2;
    let fits = |ago: i32| hits.iter().filter(|x| **x & near(ago) != 0).count() as f64 >= FIT * hits.len() as f64;
    (0..=ANSWERS_WITHIN).rev().find(|&ago| fits(ago))
}

/// How many hits landed on somebody in these ticks.
fn hits_in(t: &PlayerTrack, when: std::ops::Range<Tick>) -> usize {
    (0..t.size() - 1)
        .take_while(|&k| t.tick_at(k) >= when.start)
        .filter(|&k| when.contains(&t.tick_at(k)) && hurt_at(t, k))
        .count()
}

/// Whether something moved somebody after a silence that ended in tick `from`, and it was not they themselves: a push, or what looks like one.
/// `lifts`: a hit that waited for them would have lifted them off the ground. `None`: they hardly moved at all, so nothing is known.
fn pushed_after(t: &PlayerTrack, from: Tick, lifts: bool) -> Option<bool> {
    let arrived = |k: &i32| t.update_tick_at(*k) == t.tick_at(*k) && t.update_tick_at(k + 1) != t.tick_at(*k);
    let mut steps = (0..t.size() - 1).take_while(|&k| t.tick_at(k) >= from).filter(arrived).map(|k| {
        let took = (t.update_tick_at(k) - t.update_tick_at(k + 1)).max(1) as f64;
        (pos(t.back(k)) - pos(t.back(k + 1))) * (1.0 / took)
    });
    let mut after = steps.next()?;
    let (mut found, mut seen, mut turned, mut rose) = (false, 0, false, 0.0);
    for step in steps {
        seen += 1;
        found |= turned || after.y > LIFTED && step.y < LIFTED;
        (turned, rose) = ((after - step).horizontal_length() > PUSHED, after.y);
        after = step;
    }
    // (The oldest of them is what had been held back: a long way in the middle. Going on elsewhere from there is no push yet, but going up is.)
    found |= if lifts { rose > RISEN } else { turned };
    (found || seen >= MOVES).then_some(found)
}

impl CheckImpl for FakeLag {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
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
            "Freezes again and again",
            "Nothing at all comes from them for half a second or longer, then everything at once, and the next silence begins, as long as the last.",
            1.4,
        );
        self.i_deaf = r.indicator(
            "aware",
            "Silent, but not cut off",
            "Nothing came from them for seconds while they were hit, and then the pushes of these hits were already behind them. Who is really cut off does not know of a hit until the connection is back, and is pushed only then.",
            // (Now and then both directions of a connection come back a second apart, and that looks the same: once does not say much.)
            1.3,
        );
        self.i_ping = r.indicator(
            "ping",
            "Later than their ping",
            "Hits push them much later than their connection takes, by the ping that the server tells, minute after minute.",
            1.6,
        );
        self.i_past = r.indicator(
            "past",
            "Hits where somebody was",
            "Hits land where somebody was long ago, and their own connection is not slow enough for that.",
            1.4,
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

    fn on_hit_taken(&self, _: &mut Ctx<'_>, ev: &CombatEvent, a: &PlayerTrack, _: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
        if ev.candidates == 1 && a.cur().is_local {
            let swung = |ago: &i32| {
                let at = a.exactly_at(ev.tick - Tick::from(*ago)).filter(|k| a.has(k + 1));
                at.is_some_and(|k| {
                    let (f, p) = (a.back(k), a.back(k + 1));
                    f.swing_in_progress && (!p.swing_in_progress || f.swing_progress < p.swing_progress)
                })
            };
            st.own_hits.push_back((0..=ANSWERS_WITHIN).filter(swung).fold(0, |all, ago| all | 1 << ago));
            while st.own_hits.len() > OWN_HITS {
                st.own_hits.pop_front();
            }
        }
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
        self.told_ping(ctx, t, st);
        self.pushes(ctx, t, st);
        self.near(ctx, t, st);
        self.silences(ctx, t, st);
        if !t.position_updated() || !t.has(2) {
            return;
        }
        let ex = ctx.exemptions(t);
        if ex.riding || ex.launched || ex.fresh || ex.dead || ex.stall || t.body(0).may_fly {
            return;
        }
        let (now, last) = (t.update_tick_at(0), t.update_tick_at(1));
        let pause = (now - last) as i32;
        let jump = (pos(t.cur()) - pos(t.back(1))).horizontal_length();
        let long = pause >= LONG_SILENCE && jump > SHORT && jump < WARPED;
        // (Who was cut off in the air seems to have flown all the while, and what they come back with looks like a teleport.)
        if !long && (ex.teleport || ex.flying) {
            return;
        }
        if pause < 1 || jump / f64::from(pause) > FAST {
            return;
        }
        // (Meanwhile they may have run away, or their opponent.)
        let near = ex.nearest_opponent <= NEAR || long && st.was_near;
        st.was_near = ex.nearest_opponent <= NEAR;
        let least = ctx.config().i(self.pause);
        let time = if pause < least {
            Time { moved: if jump / f64::from(pause) > SLOW { pause } else { 0 }, ..Time::default() }
        } else {
            let Some(k) = t.exactly_at(last).filter(|k| t.has(k + BEFORE)) else { return };
            let before = (pos(t.back(k)) - pos(t.back(k + BEFORE))).horizontal_length()
                / (t.tick_at(k) - t.tick_at(k + BEFORE)).max(1) as f64;
            let went_on = jump > SHORT && jump > 0.7 * before * f64::from(pause);
            let held = before >= SLOW && went_on && !ex.teleport && !ex.flying;
            if !held && !long || all_paused(ctx, t, last, now) {
                return;
            }
            Time { moved: if long { 0 } else { pause }, held: i32::from(held), long: i32::from(long) }
        };
        let Some((fight, around)) = st.note(near, time) else { return };
        self.long_ones(ctx, t, st, fight);
        let usual = (f64::from(around.held + 1) / f64::from(around.moved)).max(USUAL);
        let expected = usual * f64::from(fight.moved);
        let likely = chance(fight.held, expected);
        let limit = ctx.config().value(self.chance) / 100.0;
        st.fights.push_back(Fight { stood_out: likely <= limit, held: fight.held, usual: expected });
        while st.fights.len() > FIGHTS {
            st.fights.pop_front();
        }
        let (all, such) = (st.fights.len(), st.fights.iter().filter(|x| x.stood_out).count());
        let in_all = together(&st.fights) * STRICTER;
        if ctx.debug_enabled() && fight.held + around.held > 0 {
            ctx.debug(
                t,
                fmt!(
                    "held back %d times in %d ticks of a fight, %d times in %d around it, chance %.4f; %d of %d fights, together %.5f",
                    fight.held,
                    fight.moved,
                    around.held,
                    around.moved,
                    likely,
                    such as i32,
                    all as i32,
                    in_all / STRICTER
                ),
            );
        }
        let alone = likely <= limit && such >= 2 && such * 2 >= all;
        if !alone && (in_all > limit || fight.held == 0) {
            return;
        }
        let likely = if alone { likely } else { in_all };
        let such = if alone { such } else { st.fights.iter().filter(|x| x.held > 0).count() };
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
    /// Looks whether they are cut off for seconds only while they fight. How often a connection breaks off plays no part: that it knows of the
    /// fights does.
    fn long_ones(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState, fight: Time) {
        st.with_long.push_back((fight, st.before));
        while st.with_long.len() > FIGHTS_WITH_LONG {
            st.with_long.pop_front();
        }
        let all = &st.with_long;
        let such: i32 = all.iter().map(|x| x.0.long.min(LONG_IN_ONE)).sum();
        let elsewhere: i32 = all.iter().map(|x| x.1.long).sum();
        let (near, away) = all.iter().fold((0, 0), |a, x| (a.0 + x.0.moved, a.1 + x.1.moved));
        let likely = chance_of(such, such + elsewhere, f64::from(near) / f64::from((near + away).max(1)));
        let fights = all.iter().filter(|x| x.0.long > 0).count();
        if ctx.debug_enabled() && such + elsewhere > 0 {
            ctx.debug(
                t,
                fmt!(
                    "cut off for long %d times in %d of %d fights (%d ticks), %d times elsewhere (%d ticks): chance %.5f",
                    such,
                    fights as i32,
                    all.len() as i32,
                    near,
                    elsewhere,
                    away,
                    likely
                ),
            );
        }
        let limit = ctx.config().value(self.chance) / 100.0;
        if fight.long == 0 || fights < TOGETHER || such < LONG_ONES || likely > limit {
            return;
        }
        ctx.emit(
            t,
            self.i_fights,
            if likely < limit / 50.0 { 0.9 } else { 0.6 },
            fmt!("Cut off for seconds %d times, and %d of them in fights", such + elsewhere, such),
            fmt!(
                "In %d of their last %d fights nothing came from them for %.1f s or longer, and then they were elsewhere at once. They fought for %d s and were on the move with nobody near for %d s, and there it happened %d times. A connection that breaks off does so in both.",
                fights as i32,
                all.len() as i32,
                f64::from(LONG_SILENCE) / 20.0,
                near / 20,
                away / 20,
                elsewhere
            ),
            vec![V::plain("In fights", f64::from(such), ""), V::plain("Elsewhere", f64::from(elsewhere), "")],
            none(),
        );
    }

    /// Looks at silences that follow each other. A connection that comes back after one stays for a while, and one that is as bad as that has them of
    /// any length.
    fn silences(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(t);
        if ex.stall || ex.riding || ex.launched || ex.fresh || ex.dead || t.body(0).may_fly {
            (st.silences, st.regular) = (Silences::default(), None);
            return;
        }
        self.regular(ctx, t, st);
        self.aware(ctx, t, st);
        let Some(s) = st.silences.note(t) else { return };
        if s.way / f64::from(s.ticks()) > FAST || all_paused(ctx, t, s.from, s.to) {
            st.silences.row.clear();
            return;
        }
        if let Some(last) = st.silences.row.back_mut() {
            last.known = others_went_on(ctx, t, &s);
        }
        if s.ticks() >= LONG_SILENCE && s.far {
            let hits = hits_in(t, s.from + 2..s.to - SWALLOWED + 1);
            st.swallowed = (hits > 0).then_some((s, hits));
        }
        let row = &st.silences.row;
        let silent: i32 = row.iter().map(Silence::ticks).sum();
        let (known, far) = (row.iter().filter(|s| s.known).count(), row.iter().filter(|s| s.far).count());
        // (Who only stands there and hits whenever their weapon is ready is silent in between as well.)
        let with_a_hit = |s: &&Silence| s.way > SHORT && st.given.iter().any(|h| (s.to - 1..=s.to + 2).contains(&h.0));
        let hits = row.iter().filter(with_a_hit).count();
        let alike = st.silences.alike();
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "silent for %d ticks, then %.1f blocks; %d in a row: %d ticks, alike %d, %d known, %d too far, %d with a hit",
                    s.ticks(),
                    s.way,
                    row.len() as i32,
                    silent,
                    i32::from(alike),
                    known as i32,
                    far as i32,
                    hits as i32
                ),
            );
        }
        let more = far >= TOO_FAR || hits >= WITH_THE_END && hits * 2 >= row.len();
        if row.len() < IN_A_ROW || silent < ALTOGETHER || !alike || known < KNOWN || !more {
            return;
        }
        // (These have spoken.)
        if let Some(regular) = &mut st.regular {
            regular.row.clear();
        }
        ctx.emit(
            t,
            self.i_silence,
            cpp::clamp(0.1 * row.len() as f64, 0.5, 1.0) as f32,
            fmt!("%d silences in a row, the last of %.1f s", row.len() as i32, f64::from(s.ticks()) / 20.0),
            fmt!(
                "Again and again nothing at all comes from them, no step, no turn, and no swing, and then everything at once. The next silence begins with it, and nearly all are equally long. The last time they were %.1f blocks further, and %d of these silences ended with a hit of theirs. After a real break a connection works again for a while.",
                s.way,
                hits as i32
            ),
            vec![
                V::plain("Silent for", f64::from(s.ticks()) / 20.0, "s"),
                V::plain("Then further", s.way, "blocks"),
                V::plain("In a row", row.len() as f64, ""),
            ],
            none(),
        );
    }

    /// Looks whether the hits that somebody took in a long silence still push them after it. In a real one they do: their game hears of these hits only
    /// when everything arrives. It cannot be a game that hung either: that never makes up for so long a way.
    fn aware(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let Some((s, hits)) = st.swallowed else { return };
        let now = ctx.tick();
        let waits = Tick::from(s.ticks()).clamp(WAITS.0, WAITS.1);
        let hit_again = hurt_at(t, 0) || hits_in(t, s.to - SWALLOWED + 1..now) > 0;
        if !hit_again && now - s.to < waits {
            return;
        }
        st.swallowed = None;
        let pushed = pushed_after(t, s.to, ctx.game() == Game::V1_8_9);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "silent for %d ticks with %d hits, %d ticks later pushed: %d",
                    s.ticks(),
                    hits as i32,
                    (now - s.to) as i32,
                    pushed.map_or(-1, i32::from)
                ),
            );
        }
        if now - s.to < WAITS.0 || pushed != Some(false) {
            return;
        }
        ctx.emit(
            t,
            self.i_deaf,
            cpp::clamp(0.4 + 0.15 * hits as f64, 0.5, 1.0) as f32,
            fmt!("Silent for %.1f s, and yet they knew of the hits", f64::from(s.ticks()) / 20.0),
            fmt!(
                "For %.1f s nothing at all came from them, then they were %.1f blocks further. %d hits landed on them meanwhile, and none of them pushed them afterwards: the pushes were already in the way that came at once. So the server reached their game all the time, and only what they sent was held back.",
                f64::from(s.ticks()) / 20.0,
                s.way,
                hits as i32
            ),
            vec![
                V::plain("Silent for", f64::from(s.ticks()) / 20.0, "s"),
                V::plain("Then further", s.way, "blocks"),
                V::plain("Hits meanwhile", hits as f64, ""),
            ],
            none(),
        );
    }

    /// Looks at silences that say it by their regularity alone, shorter ones as well. (A computer that shows two pictures a second for a long time, and
    /// all of them equally late, looks the same. So a minute of it is no alert yet.)
    fn regular(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let silences = st.regular.get_or_insert_with(Silences::shorter);
        let Some(s) = silences.note(t) else { return };
        if s.way / f64::from(s.ticks()) > FAST || all_paused(ctx, t, s.from, s.to) {
            silences.row.clear();
            return;
        }
        if let Some(last) = silences.row.back_mut() {
            last.known = others_went_on(ctx, t, &s);
        }
        let n = silences.row.len();
        let silent: i32 = silences.row.iter().map(Silence::ticks).sum();
        let known = silences.row.iter().filter(|s| s.known).count();
        let everything = silences.row.iter().filter(|s| s.everything).count();
        let regular = silences.regular();
        if ctx.debug_enabled() && n >= IN_A_ROW {
            ctx.debug(
                t,
                fmt!(
                    "%d silences of %d ticks altogether, regular %d, %d known, %d with everything",
                    n as i32,
                    silent,
                    i32::from(regular),
                    known as i32,
                    everything as i32
                ),
            );
        }
        if n < REGULAR || silent < REGULAR_ALTOGETHER || !regular || known < REGULAR_KNOWN || everything * 4 < n * 3 {
            return;
        }
        // The next time goes by others.
        silences.row.clear();
        ctx.emit(
            t,
            self.i_silence,
            0.5,
            fmt!("%d silences in a row, all of about %.1f s", n as i32, f64::from(silent) / 20.0 / n as f64),
            fmt!(
                "For %.0f s nothing at all came from them but every %.1f s, and then their steps, turns, and swings at once. A connection that breaks does so for longer and shorter, and works again in between.",
                f64::from(silent) / 20.0,
                f64::from(silent) / 20.0 / n as f64
            ),
            vec![
                V::plain("Silent for", f64::from(s.ticks()) / 20.0, "s"),
                V::plain("In a row", n as f64, ""),
                V::plain("Altogether", f64::from(silent) / 20.0, "s"),
            ],
            none(),
        );
    }

    /// Remembers which ping the server told of them.
    fn told_ping(&self, ctx: &Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let ping = t.cur().ping_ms;
        if st.pings.back().is_none_or(|x| x.1 != ping) {
            st.pings.push_back((ctx.tick(), ping));
            while st.pings.len() > PINGS_KNOWN {
                st.pings.pop_front();
            }
        }
    }

    /// Compares how late pushes reach somebody with their ping. (Servers that hide it tell the same for everybody, all the time.)
    fn later_than_ping(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState, late: i32) {
        let now = ctx.tick();
        if t.cur().ping_ms <= 1 || st.pings.iter().filter(|x| x.1 > 1).count() < 2 {
            st.with_ping.clear();
            return;
        }
        // (Each of them held until the next was told.)
        let since = st.pings.iter().rposition(|x| x.0 <= now - FOR_LONG).unwrap_or(0);
        let highest = st.pings.iter().skip(since).map(|x| x.1).max().unwrap_or(0);
        st.with_ping.push_back((now, late, highest));
        st.new_with_ping += 1;
        while st.with_ping.len() > WITH_PING && st.with_ping.get(1).is_some_and(|x| now - x.0 >= FOR_LONG) {
            st.with_ping.pop_front();
        }
        let all = st.with_ping.len();
        let such = st.with_ping.iter().filter(|x| x.1 - x.2 >= LATER_THAN_PING).count();
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!("pushed after %d ms with a ping of %d, %d of %d such", late, highest, such as i32, all as i32),
            );
        }
        let long = st.with_ping.front().is_some_and(|x| now - x.0 >= FOR_LONG);
        if !long || all < WITH_PING || such * 10 < all * MOST_OF_TEN || st.new_with_ping < NEW_WITH_PING {
            return;
        }
        st.new_with_ping = 0;
        let mut sorted: Vec<i32> = st.with_ping.iter().map(|x| x.1).collect();
        sorted.sort_unstable();
        let usual = sorted[sorted.len() / 2];
        ctx.emit(
            t,
            self.i_ping,
            cpp::clamp(f64::from(usual - highest) / 400.0, 0.5, 1.0) as f32,
            fmt!("Hits push them after %d ms, their ping is %d ms", usual, highest),
            fmt!(
                "%d of their last %d pushes came more than %d ms later than their connection takes. A push is on its way as long as the ping, and the server tells both.",
                such as i32,
                all as i32,
                LATER_THAN_PING
            ),
            vec![
                V::limited("Pushed after", f64::from(usual), "ms", f64::from(highest + LATER_THAN_PING)),
                V::plain("Ping", f64::from(highest), "ms"),
            ],
            none(),
        );
    }

    /// Looks how long the hits on them took to push them.
    fn pushes(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut FakeLagState) {
        let ex = ctx.exemptions(t);
        if ex.stall || ex.teleport || ex.riding || ex.dead || ex.liquid || ex.web || ex.climbing || ex.fresh {
            st.taken.clear();
            st.owed = None;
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
            // A push that comes soon after this hit can be that of the one before, if that was not seen to push them.
            let owed = st.owed.take().filter(|&before| hit - before <= ANSWERED);
            let Some((late, steady)) = answer(t, hit, dir, until) else {
                st.owed = Some(hit);
                continue;
            };
            if steady && owed.is_none() {
                self.later_than_ping(ctx, t, st, late * 50);
            }
            // (Who stands still sends nothing, and the first step after that says little.)
            if steady && air == Some(false) {
                st.ground.push_back(late);
                self.on_the_ground(ctx, t, st);
            }
            let more = ctx.config().i(self.late);
            let paused = t.max_update_gap((now - hit) as i32) >= ctx.config().i(self.pause);
            let found =
                st.answers.note(Answer { late, in_the_air: air == Some(true), paused, own: owed.is_none() }, more);
            if ctx.debug_enabled() {
                ctx.debug(t, fmt!("a hit pushed them after %d ticks, steady: %d", late, i32::from(steady)));
            }
            let Some(Late { times, quick, own, usual, apart, such, all, paused, astray }) = found else { continue };
            // As late as that is after the next hit, if there is one, and then it looks like a quick answer to that.
            let mixed_up = late >= mc::HURT_TIME_MAX && own < ITS_OWN;
            // A connection that held up anything else lately does it to a push as well.
            let held_up = t.held_up(now - LATELY, now);
            if ctx.debug_enabled() {
                ctx.debug(
                    t,
                    fmt!(
                        "late: %d times, %d quick, %d own, held up %d, apart %d, astray %d of %d",
                        times,
                        quick,
                        own,
                        i32::from(held_up),
                        i32::from(apart),
                        astray,
                        all
                    ),
                );
            }
            if held_up || mixed_up || !steady || !apart || times < LATE || quick < LATE {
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
        // (How slow this computer's own connection is adds to how late its own player is hit.)
        if ex.teleport || ex.stall || ex.riding || ctx.exemptions(v).teleport || a.cur().is_local {
            return;
        }
        let own = if v.cur().is_local { own_delay(&st.own_hits) } else { Some(0) };
        let Some(own) = own else { return };
        let Some(back) = combat::ticks_back(a, v, ctx.game(), tick, PAST) else { return };
        st.past.push_back(back);
        while st.past.len() > LAST_HITS {
            st.past.pop_front();
        }
        let Some(usual) = st.answers.usual() else { return };
        let limit = usual + own + ctx.config().i(self.past);
        let such = st.past.iter().filter(|&&x| x >= limit).count() as i32;
        if ctx.debug_enabled() {
            ctx.debug(
                a,
                fmt!(
                    "hit %d ticks into the past, pushed after %d, own connection %d, %d such hits",
                    back,
                    usual,
                    own,
                    such
                ),
            );
        }
        let nearly = st.past.iter().filter(|&&x| x >= limit - NEARLY).count() as i32;
        let likely = chance_of(nearly, st.past.len() as i32, HONEST_PAST);
        let many = likely <= ctx.config().value(self.chance) / 100.0;
        if back < limit - NEARLY || nearly < INTO_THE_PAST || !many && (back < limit || such < INTO_THE_PAST) {
            return;
        }
        let (limit, such) = if many { (limit - NEARLY, nearly) } else { (limit, such) };
        ctx.emit(
            a,
            self.i_past,
            if likely < 1e-5 { 1.0 } else { cpp::clamp(0.5 + 0.1 * f64::from(back - limit), 0.5, 1.0) as f32 },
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
    fn fights_together() {
        let fights = |held: &[i32]| held.iter().map(|&held| Fight { stood_out: false, held, usual: 0.2 }).collect();
        assert_eq!(together(&fights(&[3, 2])), 1.0, "two are too few");
        assert!(together(&fights(&[3, 2, 2])) < 1e-4);
        assert_eq!(together(&fights(&[9, 0, 0, 1])), 1.0, "one bad moment");
        assert!(together(&fights(&[9, 1, 1])) > 0.01, "nor does it count for more than the others");
    }

    #[test]
    fn a_fight_is_compared_with_what_is_around_it() {
        let time = |moved: i32, held: i32| Time { moved, held, long: 0 };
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

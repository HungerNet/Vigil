//! End crystals that somebody makes explode without looking at them, or before they can have seen them. Only from 1.21.11 on, whose reader
//! says who blew up which ([`crate::body::Crystal`]).

use super::habit::{Habit, Limits};
use super::latency::chance_of;
use super::prelude::*;
use crate::types::angle_outside_box;

/// The turn of another player, and the swing of their hand, come a little before or after the blow.
const LATELY: i32 = 6;
/// Farther from the eyes than a hand reaches it was an arrow (blocks). Others are seen a little beside where they are.
const HAND: f64 = 5.0;
/// A tick more or less is this computer's own connection (ticks).
const UNSURE: i32 = 1;
/// A connection is as good as it was at its best in this time (ticks), and known only after so many.
const CONNECTION: Tick = 3600;
const KNOWN: Tick = 600;
/// Crystals that are remembered, and how many say something.
const REMEMBERED: usize = 8;
const ENOUGH: usize = 4;
/// Crystals whose times are compared, how many it takes, and how many must be new each time. Pauses longer than this (ticks) are between two rows.
const COMPARED: usize = 16;
const TIMES: usize = 10;
const NEW: usize = 4;
const A_ROW: Tick = 40;
/// So many of a person's crystals are there for equally long, to the tick, and so many come as soon after the last as usual, give or take a tick.
/// (Whoever clicks as fast as they can hits most of them as soon as they are shown.)
const AS_LONG: f64 = 0.6;
const AS_SOON: f64 = 0.5;
/// So unlikely both together must be.
const UNLIKELY: f64 = 1e-3;
/// So far somebody must have turned from one crystal to the next to have aimed anew (degrees), and so close to it (blocks) a degree hardly matters.
const TURNED: f64 = 20.0;
const CLOSE: f64 = 1.0;
/// The game tells the turn of others in steps of so many degrees, always the lower one; and it comes a little before or after their steps.
const STEP: f64 = 360.0 / 256.0;
const LOOSE: f64 = 0.5;
/// So many of a person's crystals are aimed at within so little of the same height. (Hardly any step of the mouse goes exactly sideways: it is fewer.)
const AS_HIGH: f64 = 0.5;
/// The share of them that must have been like the last one.
const MOST: f64 = 0.75;
/// An end crystal in the hand.
const CRYSTAL: i32 = 258;
/// From the obsidian in the hand to the explosion: what takes longer than this is not one go, and what takes no longer than this, with the way
/// there and back, was not done by hand (ticks). (Take it, set it down, take the crystal, set it down, see it, hit it.)
const ONE_GO: Tick = 40;
const GO_AT_ONCE: Tick = 4;
const GOES: Limits = Limits { told: 10, anew: 2, by_hand: 0.15, unlikely: 2e-3 };

#[derive(Default)]
struct CrystalState {
    /// The connection in milliseconds, and since when: the best one of each half minute.
    pings: VecDeque<(Tick, i32)>,
    /// Of the last crystals: how far they looked past each (degrees), and whether it was there for too short a time to be seen (if known).
    past: VecDeque<f64>,
    early: VecDeque<bool>,
    /// The last ones: when they went off, and for how long they were there; and how many of them are new.
    times: VecDeque<(Tick, i32)>,
    new: usize,
    /// Of those that they had to turn to: between which heights above its block they looked at each (blocks); how many of them are new, and which way
    /// they looked for the last one (degrees).
    heights: VecDeque<(f64, f64)>,
    new_heights: usize,
    way: Option<f64>,
    /// Since when a block was in the hand that the crystal follows, and the last crystals on a block of their own.
    block: Option<Tick>,
    goes: Habit,
}

#[derive(Debug, Default)]
struct CrystalAura {
    i_elsewhere: i32,
    i_early: i32,
    i_rhythm: i32,
    i_height: i32,
    i_go: i32,
    angle: ParamId,
    share: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "crystalaura",
        "CrystalAura",
        CheckCategory::Combat,
        "Blows up crystals that they do not look at, or cannot have seen yet",
        "Whoever fights with end crystals sets one down, waits until the server shows it, and hits it. Software does this around its owner whatever they look at, and some of it hits crystals that the server has not even shown yet. The server says who hurt somebody with an explosion; Vigil knows which crystal that was, and for how long it was there.",
    );
    b.def_alert = 80.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 4;
    Check::new(b, Box::new(CrystalAura::default()))
}

fn remember<T>(all: &mut VecDeque<T>, one: T) {
    all.push_back(one);
    if all.len() > REMEMBERED {
        all.pop_front();
    }
}

/// How many of these are so; none if it is not known of enough of them, or of too few.
fn mostly<T>(all: &VecDeque<T>, so: impl Fn(&T) -> bool) -> Option<usize> {
    let n = all.iter().filter(|one| so(one)).count();
    (all.len() >= ENOUGH && n as f64 >= MOST * all.len() as f64).then_some(n)
}

/// How far somebody looked past a crystal in the last ticks, at the nearest (degrees); none if it was out of their hand's reach.
fn past(t: &PlayerTrack, [x, y, z]: [i32; 3]) -> Option<f64> {
    let corner = Vec3::new(f64::from(x) - 0.5, f64::from(y), f64::from(z) - 0.5);
    let crystal = BoxAabb { min: corner, max: corner + Vec3::new(2.0, 2.0, 2.0) };
    let seen = (0..=LATELY).filter(|k| t.has(*k)).map(|k| {
        let f = t.back(k);
        let eye = pos(f) + Vec3::new(0.0, t.body(k).eye, 0.0);
        let far = crystal.distance_to(&eye);
        // Whoever stands in it or right at it can look anywhere.
        let past =
            if far < 0.3 { 0.0 } else { angle_outside_box(&eye, f64::from(f.yaw), f64::from(f.pitch), &crystal) };
        (far, past)
    });
    let (far, past) = seen.fold((f64::MAX, 180.0), |(far, past), (f, p)| (f64::min(far, f), f64::min(past, p)));
    (far <= HAND).then_some(past)
}

impl CrystalState {
    fn connection(&mut self, now: Tick, ping: i32) {
        if ping >= 0 {
            match self.pings.back_mut() {
                Some((since, best)) if now - *since < KNOWN => *best = (*best).min(ping),
                _ => self.pings.push_back((now, ping)),
            }
        }
        while self.pings.front().is_some_and(|(since, _)| now - *since > CONNECTION) {
            self.pings.pop_front();
        }
    }

    /// Since when the block was in the hand that the crystal in it followed, if that is what is there.
    fn block_before(&mut self, t: &PlayerTrack, now: Tick) -> Option<Tick> {
        if !t.has(1) || t.tick_at(1) != now - 1 {
            self.block = None;
            return None;
        }
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was != is {
            self.block = match is {
                _ if mc::is_block_item(is) => Some(now),
                CRYSTAL if mc::is_block_item(was) => self.block,
                _ => None,
            };
        }
        let since = self.block.filter(|since| now - since <= ONE_GO && is == CRYSTAL);
        // (The next crystal is on the same block.)
        if t.body(0).blew_up.is_some() {
            self.block = None;
        }
        since
    }

    /// Milliseconds there and back, at the best of the last minutes: a number that lags behind must accuse nobody.
    fn best_ping(&self, now: Tick) -> Option<i32> {
        self.pings.front().filter(|(since, _)| now - *since >= KNOWN)?;
        self.pings.iter().map(|(_, ping)| *ping).min()
    }
}

impl CheckImpl for CrystalAura {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(CrystalState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Head rotation", "Hurt animations", "Arm swings"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_elsewhere = r.indicator(
            "elsewhere",
            "Not looked at",
            "Again and again blew up a crystal that was nowhere near their crosshair.",
            1.0,
        );
        self.i_early = r.indicator(
            "early",
            "Before it was seen",
            "Again and again blew up a crystal sooner than the server's news of it reaches them and their hit reaches the server.",
            1.0,
        );
        self.i_rhythm = r.indicator(
            "rhythm",
            "Every crystal after the same time",
            "One crystal after the other is there for equally long, to the tick, and the next one follows as evenly.",
            1.6,
        );
        self.i_height = r.indicator(
            "height",
            "Every crystal at the same height",
            "Turns from one crystal to the other and aims at exactly the same height of each.",
            1.6,
        );
        self.i_go = r.indicator(
            "go",
            "Block, crystal, and explosion at once",
            "Again and again set down a block and a crystal on it and blew it up, faster than a hand can change items.",
            1.6,
        );
        self.angle = r.float(
            "angle",
            "Angle beside the crystal",
            30.0,
            range(10.0, 90.0, 5.0, 0, "\u{b0}"),
            "How far past the crystal somebody must have looked. Turns of others arrive coarse and a little late.",
        );
        r.preset(self.angle, 45.0, 30.0, 20.0);
        self.share = r.float(
            "share",
            "Share of the connection",
            0.75,
            range(0.4, 1.0, 0.05, 2, ""),
            "A crystal that was there for a shorter time than this share of their latency was not seen by them. The number that a server gives for it is not exact.",
        );
        r.preset(self.share, 0.6, 0.75, 0.9);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<CrystalState>(s);
        st.connection(ctx.tick(), t.cur().ping_ms);
        let block = st.block_before(t, ctx.tick());
        let Some(crystal) = t.body(0).blew_up else { return };
        let ex = ctx.exemptions(t);
        let swung = ctx.tick() - t.last_swing_tick() <= Tick::from(LATELY);
        if !swung || ex.teleport || ex.fresh || ex.dead || ex.stall {
            return;
        }
        if let Some(block) = block {
            self.go(ctx, t, st, ctx.tick() - block);
        }
        self.rhythm(ctx, t, st, crystal.ticks);
        self.height(ctx, t, st, crystal.at);
        let Some(past) = past(t, crystal.at) else { return };
        let (limit, share) = (ctx.config().value(self.angle), ctx.config().value(self.share));
        let ping = st.best_ping(ctx.tick());
        let shown = (crystal.ticks + UNSURE) * 50;
        let early = ping.map(|ping| f64::from(shown) < f64::from(ping) * share);
        remember(&mut st.past, past);
        if let Some(early) = early {
            remember(&mut st.early, early);
        }
        if ctx.debug_enabled() {
            let ping = ping.unwrap_or(-1);
            ctx.debug(
                t,
                fmt!("blew up a crystal after %d ticks, %.0f° past it, latency %d ms", crystal.ticks, past, ping),
            );
        }
        if let Some(n) = mostly(&st.past, |past| *past >= limit).filter(|_| past >= limit) {
            ctx.emit(
                t,
                self.i_elsewhere,
                cpp::clamp(0.5 + (past - limit) / 120.0, 0.5, 1.0) as f32,
                fmt!("Blew up a crystal %.0f° beside their crosshair", past),
                fmt!(
                    "At %d of the last %d crystals they never looked closer than %.0f° past it. The game only hits what is under the crosshair.",
                    n as i32,
                    st.past.len() as i32,
                    limit
                ),
                vec![V::limited("Looked past it by", past, "°", limit)],
                none(),
            );
        }
        let (Some(true), Some(ping)) = (early, ping) else { return };
        if let Some(n) = mostly(&st.early, |early| *early) {
            ctx.emit(
                t,
                self.i_early,
                0.9,
                fmt!("Blew up a crystal %d ms after it was set down", crystal.ticks * 50),
                fmt!(
                    "News of it needs %d ms to them and back, at the best of the last minutes. %d of the last %d crystals were gone sooner than they can have seen them.",
                    ping,
                    n as i32,
                    st.early.len() as i32
                ),
                vec![V::limited("There to be seen", f64::from(crystal.ticks) * 50.0, "ms", f64::from(ping) * share)],
                none(),
            );
        }
    }
}

/// How likely it is that a person's crystals are all as alike as these: how long they were there, and how soon each followed the last.
fn as_alike(times: &VecDeque<(Tick, i32)>) -> f64 {
    let most = times.iter().map(|x| times.iter().filter(|y| y.1 == x.1).count()).max().unwrap_or(0);
    let mut apart: Vec<Tick> = times.iter().zip(times.iter().skip(1)).map(|(a, b)| b.0 - a.0).collect();
    apart.sort_unstable();
    let middle = apart.get(apart.len() / 2).copied().unwrap_or(0);
    let near = apart.iter().filter(|x| (*x - middle).abs() <= 1).count();
    chance_of(most as i32, times.len() as i32, AS_LONG) * chance_of(near as i32, apart.len() as i32, AS_SOON)
}

/// Between which heights above the block of a crystal somebody looks, right above its middle, and which way it is to it (degrees).
fn looks_at(t: &PlayerTrack, [x, y, z]: [i32; 3]) -> Option<((f64, f64), f64)> {
    let (eye, f) = (pos(t.cur()) + Vec3::new(0.0, t.body(0).eye, 0.0), t.cur());
    let to = Vec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5) - eye;
    let far = to.horizontal_length();
    if !(CLOSE..=HAND).contains(&far) {
        return None;
    }
    let at = |pitch: f64| -to.y - far * pitch.to_radians().tan();
    let pitch = f64::from(f.pitch);
    Some(((at(pitch + STEP + LOOSE), at(pitch - LOOSE)), (-to.x).atan2(to.z).to_degrees()))
}

/// How many of these have a height in common, and which.
fn in_common(heights: &VecDeque<(f64, f64)>) -> (usize, f64) {
    let with = |h: f64| heights.iter().filter(|x| x.0 <= h && h <= x.1).count();
    heights.iter().map(|x| (with(x.0), x.0)).max_by_key(|x| x.0).unwrap_or_default()
}

impl CrystalAura {
    /// Whether the block, the crystal on it and the explosion came in one go that is too fast for a hand.
    fn go(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut CrystalState, took: Tick) {
        // The crystal is hit when the server has shown it.
        let way = Tick::from(st.best_ping(ctx.tick()).unwrap_or(0).clamp(0, 400)) / 50;
        let most = GO_AT_ONCE + way;
        let again = st.goes.again(took <= most, &GOES);
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("block, crystal, and explosion within %d ticks (limit %d)", took as i32, most as i32));
        }
        let Some(again) = again else { return };
        ctx.emit(
            t,
            self.i_go,
            again.severity(),
            fmt!("Block, crystal, and explosion within %d ms", took as i32 * 50),
            fmt!(
                "So at %d of the last %d crystals on a block of their own. A hand has to take the block, set it down, take the crystal, set it down, and hit it once it is there.",
                again.such,
                again.all
            ),
            vec![
                V::limited("Time for all of it", took as f64 * 50.0, "ms", most as f64 * 50.0),
                V::limited("Crystals like this", f64::from(again.such), "", f64::from(again.all)),
            ],
            none(),
        );
    }

    /// Whether they look at the same height of every crystal, however far they turn to it.
    fn height(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut CrystalState, at: [i32; 3]) {
        let Some((height, way)) = looks_at(t, at) else { return };
        let turned = st.way.is_none_or(|last| ((way - last + 540.0).rem_euclid(360.0) - 180.0).abs() >= TURNED);
        if !turned {
            return;
        }
        st.way = Some(way);
        st.heights.push_back(height);
        st.new_heights += 1;
        while st.heights.len() > COMPARED {
            st.heights.pop_front();
        }
        let (n, h) = in_common(&st.heights);
        let all = st.heights.len();
        let likely = chance_of(n as i32, all as i32, AS_HIGH);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "turned to a crystal and aimed %.2f to %.2f above, %d of %d alike, chance %.6f",
                    height.0,
                    height.1,
                    n as i32,
                    all as i32,
                    likely
                ),
            );
        }
        if all < TIMES || st.new_heights < NEW || likely > UNLIKELY {
            return;
        }
        st.new_heights = 0;
        ctx.emit(
            t,
            self.i_height,
            if likely < UNLIKELY / 50.0 { 1.0 } else { 0.6 },
            fmt!("Turned to %d crystals and aimed at the same height of %d", all as i32, n as i32),
            fmt!(
                "They turned at least %.0f° for each of them, and yet they looked at a point %.2f blocks above its block nearly every time, as exactly as the server tells it. No hand moves a mouse exactly sideways.",
                TURNED,
                h
            ),
            vec![V::plain("Same height", n as f64, ""), V::plain("Of the last", all as f64, "")],
            none(),
        );
    }

    /// Whether one crystal goes like the other.
    fn rhythm(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut CrystalState, there: i32) {
        let now = ctx.tick();
        if st.times.back().is_some_and(|x| now - x.0 > A_ROW) {
            (st.times, st.new) = (VecDeque::new(), 0);
        }
        // (Two that go off together are one blow.)
        if st.times.back().is_some_and(|x| now - x.0 <= 1) {
            return;
        }
        st.times.push_back((now, there));
        st.new += 1;
        while st.times.len() > COMPARED {
            st.times.pop_front();
        }
        let likely = as_alike(&st.times);
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("%d crystals in a row, chance %.6f", st.times.len() as i32, likely));
        }
        if st.times.len() < TIMES || st.new < NEW || likely > UNLIKELY {
            return;
        }
        st.new = 0;
        let first = st.times.front().map_or(now, |x| x.0);
        let each = (now - first) as f64 / (st.times.len() - 1) as f64 * 50.0;
        ctx.emit(
            t,
            self.i_rhythm,
            if likely < UNLIKELY / 50.0 { 1.0 } else { 0.6 },
            fmt!("%d crystals in a row, each gone after %d ms", st.times.len() as i32, there * 50),
            fmt!(
                "One followed the other every %.0f ms, and nearly all of them went off after the same time, to the tick. Hands and eyes take a different time each time.",
                each
            ),
            vec![
                V::plain("There for", f64::from(there) * 50.0, "ms"),
                V::plain("One every", each, "ms"),
                V::plain("In a row", st.times.len() as f64, ""),
            ],
            none(),
        );
    }
}

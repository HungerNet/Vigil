//! Movements that are held back and then come all at once, in fights and nowhere else. Only from 1.21.11 on: 1.8.9 keeps the checks it has.

use super::prelude::*;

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
/// So long on the move away from everybody a fight is over, and enough is known of their connection right before or after it (ticks).
const AROUND: i32 = 160;
/// What is longer ago than about this says nothing about now (ticks on the move).
const REMEMBERED: i32 = 1200;
/// Shorter than this it was no fight (ticks on the move).
const A_FIGHT: i32 = 60;
/// Fights that are remembered, and how many it takes at the least to judge them together.
const FIGHTS: usize = 6;
const TOGETHER: usize = 3;
/// Together they must be less likely than one alone by so much: they are looked at after every fight.
const STRICTER: f64 = 20.0;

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

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FakeLagState>(s);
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

#[cfg(test)]
mod tests {
    use super::*;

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

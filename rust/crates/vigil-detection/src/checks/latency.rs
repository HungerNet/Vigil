//! Which of somebody's movements came late, and which came in one go: what software leaves behind that holds back what its owner receives or
//! sends. A connection does the same to everything; software does it to the one thing that helps in a fight.

use std::collections::VecDeque;

use crate::track::PlayerTrack;
use crate::types::{Tick, Vec3, mc, pos, speed_multiplier};

/// One position that arrived, and how it differs from the one before.
#[derive(Clone, Copy, Debug)]
struct Step {
    at: Tick,
    way: Vec3,
    ticks: i32,
    from_ground: bool,
}

/// The positions that arrived in the last `back` ticks, the oldest first.
fn steps(t: &PlayerTrack, back: i32) -> Vec<Step> {
    let mut found = Vec::new();
    let mut k = 0;
    while k <= back && t.has(k + 1) {
        // The newest frame that still shows the position before this one.
        let at = t.update_tick_at(k);
        let mut b = k + 1;
        while t.has(b) && t.update_tick_at(b) == at {
            b += 1;
        }
        if !t.has(b) {
            break;
        }
        let ticks = (at - t.update_tick_at(b)) as i32;
        found.push(Step { at, way: pos(t.back(k)) - pos(t.back(b)), ticks, from_ground: t.back(b).on_ground });
        k = b;
    }
    found.reverse();
    found
}

/// How fast somebody rises in the last of `ticks` ticks in which they rose by `dy`, on their way through the air.
fn rise_after(dy: f64, ticks: i32) -> f64 {
    // The middle of the way, and from there on down with everybody's weight.
    dy / f64::from(ticks) - 0.075 * f64::from(ticks - 1) / 2.0
}

/// How much sooner a push must turn somebody than their keys could (blocks a tick), and somebody in the air, whom it may not lift.
const TURN: f64 = 0.15;
const TURN_IN_AIR: f64 = 0.2;
/// So fast a push carries somebody away who came running (blocks a tick). Who only stops, or lands, does not go back.
const AWAY: f64 = 0.1;
const LIFT: f64 = 0.2;

/// Until when a push is that of the hit at `hit`: what comes after the next hurt can be its own doing, whoever did it.
fn until_the_next(t: &PlayerTrack, hit: Tick, until: Tick) -> Tick {
    let hurt = |k: i32| t.back(k).hurt_time > t.back(k + 1).hurt_time && t.back(k).hurt_time >= mc::HURT_TIME_MAX - 2;
    let next = (0..mc::HURT_TIME_MAX * 2).rev().find(|&k| t.has(k + 1) && t.tick_at(k) > hit && hurt(k));
    next.map_or(until, |k| until.min(t.tick_at(k)))
}

/// Whether they were in the air when the hit at `hit` came. `None`: not known.
pub fn in_the_air(t: &PlayerTrack, hit: Tick) -> Option<bool> {
    let k = t.exactly_at(hit).filter(|k| t.has(k + 1))?;
    Some(!t.back(k).on_ground && !t.back(k + 1).on_ground)
}

/// In how many ticks after the hit at `hit` it turned somebody who was in the air: no key does that there. `None`: it was not seen, or their
/// positions did not come without a pause until then.
pub fn answer_in_air(t: &PlayerTrack, hit: Tick, dir: Vec3, until: Tick) -> Option<i32> {
    let until = until_the_next(t, hit, until);
    let all = steps(t, (t.tick_at(0) - hit) as i32 + 8);
    let along = |s: &Step| s.way.dot(&dir) / f64::from(s.ticks);
    let turned = |w: &&[Step]| w[1].at >= hit && along(&w[1]) > AWAY && along(&w[1]) - along(&w[0]) > TURN_IN_AIR;
    let steady = |w: &&[Step]| w[1].at < hit || w[1].at <= until && w[1].ticks <= 3;
    all.windows(2).take_while(steady).find(turned).map(|w| (w[1].at - hit) as i32)
}

/// In how many ticks after the hit at `hit` the push reached them; `dir` leads away from whoever hit. `None`: it was not seen. The second
/// value: whether positions came without a pause until then.
pub fn answer(t: &PlayerTrack, hit: Tick, dir: Vec3, until: Tick) -> Option<(i32, bool)> {
    let until = until_the_next(t, hit, until);
    let all = steps(t, (t.tick_at(0) - hit) as i32 + 8);
    let (mut steady, mut seen) = (true, 0);
    for w in all.windows(2) {
        let (before, now) = (w[0], w[1]);
        if now.at < hit {
            continue;
        }
        if now.at > until {
            break;
        }
        let (rose, along) = (now.way.y, now.way.dot(&dir) / f64::from(now.ticks));
        let expected = if now.from_ground {
            0.0
        } else {
            let mut v = rise_after(before.way.y, before.ticks);
            let mut y = 0.0;
            for _ in 0..now.ticks {
                v = (v - 0.08) * 0.98;
                y += v;
            }
            y
        };
        let lifted = rose > LIFT && rose - expected > LIFT;
        let turned = along - before.way.dot(&dir) / f64::from(before.ticks) > TURN;
        if lifted && turned {
            let late = (now.at - hit) as i32;
            return Some((late, steady && (seen > 0 || late <= 4)));
        }
        steady &= now.ticks <= 3;
        seen += 1;
    }
    None
}

/// Whether the position that arrived in tick `at` is further away than anybody runs in that time: several ticks came in one go.
pub fn rushed(t: &PlayerTrack, at: Tick) -> bool {
    let back = (t.tick_at(0) - at) as i32;
    if back < 0 || !t.has(back + 1) || t.update_tick_at(back) != at {
        return false;
    }
    let Some(step) = steps(t, back + 1).into_iter().find(|s| s.at == at) else { return false };
    let way = step.way.horizontal_length();
    // (Who jumps while they run is as fast for a moment. After a hit it is the push that carries them.)
    let jumped = step.way.y > LIFT;
    let hurt = (0..=14).any(|k| t.has(back + k) && t.back(back + k).hurt_time == mc::HURT_TIME_MAX - 1 && k > 1);
    let limit = if hurt { PUSHED } else { RUN } * speed_multiplier(t.back(back));
    !jumped && way < FAR && way / f64::from(step.ticks.max(2)) > limit
}

/// Faster than this over two ticks nobody runs, and nobody is pushed (blocks a tick); further than this it was a teleport (blocks).
const RUN: f64 = 0.42;
const PUSHED: f64 = 0.8;
const FAR: f64 = 8.0;

/// How long the last hits took to be answered, whether each came while they were in the air, and whether the push can only be its own.
#[derive(Debug, Default)]
pub struct Answers {
    last: VecDeque<(i32, bool, bool)>,
}

/// One answer that was late.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Late {
    /// How often that came anew after a quick one. (A connection that is slow for a while makes a row of late ones, and that is one time.)
    pub times: i32,
    /// How many were quick, and how long those take.
    pub quick: i32,
    /// How many of the quick ones cannot have been the push of the hit before.
    pub own: i32,
    pub usual: i32,
    /// Whether hardly any were neither quick nor late. Software holds a push back or it does not; a connection that comes and goes takes every
    /// time in between as well.
    pub apart: bool,
}

/// So many answers are remembered.
const ANSWERS: usize = 24;
/// So many that came with the hit itself are no jumps at the right moment any more.
const AT_ONCE: usize = 2;
/// An uneven connection makes the slower answers the rarer ones, so that at least every second slow one is only a little late. So unlikely must
/// it be that so few were.
const BY_CHANCE: f64 = 0.03;

impl Answers {
    /// How long it usually takes, once enough is known.
    pub fn usual(&self) -> Option<i32> {
        let sorted = self.sorted();
        (sorted.len() >= 4).then(|| sorted[sorted.len() / 2])
    }

    fn sorted(&self) -> Vec<i32> {
        let mut sorted: Vec<i32> = self.last.iter().map(|x| x.0).collect();
        sorted.sort_unstable();
        sorted
    }

    /// Notes one that was late by `more` ticks or was not.
    pub fn note(&mut self, late: i32, in_the_air: bool, own: bool, more: i32) -> Option<Late> {
        self.last.push_back((late, in_the_air, own));
        while self.last.len() > ANSWERS {
            self.last.pop_front();
        }
        // A push is on its way for a tick at the least. What comes with a hit answers the one before it, on a connection so slow that nobody can
        // tell which push is whose.
        if self.last.iter().filter(|x| x.0 <= 0).count() >= AT_ONCE {
            return None;
        }
        // (One quick answer can be a jump at the right moment.)
        let usual = *self.sorted().get(2)?;
        let (mut times, mut quick, mut its_own, mut slow, mut between, mut anew) = (0, 0, 0, 0, 0, true);
        for &(x, in_the_air, own) in &self.last {
            if x >= usual + more {
                times += i32::from(anew);
                slow += i32::from(!in_the_air);
                anew = false;
            } else if x <= usual + 1 {
                quick += 1;
                its_own += i32::from(own);
                anew = true;
            } else {
                // (In the air software holds a push back too, but not for as long.)
                between += i32::from(!in_the_air);
            }
        }
        (late >= usual + more).then_some(Late {
            times,
            quick,
            own: its_own,
            usual,
            apart: chance_of(slow, slow + between, 0.5) <= BY_CHANCE,
        })
    }
}

/// How likely numbers as high as `these` are among `these` and `those` together, if it makes no difference which is which: of all ways to pick as
/// many of them, the share in which their ranks are as high. (For a few dozen of them.)
pub fn chance_of_higher(these: &[i32], those: &[i32]) -> f64 {
    let all: Vec<i32> = these.iter().chain(those).copied().collect();
    // Twice the middle rank, a whole number where some are equal too.
    let rank = |x: i32| all.iter().map(|&y| if y < x { 2 } else { usize::from(y == x) }).sum::<usize>();
    let seen: usize = these.iter().map(|&x| rank(x)).sum();
    // ways[k][s]: in how many ways k of them have the ranks s together.
    let most = 2 * all.len() * these.len();
    let mut ways = vec![vec![0.0f64; most + 1]; these.len() + 1];
    ways[0][0] = 1.0;
    for &x in &all {
        let r = rank(x);
        for k in (0..these.len()).rev() {
            for s in (0..=most.saturating_sub(r)).rev() {
                let more = ways[k][s];
                if more > 0.0 {
                    ways[k + 1][s + r] += more;
                }
            }
        }
    }
    let last = &ways[these.len()];
    last[seen.min(most)..].iter().sum::<f64>() / last.iter().sum::<f64>()
}

/// How likely at least `n` of `all` are where each is with a chance of `p` (binomial).
pub fn chance_of(n: i32, all: i32, p: f64) -> f64 {
    if p <= 0.0 || p >= 1.0 {
        return if n <= 0 || p >= 1.0 { 1.0 } else { 0.0 };
    }
    let mut one = (1.0 - p).powi(all);
    let mut fewer = 0.0;
    for k in 0..n {
        fewer += one;
        one *= p / (1.0 - p) * f64::from(all - k) / f64::from(k + 1);
    }
    (1.0 - fewer).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said of the last of these answers, all on the ground and surely those of their own hits.
    fn last_of(late: &[i32]) -> Option<Late> {
        let mut answers = Answers::default();
        late.iter().map(|&late| answers.note(late, false, true, 4)).last().flatten()
    }

    #[test]
    fn late_answers() {
        // Software holds back every second push.
        let held = last_of(&[1, 7, 1, 7, 1, 7, 1, 7, 1, 7, 1, 7]).unwrap();
        assert_eq!(held, Late { times: 6, quick: 6, own: 6, usual: 1, apart: true });
        // One came with the hit itself: a jump. Two did: the pushes of the hits before, on a slow connection.
        assert!(last_of(&[0, 7, 1, 7, 1, 7, 1, 7, 1, 7, 1, 7]).is_some());
        assert_eq!(last_of(&[0, 7, 1, 7, 1, 7, 0, 7, 1, 7, 1, 7]), None);
        // A connection that comes and goes takes every time in between as well.
        assert!(!last_of(&[1, 7, 2, 4, 1, 3, 1, 7, 4, 1, 5, 7]).unwrap().apart);
    }
}

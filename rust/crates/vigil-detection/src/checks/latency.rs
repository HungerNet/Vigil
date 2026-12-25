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

/// How much sooner a push must turn somebody than their keys could (blocks a tick).
const TURN: f64 = 0.15;
const LIFT: f64 = 0.2;

/// In how many ticks after the hit at `hit` the push reached them; `dir` leads away from whoever hit. `None`: it was not seen. The second
/// value: whether positions came without a pause until then.
pub fn answer(t: &PlayerTrack, hit: Tick, dir: Vec3, until: Tick) -> Option<(i32, bool)> {
    // What comes after the next hurt can be its own doing, whoever did it.
    let hurt = |k: i32| t.back(k).hurt_time > t.back(k + 1).hurt_time && t.back(k).hurt_time >= mc::HURT_TIME_MAX - 2;
    let next = (0..mc::HURT_TIME_MAX * 2).rev().find(|&k| t.has(k + 1) && t.tick_at(k) > hit && hurt(k));
    let until = next.map_or(until, |k| until.min(t.tick_at(k)));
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

/// How long the last hits took to be answered.
#[derive(Debug, Default)]
pub struct Answers {
    last: VecDeque<i32>,
}

/// So many answers are remembered.
const ANSWERS: usize = 16;

impl Answers {
    /// How long it usually takes, once enough is known.
    pub fn usual(&self) -> Option<i32> {
        let mut sorted: Vec<i32> = self.last.iter().copied().collect();
        sorted.sort_unstable();
        (sorted.len() >= 4).then(|| sorted[sorted.len() / 2])
    }

    /// Notes one that was late by `more` ticks or was not. If it was: how often that came anew after a quick one, how many were quick, and how
    /// long those take. (A connection that is slow for a while makes a row of late ones, and that is one time.)
    pub fn note(&mut self, late: i32, more: i32) -> Option<(i32, i32, i32)> {
        self.last.push_back(late);
        while self.last.len() > ANSWERS {
            self.last.pop_front();
        }
        let mut sorted: Vec<i32> = self.last.iter().copied().collect();
        sorted.sort_unstable();
        // (One quick answer can be a jump at the right moment.)
        let usual = *sorted.get(2)?;
        let (mut times, mut quick, mut anew) = (0, 0, true);
        for &x in &self.last {
            if x >= usual + more {
                times += i32::from(anew);
                anew = false;
            } else if x <= usual + 1 {
                quick += 1;
                anew = true;
            }
        }
        (late >= usual + more).then_some((times, quick, usual))
    }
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

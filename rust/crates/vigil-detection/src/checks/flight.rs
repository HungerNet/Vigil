//! What the game itself does with somebody whom a hit has sent flying. Everybody's own game computes that, so the same steps come from every
//! honest one, whatever the server's push was: in the air nobody can brake by more than [`CONTROL`] a tick, and nothing at all changes how they
//! rise and fall.

use crate::types::{Vec3, mc};

/// What pulls everybody down in every tick, and what the air leaves of it.
const GRAVITY: f64 = 0.08;
const DRAG: f64 = 0.98;
/// What the keys can do in the air (blocks a tick).
const CONTROL: f64 = mc::AIR_CONTROL_SPRINT;
/// How a jump begins (blocks a tick).
const JUMP: f64 = 0.42;
/// Who hits somebody while they sprint is slowed down to this.
const HITTING: f64 = 0.6;
/// The first step still has the ground's friction, also where the ground was ice or they were in the air: the least that is left.
const FIRST: f64 = mc::AIR_FRICTION * mc::GROUND_SLIPPERINESS;
/// Positions of others arrive in steps of a 32nd of a block, so a way can be wrong by two halves of it, and a little.
const ROUGH: f64 = 0.04;
/// A way up and the one after it can each be wrong by a 32nd of a block, and the first one shows how fast the second is.
const RISES: f64 = 0.065;
/// So many ticks at the most belong to one position, where positions come steadily.
pub const MOST: i32 = 3;

/// How far a player who rises by `v` in one tick comes in this one and those after it, and with which speed they go on.
fn climb(mut v: f64, ticks: i32) -> (f64, f64) {
    let mut y = 0.0;
    for _ in 0..ticks {
        y += v;
        v = (v - GRAVITY) * DRAG;
    }
    (y, v)
}

/// With which first step they rose by `dy` within `ticks`.
fn first_step(dy: f64, ticks: i32) -> f64 {
    let (zero, one) = (climb(0.0, ticks).0, climb(1.0, ticks).0);
    (dy - zero) / (one - zero)
}

/// Whether they rose just as a jump does within the first ticks. (Newer than 1.8.9, whose steps are too rough for that. A push lifts by 0.4 at the
/// most there, and by less through netherite, and a jump by 0.42.)
pub fn is_jump(dy: f64) -> bool {
    jumped_for(dy, MOST).is_some()
}

/// For how many of the last `ticks` ticks somebody who rose by `dy` was in the air, if a jump explains it.
pub fn jumped_for(dy: f64, ticks: i32) -> Option<i32> {
    (1..=ticks).find(|&n| (climb(JUMP, n).0 - dy).abs() < 0.002)
}

/// The least that is left of a push: they were moved by `first` within `n1` ticks, and this is how far they come on that way in the next `n2`,
/// however they steer against it, and if they hit somebody (`hits`) in every one of these ticks.
fn least(first: f64, n1: i32, n2: i32, hits: bool) -> f64 {
    let slow = if hits { HITTING } else { 1.0 };
    // way = a·x − b, where x is the speed of the first tick.
    let (mut va, mut vb, mut a, mut b) = (1.0, 0.0, 0.0, 0.0);
    let step = |va: &mut f64, vb: &mut f64, friction: f64| {
        (*va, *vb) = (*va * friction * slow, *vb * friction * slow + CONTROL);
    };
    for n in 0..n1 {
        a += va;
        b += vb;
        step(&mut va, &mut vb, if n == 0 { FIRST } else { mc::AIR_FRICTION });
    }
    let x = (first + b) / a;
    let mut way = 0.0;
    for _ in 0..n2 {
        way += (va * x - vb).max(0.0);
        step(&mut va, &mut vb, mc::AIR_FRICTION);
    }
    way
}

/// One movement between two positions that arrived, and the ticks between them.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub way: Vec3,
    pub ticks: i32,
}

/// What was left of a push after its first step.
pub struct Kept {
    /// Of the least that Minecraft leaves (0 to about 1): how far they came on the push's way,
    pub along: f64,
    /// and how far in any direction.
    pub anywhere: f64,
    /// That least, in blocks.
    pub least: f64,
}

/// How much of a push was left after its first step. `None`: these two steps do not rise as somebody does who was pushed, so nothing is known of
/// the ticks they stand for. `run`: how they moved on the ground right before (blocks a tick). Where the first step holds a tick of that as well,
/// it is not the push's; of all ways to read the two steps, the one counts that speaks most for them.
pub fn kept(first: Step, then: Step, hits: bool, run: Vec3) -> Option<Kept> {
    if first.way.horizontal_length() < 0.2 || first.way.y < 0.2 {
        return None;
    }
    let mut found: Option<Kept> = None;
    for n1 in 1..=MOST {
        let v = first_step(first.way.y, n1);
        // (A push lifts by 0.4 at the most in Minecraft, a jump by 0.42; servers and jump boosts add to it.)
        if !(0.2..=0.9).contains(&v) {
            continue;
        }
        let on = climb(v, n1).1;
        for n2 in (then.ticks - 1).max(1)..=then.ticks + 1 {
            if (climb(on, n2).0 - then.way.y).abs() <= RISES {
                for before in [0, (first.ticks - n1).max(0)] {
                    let push = (first.way - run * f64::from(before)).horizontal();
                    let long = push.horizontal_length();
                    let least = least(long, n1, n2, hits).max(1e-6);
                    let of_least = |way: f64| ((way + ROUGH) / least).max(0.0);
                    let along = of_least(then.way.dot(&push) / long.max(1e-6));
                    if found.as_ref().is_none_or(|f| f.along < along) {
                        found = Some(Kept { along, anywhere: of_least(then.way.horizontal_length()), least });
                    }
                }
            }
        }
    }
    found
}

/// Newer than 1.8.9, where positions are exact: the least that somebody rises in the step after one that a hit lifted them in, or the most that they
/// fall, in `then` ticks or fewer: a connection stretches them. Full netherite leaves a push of 0.2, and nothing leaves less. `None`: no push lifts
/// like that.
pub fn lowest(first: Step, then: i32) -> Option<f64> {
    let after = (1..=first.ticks.clamp(2, MOST)).filter_map(|n| {
        let v = first_step(first.way.y, n);
        let on = climb(v, n).1;
        (0.19..=0.5).contains(&v).then(|| (1..=then).map(|m| climb(on, m).0).fold(f64::MAX, f64::min))
    });
    after.reduce(f64::min)
}

/// How high somebody comes who rose by `dy` at first; `None`: no push lifts like that, or more ticks came in one than anybody can tell.
pub fn peak(dy: f64) -> Option<f64> {
    let mut v = (1..=MOST).map(|n| first_step(dy, n)).find(|v| (0.2..=0.5).contains(v))?;
    let mut y = 0.0;
    while v > 0.0 {
        y += v;
        v = (v - GRAVITY) * DRAG;
    }
    Some(y)
}

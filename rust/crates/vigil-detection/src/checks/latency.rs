//! Which of somebody's movements came late, and which came in one go: what software leaves behind that holds back what its owner receives or
//! sends. A connection does the same to everything; software does it to the one thing that helps in a fight.

use std::collections::VecDeque;

use crate::track::PlayerTrack;
use crate::types::{Tick, Vec3, mc, pos, speed_multiplier};

/// One position that arrived, and how it differs from the one before.
#[derive(Clone, Copy, Debug)]
struct Step {
    at: Tick,
    /// How high they are now.
    y: f64,
    way: Vec3,
    ticks: i32,
    from_ground: bool,
    in_the_air: bool,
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
        let (now, before) = (t.back(k), t.back(b));
        let way = pos(now) - pos(before);
        found.push(Step { at, y: now.pos[1], way, ticks, from_ground: before.on_ground, in_the_air: !now.on_ground });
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

/// How far somebody who went through the air like this rises in the next ticks.
fn goes_on(before: &Step, ticks: i32) -> f64 {
    let mut v = rise_after(before.way.y, before.ticks);
    let mut y = 0.0;
    for _ in 0..ticks {
        v = (v - 0.08) * 0.98;
        y += v;
    }
    y
}

/// How high somebody is above the ground in each tick of a jump, and by how much that can be wrong: positions come in steps of a 32nd of a block.
/// (A push lifts by 0.4 blocks in its first tick, and by 0.5 if whoever hit was sprinting.)
const JUMP: [f64; 8] = [0.42, 0.7532, 1.0013, 1.1661, 1.2492, 1.2522, 1.1768, 1.0244];
const EXACT: f64 = 0.0145;

/// In which tick of a jump somebody is at the height `y`, who took off at most `ticks` ticks ago: off the ground at `from`, if that is known.
/// Otherwise the ground is at a whole or at half a block, as nearly everywhere.
fn tick_of_jump(y: f64, from: Option<f64>, ticks: i32) -> Option<usize> {
    (0..=ticks as usize).find(|&k| {
        let Some(up) = JUMP.get(k) else { return false };
        let ground = y - up;
        (ground - from.unwrap_or((ground * 2.0).round() / 2.0)).abs() < EXACT
    })
}

/// How far they would have risen in the last of these two steps without any push.
fn alone(before: &Step, now: &Step) -> f64 {
    if now.from_ground {
        return 0.0;
    }
    // (Who jumped in the step before did not rise evenly in it.)
    let was = now.y - now.way.y;
    let from = before.from_ground.then_some(was - before.way.y);
    let jump = tick_of_jump(was, from, before.ticks).and_then(|k| Some(JUMP.get(k + now.ticks as usize)? - JUMP[k]));
    goes_on(before, now.ticks).max(jump.unwrap_or(f64::MIN))
}

/// Whether they jumped in the last of these two steps: off where they stood, or, if they came down in between, off the ground there.
fn jumped(before: &Step, now: &Step) -> bool {
    let was = now.y - now.way.y;
    let Some(k) = tick_of_jump(now.y, now.from_ground.then_some(was), now.ticks) else { return false };
    let ground = now.y - JUMP[k];
    now.from_ground || was > ground - EXACT && was + goes_on(before, now.ticks - k as i32) < ground + LIFT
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
        let lifted = rose > LIFT && rose - alone(&before, &now) > LIFT && now.in_the_air;
        let turned = along - before.way.dot(&dir) / f64::from(before.ticks) > TURN;
        if lifted && turned {
            // (Then nobody can tell whether it was the push, nor whose doing the next step up is.)
            if jumped(&before, &now) {
                return None;
            }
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

/// One hit that was answered.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    /// After how many ticks.
    pub late: i32,
    /// Whether it came while they were in the air, and whether their own movements paused meanwhile.
    pub in_the_air: bool,
    pub paused: bool,
    /// Whether the push can only be that of this hit.
    pub own: bool,
}

/// How the last hits were answered.
#[derive(Debug, Default)]
pub struct Answers {
    last: VecDeque<Answer>,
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
    /// All late ones, all that are remembered, and in how many of these their own movements paused.
    pub such: i32,
    pub all: i32,
    pub paused: i32,
    /// How many of those that were not quick took another time than most of them do: a connection takes nearly always the same, give or take a tick.
    pub astray: i32,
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
        let mut sorted: Vec<i32> = self.last.iter().map(|x| x.late).collect();
        sorted.sort_unstable();
        sorted
    }

    /// Notes one that was late by `more` ticks or was not.
    pub fn note(&mut self, one: Answer, more: i32) -> Option<Late> {
        self.last.push_back(one);
        while self.last.len() > ANSWERS {
            self.last.pop_front();
        }
        // A push is on its way for a tick at the least. What comes with a hit answers the one before it, on a connection so slow that nobody can
        // tell which push is whose.
        if self.last.iter().filter(|x| x.late <= 0).count() >= AT_ONCE {
            return None;
        }
        // (One quick answer can be a jump at the right moment.)
        let usual = *self.sorted().get(2)?;
        let (mut times, mut quick, mut its_own, mut such, mut slow, mut between, mut anew) = (0, 0, 0, 0, 0, 0, true);
        for &Answer { late: x, in_the_air, own, .. } in &self.last {
            if x >= usual + more {
                such += 1;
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
        let slower: Vec<i32> = self.last.iter().map(|x| x.late).filter(|&x| x > usual + 1).collect();
        let alike = |from: i32| slower.iter().filter(|&&x| x == from || x == from + 1).count();
        let most = slower.iter().map(|&x| alike(x)).max().unwrap_or(0);
        (one.late >= usual + more).then_some(Late {
            times,
            quick,
            own: its_own,
            usual,
            such,
            all: self.last.len() as i32,
            paused: self.last.iter().filter(|x| x.paused).count() as i32,
            astray: (slower.len() - most) as i32,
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

/// How likely it is that two things that have nothing to do with each other are together as unlikely as this (Fisher).
pub fn chance_of_both(a: f64, b: f64) -> f64 {
    let both = (a * b).clamp(1e-300, 1.0);
    both * (1.0 - both.ln())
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
        let one = |&late: &i32| Answer { late, in_the_air: false, paused: false, own: true };
        late.iter().map(|x| answers.note(one(x), 4)).last().flatten()
    }

    #[test]
    fn late_answers() {
        // Software holds back every second push.
        let held = last_of(&[1, 7, 1, 7, 1, 7, 1, 7, 1, 7, 1, 7]).unwrap();
        let wanted = Late { times: 6, quick: 6, own: 6, usual: 1, such: 6, all: 12, paused: 0, astray: 0, apart: true };
        assert_eq!(held, wanted);
        // One came with the hit itself: a jump. Two did: the pushes of the hits before, on a slow connection.
        assert!(last_of(&[0, 7, 1, 7, 1, 7, 1, 7, 1, 7, 1, 7]).is_some());
        assert_eq!(last_of(&[0, 7, 1, 7, 1, 7, 0, 7, 1, 7, 1, 7]), None);
        // A connection that comes and goes takes every time in between as well.
        assert!(!last_of(&[1, 7, 2, 4, 1, 3, 1, 7, 4, 1, 5, 7]).unwrap().apart);
    }
}

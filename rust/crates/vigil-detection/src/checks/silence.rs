//! Silences: nothing at all comes from somebody for a while, and then everything at once. Software does that which holds back whatever its owner
//! sends. So do a connection that breaks and a computer that hangs, but hardly ever one right after the other, and for equally long.

use std::collections::VecDeque;

use crate::track::PlayerTrack;
use crate::types::{PlayerFrame, Tick, Vec3, pos, speed_multiplier};

/// So long nothing at all must come from somebody for a silence (ticks): no step, no turn, no swing. A computer that hangs makes up for this many
/// ticks with its next picture, and never for more.
pub const SILENCE: i32 = 10;
/// Everything that was held back arrives within so many ticks.
const AT_ONCE: Tick = 3;
/// Silences of a row that are remembered, so many of which are compared, and how much one of them may differ from the middle one (as a part of it).
const ROW: usize = 12;
const COMPARED: usize = 6;
const ALIKE: f64 = 0.2;
/// Further than this for each tick nobody gets by running and jumping, nor when a hit pushes them as well (blocks).
const AHEAD: f64 = 0.36;
const PUSHED_AHEAD: f64 = 0.5;

/// Whether they were hit in the tick that is `k` ticks ago.
pub fn hurt_at(t: &PlayerTrack, k: i32) -> bool {
    t.back(k).hurt_time > t.back(k + 1).hurt_time
}

/// Nothing came from somebody after the tick `from` until `to`, and then they were `way` blocks further.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Silence {
    pub from: Tick,
    pub to: Tick,
    pub way: f64,
    /// Further than a computer brings them that hung meanwhile.
    pub far: bool,
    /// Whether something else came from the server meanwhile, so that it was not Vigil's own connection that paused.
    pub known: bool,
}

impl Silence {
    pub fn ticks(&self) -> i32 {
        (self.to - self.from) as i32
    }
}

/// Silences that follow each other at once.
#[derive(Debug, Default)]
pub struct Silences {
    /// The last sign of them, and where they were then.
    last: Option<(Tick, Vec3)>,
    /// The silence that ended just now, until all that came with its end is there, and when the last one ended.
    ended: Option<(Tick, Tick, Vec3)>,
    end: Tick,
    pub row: VecDeque<Silence>,
}

/// Whether something came from somebody themselves between these two frames. (Hits, health and effects are the server's word.)
fn sign(a: &PlayerFrame, b: &PlayerFrame) -> bool {
    pos(a) != pos(b)
        || (a.yaw, a.pitch) != (b.yaw, b.pitch)
        || (a.sneaking, a.sprinting, a.using_item, a.blocking) != (b.sneaking, b.sprinting, b.using_item, b.blocking)
        || a.held_item != b.held_item
}

impl Silences {
    /// Goes on by a tick. A silence, as soon as everything that came with its end is there.
    pub fn note(&mut self, t: &PlayerTrack) -> Option<Silence> {
        let now = t.tick_at(0);
        if !t.has(1) || now - t.tick_at(1) > AT_ONCE {
            *self = Silences { last: Some((now, pos(t.cur()))), ..Silences::default() };
            return None;
        }
        if t.swing_started() || sign(t.cur(), t.back(1)) {
            if let Some((last, at)) = self.last.filter(|l| now - l.0 >= Tick::from(SILENCE)) {
                if last - self.end > AT_ONCE {
                    self.row.clear();
                }
                self.ended = Some((last, now, at));
                self.end = now;
            }
            self.last = Some((now, pos(t.cur())));
        }
        let (from, to, before) = self.ended.take_if(|e| now - e.1 >= AT_ONCE)?;
        let way = (pos(t.cur()) - before).horizontal_length();
        let pushed = (0..(now - from) as i32 + 10).take_while(|&k| t.has(k + 1)).any(|k| hurt_at(t, k));
        let most = f64::from(SILENCE + 1) * if pushed { PUSHED_AHEAD } else { AHEAD } * speed_multiplier(t.cur());
        let far = to - from > Tick::from(SILENCE) + 1 && way > most;
        self.row.push_back(Silence { from, to, way, far, known: false });
        while self.row.len() > ROW {
            self.row.pop_front();
        }
        self.row.back().copied()
    }

    /// Whether the last ones were equally long, but for one of them.
    pub fn alike(&self) -> bool {
        let mut last: Vec<i32> = self.row.iter().rev().take(COMPARED).map(Silence::ticks).collect();
        last.sort_unstable();
        let Some(&middle) = last.get(last.len() / 2) else { return false };
        let near = |x: i32| f64::from((x - middle).abs()) <= ALIKE * f64::from(middle);
        last.iter().filter(|&&x| near(x)).count() + 1 >= last.len()
    }
}

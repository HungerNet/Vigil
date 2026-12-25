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
/// The same for shorter silences, which say something only where there are many of them. At least so many ticks must the middle one be long: networks
/// for phones deliver in chunks of up to 320 ms.
pub const SHORTER: i32 = 6;
const LONGER_ROW: usize = 32;
const CHUNKS: i32 = 8;
/// The game tells of others every second tick, so equally long ones differ by this much at the least (ticks).
const RHYTHM: f64 = 2.0;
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
    /// Whether it ended with a step, and with a turn or a swing as well. Who stands there and clicks, or turns now and then, does only one of these.
    pub everything: bool,
}

impl Silence {
    pub fn ticks(&self) -> i32 {
        (self.to - self.from) as i32
    }
}

/// Silences that follow each other at once.
#[derive(Debug)]
pub struct Silences {
    /// So long is one at the least, and so many are remembered.
    least: i32,
    most: usize,
    /// The last sign of them, and where they were and looked then.
    last: Option<(Tick, Seen)>,
    /// The silence that ended just now, until all that came with its end is there, and when the last one ended.
    ended: Option<(Tick, Tick, Seen)>,
    end: Tick,
    pub row: VecDeque<Silence>,
}

type Seen = (Vec3, (f32, f32));

fn seen(f: &PlayerFrame) -> Seen {
    (pos(f), (f.yaw, f.pitch))
}

/// Whether something came from somebody themselves between these two frames. (Hits, health and effects are the server's word.)
fn sign(a: &PlayerFrame, b: &PlayerFrame) -> bool {
    pos(a) != pos(b)
        || (a.yaw, a.pitch) != (b.yaw, b.pitch)
        || (a.sneaking, a.sprinting, a.using_item, a.blocking) != (b.sneaking, b.sprinting, b.using_item, b.blocking)
        || a.held_item != b.held_item
}

impl Default for Silences {
    fn default() -> Self {
        Silences { least: SILENCE, most: ROW, last: None, ended: None, end: 0, row: VecDeque::new() }
    }
}

impl Silences {
    pub fn shorter() -> Silences {
        Silences { least: SHORTER, most: LONGER_ROW, ..Silences::default() }
    }

    /// Goes on by a tick. A silence, as soon as everything that came with its end is there.
    pub fn note(&mut self, t: &PlayerTrack) -> Option<Silence> {
        let now = t.tick_at(0);
        if !t.has(1) || now - t.tick_at(1) > AT_ONCE {
            *self = Silences {
                least: self.least,
                most: self.most,
                last: Some((now, seen(t.cur()))),
                ..Silences::default()
            };
            return None;
        }
        if t.swing_started() || sign(t.cur(), t.back(1)) {
            if let Some((last, at)) = self.last.filter(|l| now - l.0 >= Tick::from(self.least)) {
                if last - self.end > AT_ONCE {
                    self.row.clear();
                }
                self.ended = Some((last, now, at));
                self.end = now;
            }
            self.last = Some((now, seen(t.cur())));
        }
        let (from, to, before) = self.ended.take_if(|e| now - e.1 >= AT_ONCE)?;
        let way = (pos(t.cur()) - before.0).horizontal_length();
        let (stepped, turned) = (pos(t.cur()) != before.0, (t.cur().yaw, t.cur().pitch) != before.1);
        let everything = stepped && (turned || t.last_swing_tick() >= to);
        let pushed = (0..(now - from) as i32 + 10).take_while(|&k| t.has(k + 1)).any(|k| hurt_at(t, k));
        let most = f64::from(SILENCE + 1) * if pushed { PUSHED_AHEAD } else { AHEAD } * speed_multiplier(t.cur());
        let far = to - from > Tick::from(SILENCE) + 1 && way > most;
        self.row.push_back(Silence { from, to, way, far, known: false, everything });
        while self.row.len() > self.most {
            self.row.pop_front();
        }
        self.row.back().copied()
    }

    /// Whether all but every tenth are equally long, and longer than any connection's chunks.
    pub fn regular(&self) -> bool {
        let mut all: Vec<i32> = self.row.iter().map(Silence::ticks).collect();
        all.sort_unstable();
        let Some(&middle) = all.get(all.len() / 2) else { return false };
        let near = |x: i32| f64::from((x - middle).abs()) <= (ALIKE * f64::from(middle)).max(RHYTHM);
        middle >= CHUNKS && all.iter().filter(|&&x| !near(x)).count() <= all.len().div_ceil(10)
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

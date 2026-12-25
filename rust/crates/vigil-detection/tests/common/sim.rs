//! The simulated world of the mirrored suites: the simulator and the frames are `vigil-testgen`'s (shared with
//! the session generators); [`World`] feeds them to the real engine, as the C++ `EngineWorld` did.

use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};

use vigil_detection::engine::Engine;
use vigil_detection::session::PlayerRecord;
use vigil_detection::types::PlayerFrame;
use vigil_testgen::sim::FrameWorld;

/// How late (ticks) what somebody does in a tick arrives, what is on its way, and what was shown last. It arrives in the order in which it was
/// done, and is passed on every second tick.
pub struct Connection {
    late: fn(i64) -> i64,
    way: VecDeque<(i64, PlayerFrame)>,
    shown: Option<PlayerFrame>,
}

pub struct World {
    pub engine: Engine,
    pub frames: FrameWorld,
    /// The engine sees one tick of so many, as on a computer that is too slow.
    pub sees_one_in: i64,
    /// The connection of some of them, where it is a bad one.
    pub connections: Vec<(usize, Connection)>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

/// The simulated world is addressed directly: `w[runner]`, `w.context`, `w.chat`.
impl Deref for World {
    type Target = FrameWorld;
    fn deref(&self) -> &FrameWorld {
        &self.frames
    }
}

impl DerefMut for World {
    fn deref_mut(&mut self) -> &mut FrameWorld {
        &mut self.frames
    }
}

impl World {
    pub fn new() -> World {
        Self::with(Engine::new())
    }

    pub fn with(mut engine: Engine) -> World {
        let frames = FrameWorld::new();
        engine.reset_session(frames.tick as f64 * 50.0);
        World { engine, frames, sees_one_in: 1, connections: Vec::new() }
    }

    pub fn connect(&mut self, s: usize, late: fn(i64) -> i64) {
        self.connections.push((s, Connection { late, way: VecDeque::new(), shown: None }));
    }

    pub fn frame(&mut self) {
        let mut w = self.frames.frame();
        for (s, c) in &mut self.connections {
            let id = self.frames.sims[*s].f.entity_id;
            let Some(p) = w.players.iter_mut().find(|p| p.entity_id == id) else { continue };
            let at = c.way.back().map_or(0, |x| x.0).max(w.tick + (c.late)(w.tick));
            c.way.push_back((at, p.clone()));
            while w.tick % 2 == 0 && c.way.front().is_some_and(|x| x.0 <= w.tick) {
                c.shown = c.way.pop_front().map(|x| x.1);
            }
            // (That somebody is hit is the server's doing, and seen at once.)
            let hurt_time = p.hurt_time;
            *p = PlayerFrame { hurt_time, ..c.shown.clone().unwrap_or_else(|| p.clone()) };
        }
        if w.tick % self.sees_one_in != 0 {
            return;
        }
        super::feed_frame(&vigil_formats::trace::frame_line(&w)); // test parity (common::Expect)
        self.engine.on_frame(&w);
    }

    pub fn rec(&self, s: usize) -> Option<&PlayerRecord> {
        let ri = self.engine.session().find(&self.sims[s].f.uuid)?;
        Some(self.engine.session().player(ri))
    }
    fn check_index(&self, check_id: &str) -> Option<usize> {
        self.engine.check_by_id(check_id).map(|c| c.base.index as usize)
    }
    pub fn detections(&self, s: usize, check_id: &str) -> i32 {
        match (self.rec(s), self.check_index(check_id)) {
            (Some(r), Some(c)) => r.checks[c].detections,
            _ => 0,
        }
    }
    pub fn evidence(&self, s: usize, check_id: &str) -> i32 {
        match (self.rec(s), self.check_index(check_id)) {
            (Some(r), Some(c)) => r.checks[c].evidence,
            _ => 0,
        }
    }
    pub fn indicator_count(&self, s: usize, check_id: &str, indicator: &str) -> i32 {
        let (Some(r), Some(c)) = (self.rec(s), self.engine.check_by_id(check_id)) else { return 0 };
        let cr = &r.checks[c.base.index as usize];
        for (i, ind) in c.base.indicators.iter().enumerate() {
            if ind.id == indicator {
                return cr.indicator_counts.get(i).copied().unwrap_or(0);
            }
        }
        0
    }
    pub fn total_detections(&self, s: usize) -> i32 {
        self.rec(s).map_or(0, |r| r.detections.len() as i32)
    }
}

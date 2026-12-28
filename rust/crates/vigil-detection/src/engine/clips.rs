//! The replays: with each piece of evidence the seconds around it are kept, from the tracks that the checks read anyway.
//!
//! ```text
//!              evidence        evidence in the same clip
//!   ├── BEFORE ──┼── AFTER ──┤ ─ ─ ─ ─┼── AFTER ──┤          at most MAX_TICKS, then the next clip begins
//! ```
//!
//! They are for the user to look at: no check reads them, and they are in no digest. The memory they may take is bounded: MAX_CLIPS for each
//! player and [`MOST_BYTES`] for all of them together.

use super::Engine;
use crate::combat::CombatEvent;
use crate::evidence::Text;
use crate::track::PlayerTrack;
use crate::types::{Tick, Vec3, pos};
use vigil_formats::clip::{self, Actor, Clip, Hit, MAX_CLIPS, MAX_HITS, MAX_PLAYERS, MAX_TICKS, Place};

/// Three seconds before the evidence, and one and a half after it.
const BEFORE: usize = 60;
const AFTER: usize = 30;
/// Who is shown besides the two it is about: at most so many in all, and nobody farther away than this (blocks).
const CROWD: usize = 8;
const NEAR: f64 = 24.0;
/// So many are recorded at the same time.
const AT_ONCE: usize = 24;
/// Of a player who has too many clips the latest stay, and of those before them the ones with the strongest evidence.
const LATEST: usize = 8;
/// All that is recorded together.
pub const MOST_BYTES: usize = 12 << 20;

/// A clip that still grows; it lies in its player's record already.
#[derive(Clone, Debug)]
struct Shot {
    record: Text,
    subject: i32,
    /// The clip's first tick; a player has no two that begin in the same.
    from: Tick,
    until: Tick,
    /// The entities of the clip's players, in their order.
    who: Vec<i32>,
}

/// What records the clips.
#[derive(Clone, Debug, Default)]
pub(super) struct Camera {
    on: bool,
    shots: Vec<Shot>,
}

impl Camera {
    /// Whatever is being recorded ends here.
    pub(super) fn cut(&mut self) {
        self.shots.clear();
    }
}

fn from_origin(p: Vec3, origin: &[f64; 3]) -> [f32; 3] {
    [p.x - origin[0], p.y - origin[1], p.z - origin[2]].map(|v| v as f32)
}

/// Where somebody was in a tick, if Vigil saw them in it.
fn place(t: &PlayerTrack, tick: Tick, origin: &[f64; 3]) -> Place {
    let Some(k) = t.exactly_at(tick) else { return Place::default() };
    let f = t.back(k);
    let flags = [
        (true, clip::HERE),
        (f.swing_in_progress, clip::SWINGS),
        (f.hurt_time > 0, clip::HURT),
        (f.sneaking, clip::SNEAKS),
        (f.on_ground, clip::ON_GROUND),
        (f.invisible, clip::INVISIBLE),
        (f.using_item, clip::USES),
    ];
    Place {
        at: from_origin(pos(f), origin),
        yaw: f.yaw,
        pitch: f.pitch,
        flags: flags.iter().filter(|(so, _)| *so).fold(0, |all, (_, flag)| all | flag),
    }
}

impl Engine {
    /// Whether the seconds around evidence are kept. Off unless the host wants them.
    pub fn set_replays(&mut self, on: bool) {
        self.camera.on = on;
        if !on {
            self.camera.cut();
        }
    }

    /// The memory all clips take.
    pub fn replay_bytes(&self) -> usize {
        self.session.players().iter().flat_map(|r| &r.clips).map(Clip::bytes).sum()
    }

    fn clip_of(&mut self, shot: usize) -> Option<&mut Clip> {
        let s = &self.camera.shots[shot];
        let ri = self.session.find(&s.record)?;
        self.session.player_mut(ri).clips.iter_mut().rev().find(|c| c.tick == s.from)
    }

    /// There is evidence for `subject`, against `target` (a name, or none).
    pub(super) fn film(&mut self, subject: i32, ri: usize, target: &[u8], worth: f32) {
        if !self.camera.on {
            return;
        }
        let tick = self.tick;
        let end = |s: &Shot| s.from + MAX_TICKS as Tick - 1;
        let running =
            self.camera.shots.iter().rposition(|s| s.subject == subject && tick + (AFTER / 2) as Tick <= end(s));
        let shot = match running {
            Some(i) => {
                let s = &mut self.camera.shots[i];
                s.until = end(s).min(tick + AFTER as Tick);
                i
            }
            None if self.camera.shots.len() >= AT_ONCE => return,
            None => {
                self.roll(subject, ri);
                self.camera.shots.len() - 1
            }
        };
        if let Some(c) = self.clip_of(shot) {
            c.worth = c.worth.max(worth);
        }
        let whom =
            self.tracked.iter().find(|(id, t)| **id != subject && !target.is_empty() && t.track.name() == target);
        if let Some(whom) = whom.map(|(id, _)| *id) {
            self.enters(shot, whom, MAX_PLAYERS);
        }
        if running.is_none() {
            let crowd = self.crowd_around(subject);
            for id in crowd {
                self.enters(shot, id, CROWD);
            }
            let hits: Vec<CombatEvent> = self.recent_combat.clone();
            for ev in &hits {
                self.record_hit(shot, ev);
            }
        }
    }

    /// Begins a clip of `subject`, with what is known of the seconds before.
    fn roll(&mut self, subject: i32, ri: usize) {
        let track = &self.tracked.get(&subject).expect("tracked").track;
        let known =
            (0..track.size()).take_while(|&k| self.tick - track.tick_at(k) <= BEFORE as Tick).last().unwrap_or(0);
        let from = track.tick_at(known);
        let p = pos(track.cur());
        let c = Clip {
            tick: from,
            time_ms: self.time_ms - (self.tick - from) as f64 * 50.0,
            origin: [p.x, p.y, p.z],
            ..Clip::default()
        };
        let r = self.session.player_mut(ri);
        while r.clips.len() >= MAX_CLIPS {
            let old = r.clips.iter().enumerate().take(MAX_CLIPS - LATEST);
            let least = old.min_by(|a, b| a.1.worth.total_cmp(&b.1.worth)).map_or(0, |(i, _)| i);
            r.clips.remove(least);
        }
        r.clips.push_back(c);
        let record = r.key.clone();
        self.camera.shots.push(Shot { record, subject, from, until: self.tick + AFTER as Tick, who: Vec::new() });
        self.enters(self.camera.shots.len() - 1, subject, MAX_PLAYERS);
    }

    /// Those near `subject` now, the nearest first.
    fn crowd_around(&self, subject: i32) -> Vec<i32> {
        let here = pos(self.tracked.get(&subject).expect("tracked").track.cur());
        let others = self.tracked.iter().filter(|(id, t)| **id != subject && t.last_seen == self.tick && t.is_player());
        let mut near: Vec<(f64, i32)> =
            others.map(|(id, t)| ((pos(t.track.cur()) - here).length(), *id)).filter(|n| n.0 <= NEAR).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(CROWD);
        near.into_iter().map(|n| n.1).collect()
    }

    /// Somebody comes into a clip, with where they were until now, unless `most` are in it.
    fn enters(&mut self, shot: usize, id: i32, most: usize) -> Option<usize> {
        if let Some(i) = self.camera.shots[shot].who.iter().position(|&w| w == id) {
            return Some(i);
        }
        let now = self.tick;
        // (This tick comes with everybody's, at the end of the frame. The first player is as long as the clip is.)
        let c = self.clip_of(shot)?;
        let (from, origin, long) = (c.tick, c.origin, if c.is_empty() { (now - c.tick) as usize } else { c.len() });
        if c.actors.len() >= most {
            return None;
        }
        let t = &self.tracked.get(&id)?.track;
        let places = (0..long).map(|i| place(t, from + i as Tick, &origin)).collect();
        let actor = Actor { name: t.name().to_vec(), places };
        let who = &mut self.camera.shots[shot].who;
        who.push(id);
        let i = who.len() - 1;
        self.clip_of(shot)?.actors.push(actor);
        Some(i)
    }

    fn record_hit(&mut self, shot: usize, ev: &CombatEvent) {
        let s = &self.camera.shots[shot];
        let about = ev.attacker == s.subject || ev.victim == s.subject;
        if ev.tick < s.from || ev.tick > s.until {
            return;
        }
        let most = if about { MAX_PLAYERS } else { 0 };
        let (Some(by), Some(on)) = (self.enters(shot, ev.attacker, most), self.enters(shot, ev.victim, most)) else {
            return;
        };
        let Some(c) = self.clip_of(shot).filter(|c| c.hits.len() < MAX_HITS) else { return };
        c.hits.push(Hit {
            at: (ev.tick - c.tick) as usize,
            by,
            on,
            reach: ev.reach as f32,
            allowed: ev.allowed as f32,
            beside: ev.aim_outside as f32,
            eye: from_origin(ev.attacker_eye, &c.origin),
            feet: from_origin(ev.victim_pos, &c.origin),
        });
    }

    /// A hit that was settled in this tick.
    pub(super) fn film_hit(&mut self, ev: &CombatEvent) {
        for shot in 0..self.camera.shots.len() {
            self.record_hit(shot, ev);
        }
    }

    /// Everybody's places in this tick, and the clips that are done with it.
    pub(super) fn film_tick(&mut self) {
        if self.camera.shots.is_empty() {
            return;
        }
        let now = self.tick;
        for shot in (0..self.camera.shots.len()).rev() {
            let (who, until) = (self.camera.shots[shot].who.clone(), self.camera.shots[shot].until);
            let Some(c) = self.clip_of(shot) else {
                self.camera.shots.remove(shot);
                continue;
            };
            let (origin, first) = (c.origin, c.tick + c.len() as Tick);
            // (A computer that is too slow shows Vigil not every tick.)
            for tick in first..=now.min(until) {
                let places: Vec<Place> = who
                    .iter()
                    .map(|id| self.tracked.get(id).map_or(Place::default(), |t| place(&t.track, tick, &origin)))
                    .collect();
                let c = self.clip_of(shot).expect("just found");
                for (a, p) in c.actors.iter_mut().zip(places) {
                    a.places.push(p);
                }
            }
            if now >= until {
                self.clip_of(shot).expect("just found").shrink();
                self.camera.shots.remove(shot);
            }
        }
        self.forget_old_clips(MOST_BYTES);
    }

    /// Drops the oldest clips until all together take no more than `most`.
    fn forget_old_clips(&mut self, most: usize) {
        let mut bytes = self.replay_bytes();
        while bytes > most {
            let players = self.session.players().iter().enumerate();
            let first = players.filter_map(|(i, r)| r.clips.front().map(|c| (c.tick, i))).min();
            let Some((_, ri)) = first else { return };
            let Some(c) = self.session.player_mut(ri).clips.pop_front() else { return };
            bytes -= c.bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{GameContext, PlayerFrame, WorldFrame};

    /// A hundred players in a circle, all of whom do something wrong in every tick: more than any game asks for.
    fn everybody_cheats(ticks: i64) -> (Engine, usize) {
        let mut e = Engine::new();
        e.set_replays(true);
        let mut most = 0;
        for tick in 0..ticks {
            let players = (0..100).map(|i| PlayerFrame {
                entity_id: i,
                name: format!("P{i}").into_bytes(),
                uuid: format!("00000000-0000-4000-8000-{i:012}").into_bytes(),
                pos: [f64::from(i % 10) * 2.0 + tick as f64 * 0.01, 64.0, f64::from(i / 10) * 2.0],
                health: 20.0,
                ..PlayerFrame::default()
            });
            let w = WorldFrame {
                tick,
                time_ms: 1000.0 + tick as f64 * 50.0,
                players: players.collect(),
                context: GameContext::InGame,
                ..WorldFrame::default()
            };
            e.on_frame(&w);
            for i in 0..100 {
                let ri = e.record_for(i);
                let target = format!("P{}", (i + 1) % 100);
                e.film(i, ri, target.as_bytes(), (tick % 7) as f32);
            }
            e.film_tick();
            if tick % 10 == 0 {
                most = most.max(e.replay_bytes());
            }
        }
        (e, most)
    }

    #[test]
    fn the_memory_has_a_limit() {
        let (e, most) = everybody_cheats(3000);
        // (Each of those that are being recorded grows after the limit was last looked at.)
        assert!(most <= MOST_BYTES, "{most} bytes");
        assert!(most > MOST_BYTES / 2, "the test asks for too little: {most} bytes");
        for c in e.session().players().iter().flat_map(|r| &r.clips) {
            assert!(c.len() <= MAX_TICKS && c.actors.len() <= MAX_PLAYERS && c.bytes() < 64 << 10);
            assert!(c.actors.iter().all(|a| a.places.len() == c.len()));
        }
        assert!(e.session().players().iter().all(|r| r.clips.len() <= MAX_CLIPS));
        assert!(e.camera.shots.len() <= AT_ONCE);
    }

    #[test]
    fn the_strongest_and_the_latest_stay() {
        let mut e = Engine::new();
        e.set_replays(true);
        let mut tick = 0;
        for n in 0..30 {
            for i in 0..100 {
                let p =
                    PlayerFrame { entity_id: 1, name: b"A".to_vec(), uuid: b"u".to_vec(), ..PlayerFrame::default() };
                e.on_frame(&WorldFrame {
                    tick,
                    time_ms: 1.0 + tick as f64 * 50.0,
                    players: vec![p],
                    context: GameContext::InGame,
                    ..WorldFrame::default()
                });
                if i == 0 {
                    let ri = e.record_for(1);
                    e.film(1, ri, b"", if n == 3 { 50.0 } else { 1.0 });
                }
                e.film_tick();
                tick += 1;
            }
        }
        let clips = &e.session().player(0).clips;
        assert_eq!(clips.len(), MAX_CLIPS);
        assert!(clips.iter().any(|c| c.worth == 50.0));
        assert!(e.session().player(0).clip_at(2900).is_some(), "the last one");
        // Three seconds before it, and one and a half after.
        let c = e.session().player(0).clip_at(2900).unwrap();
        assert_eq!((c.tick, c.len(), c.index_of(2900)), (2840, BEFORE + AFTER + 1, Some(BEFORE)));
    }

    #[test]
    fn off_nothing_is_kept() {
        let mut e = Engine::new();
        let p = PlayerFrame { entity_id: 1, name: b"A".to_vec(), uuid: b"u".to_vec(), ..PlayerFrame::default() };
        e.on_frame(&WorldFrame {
            tick: 1,
            time_ms: 1.0,
            players: vec![p],
            context: GameContext::InGame,
            ..WorldFrame::default()
        });
        let ri = e.record_for(1);
        e.film(1, ri, b"", 1.0);
        e.film_tick();
        assert_eq!(e.replay_bytes(), 0);
    }
}

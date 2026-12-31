//! What is heard in a film. A server makes these sounds, and a film has none of them: they follow from what is seen in it, so older films have
//! them too. How a block breaks is in `Session::break_blocks`, and how somebody is hurt in `Voice::acts`.

use super::Session;
use crate::film::voice::{Blow, Sound, Source};
use std::io;
use vigil_formats::film::{Act, Actor, GLIDES, Place, SNEAKS, SPRINTS, SWIMS, USES};

/// Nobody hears what is farther away (blocks).
const HEARD: f64 = 48.0;
/// More blocks than this at once nobody places.
const MOST_PLACED: usize = 8;
/// How far somebody reaches who places a block or hits, and how far something they threw is when it is seen first.
const REACH: f64 = 7.0;
const THROWN: f64 = 10.0;
/// The arm moves so many ticks before a block is there or somebody is hurt, and at the most so many after it.
const SWUNG: u32 = 6;
const LATE: u32 = 2;
/// From a fall this deep a mace smashes (blocks).
const SMASH: f64 = 1.5;

/// How far somebody has walked, as the game counts it, and where the next step is heard.
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    walked: f64,
    next: f64,
}

impl Default for Steps {
    fn default() -> Steps {
        Steps { walked: 0.0, next: 1.0 }
    }
}

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn at(a: &Actor, tick: u32) -> [f64; 3] {
    a.place(f64::from(tick)).pos()
}

fn swung(a: &Actor, tick: u32) -> bool {
    let near = a.acts_between(tick.saturating_sub(SWUNG + 1), tick + LATE);
    near.iter().any(|(_, act)| *act == Act::Swings)
}

/// How deep somebody has fallen by this tick, without having stood anywhere.
fn fallen(a: &Actor, tick: u32) -> f64 {
    let (now, mut top) = (at(a, tick)[1], at(a, tick)[1]);
    for before in (a.from..tick).rev().take(200) {
        let y = at(a, before)[1];
        if y <= top {
            break;
        }
        top = y;
    }
    top - now
}

fn stands(a: &Actor, tick: u32) -> bool {
    tick > a.from && (at(a, tick)[1] - at(a, tick - 1)[1]).abs() < 0.01
}

impl Session<'_> {
    fn hear(&mut self, sound: Sound, source: Source, from: [f64; 3]) -> io::Result<()> {
        if far(from, self.at) > HEARD { Ok(()) } else { self.send(self.voice.sounds(sound, source, from)) }
    }

    /// Before the blocks change: where there was nothing, and somebody close by moved their arm, one was placed.
    pub(super) fn place_blocks(&mut self, was: u32, now: u32) -> io::Result<()> {
        let film = self.film;
        let changes = film.changes_between(was, now);
        if changes.len() > MOST_PLACED {
            return Ok(());
        }
        for c in changes {
            let before = self.world.get(&c.spot).map_or(0, |s| s[usize::from(c.at)]);
            let Some(noise) = self.voice.noise(c.block).filter(|_| self.voice.noise(before).is_none()) else {
                continue;
            };
            let there = self.place_of(c).map(|v| f64::from(v) + 0.5);
            let near = |a: &&Actor| a.here(c.tick) && far(at(a, c.tick), there) < REACH && swung(a, c.tick);
            if film.actors.iter().any(|a| near(&a)) {
                let sound = Sound(noise.place, (noise.volume + 1.0) / 2.0, noise.pitch * 0.8);
                self.hear(sound, Source::Blocks, there)?;
            }
        }
        Ok(())
    }

    /// Steps, hits, and what is thrown and bursts, after `was` and up to `now`.
    pub(super) fn make_noise(&mut self, was: u32, now: u32) -> io::Result<()> {
        let film = self.film;
        for tick in was + 1..=now {
            for (i, a) in film.actors.iter().enumerate().filter(|(_, a)| a.here(tick)) {
                self.step(i, a, tick)?;
                for _ in a.acts_between(tick - 1, tick).iter().filter(|(_, act)| *act == Act::Hurt) {
                    self.hit(i, a, tick)?;
                }
            }
        }
        for t in film.things.iter().take_while(|t| t.from <= now) {
            let anybody = |place: Place, tick: u32, near: f64| {
                film.actors.iter().any(|a| a.here(tick) && far(at(a, tick), place.pos()) < near)
            };
            if t.from > was
                && let Some(sound) = self.voice.flies_off(&t.thing)
                // (What lies there already was not shot now.)
                && t.places.get(1).is_some_and(|p| p.1 != t.places[0].1)
                && anybody(t.places[0].1, t.from, THROWN)
            {
                self.hear(sound, Source::Players, t.places[0].1.pos())?;
            }
            // (And what is far from whoever recorded this is only out of their sight.)
            if t.to > was
                && t.to <= now
                && t.to <= film.ticks
                && let Some(sound) = self.voice.bursts(&t.thing)
                && let Some((_, last)) = t.places.last()
                && film.actors.iter().any(|a| a.who.local && a.here(t.to) && far(at(a, t.to), last.pos()) < HEARD)
            {
                self.hear(sound, Source::Players, last.pos())?;
            }
        }
        Ok(())
    }

    fn step(&mut self, i: usize, a: &Actor, tick: u32) -> io::Result<()> {
        if tick <= a.from || a.look(tick).flags & (SNEAKS | GLIDES | SWIMS) != 0 {
            return Ok(());
        }
        let (from, to) = (at(a, tick - 1), at(a, tick));
        let way = (to[0] - from[0]).hypot(to[2] - from[2]);
        // (Whoever is somewhere else at once has not walked there.)
        if way > 4.0 {
            return Ok(());
        }
        let steps = &mut self.steps[i];
        steps.walked += way * 0.6;
        if steps.walked < steps.next || !stands(a, tick) {
            return Ok(());
        }
        let under = [to[0], to[1] - 0.2, to[2]].map(|v| v.floor() as i32);
        let Some(noise) = self.block_at(under).and_then(|block| self.voice.noise(block)) else { return Ok(()) };
        self.steps[i].next = self.steps[i].walked.floor() + 1.0;
        self.hear(Sound(noise.step, noise.volume * 0.15, noise.pitch), Source::Players, to)
    }

    fn block_at(&self, [x, y, z]: [i32; 3]) -> Option<u16> {
        let part = u8::try_from((y >> 4) - self.film.head.low).ok()?;
        let section = self.world.get(&(x >> 4, z >> 4, part))?;
        Some(section[((y & 15) << 8 | (z & 15) << 4 | x & 15) as usize])
    }

    /// Somebody is hurt: whoever is nearest, moved their arm just now (or holds a spear out) and looks there has hit them.
    fn hit(&mut self, hurt: usize, a: &Actor, tick: u32) -> io::Result<()> {
        let there = at(a, tick);
        let looks_there = |b: &Actor| {
            let (place, from) = (b.place(f64::from(tick)), at(b, tick));
            let (sin, cos) = (f64::from(place.yaw) / 100.0).to_radians().sin_cos();
            let (x, z) = (there[0] - from[0], there[2] - from[2]);
            x.hypot(z) < 1.0 || (-sin * x + cos * z) / x.hypot(z) > 0.5
        };
        let film = self.film;
        let charges = |b: &Actor| {
            let look = b.look(tick.saturating_sub(1));
            look.flags & USES != 0 && self.voice.charges(&look.items[0])
        };
        let hits = |b: &Actor| b.here(tick) && (swung(b, tick) || charges(b));
        let hitters = film.actors.iter().enumerate().filter(|(j, b)| *j != hurt && hits(b)).map(|(_, b)| b);
        // (The nearest that they were just now: whoever glides is far away again when it is seen.)
        let from = tick.saturating_sub(4).max(a.from);
        let near = |b: &Actor| (from..=tick).map(|t| far(at(b, t), at(a, t))).fold(f64::INFINITY, f64::min);
        let near = hitters.map(|b| (near(b), b)).filter(|(d, b)| *d < REACH && looks_there(b));
        let Some((_, by)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else { return Ok(()) };
        // (Of the ticks since they hit, the one in which they were deepest: they may have landed since.)
        let depth = (tick.saturating_sub(2).max(by.from)..=tick).map(|t| fallen(by, t)).fold(0.0, f64::max);
        let look = by.look(tick);
        let how = match () {
            () if depth > SMASH => Blow::FromAbove(stands(a, tick)),
            () if look.flags & SPRINTS != 0 => Blow::Running,
            () if depth > 0.0 => Blow::Falling,
            () => Blow::Standing,
        };
        // (They may hold something else by now.)
        let swing =
            by.acts_between(tick.saturating_sub(SWUNG + 1), tick + LATE).iter().rev().find(|s| s.1 == Act::Swings);
        let with = swing.map_or(look, |s| by.look(s.0)).items[0];
        match self.voice.hits(&with, how) {
            Some(sound) => self.hear(sound, Source::Players, at(by, tick)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_is_as_deep_as_the_highest_place_since() {
        let mut a = Actor { to: 99, ..Actor::default() };
        let ys = [64.0, 64.0, 65.0, 66.0, 65.5, 64.6, 64.0, 64.0];
        a.places = ys.iter().zip(0..).map(|(y, t)| (t, Place::new([0.0, *y, 0.0], 0.0, 0.0))).collect();
        assert_eq!([3, 5, 6, 7].map(|t| fallen(&a, t)), [0.0, 1.4000000000000057, 2.0, 0.0]);
        assert_eq!([1, 3, 6, 7].map(|t| stands(&a, t)), [true, false, false, true]);
    }
}

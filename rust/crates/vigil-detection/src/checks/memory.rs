//! Moments that a check remembers. A match can go on for hours, so nothing here is kept for longer than it says something about now.

use std::collections::VecDeque;

use crate::types::Tick;

/// What was longer ago than this is forgotten (ticks): ten minutes.
pub const LONG: Tick = 12_000;

/// Remembers one more moment, and forgets those that are too long ago.
pub fn remember(all: &mut VecDeque<Tick>, now: Tick, long: Tick) {
    all.push_back(now);
    forget(all, now - long);
}

/// Forgets what was before `since`.
pub fn forget(all: &mut VecDeque<Tick>, since: Tick) {
    while all.front().is_some_and(|&x| x < since) {
        all.pop_front();
    }
}

/// Every tick in which something was so, as stretches from the first to the last: most of these ticks follow each other.
#[derive(Debug, Default)]
pub struct Stretches {
    all: VecDeque<(Tick, Tick)>,
}

impl Stretches {
    /// It is so in this tick. Forgets what is too long ago.
    pub fn remember(&mut self, now: Tick) {
        match self.all.back_mut() {
            Some((_, last)) if now - *last <= 1 => *last = now,
            _ => self.all.push_back((now, now)),
        }
        self.forget(now - LONG);
    }

    /// Forgets what was before `since`.
    pub fn forget(&mut self, since: Tick) {
        while self.all.front().is_some_and(|x| x.1 < since) {
            self.all.pop_front();
        }
        if let Some((first, _)) = self.all.front_mut() {
            *first = since.max(*first);
        }
    }

    /// In how many ticks it was so.
    pub fn ticks(&self) -> f64 {
        self.all.iter().map(|(first, last)| last - first + 1).sum::<Tick>() as f64
    }

    /// How many stretches are kept.
    #[cfg(test)]
    pub fn kept(&self) -> usize {
        self.all.len()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::rules::Game;
    use crate::types::{GameContext, PlayerFrame, Vec3, WorldFrame, mc, pitch_towards, yaw_towards};

    /// A fight without an end, over a bad connection and with a sword that is raised all the time: the player 2 hits the player 3 again and
    /// again, and nobody ever hits the player 2, nor does the player 3 hit anybody.
    pub(in crate::checks) fn an_endless_fight(ticks: Tick) -> Engine {
        let mut engine = Engine::of(Game::V1_8_9);
        engine.reset_session(0.0);
        let player = |id: i32| PlayerFrame {
            entity_id: id,
            name: format!("Player{id}").into_bytes(),
            uuid: format!("00000000-0000-4000-8000-{id:012}").into_bytes(),
            pos: [200.0, 64.0, 200.0],
            on_ground: true,
            server_position: true,
            potions_known: true,
            block_below: 2,
            held_item: 276,
            health: 20.0,
            ..PlayerFrame::default()
        };
        let mut all = vec![PlayerFrame { is_local: true, ..player(1) }, player(2), player(3)];
        // Both run in a circle.
        let place = |tick: Tick, behind: f64| {
            let angle = (tick as f64 * 0.27 - behind) / 20.0;
            [20.0 * angle.cos(), 64.0, 20.0 * angle.sin()]
        };
        let aims = |from: [f64; 3], at: [f64; 3]| {
            let eye = Vec3::new(from[0], from[1] + mc::EYE_HEIGHT, from[2]);
            let chest = Vec3::new(at[0], at[1] + 0.9, at[2]);
            (yaw_towards(&eye, &chest) as f32, pitch_towards(&eye, &chest) as f32)
        };
        for tick in 1..=ticks {
            let (since, two) = (tick % 24, tick % 2 == 0);
            if two {
                all[1].pos = place(tick, 2.4);
                // Six ticks late, and all of it at once every now and then.
                all[2].pos = place(if since == 0 { tick } else { tick - since.min(6) }, 0.0);
            }
            (all[1].yaw, all[1].pitch) = aims(all[1].pos, all[2].pos);
            all[1].blocking = tick % 7 < 3;
            all[1].swing_progress = ((tick + 2) % 12) as i32;
            all[1].swing_in_progress = all[1].swing_progress < 6;
            all[2].hurt_time = (9 - (tick % 12) as i32).max(0);
            engine.on_frame(&WorldFrame {
                tick,
                time_ms: tick as f64 * 50.0,
                context: GameContext::InGame,
                players: all.clone(),
                ..WorldFrame::default()
            });
        }
        engine
    }

    #[test]
    fn ticks_are_counted_and_forgotten() {
        let mut s = Stretches::default();
        assert_eq!(s.ticks(), 0.0);
        for now in (1..=10).chain(20..=25).chain(27..=27) {
            s.remember(now);
        }
        assert_eq!((s.ticks(), s.kept()), (17.0, 3));
        s.forget(4);
        assert_eq!((s.ticks(), s.kept()), (14.0, 3), "a stretch loses its beginning");
        s.forget(11);
        assert_eq!((s.ticks(), s.kept()), (7.0, 2));
        s.forget(100);
        assert_eq!((s.ticks(), s.kept()), (0.0, 0));
    }

    #[test]
    fn nothing_is_kept_for_longer_than_ten_minutes() {
        let mut s = Stretches::default();
        let mut moments = VecDeque::new();
        for now in 0..100_000 {
            s.remember(now);
            remember(&mut moments, now, 40);
        }
        assert_eq!((s.ticks(), s.kept()), (LONG as f64 + 1.0, 1));
        assert_eq!(moments.len(), 41);
        for now in (100_000..200_000).step_by(2) {
            s.remember(now);
        }
        assert_eq!(s.kept() as Tick, LONG / 2 + 1, "at the very worst");
    }
}

//! `checks/reach.cpp` — melee hits landed from farther than vanilla allows.

use super::prelude::*;
use crate::rules::Game;

/// Everybody hits somebody whom they see where that was some ticks ago: by their connection, and by how the game moves others. So many ticks are
/// tried.
const DELAYS: usize = 15;
/// Nobody sees others sooner than this: the game itself takes so long to move them.
const LEAST: usize = 2;
/// A delay by which the view is off by so little more (degrees) than by the best one fits as well.
const SURE: f64 = 0.5;
/// Without any delay the view has to be off by so many times as much. Else it does not tell the delay: the opponent stands still, or the connection
/// jumps about.
const TELLS: f64 = 1.5;
/// The view is compared with the victim's place for so many ticks before a hit, and after it.
const FOLLOWED: (i64, i64) = (12, 3);
/// A view that is farther off than this (degrees) is on something else.
const ELSEWHERE: f64 = 30.0;
/// Closer than this (blocks) the direction to somebody says little.
const TOO_CLOSE: f64 = 0.8;
/// The last hits that count, and how many there have to be.
const HITS: (usize, usize) = (40, 20);
/// After so many more hits it is looked at again.
const AGAIN: i32 = 6;

fn eye(t: &PlayerTrack, k: i32) -> Vec3 {
    let feet = pos(t.back(k));
    Vec3::new(feet.x, feet.y + t.body(k).eye, feet.z)
}

#[derive(Default)]
struct ReachState {
    /// For every delay: how far the view was off in all, and in how many ticks.
    off: [(f64, u32); DELAYS],
    /// For every delay: how far beyond the weapon's reach each of the last hits was.
    beyond: VecDeque<[f64; DELAYS]>,
    since: i32,
}

impl ReachState {
    /// One more hit. The delay is the attacker's own: the one with which their view follows the victim best. Only places that belong together by it
    /// are compared, not every place of the one with every place of the other.
    fn add(&mut self, game: Game, ev: &CombatEvent, attacker: &PlayerTrack, victim: &PlayerTrack) {
        let eye = |k| eye(attacker, k);
        for tick in ev.tick - FOLLOWED.0..=ev.tick + FOLLOWED.1 {
            let Some(a) = attacker.seen_at(game, tick) else { continue };
            let from = eye(a);
            for (delay, (sum, n)) in (0..).zip(&mut self.off) {
                let Some(v) = victim.seen_at(game, tick - delay) else { continue };
                let there = pos(victim.back(v));
                if (there - from).horizontal_length() > TOO_CLOSE {
                    let off = wrap_degrees(yaw_towards(&from, &there) - f64::from(attacker.back(a).yaw)).abs();
                    *sum += cpp::min(off, ELSEWHERE);
                    *n += 1;
                }
            }
        }
        let nearest = Self::nearest(game, ev, attacker, victim);
        self.beyond.push_back(nearest.map(|d| if d == f64::MAX { 0.0 } else { d - ev.allowed }));
        if self.beyond.len() > HITS.0 {
            self.beyond.pop_front();
        }
        self.since += 1;
    }

    /// The shortest distance of a hit, by every delay.
    fn nearest(game: Game, ev: &CombatEvent, attacker: &PlayerTrack, victim: &PlayerTrack) -> [f64; DELAYS] {
        // (The news of the user's own hits come back later than they hit.)
        let own = attacker.cur().is_local && game != Game::V1_8_9;
        let since = if own { 1 + i64::from(cpp::clamp(attacker.cur().ping_ms, 0, 1000) / 50) } else { 0 };
        let mut nearest = [f64::MAX; DELAYS];
        for tick in ev.tick - 1 - since..=ev.tick + FOLLOWED.1 {
            let Some(a) = attacker.seen_at(game, tick) else { continue };
            let from = eye(attacker, a);
            for (delay, least) in (0..).zip(&mut nearest) {
                for v in (-1..=1).filter_map(|d| victim.seen_at(game, tick - delay + d)) {
                    let to = BoxAabb::player(&pos(victim.back(v)), &victim.body(v), attacker.body(a).margin);
                    *least = cpp::min(*least, to.distance_to(&from));
                }
            }
        }
        nearest
    }

    /// How many of the last hits were longer than allowed by more than this, and by which delay. Where the victim hardly moves, the view follows them
    /// as well by many delays: of all that fit, the one counts that says the least.
    fn long(&self, by: f64) -> Option<(usize, usize)> {
        let mean = |i: &usize| self.off[*i].0 / f64::from(self.off[*i].1);
        let known = || (LEAST..DELAYS).filter(|i| self.off[*i].1 > 50);
        let best = known().map(|i| mean(&i)).min_by(f64::total_cmp)?;
        if self.off[0].1 <= 50 || mean(&0) < best * TELLS {
            return None;
        }
        known().filter(|i| mean(i) <= best + SURE).map(|i| (self.beyond.iter().filter(|b| b[i] > by).count(), i)).min()
    }
}

#[derive(Debug, Default)]
struct Reach {
    i_dist: i32,
    i_long: i32,
    threshold: ParamId,
    long_by: ParamId,
    long_share: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "reach",
        "Reach",
        CheckCategory::Combat,
        "Melee hits from beyond vanilla range",
        "Measures every attributed hit from the attacker's eyes to the nearest point of the victim's hitbox, taking the closest the two were over the latency window, so the reading is always the most charitable one. Vanilla reach is 3.00 blocks.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 40.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Reach::default()))
}

impl CheckImpl for Reach {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(ReachState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_dist = r.indicator("distance", "Extended hit", "A hit landed beyond the reach threshold.", 1.0);
        self.i_long = r.indicator(
            "long",
            "Long hits",
            "Hit after hit comes from beyond vanilla range, by the attacker's own delay.",
            2.4,
        );
        self.threshold = r.float(
            "threshold",
            "Reach threshold",
            3.30,
            range(3.0, 4.5, 0.05, 2, "blocks"),
            "Latency-compensated distance beyond which a single hit counts as evidence.",
        );
        r.warn(
            self.threshold,
            "Thresholds this close to 3.00 blocks leave almost no room for measurement error.",
            |s| s.value < 3.15,
        );
        r.preset(self.threshold, 3.45, 3.30, 3.20);
        self.long_by = r.float_in(
            "longBy",
            "Long hit",
            0.1,
            range(0.0, 0.6, 0.01, 2, "blocks"),
            "How far beyond vanilla range a hit counts as a long one.",
            "Detection",
            true,
        );
        self.long_share = r.float_in(
            "longShare",
            "Share of long hits",
            0.35,
            range(0.15, 1.0, 0.05, 2, ""),
            "How many of the last 40 hits have to be long ones. Honest players stay below 0.1.",
            "Detection",
            true,
        );
        r.preset(self.long_share, 0.45, 0.35, 0.30);
    }

    fn on_combat(
        &self,
        ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        attacker: &PlayerTrack,
        victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        let st = state::<ReachState>(s);
        let cfg = ctx.config();
        if ev.candidates != 1 {
            return;
        }
        let ex = ctx.exemptions(attacker);
        if ex.teleport || ex.riding || ex.dead {
            return;
        }
        if ctx.exemptions(victim).teleport {
            return;
        }
        if victim.horizontal_speed(3) > 1.2 {
            return;
        }

        // The limits are for a reach of 3 blocks; a longer weapon moves them.
        let longer = ev.allowed - mc::VANILLA_REACH;
        let limit = cfg.value(self.threshold) + longer;
        if ctx.debug_enabled() {
            let mut line =
                fmt!("hit %s reach=%.3f raw=%.3f aim=%.1f°", victim.name(), ev.reach, ev.reach_raw, ev.aim_outside);
            if ev.said {
                line.extend_from_slice(b", said by the server");
            }
            ctx.debug(attacker, line);
        }
        // Who has a slow connection sees others longer ago than the latency window reaches back.
        let mut reach = ev.reach;
        let slow = 3 + cpp::clamp(attacker.cur().ping_ms, 0, 600) as usize / 50;
        if reach > limit && slow > 4 {
            let nearest = ReachState::nearest(ctx.game(), ev, attacker, victim);
            reach = nearest.iter().take(slow).copied().fold(reach, cpp::min);
        }
        if reach > limit {
            let sev = cpp::clamp((reach - limit) / 0.5 + 0.35, 0.35, 1.0) as f32;
            ctx.emit(
                attacker,
                self.i_dist,
                sev,
                fmt!("Hit %s from %.2f blocks", victim.name(), reach),
                fmt!(
                    "Vanilla reach is %.2f blocks. Even the most favorable reading across the latency window (eyes to the nearest point of the hitbox) is %.2f blocks beyond it.",
                    ev.allowed,
                    reach - ev.allowed
                ),
                vec![
                    V::limited("Compensated reach", reach, "blocks", limit),
                    V::expected("Vanilla reach", ev.allowed, "blocks"),
                    V::plain("Uncompensated reach", ev.reach_raw, "blocks"),
                    V::plain("Aim outside hitbox", ev.aim_outside, "°"),
                ],
                victim.name().to_vec(),
            );
        }

        if ev.smash {
            return; // Out of a fall: nobody sees well where the two were.
        }
        st.add(ctx.game(), ev, attacker, victim);
        if st.beyond.len() < HITS.1 || st.since < AGAIN {
            return;
        }
        let (by, wanted) = (cfg.value(self.long_by), cfg.value(self.long_share));
        let Some((long, delay)) = st.long(by) else { return };
        let share = long as f64 / st.beyond.len() as f64;
        if share < wanted {
            return;
        }
        st.since = 0;
        ctx.emit(
            attacker,
            self.i_long,
            cpp::clamp(share + 0.3, 0.5, 1.0) as f32,
            fmt!("%d of last %d hits from too far", long as i32, st.beyond.len() as i32),
            fmt!(
                "Measured where the victim was for the attacker, whose view follows others %d ticks late. Legitimate players land less than one hit in ten from there.",
                delay as i32
            ),
            vec![V::limited("Long hits", share * 100.0, "%", wanted * 100.0), V::plain("Delay", delay as f64, "ticks")],
            none(),
        );
    }
}

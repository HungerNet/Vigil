//! `hitflick`: the view jumps away from the opponent for the moment of a hit and is back at once, so that the knockback goes sideways.

use super::habit::{Habit, Limits};
use super::prelude::*;
use crate::rules::Game;

/// The view was this near the opponent (degrees), went at least this far away, and came back but for this part of the way.
const ON_THEM: f64 = 30.0;
const AWAY: f64 = 30.0;
const NOT_BACK: f64 = 0.35;
/// It leaves within so many ticks (the newer versions show a turn in three steps), so many ticks before the hit is seen up to so many after it,
/// and is back within so many.
const LEAVES: Tick = 3;
const AROUND: (Tick, Tick) = (4, 4);
const RETURNS: Tick = 4;
/// Somebody else whom the view is on: this near (blocks), and this close to its middle (degrees).
const NEAR: f64 = 8.0;
const AT_THEM: f64 = 20.0;
/// Honest players looked away and back at no more than 4 of 20 hits in a row, software at 10 to 15.
const HITS: Limits = Limits { told: 20, anew: 3, by_hand: 0.07, unlikely: 5e-4 };

struct Hit {
    tick: Tick,
    victim: i32,
    name: Text,
}

#[derive(Default)]
struct HitFlickState {
    hits: VecDeque<Hit>,
    flicks: Habit,
}

#[derive(Debug, Default)]
struct HitFlick {
    i_flick: i32,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "hitflick",
        "HitFlick",
        CheckCategory::Combat,
        "Looking away for the moment of a hit",
        "The direction of a view decides where a hit throws its victim. Software turns the view away for the hit and back at once. Vigil counts how often that happens.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 60.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(HitFlick::default()))
}

/// How far the view went away and came back around this hit; 0: it did not. Who looks at one of the `others` meanwhile fights them as well.
fn flick(t: &PlayerTrack, victim: &PlayerTrack, others: &[&PlayerTrack], game: Game, hit: Tick) -> f64 {
    let yaw = |tick: Tick| t.seen_at(game, tick).map(|k| f64::from(t.back(k).yaw));
    let apart = |a: f64, b: f64| wrap_degrees(a - b).abs();
    let mut farthest: f64 = 0.0;
    for out in hit - AROUND.0..=hit + AROUND.1 {
        let Some(there) = yaw(out) else { continue };
        let at_another = |o: &&PlayerTrack| {
            let (Some(a), Some(b)) = (t.seen_at(game, out), o.seen_at(game, out)) else { return false };
            let (eye, place) = (pos(t.back(a)), pos(o.back(b)));
            (place - eye).horizontal_length() < NEAR && apart(yaw_towards(&eye, &place), there) < AT_THEM
        };
        for from in (1..=LEAVES).map(|n| out - n) {
            let (Some(a), Some(v)) = (t.seen_at(game, from), victim.seen_at(game, from)) else { continue };
            let before = f64::from(t.back(a).yaw);
            let away = apart(there, before);
            if away > farthest.max(AWAY)
                && apart(yaw_towards(&pos(t.back(a)), &pos(victim.back(v))), before) <= ON_THEM
                && (1..=RETURNS).filter_map(|n| yaw(out + n)).any(|y| apart(y, before) < away * NOT_BACK)
            {
                if others.iter().any(at_another) {
                    return 0.0;
                }
                farthest = away;
            }
        }
    }
    farthest
}

impl CheckImpl for HitFlick {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(HitFlickState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_flick = r.indicator(
            "flick",
            "Away and back",
            "The view leaves the victim for the moment of the hit and is back within 200 ms, hit after hit.",
            1.6,
        );
    }

    fn on_combat(
        &self,
        ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        attacker: &PlayerTrack,
        victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        let ex = ctx.exemptions(attacker);
        if ev.candidates != 1 || ev.smash || ex.teleport || ex.riding || ex.dead {
            return;
        }
        let hit = Hit { tick: ev.tick, victim: ev.victim, name: victim.name().to_vec() };
        state::<HitFlickState>(s).hits.push_back(hit);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, subject: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<HitFlickState>(s);
        while st.hits.front().is_some_and(|hit| subject.tick_at(0) - hit.tick >= AROUND.1 + RETURNS) {
            let Some(hit) = st.hits.pop_front() else { break };
            let Some(victim) = ctx.track(hit.victim).filter(|v| !v.is_empty()) else { continue };
            let others: Vec<_> = (ctx.everybody())
                .filter(|o| !o.is_empty() && ![hit.victim, subject.entity_id()].contains(&o.entity_id()))
                .collect();
            let away = flick(subject, victim, &others, ctx.game(), hit.tick);
            let again = st.flicks.again(away > 0.0, &HITS);
            if ctx.debug_enabled() {
                let (such, all) = st.flicks.told();
                ctx.debug(subject, fmt!("hit %s: away and back %.0f°, %d of %d", &hit.name, away, such, all));
            }
            let Some(again) = again else { continue };
            ctx.emit(
                subject,
                self.i_flick,
                again.severity(),
                fmt!("Looked away for the hit and back, %d times of %d", again.such, again.all),
                fmt!(
                    "Their view turned %.0f° away from %s as they hit, and was back within 200 ms. That sends the knockback to the side.",
                    away,
                    &hit.name
                ),
                vec![
                    V::limited("Turned away", away, "°", AWAY),
                    V::plain("Such hits", f64::from(again.such), ""),
                    V::plain("Of the last", f64::from(again.all), ""),
                ],
                hit.name.clone(),
            );
        }
    }
}

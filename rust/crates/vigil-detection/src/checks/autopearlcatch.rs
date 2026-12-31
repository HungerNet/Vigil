//! An ender pearl and a wind charge after it, which catches the pearl and carries its owner up, changed in the hand within one tick, again and
//! again. The trick itself is an honest one; a hand needs a few ticks for each of the two. Only from 1.21.11 on: 1.8.9 has no wind charges.

use super::habit::{Habit, Limits};
use super::latency::chance_of;
use super::prelude::*;
use crate::body::WIND_CHARGE;

const PEARL: i32 = 368;
/// What is in the hand for no longer than this (ticks) was taken, thrown and put away at once. (A cheat client: the pearl at 51 of 51, or, where it
/// waits before the wind charge, the wind charge at 25 of 26; by hand three ticks and more.)
const AT_ONCE: Tick = 1;
/// A pearl or a wind charge that stays for longer than this belongs to something else (ticks).
const KEPT: Tick = 20;
/// Catches that are told of, and how many of them the next word needs anew.
const TOLD: usize = 10;
const ANEW: usize = 2;
/// How often a very fast hand may be that fast, and how unlikely it has to be that it was one.
const FAST_BY_CHANCE: f64 = 0.25;
const UNLIKELY: f64 = 3e-3;

/// Software turns the view up for the throw and back where it was, for the server alone: so far at least within so many ticks, and back to it as
/// exactly as this (degrees) no later than so long after the pearl came (ticks).
const JUMP: f32 = 45.0;
const JUMP_TICKS: i32 = 2;
const SAME: f32 = 2.0;
const BACK: Tick = 14;
const VIEWS: Limits = Limits { told: 8, anew: 1, by_hand: 0.1, unlikely: 2e-3 };

#[derive(Clone, Copy)]
enum Step {
    /// Since when the pearl is in the hand, and what was there before.
    Pearl(Tick, i32),
    /// Since when the wind charge is there, for how long the pearl was, and what was there before both.
    Charge(Tick, Tick, i32),
}

#[derive(Default)]
struct CatchState {
    step: Option<Step>,
    /// The last catches: whether one of the two was in the hand for a tick only.
    catches: VecDeque<bool>,
    /// When the pearl of the last catch came, until its view was looked at.
    pearl: Option<Tick>,
    views: Habit,
}

#[derive(Debug, Default)]
struct AutoPearlCatch {
    i_at_once: i32,
    i_view: i32,
    at_once: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "autopearlcatch",
        "AutoPearlCatch",
        CheckCategory::Movement,
        "Catches ender pearls faster than a hand can",
        "A wind charge thrown right after an ender pearl catches it and carries its owner up. Software takes both, throws them, and has the former item back within a tick each, every time. Vigil looks at how long the two are in the hand. Catching pearls by hand is a good way to move and does not count.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_window = RARE;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(AutoPearlCatch::default()))
}

/// Whether the hand changed that fast. Who had a wind charge in the hand before has it there afterwards too, for however long.
fn is_at_once(pearl: Tick, charge: Tick, before: i32, after: i32) -> bool {
    pearl <= AT_ONCE || before != WIND_CHARGE && charge <= AT_ONCE && after == before
}

impl CheckImpl for AutoPearlCatch {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(CatchState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn remembers(&self, s: &mut dyn Any) -> bool {
        let st = state::<CatchState>(s);
        st.step = None;
        !st.catches.is_empty() || st.views.told().1 > 0
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_at_once = r.indicator(
            "atonce",
            "Thrown within one tick",
            "The pearl or the wind charge after it is in the hand for a single tick, every time.",
            1.6,
        );
        self.i_view = r.indicator(
            "view",
            "The view jumps up and back",
            "The view jumps up for the throw and is back exactly where it was, every time.",
            1.6,
        );
        self.at_once = r.float(
            "minAtOnce",
            "Fast catches",
            5.0,
            range(5.0, 10.0, 1.0, 0, "catches"),
            "At how many of the last 10 catches the pearl or the wind charge must have been in the hand for a single tick.",
        );
        r.preset(self.at_once, 8.0, 5.0, 5.0);
    }

    /// (Who threw something the game does not say, but in whose hand it was.)
    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<CatchState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 {
            (st.step, st.pearl) = (None, None);
            return;
        }
        self.view(ctx, t, st);
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was == is {
            return;
        }
        let (pearl, charge, before) = match st.step.take() {
            _ if is == PEARL => {
                st.step = Some(Step::Pearl(now, was));
                return;
            }
            Some(Step::Pearl(since, before)) if is == WIND_CHARGE && now - since <= KEPT => {
                st.pearl = Some(since).filter(|since| now - since < BACK);
                if before != WIND_CHARGE {
                    st.step = Some(Step::Charge(now, now - since, before));
                    return;
                }
                (now - since, 0, before)
            }
            Some(Step::Charge(since, pearl, before)) if now - since <= KEPT => (pearl, now - since, before),
            _ => return,
        };
        st.catches.push_back(is_at_once(pearl, charge, before, is));
        while st.catches.len() > TOLD {
            st.catches.pop_front();
        }
        let (such, all) = (st.catches.iter().filter(|fast| **fast).count() as i32, st.catches.len() as i32);
        let wanted = ctx.config().value(self.at_once);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "a pearl for %d ticks and a wind charge for %d; at once at %d of the last %d (limit %.0f)",
                    pearl as i32,
                    charge as i32,
                    such,
                    all,
                    wanted
                ),
            );
        }
        let likely = chance_of(such, all, FAST_BY_CHANCE);
        if !is_at_once(pearl, charge, before, is) || f64::from(such) < wanted || likely > UNLIKELY {
            return;
        }
        st.catches.drain(..ANEW);
        ctx.emit(
            t,
            self.i_at_once,
            if likely <= UNLIKELY / 10.0 { 1.0 } else { 0.85 },
            fmt!("Threw a pearl and a wind charge within a tick each, %d times", such),
            fmt!(
                "At %d of the last %d catches the pearl or the wind charge was in the hand for a single tick. A hand needs longer to take it, throw it, and change again.",
                such,
                all
            ),
            vec![V::limited("Catches like this", f64::from(such), "", f64::from(all))],
            none(),
        );
    }
}

/// Whether the view jumped for the pearl that came in tick `pearl` and is back where it was.
fn jumped_and_back(t: &PlayerTrack, pearl: Tick) -> Option<bool> {
    let at = t.exactly_at(pearl)?;
    let pitch = |k: i32| t.has(k).then(|| t.back(k).pitch);
    // (The turn can come a tick before the pearl or after it.)
    let jump = (at - 1..=at + 2).find_map(|k| {
        let (up, before) = (pitch(k)?, pitch(k + JUMP_TICKS)?);
        ((up - before).abs() >= JUMP).then_some((k, up, before))
    });
    let Some((k, up, before)) = jump else { return Some(false) };
    let held = pitch(k - 1).is_some_and(|p| (p - up).abs() <= SAME);
    Some(held && (0..k).any(|k| pitch(k).is_some_and(|p| (p - before).abs() <= SAME)))
}

impl AutoPearlCatch {
    fn view(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut CatchState) {
        let Some(pearl) = st.pearl.filter(|pearl| ctx.tick() - pearl >= BACK) else { return };
        st.pearl = None;
        let Some(so) = jumped_and_back(t, pearl) else { return };
        let Some(again) = st.views.again(so, &VIEWS) else { return };
        ctx.emit(
            t,
            self.i_view,
            again.severity(),
            text("The view jumped up for a pearl and back"),
            fmt!(
                "At %d of the last %d catches the view jumped at least %.0f\u{b0} for the throw and was back exactly where it was within %d ms. A hand moves there and back, and never ends in the same place every time.",
                again.such,
                again.all,
                f64::from(JUMP),
                BACK as i32 * 50
            ),
            vec![V::limited("Catches like this", f64::from(again.such), "", f64::from(again.all))],
            none(),
        );
    }
}

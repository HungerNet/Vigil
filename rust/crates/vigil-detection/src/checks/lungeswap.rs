//! A spear that is in the hand for equally long at every lunge. To take it only for the lunge is a good way to move by hand, however quickly; to
//! be equally quick to the tick each time is not what a hand does. Only from 1.21.11 on: 1.8.9 has no spears.

use super::habit::{Habit, Limits};
use super::latency::chance_of;
use super::prelude::*;
use crate::body::SPEAR;

/// Somebody who keeps the spear for longer than this (ticks) fights with it.
const KEPT: Tick = 20;
/// A spear that is in the hand for longer than this around a lunge may be there by hand, however evenly (ticks).
const LUNGE: i32 = 4;
/// Lunges that are told of, and how many of them the next word needs anew.
const TOLD: usize = 12;
/// Of lunges that take longer than a single tick more are looked at.
const TOLD_LONGER: usize = 24;
const ANEW: usize = 4;
/// The same for lunges of a single tick: a duel has few of them.
const ANEW_AT_ONE: usize = 2;
/// Of at least so many lunges a person has so many alike by chance; if it is less likely than this, no hand did it. (A cheat client: 56 of 66, and
/// 80 of 80 in somebody's own hand; of twenty other players, who went back to the same item 8 to 75 times, at most 5 of 12.)
const TO_COMPARE: usize = 8;
const ALIKE_BY_CHANCE: f64 = 0.45;
/// Practiced players keep it for exactly two ticks far more often: 23 of 39, 56 of 106, once 10 of 12.
const ALIKE_LONGER: f64 = 0.7;
const UNLIKELY: f64 = 3e-3;
/// Who has the spear, swings it in the very same tick and has it away within so many more did three things at once.
const AT_ONCE: i32 = 2;
const LIMITS: Limits = Limits { told: 12, anew: 4, by_hand: 0.4, unlikely: 1e-3 };

#[derive(Default)]
struct LungeState {
    /// Since when a spear is in the hand, whether the hand swung with it, and whether that began in the tick in which the spear came.
    spear: Option<(Tick, bool, bool)>,
    /// How long it was there, the last times (ticks).
    lunges: VecDeque<i32>,
    at_once: Habit,
    /// What was in the hand before it.
    before: i32,
}

#[derive(Debug, Default)]
struct LungeSwap {
    i_alike: i32,
    i_at_once: i32,
    alike: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "lungeswap",
        "LungeSwap",
        CheckCategory::Movement,
        "Lunges with a spear as evenly as a machine",
        "A spear with Lunge throws its owner forward. Software takes the spear, lunges, and has the former item back after exactly the same time, every time. Vigil compares these times. How short they are does not count: quick swapping is a good way to move.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_window = RARE;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(LungeSwap::default()))
}

impl CheckImpl for LungeSwap {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(LungeState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn remembers(&self, s: &mut dyn Any) -> bool {
        let st = state::<LungeState>(s);
        st.spear = None;
        !st.lunges.is_empty() || st.at_once.told().1 > 0
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_alike = r.indicator(
            "alike",
            "Spear always for equally long",
            "The spear of a lunge is in the hand for the same few ticks, again and again.",
            1.6,
        );
        self.i_at_once = r.indicator(
            "atonce",
            "Swap and lunge at once",
            "Again and again the spear came, was used, and went within two ticks, the lunge in the very tick in which it came.",
            1.6,
        );
        self.alike = r.float(
            "minAlike",
            "Equal times",
            8.0,
            range(8.0, 12.0, 1.0, 0, "lunges"),
            "At how many of the last 12 lunges the spear must have been in the hand for exactly the same time.",
        );
        r.preset(self.alike, 11.0, 8.0, 8.0);
    }

    /// (Of a lunge the game tells nobody but by the hand.)
    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<LungeState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 {
            st.spear = None;
            return;
        }
        let (was, is, swings) = (t.back(1).held_item, t.cur().held_item, t.cur().swing_in_progress);
        // (One's own swing is seen the tick after the spear, when that is gone already.)
        if let Some((_, swung, _)) = &mut st.spear {
            *swung |= swings;
        }
        if was == is {
            return;
        }
        if is == SPEAR {
            st.spear = Some((now, swings, t.swing_started()));
            st.before = was;
            return;
        }
        let Some((since, swung, with_it)) = st.spear.take() else { return };
        if !swung || now - since > KEPT {
            return;
        }
        let lasted = (now - since) as i32;
        self.at_once(ctx, t, &mut st.at_once, with_it && lasted <= AT_ONCE);
        // Software puts back what was there. Whoever goes on to another item keeps the spear for as long as their plan takes.
        if is != st.before {
            return;
        }
        st.lunges.push_back(lasted);
        while st.lunges.len() > TOLD_LONGER {
            st.lunges.pop_front();
        }
        let (told, anew, by_chance) =
            if lasted <= 1 { (TOLD, ANEW_AT_ONE, ALIKE_BY_CHANCE) } else { (TOLD_LONGER, ANEW, ALIKE_LONGER) };
        let last = st.lunges.iter().rev().take(told);
        let (such, all) = (last.clone().filter(|n| **n == lasted).count() as i32, last.len() as i32);
        let wanted = ctx.config().value(self.alike);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "a spear in the hand for %d ticks; so at %d of the last %d (limit %.0f)",
                    lasted,
                    such,
                    all,
                    wanted
                ),
            );
        }
        let likely = chance_of(such, all, by_chance);
        if lasted > LUNGE || st.lunges.len() < TO_COMPARE || f64::from(such) < wanted || likely > UNLIKELY {
            return;
        }
        st.lunges.drain(..(st.lunges.len().saturating_sub(told) + anew).min(st.lunges.len()));
        ctx.emit(
            t,
            self.i_alike,
            if lasted <= 1 || likely <= UNLIKELY / 10.0 { 1.0 } else { 0.85 },
            fmt!("Spear in the hand for exactly %d ms, again and again", lasted * 50),
            fmt!(
                "At %d of the last %d lunges the spear was in the hand for exactly as long. A quick hand is quick, but never equally quick every time.",
                such,
                all
            ),
            vec![V::plain("Time in the hand", f64::from(lasted) * 50.0, "ms"), V::limited("Lunges like this", f64::from(such), "", f64::from(all))],
            none(),
        );
    }
}

impl LungeSwap {
    /// The spear came with its swing and was gone at once.
    fn at_once(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, habit: &mut Habit, so: bool) {
        let Some(again) = habit.again(so, &LIMITS) else { return };
        ctx.emit(
            t,
            self.i_at_once,
            again.severity(),
            text("Took the spear, lunged, and put it away at once"),
            fmt!(
                "At %d of the last %d lunges the spear came and was used in the same tick, and was gone within %d ms. Those are a key, a click, and another key: a hand does not do all three at once every time.",
                again.such,
                again.all,
                AT_ONCE * 50
            ),
            vec![V::limited("Lunges like this", f64::from(again.such), "", f64::from(again.all))],
            none(),
        );
    }
}

//! A mace that is in the hand for each hit on the ground after exactly the same moments, and then the sword again. To swap for a hit is a good way
//! to fight by hand, however quickly; to be equally quick to the tick each time is not what a hand does. (Hits out of a fall are AutoMace's.)
//! Only from 1.21.11 on: 1.8.9 has no maces.

use super::latency::chance_of;
use super::prelude::*;
use crate::body::MACE;

/// Somebody who keeps the mace for longer than this (ticks) fights with it.
const KEPT: Tick = 10;
/// Swaps that are told of, and how many of them the next word needs anew.
const TOLD: usize = 12;
const ANEW: usize = 4;
/// So often a person hits after the same time and has the sword back after the same time, to the tick, at the most; and so unlikely it must be that
/// all of theirs were by hand.
const ALIKE_BY_HAND: f64 = 0.45;
const NOT_BY_HAND: f64 = 3e-3;

/// How long after the mace came the hand swung, and how long the mace was there (ticks).
type Swap = (Tick, Tick);

#[derive(Default)]
struct BreachState {
    /// What was in the hand before the mace, since when that is there, and when the hand swung.
    mace: Option<(i32, Tick, Option<Tick>)>,
    swaps: VecDeque<Swap>,
}

#[derive(Debug, Default)]
struct BreachSwap {
    i_alike: i32,
    alike: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "breachswap",
        "BreachSwap",
        CheckCategory::Combat,
        "Swaps to the mace for a hit as evenly as a machine",
        "A mace with Breach goes through armor, so some take it only for the moment of a hit. Software has it in the hand for that hit and the sword back after exactly the same moments, every time. Vigil compares these times. How short they are does not count: quick swapping is a good way to fight.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_window = RARE;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(BreachSwap::default()))
}

impl CheckImpl for BreachSwap {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(BreachState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn remembers(&self, s: &mut dyn Any) -> bool {
        let st = state::<BreachState>(s);
        st.mace = None;
        !st.swaps.is_empty()
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items", "Arm swings"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_alike = r.indicator(
            "alike",
            "Same moments at every hit",
            "Again and again the mace came for a hit and went after exactly the same time.",
            1.6,
        );
        self.alike = r.float(
            "minAlike",
            "Equal times",
            8.0,
            range(8.0, 12.0, 1.0, 0, "hits"),
            "At how many of the last 12 hits the mace must have come and gone after exactly the same time.",
        );
        r.preset(self.alike, 11.0, 8.0, 8.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<BreachState>(s);
        let now = ctx.tick();
        // (Who is in the air may be falling onto somebody.)
        if !t.has(1) || t.tick_at(1) != now - 1 || !t.cur().on_ground {
            st.mace = None;
            return;
        }
        if t.swing_started()
            && let Some((_, _, swung)) = &mut st.mace
        {
            swung.get_or_insert(now);
        }
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was == is {
            return;
        }
        if is == MACE {
            // (The swing can be seen a tick before the mace.)
            let swung = Some(t.last_swing_tick()).filter(|tick| now - tick <= 1);
            st.mace = mc::is_sword(was).then_some((was, now, swung));
            return;
        }
        let Some((before, since, Some(swung))) = st.mace.take() else { return };
        if is != before || now - since > KEPT {
            return;
        }
        let swap: Swap = (swung - since, now - since);
        st.swaps.push_back(swap);
        while st.swaps.len() > TOLD {
            st.swaps.pop_front();
        }
        let (alike, all) = (st.swaps.iter().filter(|s| **s == swap).count() as i32, st.swaps.len() as i32);
        let wanted = ctx.config().value(self.alike);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "hit %d ticks after the mace came, which was in the hand for %d; so at %d of the last %d (limit %.0f)",
                    swap.0 as i32,
                    swap.1 as i32,
                    alike,
                    all,
                    wanted
                ),
            );
        }
        let likely = chance_of(alike, all, ALIKE_BY_HAND);
        if f64::from(alike) < wanted || likely > NOT_BY_HAND {
            return;
        }
        st.swaps.drain(..ANEW);
        let held = swap.1 as f64 * 50.0;
        ctx.emit(
            t,
            self.i_alike,
            if likely <= NOT_BY_HAND / 10.0 { 1.0 } else { 0.85 },
            fmt!("Took the mace for a hit for exactly %.0f ms, again and again", held),
            fmt!(
                "At %d of the last %d hits the mace came, hit, and was gone after exactly the same moments. Quick hands are quick, but never equally quick every time.",
                alike,
                all
            ),
            vec![V::plain("Time in the hand", held, "ms"), V::limited("Hits like this", f64::from(alike), "", f64::from(all))],
            none(),
        );
    }
}

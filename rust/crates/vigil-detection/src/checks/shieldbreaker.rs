//! An axe that takes shields down after exactly the same moments, every time. To have it in the hand only for the shield is a good way to fight
//! by hand, however quickly; to be equally quick to the tick each time is not what a hand does. Only from 1.21.11 on: 1.8.9 has no shields.

use super::automace::shield_down;
use super::latency::chance_of;
use super::prelude::*;
use crate::body::{AXE, MACE, SPEAR};

/// The news of a shield and of a hand may come so far apart (ticks).
const BESIDE: Tick = 1;
/// Somebody who keeps the axe for longer than this (ticks) fights with it.
const KEPT: Tick = 20;
/// Shields that are told of, and how many of them the next word needs anew.
const TOLD: usize = 12;
const ANEW: usize = 3;
/// So often a person hits after the same time and has the former item back after the same time, to the tick, at the most; and so unlikely it
/// must be that all of theirs were by hand. (By hand, as fast as it goes: at 3 of 12 shields. Vape v4: at 9 of 10.)
const ALIKE_BY_HAND: f64 = 0.45;
const NOT_BY_HAND: f64 = 5e-3;

/// One shield: how long after the axe was taken it went down, and how long the axe was in the hand (ticks).
type Swap = (Tick, Tick);

#[derive(Default)]
struct BreakerState {
    /// An axe was taken: what was in the hand before, and since when it is not.
    taken: Option<(i32, Tick)>,
    /// It was put away: since when it was in the hand, and until when.
    away: Option<(Tick, Tick)>,
    swaps: VecDeque<Swap>,
}

#[derive(Debug, Default)]
struct ShieldBreaker {
    i_swap: i32,
    alike: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "shieldbreaker",
        "ShieldBreaker",
        CheckCategory::Combat,
        "Breaks shields as evenly as a machine",
        "A hit with an axe takes a shield down for five seconds. Software takes the axe, hits and has the former weapon back after exactly the same moments, every time. Vigil compares these times. How short they are does not count: quick swapping is a good way to fight.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_min_evidence = 2;
    Check::new(b, Box::new(ShieldBreaker::default()))
}

impl CheckImpl for ShieldBreaker {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(BreakerState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_swap = r.indicator(
            "swap",
            "Same moments at every shield",
            "Again and again an axe took a shield down after exactly the same time, and the former item was back after exactly the same time.",
            2.6,
        );
        self.alike = r.float(
            "minAlike",
            "Equal times",
            8.0,
            range(7.0, 12.0, 1.0, 0, "shields"),
            "At how many of the last 12 shields the axe must have hit, and must have been put away, after exactly the same time.",
        );
        r.preset(self.alike, 10.0, 8.0, 7.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<BreakerState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 || t.cur().is_local {
            (st.taken, st.away) = (None, None);
            return;
        }
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was != is {
            match st.taken.take() {
                // (With a mace after it, it is AutoMace's.)
                Some((before, since)) if is == before && now - since <= KEPT => st.away = Some((since, now)),
                None if is == AXE && ![MACE, SPEAR].contains(&was) => st.taken = Some((was, now)),
                _ => {}
            }
        }
        let Some((since, until)) = st.away.filter(|(_, until)| now >= until + BESIDE) else { return };
        st.away = None;
        let mut downs = (since..=until + BESIDE)
            .filter(|down| ctx.everybody().any(|v| v.entity_id() != t.entity_id() && shield_down(t, v, *down)));
        let Some(down) = downs.next() else { return };
        let swap: Swap = (down - since, until - since);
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
                    "a shield went down %d ticks after the axe came, which was in the hand for %d; so at %d of the last %d (limit %.0f)",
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
            self.i_swap,
            if likely <= NOT_BY_HAND / 10.0 { 1.0 } else { 0.85 },
            fmt!("Broke %d of the last %d shields after exactly the same moments", alike, all),
            fmt!(
                "At %d of the last %d shields the axe hit after the same time, and the former item was back after the same %.0f ms. Quick hands are quick, but never equally quick every time.",
                alike,
                all,
                held
            ),
            vec![V::plain("Time in the hand", held, "ms"), V::limited("Shields like this", f64::from(alike), "", f64::from(all))],
            none(),
        );
    }
}

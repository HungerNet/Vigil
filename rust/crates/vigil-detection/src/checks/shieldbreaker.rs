//! An axe that is in the hand only while it takes a shield down. Only from 1.21.11 on: 1.8.9 has no shields.

use super::automace::{all_alike, shield_down};
use super::prelude::*;
use crate::body::{AXE, MACE, SPEAR};

/// The news of a shield and of a hand may come so far apart (ticks).
const BESIDE: Tick = 1;
/// Somebody who keeps the axe for longer than this (ticks) fights with it.
const KEPT: Tick = 20;
/// What it counts when the axe was in the hand for 1, 2, 3 or 4 ticks and the same thing as before is back in it.
const QUICK: [f64; 4] = [2.0, 1.0, 0.6, -0.5];
/// What it takes away when that lasted longer. Fast hands manage a quick one now and then, but not one after the other.
const BY_HAND: f64 = 2.5;
/// Shields that are told of.
const TOLD: usize = 12;

#[derive(Default)]
struct BreakerState {
    /// An axe was taken: what was in the hand before, and since when it is not.
    taken: Option<(i32, Tick)>,
    /// It was put away: since when it was in the hand, and until when.
    away: Option<(Tick, Tick)>,
    /// How long it was in the hand at each of the last shields (ticks), and what that counts together.
    held: VecDeque<i32>,
    points: f64,
}

#[derive(Debug, Default)]
struct ShieldBreaker {
    i_swap: i32,
    points: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "shieldbreaker",
        "ShieldBreaker",
        CheckCategory::Combat,
        "The axe is in the hand only for the shield",
        "A hit with an axe takes a shield down for five seconds. Software fights with another weapon, takes the axe for the one tick in which it hits the shield, and is back at once, every time. Vigil looks how long the axe was in the hand when somebody's shield went down.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_min_evidence = 2;
    Check::new(b, Box::new(ShieldBreaker::default()))
}

impl CheckImpl for ShieldBreaker {
    fn create_state(&self) -> Box<dyn Any> {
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
            "Axe only for the shield",
            "Again and again an axe took a shield down, and what was in the hand before was back within a moment.",
            2.6,
        );
        self.points = r.float(
            "minPoints",
            "Quick changes",
            6.0,
            range(3.0, 20.0, 0.5, 1, "points"),
            "How much quick changes to the axe must add up to. One that lasts 50 ms counts 2, one of 100 ms 1, one of 150 ms 0.6. One of 200 ms takes 0.5 away, a longer one 2.5.",
        );
        r.preset(self.points, 9.0, 6.0, 5.0);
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
        let took_it = |v: &PlayerTrack| (since..=until + BESIDE).any(|down| shield_down(t, v, down));
        if !ctx.everybody().any(|v| v.entity_id() != t.entity_id() && took_it(v)) {
            return;
        }
        let held = (until - since) as i32;
        st.held.push_back(held);
        while st.held.len() > TOLD {
            st.held.pop_front();
        }
        let quick = QUICK.get(held as usize - 1);
        st.points = (st.points + quick.unwrap_or(&-BY_HAND)).max(0.0);
        let alike = all_alike(&st.held);
        let wanted = ctx.config().value(self.points) * if alike { 0.5 } else { 1.0 };
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!("an axe in the hand for %d ticks at a shield, %.1f points of %.1f", held, st.points, wanted),
            );
        }
        if st.points < wanted || quick.is_none_or(|more| *more < 0.0) {
            return;
        }
        // The next one needs new ones.
        st.points -= wanted / 2.0;
        let all = st.held.len() as i32;
        let short = st.held.iter().filter(|n| **n as usize <= QUICK.len()).count() as i32;
        let usual = f64::from(st.held.iter().sum::<i32>()) * 50.0 / f64::from(all);
        ctx.emit(
            t,
            self.i_swap,
            0.85,
            fmt!("Axe in the hand for only %.0f ms at each shield", usual),
            fmt!(
                "Of the last %d shields that their axe took down, the former item was back within 200 ms %d times. By hand that works now and then, but not every time%s.",
                all,
                short,
                if alike { ", and never for equally long each time" } else { "" }
            ),
            vec![V::plain("Time in the hand", usual, "ms"), V::limited("Quick changes", f64::from(short), "", f64::from(all))],
            none(),
        );
    }
}

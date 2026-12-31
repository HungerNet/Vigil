//! An axe that takes shields down after exactly the same moments, every time. To have it in the hand only for the shield is a good way to fight
//! by hand, however quickly; to be equally quick to the tick each time is not what a hand does. Only from 1.21.11 on: 1.8.9 has no shields.

use super::automace::shield_down;
use super::habit::{Habit, Limits};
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
/// must be that all of theirs were by hand. (By hand, as fast as it goes: at 3 of 12 shields. A cheat client: at 9 of 10.)
const ALIKE_BY_HAND: f64 = 0.45;
const NOT_BY_HAND: f64 = 5e-3;

/// A raised shield works, and is seen to, five ticks after the hand began to raise it. Eyes and hand need four at the very least, and the way
/// there and back. Who has the axe before that knew it from software; who has it still earlier had it for something else (ticks).
const RAISING: Tick = 4;
const REACTS: Tick = -1;
/// A shield that is up for longer than this is no news (ticks).
const NEWS: Tick = 40;
/// Nobody breaks a shield that is farther away than this (blocks).
const NEAR: f64 = 6.0;
const LIMITS: Limits = Limits { told: 12, anew: 2, by_hand: 0.3, unlikely: 2e-3 };

/// One shield: how long after the axe was taken it went down, and how long the axe was in the hand (ticks).
type Swap = (Tick, Tick);

#[derive(Default)]
struct BreakerState {
    /// An axe was taken: what was in the hand before, and since when it is not.
    taken: Option<(i32, Tick)>,
    /// It was put away: since when it was in the hand, and until when.
    away: Option<(Tick, Tick)>,
    swaps: VecDeque<Swap>,
    /// When an axe was taken whose shield is still looked for, and when the last shield went up that one was taken for.
    drawn: Option<Tick>,
    raised: Tick,
    knew: Habit,
}

#[derive(Debug, Default)]
struct ShieldBreaker {
    i_swap: i32,
    i_knew: i32,
    alike: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "shieldbreaker",
        "ShieldBreaker",
        CheckCategory::Combat,
        "Breaks shields as evenly as a machine",
        "A hit with an axe takes a shield down for five seconds. Software takes the axe, hits, and has the former weapon back after exactly the same moments, every time. Vigil compares these times. How short they are does not count: quick swapping is a good way to fight.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_window = RARE;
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
        self.i_knew = r.indicator(
            "knew",
            "The axe comes with the shield",
            "Again and again the axe was in the hand before anybody can have seen the shield.",
            1.6,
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
        if !t.has(1) || t.tick_at(1) != now - 1 {
            (st.taken, st.away, st.drawn) = (None, None, None);
            return;
        }
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was != is && is == AXE {
            st.drawn = Some(now);
        }
        self.reacts(ctx, t, st);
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

/// When the shield went up that somebody near holds up now or did a moment ago; none if it is not known.
fn went_up(t: &PlayerTrack, v: &PlayerTrack, now: Tick) -> Option<Tick> {
    if v.entity_id() == t.entity_id() || (pos(v.cur()) - pos(t.cur())).horizontal_length() > NEAR {
        return None;
    }
    let up = |k: i32| v.has(k + 1) && v.back(k).blocking && !v.back(k + 1).blocking;
    (0..(NEWS + RAISING) as i32).find(|&k| up(k)).map(|k| v.tick_at(k)).filter(|up| now - up <= NEWS + RAISING)
}

impl ShieldBreaker {
    /// Whether the axe was there sooner than eyes and hand can bring it.
    fn reacts(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut BreakerState) {
        let now = ctx.tick();
        // (The shield is seen to work only after the axe.)
        let Some(drawn) = st.drawn.filter(|drawn| now - drawn >= RAISING) else { return };
        st.drawn = None;
        let Some(up) = ctx.everybody().filter_map(|v| went_up(t, v, now)).max() else { return };
        // (Only the first axe after a shield was taken for it.)
        if up == st.raised {
            return;
        }
        st.raised = up;
        let way = Tick::from(cpp::clamp(t.cur().ping_ms, 0, 400)) / 50;
        let after = drawn - up;
        let so = (-RAISING..=REACTS + way).contains(&after);
        let again = st.knew.again(so, &LIMITS);
        if ctx.debug_enabled() {
            let (such, all) = st.knew.told();
            ctx.debug(t, fmt!("the axe came %d ticks after the shield; %d of %d too soon", after as i32, such, all));
        }
        let Some(again) = again else { return };
        ctx.emit(
            t,
            self.i_knew,
            again.severity(),
            text("Had the axe before the shield was up"),
            fmt!(
                "So at %d of the last %d shields. A shield works a quarter of a second after the hand begins to raise it. Whoever sees that and takes an axe needs about as long, and seldom less.",
                again.such,
                again.all
            ),
            vec![V::limited("Shields like this", f64::from(again.such), "", f64::from(again.all))],
            none(),
        );
    }
}

//! Splash potions that nobody ever sees in the hand. Software takes the potion and throws it within one tick, every time, and does the
//! next thing (another potion, or the former item back) after the same time, to the tick. A practised hand can press both keys at almost the same time too, and then nobody sees the
//! potion either (measured with keys and clicks played at the times of hands: at 0 of 28 potions with a tenth of a second between them, at 39 of
//! 48 with half of that). So it is not enough: the next thing has to follow equally fast nearly every time.

use super::latency::chance_of;
use super::prelude::*;
use crate::body::{NOTHING, POTION};

/// A potion belongs to a throw that follows so soon (ticks).
const HELD: i32 = 20;
/// Whoever does the next thing later than this did something else meanwhile (ticks).
const NEXT: Tick = 12;
/// So many throws are remembered, and so many must be new since it was said last.
const THROWS: usize = 30;
const NEW: usize = 4;
/// So often a fast hand does the next thing after the same time, to the tick (measured: 15 of 27); and so unlikely it must be that all of theirs
/// were by hand. (Software: at 26 of 29.)
const ALIKE_BY_HAND: f64 = 0.6;
const NOT_BY_HAND: f64 = 5e-3;

/// Whether the potion was in the hand for anybody to see, and after how many ticks the next one flew or something else was in the hand.
type Throw = (bool, Option<Tick>);

#[derive(Default)]
struct ThrowState {
    throws: VecDeque<Throw>,
    new: usize,
    /// The last one, as long as nothing followed.
    at: Option<Tick>,
}

#[derive(Debug, Default)]
struct Throwpot {
    i_unseen: i32,
    potions: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "throwpot",
        "Throwpot",
        CheckCategory::Combat,
        "Throws healing potions faster than a hand",
        "Before a potion flies, it is in the hand, and everybody sees it there for a moment. Software takes it and throws it at once, every time, and does the next thing after exactly the same moment. Vigil looks for many potions in a row that nobody ever saw in the hand. A few quick ones say nothing.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 300.0;
    b.def_window = RARE;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Throwpot::default()))
}

impl CheckImpl for Throwpot {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(ThrowState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_unseen = r.indicator(
            "unseen",
            "Potions that nobody saw",
            "Many potions in a row were thrown before anybody could see them in the hand, and the next thing followed after the same time.",
            2.0,
        );
        self.potions = r.float(
            "minPotions",
            "Unseen potions in a row",
            12.0,
            range(10.0, 20.0, 1.0, 0, "potions"),
            "So many potions one after the other must have been thrown without being seen in the hand.",
        );
        r.preset(self.potions, 16.0, 12.0, 10.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<ThrowState>(s);
        let now = ctx.tick();
        if t.cur().is_local {
            return;
        }
        if !t.has(1) || t.tick_at(1) != now - 1 {
            st.at = None;
            return;
        }
        if t.body(0).threw {
            // (What was seen before the last throw was that one's.)
            let since = st.at.map_or(HELD, |at| (now - at).clamp(1, Tick::from(HELD)) as i32 - 1);
            let seen = (0..=since).any(|k| t.has(k) && t.back(k).held_item == POTION);
            if let (Some(at), Some(last)) = (st.at, st.throws.back_mut())
                && !seen
                && now - at <= NEXT
            {
                last.1 = Some(now - at);
            }
            st.throws.push_back((!seen, None));
            st.new += 1;
            st.at = Some(now);
            return;
        }
        let Some(at) = st.at else { return };
        let held = t.cur().held_item;
        if held == NOTHING && now - at <= NEXT {
            return;
        }
        st.at = None;
        if held != NOTHING
            && held != POTION
            && let Some(last) = st.throws.back_mut()
        {
            last.1 = Some(now - at);
        }
        self.judge(ctx, t, st);
    }
}

impl Throwpot {
    fn judge(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, st: &mut ThrowState) {
        let wanted = ctx.config().value(self.potions);
        while st.throws.len() > THROWS {
            st.throws.pop_front();
        }
        let unseen = st.throws.iter().rev().take_while(|(unseen, _)| *unseen).count() as i32;
        let next: Vec<Tick> = st.throws.iter().filter_map(|(_, next)| *next).collect();
        let count = |b: Tick| next.iter().filter(|x| **x == b).count() as i32;
        let usual = next.iter().copied().max_by_key(|b| (count(*b), -b)).unwrap_or(0);
        let (alike, all) = (count(usual), next.len() as i32);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "threw a potion; the last %d were not seen in the hand (limit %.0f); the next thing came after %d ticks at %d of %d",
                    unseen,
                    wanted,
                    usual as i32,
                    alike,
                    all
                ),
            );
        }
        let likely = chance_of(alike, all, ALIKE_BY_HAND);
        if f64::from(unseen) < wanted || likely > NOT_BY_HAND || st.new < NEW {
            return;
        }
        st.new = 0;
        let next = usual as f64 * 50.0;
        ctx.emit(
            t,
            self.i_unseen,
            if likely <= NOT_BY_HAND / 10.0 { 1.0 } else { 0.85 },
            fmt!("Threw %d potions in a row that nobody saw in the hand", unseen),
            fmt!(
                "Each of these potions flew before anybody could see it in the hand, and at %d of the last %d the next one flew or something else was in the hand after the same %.0f ms. Quick hands are never equally quick every time.",
                alike,
                all,
                next
            ),
            vec![V::plain("Potions in a row", f64::from(unseen), ""), V::plain("Next thing after", next, "ms")],
            none(),
        );
    }
}

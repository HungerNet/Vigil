//! Respawn anchors that are set down, charged and set off faster than hands can. Only from 1.21.11 on: 1.8.9 has none.

use super::habit::{Habit, Limits};
use super::prelude::*;
use crate::body::{ANCHOR, GLOWSTONE};

/// From an anchor in the hand to the glowstone's leaving it again; what takes longer than this (ticks) is not one go.
const ONE_GO: Tick = 40;
/// (A hand changes to the anchor, clicks, changes to the glowstone, clicks and changes again: five movements, one after the other.)
const LIMITS: Limits = Limits { told: 10, anew: 2, by_hand: 0.15, unlikely: 2e-3 };

#[derive(Default)]
struct AnchorState {
    /// Since when the anchor was in the hand, and whether the glowstone followed.
    step: Option<(Tick, bool)>,
    fast: Habit,
}

#[derive(Debug, Default)]
struct AutoAnchor {
    i_fast: i32,
    most: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "autoanchor",
        "AutoAnchor",
        CheckCategory::Combat,
        "Sets down and charges anchors faster than hands can",
        "Whoever fights with respawn anchors takes one, sets it down, takes glowstone, charges it, and takes something else to set it off. Software does all of it within a few ticks, every time. Vigil measures how long that takes.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 240.0;
    b.def_window = RARE;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(AutoAnchor::default()))
}

impl CheckImpl for AutoAnchor {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(AnchorState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn remembers(&self, s: &mut dyn Any) -> bool {
        let st = state::<AnchorState>(s);
        st.step = None;
        st.fast.told().1 > 0
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_fast = r.indicator(
            "fast",
            "Set down and charged at once",
            "Again and again an anchor was set down and charged faster than a hand can change items.",
            1.6,
        );
        self.most = r.int(
            "maxTicks",
            "Time for both",
            4,
            range(2.0, 6.0, 1.0, 0, "ticks"),
            "From the anchor in the hand to the moment when the glowstone after it is gone again. Hands need longer for the five movements.",
        );
        r.preset(self.most, 3.0, 4.0, 5.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<AnchorState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 {
            st.step = None;
            return;
        }
        let (was, is) = (t.back(1).held_item, t.cur().held_item);
        if was == is {
            return;
        }
        if is == ANCHOR {
            st.step = Some((now, false));
            return;
        }
        let Some((since, charged)) = st.step.filter(|(since, _)| now - since <= ONE_GO) else { return };
        if !charged {
            st.step = Some((since, is == GLOWSTONE));
            return;
        }
        st.step = None;
        let (took, most) = ((now - since) as i32, ctx.config().i(self.most));
        let again = st.fast.again(took <= most, &LIMITS);
        if ctx.debug_enabled() {
            let (such, all) = st.fast.told();
            ctx.debug(t, fmt!("an anchor within %d ticks (limit %d); %d of %d fast", took, most, such, all));
        }
        let Some(again) = again else { return };
        ctx.emit(
            t,
            self.i_fast,
            again.severity(),
            fmt!("Set down and charged an anchor within %d ms", took * 50),
            fmt!(
                "So at %d of the last %d anchors. A hand has to change to the anchor, click, change to the glowstone, click, and change again.",
                again.such,
                again.all
            ),
            vec![
                V::limited("Time for both", f64::from(took) * 50.0, "ms", f64::from(most) * 50.0),
                V::limited("Anchors like this", f64::from(again.such), "", f64::from(again.all)),
            ],
            none(),
        );
    }
}

//! Hits that land beside the opponent. The game only hits what is under the crosshair; software makes everybody wider for its owner, or hits them
//! where they were a moment ago. One such hit can be a mistake of a connection; a share of all hits cannot.

use super::habit::{Habit, Limits};
use super::prelude::*;
use crate::body::{AXE, MACE, SPEAR};

/// Whoever is closer to the eyes than this can be anywhere on the screen (blocks).
const CLOSE: f64 = 1.0;
/// So many hits of honest players look as if they were beside, at the most: positions come late, and turns are missed. (In real matches 2 of 28.)
const LIMITS: Limits = Limits { told: 30, anew: 3, by_hand: 0.12, unlikely: 5e-4 };

#[derive(Default)]
struct HitBoxState {
    beside: Habit,
}

#[derive(Debug, Default)]
struct HitBoxes {
    i_beside: i32,
    angle: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "hitboxes",
        "HitBoxes",
        CheckCategory::Combat,
        "Hits opponents beside their body",
        "The game only hits who is under the crosshair. Software makes opponents wider than they are, so that hits land although the crosshair is beside them. Vigil looks at how close somebody aimed at the best, at every place where their opponent may have been for them, and counts how often that was still beside.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(HitBoxes::default()))
}

impl CheckImpl for HitBoxes {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(HitBoxState::default())
    }
    fn remembers(&self, s: &mut dyn Any) -> bool {
        state::<HitBoxState>(s).beside.told().1 > 0
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Head rotation", "Hurt animations"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_beside = r.indicator(
            "beside",
            "Hits beside the body",
            "Again and again a hit landed although the crosshair was beside the opponent.",
            1.2,
        );
        self.angle = r.float(
            "angle",
            "Angle beside the body",
            4.0,
            range(3.0, 15.0, 0.5, 1, "\u{b0}"),
            "How far beside the opponent somebody must have aimed, at the best. Turns of others arrive in steps of 1.4\u{b0}.",
        );
        r.preset(self.angle, 6.0, 4.0, 3.5);
    }

    fn on_combat(
        &self,
        ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        attacker: &PlayerTrack,
        victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        let st = state::<HitBoxState>(s);
        let (ex, theirs) = (ctx.exemptions(attacker), ctx.exemptions(victim));
        if ev.candidates != 1 || ex.teleport || ex.riding || ex.dead || ex.fresh || ex.stall || theirs.teleport {
            return;
        }
        // (What was thrown hits later, and wherever they look by then.)
        let armed = mc::is_sword(ev.attacker_item) || [AXE, MACE, SPEAR].contains(&ev.attacker_item);
        if !armed || ev.reach < CLOSE {
            return;
        }
        let limit = ctx.config().value(self.angle);
        let again = st.beside.again(ev.aim_outside >= limit, &LIMITS);
        if ctx.debug_enabled() {
            let (such, all) = st.beside.told();
            ctx.debug(
                attacker,
                fmt!("aimed %.1f° beside %s; %d of %d hits so", ev.aim_outside, victim.name(), such, all),
            );
        }
        let Some(again) = again else { return };
        ctx.emit(
            attacker,
            self.i_beside,
            again.severity(),
            fmt!("Hit %s while aiming %.0f° beside them", victim.name(), ev.aim_outside),
            fmt!(
                "So at %d of the last %d hits, wherever %s may have been for them. The game only hits who is under the crosshair.",
                again.such,
                again.all,
                victim.name()
            ),
            vec![
                V::limited("Aim beside the body", ev.aim_outside, "\u{b0}", limit),
                V::limited("Hits like this", f64::from(again.such), "", f64::from(again.all)),
            ],
            victim.name().to_vec(),
        );
    }
}

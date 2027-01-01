//! Blocks that are broken without being looked at, or through others: beds above all. The reader says who breaks what ([`Mining`]).

use super::prelude::*;
use crate::body::Mining;
use crate::types::{angle_outside_box, look_vector};

/// The turn of another player comes a little before or after the blow.
const LATELY: i32 = 6;
/// So far beside a block its shape still counts (blocks): Vigil knows no other shape than a whole one.
const BESIDE: f64 = 0.1;
/// Nobody breaks a block this far from their eyes (blocks). The server goes on alone with one whose end it was told of too early, as a bad
/// connection does it, wherever that player is by then.
const OUT_OF_REACH: f64 = 8.0;
/// Whose view leaps so far in one tick (degrees), so soon after a block began to break (ticks), may have looked at it in between. Where a connection
/// hangs, the beginning, the end, and the turn to the next block arrive at once: the server finishes the block alone, and others only ever see the
/// view before it and the one after.
const LEAP: f64 = 20.0;
const SOON: i32 = 3;

#[derive(Default)]
struct NukerState {
    block: Option<Mining>,
    /// How often the block was seen a little more broken than before, how often of that they looked at it, and how often it was enclosed.
    blows: i32,
    looked: i32,
    enclosed: i32,
    /// The smallest angle at which they looked past it.
    past: f64,
    said: bool,
    /// For how many ticks it has been breaking, and whether the view leapt as it began.
    ticks: i32,
    leapt: bool,
}

#[derive(Debug, Default)]
struct Nuker {
    i_elsewhere: i32,
    i_through: i32,
    angle: ParamId,
    blows: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "nuker",
        "Nuker",
        CheckCategory::World,
        "Breaks blocks that they do not look at",
        "The game only lets somebody break the block under their crosshair. Software breaks beds and other blocks around its owner whatever they look at, and through the blocks that cover them. The server shows everybody who breaks which block; Vigil compares it with where that player looks, and with what is around the block.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 300.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Nuker::default()))
}

/// The place of a block, and a little beside it.
fn place([x, y, z]: [i32; 3]) -> BoxAabb {
    let corner = Vec3::new(f64::from(x) - BESIDE, f64::from(y) - BESIDE, f64::from(z) - BESIDE);
    let size = 1.0 + 2.0 * BESIDE;
    BoxAabb { min: corner, max: corner + Vec3::new(size, size, size) }
}

/// How far somebody looked past a block in the last ticks, at the nearest (degrees).
fn past(t: &PlayerTrack, block: &BoxAabb) -> f64 {
    let angle = |k: i32| {
        let f = t.back(k);
        let eye = pos(f) + Vec3::new(0.0, t.body(k).eye, 0.0);
        // Whoever stands in it or right at it can look anywhere.
        if block.distance_to(&eye) < 0.3 {
            return 0.0;
        }
        angle_outside_box(&eye, f64::from(f.yaw), f64::from(f.pitch), block)
    };
    (0..=LATELY).filter(|k| t.has(*k)).map(angle).fold(180.0, f64::min)
}

/// How far the view turned in the last tick (degrees).
fn turn(t: &PlayerTrack) -> f64 {
    if !t.has(1) {
        return 0.0;
    }
    let look = |k: i32| look_vector(f64::from(t.back(k).yaw), f64::from(t.back(k).pitch));
    look(0).dot(&look(1)).clamp(-1.0, 1.0).acos().to_degrees()
}

impl CheckImpl for Nuker {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(NukerState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Head rotation", "Block probes"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_elsewhere = r.indicator(
            "elsewhere",
            "Not looked at",
            "Broke a block that was nowhere near their crosshair at any time.",
            1.0,
        );
        self.i_through = r.indicator(
            "through",
            "Through other blocks",
            "Broke a block that whole blocks enclosed on every side, so that nobody could see it.",
            1.0,
        );
        self.angle = r.float(
            "angle",
            "Angle beside the block",
            30.0,
            range(10.0, 90.0, 5.0, 0, "\u{b0}"),
            "How far past the block somebody must have looked. Turns of others arrive coarse and a little late.",
        );
        r.preset(self.angle, 45.0, 30.0, 20.0);
        self.blows = r.int_in(
            "minBlows",
            "Seen being broken",
            3,
            range(2.0, 8.0, 1.0, 0, "times"),
            "How often the block must have been seen a little more broken than before.",
            "Detection",
            true,
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<NukerState>(s);
        let Some(now) = t.body(0).mining else {
            *st = NukerState::default();
            return;
        };
        if st.block.is_some_and(|before| before.at == now.at) {
            st.ticks += 1;
            st.leapt |= st.ticks <= SOON && turn(t) >= LEAP;
        }
        match st.block {
            // The game keeps showing a block that nobody goes on with.
            Some(before) if before.at == now.at && before.stage == now.stage => return,
            Some(before) if before.at == now.at && before.stage < now.stage => {}
            // Begun again, or the server goes on with it alone: whoever looked at it before did break it by hand.
            Some(before) if before.at == now.at => {
                *st = NukerState { past: 180.0, looked: st.looked, leapt: turn(t) >= LEAP, ..NukerState::default() };
            }
            _ => *st = NukerState { past: 180.0, leapt: turn(t) >= LEAP, ..NukerState::default() },
        }
        st.block = Some(now);
        let ex = ctx.exemptions(t);
        if st.said || ex.teleport || ex.fresh || ex.dead || ex.stall || t.body(0).may_fly {
            return;
        }
        let block = place(now.at);
        if block.distance_to(&(pos(t.cur()) + Vec3::new(0.0, t.body(0).eye, 0.0))) > OUT_OF_REACH {
            return;
        }
        let limit = ctx.config().value(self.angle);
        let past = past(t, &block);
        st.past = st.past.min(past);
        st.blows += 1;
        st.looked += i32::from(past < limit);
        st.enclosed += i32::from(now.enclosed);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "a block broken to %d of 9, %.0f° past it, enclosed: %d",
                    i32::from(now.stage),
                    past,
                    i32::from(now.enclosed)
                ),
            );
        }
        if st.blows < ctx.config().i(self.blows) {
            return;
        }
        let blows = V::plain("Seen being broken", f64::from(st.blows), "times");
        if st.enclosed == st.blows {
            st.said = true;
            ctx.emit(
                t,
                self.i_through,
                1.0,
                text("Broke a block that is covered on every side"),
                text(
                    "Whole blocks were on every side of it all the time. The game only lets somebody break what they can see, so this one was not reached by hand.",
                ),
                vec![blows],
                none(),
            );
        } else if st.looked == 0 && !st.leapt {
            st.said = true;
            ctx.emit(
                t,
                self.i_elsewhere,
                cpp::clamp(0.5 + (st.past - limit) / 120.0, 0.5, 1.0) as f32,
                fmt!("Broke a block %.0f° beside their crosshair", st.past),
                fmt!(
                    "While the block broke they never looked closer than %.0f° past it. The game only breaks the block under the crosshair.",
                    st.past
                ),
                vec![V::limited("Looked past it by", st.past, "°", limit), blows],
                none(),
            );
        }
    }
}

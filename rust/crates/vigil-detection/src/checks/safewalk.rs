//! Who walks backwards over an edge without sneaking falls down. Software stops its owner there as if they sneaked, and lets them go at full
//! speed in between: it shows in where they become slower, always at the very same place of a block.

use super::prelude::*;
use super::scaffold::{past_edge, placement_swing};
use crate::types::speed_multiplier;

/// How far one can stand beyond a block that one does not leave (blocks): the game stops who sneaks there, in steps of 0.05.
const STOPPED: std::ops::RangeInclusive<f64> = 0.22..=0.33;
/// Walking, a tick (blocks), and the part of it below which somebody was slowed down.
const WALK: f64 = 0.2159;
const SLOWER: f64 = 0.88;
/// Positions come every second tick; behind a longer pause they stood still.
const PAUSE: i32 = 3;
/// So long after sneaking they are not looked at (ticks), and so long after placing a block they are bridging.
const SNEAKED: i32 = 8;
const BRIDGING: Tick = 20;
/// So many stops are looked at together, and so many must be new.
const STOPS: usize = 14;
const NEW_STOPS: i32 = 6;

#[derive(Default)]
struct SafeWalkState {
    placed: Tick,
    stops: VecDeque<bool>,
    new_stops: i32,
}

#[derive(Debug, Default)]
struct SafeWalk {
    i_edge: i32,
    share: ParamId,
    pitch: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "safewalk",
        "SafeWalk",
        CheckCategory::World,
        "Stops at edges without sneaking",
        "Only sneaking keeps a player from walking over an edge, and it makes them slow. Software keeps its owner from falling at full speed. Vigil watches players who bridge without sneaking: whoever becomes slower always at the one place where the game would stop a sneaking player is held there by something.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(SafeWalk::default()))
}

impl CheckImpl for SafeWalk {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(SafeWalkState { placed: -10000, ..SafeWalkState::default() })
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_edge = r.indicator(
            "edge",
            "Held at the edge",
            "Bridges without sneaking and is stopped again and again exactly where the game stops who sneaks.",
            1.2,
        );
        self.share = r.float(
            "minShare",
            "Stops at the edge",
            90.0,
            range(60.0, 100.0, 5.0, 0, "%"),
            "How many of the moments in which they become slower must be right at an edge. By chance it is about every fourth.",
        );
        r.preset(self.share, 95.0, 90.0, 80.0);
        self.pitch =
            r.float("pitch", "Look-down angle", 60.0, range(40.0, 90.0, 1.0, 0, "°"), "Minimum pitch while bridging.");
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<SafeWalkState>(s);
        let now = ctx.tick();
        let pitch = ctx.config().value(self.pitch);
        if placement_swing(t, pitch) {
            st.placed = now;
        }
        if !t.position_updated() || !t.has(SNEAKED + 2) || now - st.placed > BRIDGING {
            return;
        }
        let f = t.cur();
        let ex = ctx.exemptions(t);
        let sneaked = (0..=SNEAKED).any(|k| t.back(k).sneaking || !t.back(k).on_ground);
        if ex.movement() || ex.ice || sneaked || f64::from(f.pitch) < pitch {
            return;
        }
        // The step that just arrived, and how long it took.
        let last = t.update_tick_at(1);
        let ticks = (now - last) as i32;
        let Some(k) = t.exactly_at(last).filter(|_| ticks >= 1) else { return };
        let Some(edge) = past_edge(t, k + 4) else { return };
        let walk = WALK * speed_multiplier(f);
        let way = (pos(f) - pos(t.back(k))).horizontal_length();
        if way > SLOWER * walk * f64::from(ticks) {
            return;
        }
        // Whether the slow moment was at the edge: they are there now, went on for a tick or two since, or stood there.
        let on = if ticks > PAUSE { (way / walk).round().clamp(0.0, 3.0) as i32 } else { ticks - 1 };
        let held = (0..=on).any(|n| STOPPED.contains(&(edge - f64::from(n) * walk).rem_euclid(1.0)));
        st.stops.push_back(held);
        st.new_stops += 1;
        while st.stops.len() > STOPS {
            st.stops.pop_front();
        }
        let such = st.stops.iter().filter(|x| **x).count();
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "slower %.2f past the edge (%.2f in %d ticks), held there: %d of %d",
                    edge,
                    way,
                    ticks,
                    such as i32,
                    st.stops.len() as i32
                ),
            );
        }
        let share = such as f64 * 100.0 / st.stops.len() as f64;
        let limit = ctx.config().value(self.share);
        if st.stops.len() < STOPS || st.new_stops < NEW_STOPS || share < limit {
            return;
        }
        st.new_stops = 0;
        ctx.emit(
            t,
            self.i_edge,
            0.8,
            fmt!("Held at the edge %d of %d times without sneaking", such as i32, STOPS as i32),
            text(
                "They bridge at walking speed, and whenever they become slower it is exactly where the game holds somebody who sneaks. They do not sneak; without it nothing in Minecraft stops them there.",
            ),
            vec![
                V::limited("Right at the edge", share, "%", limit),
                V::plain("Slower moments", STOPS as f64, ""),
            ],
            none(),
        );
    }
}

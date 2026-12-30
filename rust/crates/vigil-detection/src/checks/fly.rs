//! Moving where nothing carries anybody: over air, on water, up a wall. Only from 1.21.11 on, whose reader says what is under a player's whole
//! width ([`Below`]).

use super::prelude::*;
use crate::body::Below;

/// So many ticks lie between two observations of the same player.
const PAUSE: Tick = 20;
/// Nobody who is carried by water, a wall or their own jump is judged by less than this (ticks).
const CLIMB_TICKS: i32 = 16;

/// So long after somebody was allowed to fly it may still show (ticks).
const MAY_STILL_FLY: i32 = 40;

#[derive(Default)]
struct FlyState {
    last: Option<Tick>,
}

#[derive(Debug, Default)]
struct Fly {
    i_hover: i32,
    i_water: i32,
    i_climb: i32,
    hover_ticks: ParamId,
    water_ticks: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "fly",
        "Fly",
        CheckCategory::Movement,
        "Moving where nothing carries anybody",
        "Gravity pulls everyone down in every tick. Vigil looks for players who stay at one height over nothing, who walk on water, or who rise along a wall evenly, and leaves out whatever can really do that: elytras, tridents, wind charges, slime, ladders, boats, knockback, a bad connection, and everyone who may fly.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 60.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Fly::default()))
}

/// The heights and what was below in the last `ticks` ticks, the newest first; nothing if the positions did not come regularly.
fn lately(t: &PlayerTrack, ticks: i32) -> Option<Vec<(f64, Below)>> {
    if !t.has(ticks) || t.max_update_gap(ticks) > 4 {
        return None;
    }
    Some((0..=ticks).map(|k| (t.back(k).pos[1], t.body(k).below)).collect())
}

impl CheckImpl for Fly {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(FlyState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions", "Block probes"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_hover = r.indicator(
            "hover",
            "Hovering",
            "Moved on at one height with nothing below, longer than any jump lasts.",
            1.0,
        );
        self.i_water = r.indicator("water", "Walking on water", "Walked on the surface of water or lava.", 1.0);
        self.i_climb =
            r.indicator("climb", "Climbing a wall", "Rose evenly for longer than any jump, without a ladder.", 1.0);
        self.hover_ticks = r.int(
            "hoverTicks",
            "Hover time",
            24,
            range(16.0, 60.0, 1.0, 0, "ticks"),
            "How long somebody must stay at one height over nothing. At the top of a jump nobody stays longer than a few ticks.",
        );
        r.preset(self.hover_ticks, 32.0, 24.0, 18.0);
        self.water_ticks = r.int(
            "waterTicks",
            "Time on water",
            20,
            range(12.0, 60.0, 1.0, 0, "ticks"),
            "How long somebody must walk on the surface without sinking in.",
        );
        r.preset(self.water_ticks, 30.0, 20.0, 14.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<FlyState>(s);
        let tick = ctx.tick();
        if st.last.is_some_and(|last| tick - last < PAUSE) || t.body(0).below == Below::Something {
            return;
        }
        // (Who may not any longer still glides to a stop.)
        if (0..t.size().min(MAY_STILL_FLY)).any(|k| t.body(k).may_fly) {
            return;
        }
        let ex = ctx.exemptions(t);
        // (Not `flying`: that is this check's own question. Whoever may fly says so.)
        if ex.knockback
            || ex.teleport
            || ex.riding
            || ex.launched
            || ex.liquid
            || ex.climbing
            || ex.web
            || ex.slime
            || ex.fresh
            || ex.dead
            || ex.stall
        {
            return;
        }
        let cfg = ctx.config();

        let ticks = cfg.i(self.hover_ticks);
        if let Some(way) = lately(t, ticks)
            && way.iter().all(|w| w.1 == Below::Nothing)
        {
            let (low, high) = way.iter().fold((f64::MAX, f64::MIN), |(l, h), w| (l.min(w.0), h.max(w.0)));
            let far = t.displacement(ticks);
            let far = far.x.hypot(far.z);
            // Somebody whose connection hangs stands still in the air as well, but goes nowhere.
            if high - low < 0.5 && far >= 2.0 {
                st.last = Some(tick);
                ctx.emit(
                    t,
                    self.i_hover,
                    1.0,
                    fmt!("Moved %.1f blocks through the air at one height", far),
                    fmt!(
                        "For %d ms there was no block below, and the height changed by no more than %.2f blocks. Gravity alone is %.0f blocks in that time.",
                        ticks * 50,
                        high - low,
                        fall(ticks)
                    ),
                    vec![
                        V::limited("Time at one height", f64::from(ticks) * 50.0, "ms", 600.0),
                        V::plain("Height changed by", high - low, "blocks"),
                        V::plain("Way", far, "blocks"),
                    ],
                    none(),
                );
                return;
            }
        }

        let ticks = cfg.i(self.water_ticks);
        if let Some(way) = lately(t, ticks)
            // The surface of still water is 0.11 below the top of its block, and a boat carries one higher than this.
            && way.iter().all(|w| w.1 == Below::Liquid && above_the_block(w.0) <= 0.25)
        {
            let far = t.displacement(ticks);
            let far = far.x.hypot(far.z);
            if far >= 2.0 {
                st.last = Some(tick);
                ctx.emit(
                    t,
                    self.i_water,
                    1.0,
                    fmt!("Walked %.1f blocks on water", far),
                    fmt!("For %d ms there was only liquid below, and the player did not sink into it.", ticks * 50),
                    vec![
                        V::plain("Time on the surface", f64::from(ticks) * 50.0, "ms"),
                        V::plain("Way", far, "blocks"),
                    ],
                    none(),
                );
                return;
            }
        }

        // An effect that lifts (levitation, a strong jump boost) cannot be told from others: then nothing is said.
        if let Some(way) = lately(t, CLIMB_TICKS)
            && way.iter().all(|w| w.1 == Below::Nothing)
            && (0..=CLIMB_TICKS).all(|k| !t.back(k).potion_particles)
        {
            // Four ticks at a time, because the position comes every second one.
            let rises: Vec<f64> = (0..4).map(|i| (way[i * 4].0 - way[i * 4 + 4].0) / 4.0).collect();
            let (slow, quick) = rises.iter().fold((f64::MAX, f64::MIN), |(l, h), r| (l.min(*r), h.max(*r)));
            // Whatever was thrown up slows down by 0.08 in every tick, and by 0.01 with a potion of slow falling: 0.12 between the first and the
            // last four ticks.
            if slow >= 0.06 && quick - slow < 0.06 {
                st.last = Some(tick);
                let up = way[0].0 - way[CLIMB_TICKS as usize].0;
                ctx.emit(
                    t,
                    self.i_climb,
                    1.0,
                    fmt!("Rose %.1f blocks without slowing down", up),
                    fmt!(
                        "Rose evenly for %d ms with nothing below. A jump ends after 300 ms, and whatever throws somebody up lets them slow down.",
                        CLIMB_TICKS * 50
                    ),
                    vec![V::plain("Slowest", slow * 20.0, "blocks/s"), V::plain("Fastest", quick * 20.0, "blocks/s")],
                    none(),
                );
            }
        }
    }
}

/// How far somebody falls in so many ticks.
fn fall(ticks: i32) -> f64 {
    let (mut speed, mut way) = (0.0, 0.0);
    for _ in 0..ticks {
        speed = (speed + 0.08) * 0.98;
        way += speed;
    }
    way
}

/// Feet at this height stand so far above (or in) the top of the block they would stand on.
fn above_the_block(y: f64) -> f64 {
    (y - (y + 0.15).floor()).abs()
}

//! Hits in the same rhythm to the tick, one as soon as the weapon has recovered from the last. That software hits the moment somebody is under the
//! crosshair cannot be told from a hand that clicks while it aims (docs/TRIED_AGAINST.md); that every pause is equally long can. Only from
//! 1.21.11 on, and only with modern combat: with 1.8's rules nobody waits for a weapon.

use super::latency::chance_of;
use super::prelude::*;
use crate::body::{AXE, MACE};
use crate::rules::Combat;

/// Shorter pauses are clicks before the weapon has recovered, longer ones are pauses in the fight (ticks).
const PAUSES: std::ops::RangeInclusive<Tick> = 8..=30;
/// Whoever hits has somebody this close (blocks, between the places where they stand).
const CLOSE: f64 = 4.5;
/// Hits that are told of, and how many of them the next word needs anew.
const TOLD: usize = 12;
const ANEW: usize = 4;
/// So often a person's pauses are the same to the tick (at most 5 of 12, by four players), and how unlikely it has to be that they were a
/// hand's. (A cheat client: 12 of 12; with its strongest randomization up to 9.)
const EQUAL_BY_HAND: f64 = 0.35;
const UNLIKELY: f64 = 2e-3;
/// In a longer row nearly every pause is the usual one, a tick more or less: so often a person's are (of the most even one, 11 of 14), over so many
/// hits, and how many the next word needs anew. (Software: 38 of 38.)
const NEAR_BY_HAND: f64 = 0.8;
const ROW: usize = 36;
const ROW_ANEW: usize = 8;

#[derive(Default)]
struct RhythmState {
    last: Option<Tick>,
    /// The last pauses between two hits (ticks).
    pauses: VecDeque<Tick>,
    row: VecDeque<Tick>,
}

#[derive(Debug, Default)]
struct TriggerBot {
    i_rhythm: i32,
    i_row: i32,
    equal: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "triggerbot",
        "TriggerBot",
        CheckCategory::Combat,
        "Hits in the rhythm of a machine",
        "Software hits by itself whenever somebody is under the crosshair and the weapon has recovered, so that the pause between two hits is the same to the tick, every time. Vigil compares these pauses. A good player hits about as soon as the weapon is ready, but never equally soon every time.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 180.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(TriggerBot::default()))
}

impl CheckImpl for TriggerBot {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(RhythmState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Arm swings", "Held items"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_rhythm = r.indicator(
            "rhythm",
            "Equal pauses between hits",
            "The pause between two hits is the same to the tick, again and again.",
            1.6,
        );
        self.i_row = r.indicator(
            "row",
            "Never sooner, never later",
            "In a long row of hits every pause is as long as the others, a tick more or less.",
            1.6,
        );
        self.equal = r.float(
            "minEqual",
            "Equal pauses",
            10.0,
            range(9.0, 12.0, 1.0, 0, "hits"),
            "How many of the last 12 pauses between two hits must have been equally long to the tick.",
        );
        r.preset(self.equal, 11.0, 10.0, 9.0);
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<RhythmState>(s);
        if !t.swing_started() || ctx.combat() != Combat::Modern {
            return;
        }
        let now = ctx.tick();
        let held = t.cur().held_item;
        let armed = mc::is_sword(held) || held == AXE || held == MACE;
        let me = t.cur().pos;
        let close = |v: &PlayerTrack| {
            let you = v.cur().pos;
            v.entity_id() != t.entity_id() && (0..3).map(|i| (you[i] - me[i]).powi(2)).sum::<f64>() < CLOSE * CLOSE
        };
        if !armed || !ctx.everybody().any(close) {
            st.last = None;
            return;
        }
        let Some(before) = st.last.replace(now) else { return };
        let pause = now - before;
        if !PAUSES.contains(&pause) {
            return;
        }
        self.row(ctx, t, &mut st.row, pause);
        st.pauses.push_back(pause);
        while st.pauses.len() > TOLD {
            st.pauses.pop_front();
        }
        let (such, all) = (st.pauses.iter().filter(|p| **p == pause).count() as i32, st.pauses.len() as i32);
        let wanted = ctx.config().value(self.equal);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "%d ticks after the last hit; so at %d of the last %d (limit %.0f)",
                    pause as i32,
                    such,
                    all,
                    wanted
                ),
            );
        }
        let likely = chance_of(such, all, EQUAL_BY_HAND);
        if st.pauses.len() < TOLD || f64::from(such) < wanted || likely > UNLIKELY {
            return;
        }
        st.pauses.drain(..ANEW);
        ctx.emit(
            t,
            self.i_rhythm,
            if likely <= UNLIKELY / 10.0 { 1.0 } else { 0.85 },
            fmt!("Hit every %d ms, %d times of %d", pause as i32 * 50, such, all),
            fmt!(
                "%d of the last %d pauses between two hits were equally long to the tick. A practised hand is about as fast, but never equally fast every time.",
                such,
                all
            ),
            vec![V::plain("Pause", pause as f64 * 50.0, "ms"), V::limited("Hits like this", f64::from(such), "", f64::from(all))],
            none(),
        );
    }
}

impl TriggerBot {
    fn row(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, row: &mut VecDeque<Tick>, pause: Tick) {
        row.push_back(pause);
        while row.len() > ROW {
            row.pop_front();
        }
        if row.len() < ROW {
            return;
        }
        let near = |middle: Tick| row.iter().filter(|p| (*p - middle).abs() <= 1).count() as i32;
        let (such, middle) = PAUSES.map(|m| (near(m), m)).max().unwrap_or_default();
        if chance_of(such, ROW as i32, NEAR_BY_HAND) > UNLIKELY {
            return;
        }
        row.drain(..ROW_ANEW);
        ctx.emit(
            t,
            self.i_row,
            0.85,
            fmt!("Hit %d times in a row after %d ms, a tick more or less", such, middle as i32 * 50),
            fmt!(
                "%d of the last %d pauses between two hits were no more than 50 ms shorter or longer than usual. Hands are now and then early, late, or beside.",
                such,
                ROW as i32
            ),
            vec![V::plain("Pause", middle as f64 * 50.0, "ms"), V::limited("Hits like this", f64::from(such), "", ROW as f64)],
            none(),
        );
    }
}

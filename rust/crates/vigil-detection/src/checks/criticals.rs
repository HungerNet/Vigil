//! Critical hits of somebody who neither jumped nor fell. Only from 1.21.11 on, whose reader says around whom the marks of one fly
//! ([`crate::body::Body::critical`]).

use super::prelude::*;

/// A jump or a fall that made a hit critical is seen from so many ticks before it to so many after it: what the server says of others comes
/// every second tick.
const BEFORE: Tick = 10;
const AFTER: Tick = 6;
/// The marks come with the hit, or a tick beside it.
const LATELY: Tick = 2;
/// Somebody so near to the victim (blocks) may have landed the critical hit instead: one that falls together with another's says no name.
const NEAR: f64 = 8.0;

#[derive(Default)]
struct CriticalState {
    /// Hits whose surroundings are not known yet: when, and whom.
    waiting: VecDeque<(Tick, i32)>,
}

#[derive(Debug, Default)]
struct Criticals {
    i_flat: i32,
    height: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "criticals",
        "Criticals",
        CheckCategory::Combat,
        "Critical hits without jumping or falling",
        "A hit is only critical while the attacker falls. Software tells the server of a tiny hop that nobody makes, so that every hit counts as one. The server says who was hit critically; Vigil looks whether the attacker left the ground.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(Criticals::default()))
}

/// How much somebody's height changed around a hit; none when too little of that was seen.
fn rise(t: &PlayerTrack, hit: Tick) -> Option<f64> {
    let seen = |tick: Tick| t.exactly_at(tick).map(|k| t.back(k).pos[1]);
    let all: Vec<Option<f64>> = (hit - BEFORE..=hit + AFTER).map(seen).collect();
    if all.windows(2).any(|two| two == [None, None]) {
        return None;
    }
    let heights = || all.iter().flatten().copied();
    Some(heights().fold(f64::MIN, f64::max) - heights().fold(f64::MAX, f64::min))
}

/// Whether the marks of a critical hit began to fly around somebody with this hit.
fn was_critical(victim: &PlayerTrack, hit: Tick) -> bool {
    let marked = |tick: Tick| victim.exactly_at(tick).map(|k| victim.body(k).critical);
    marked(hit - LATELY) == Some(false) && (hit - LATELY + 1..=hit + LATELY).any(|tick| marked(tick) == Some(true))
}

impl CheckImpl for Criticals {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(CriticalState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Server positions", "Hurt animations"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_flat = r.indicator(
            "flat",
            "Without leaving the ground",
            "Landed a critical hit while their height did not change at all.",
            1.0,
        );
        self.height = r.float(
            "height",
            "Height that counts as a fall",
            0.02,
            range(0.01, 0.07, 0.01, 2, "blocks"),
            "Whoever's height changed by more than this around the hit may have fallen. The shortest fall that makes a hit critical is 0.08 blocks.",
        );
        r.preset(self.height, 0.01, 0.02, 0.05);
    }

    fn on_combat(
        &self,
        _ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        _attacker: &PlayerTrack,
        _victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        if ev.candidates == 1 {
            state::<CriticalState>(s).waiting.push_back((ev.tick, ev.victim));
        }
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<CriticalState>(s);
        let Some(&(hit, victim)) = st.waiting.front() else { return };
        if ctx.tick() - hit < AFTER {
            return;
        }
        st.waiting.pop_front();
        let Some(victim) = ctx.track(victim).filter(|v| was_critical(v, hit)) else { return };
        let ex = ctx.exemptions(t);
        let low = ctx.tick() - t.last_ceiling_tick() <= BEFORE + AFTER;
        if low || ex.teleport || ex.fresh || ex.dead || ex.stall || ex.riding || ex.liquid || ex.climbing || ex.web {
            return;
        }
        let Some(rise) = rise(t, hit) else { return };
        let limit = ctx.config().value(self.height);
        let flat = rise < limit;
        let usual = ctx.criticals_from_the_ground(t, flat);
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("a critical hit, height changed by %.3f blocks (limit %.2f)", rise, limit));
        }
        let place = pos(victim.cur());
        let another = |o: &PlayerTrack| {
            ![t.entity_id(), victim.entity_id()].contains(&o.entity_id())
                && !o.is_empty()
                && (pos(o.cur()) - place).horizontal_length() <= NEAR
                && self::rise(o, hit).is_none_or(|r| r >= limit)
        };
        if !flat || usual || ctx.everybody().any(another) {
            return;
        }
        ctx.emit(
            t,
            self.i_flat,
            0.9,
            fmt!("Hit %s critically without leaving the ground", victim.name()),
            fmt!(
                "A hit is only critical while the attacker falls. From %d ms before it until %d ms after it their height changed by %.3f blocks.",
                BEFORE as i32 * 50,
                AFTER as i32 * 50,
                rise
            ),
            vec![V::limited("Change of height", rise, "blocks", limit)],
            victim.name().to_vec(),
        );
    }
}

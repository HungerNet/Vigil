//! The mace is in the hand only for the hit. Only from 1.21.11 on: 1.8.9 has no mace.

use super::prelude::*;
use crate::body::{AXE, MACE};

/// So long after a hit it is known when the mace left the hand.
const SETTLED: Tick = 6;
/// The hand and the hit may be told a little apart.
const BESIDE: Tick = 2;
/// Nobody is asked how much longer than this it was there (ticks).
const LONG: i32 = 12;
/// Hits that are remembered.
const REMEMBERED: usize = 6;
/// A shield that was up for so long before the hit was not just being raised.
const GUARDED: Tick = 6;
/// So many ticks a blow after the blocked one hurts without the news of a hit.
const PROTECTED: Tick = 10;
/// Farther than this nobody's axe reaches (blocks, from middle to middle).
const NEAR: f64 = 6.0;
/// A mace that hits so soon after the shield went down was not taken by hand.
const AT_ONCE: Tick = 1;

#[derive(Default)]
struct MaceState {
    /// Hits with a mace whose surroundings are not known yet.
    waiting: VecDeque<Tick>,
    /// How long the mace was in the hand around the last hits (ticks).
    shown: VecDeque<i32>,
    /// How long after the axe took the shield down the mace hit (ticks).
    after_axe: VecDeque<Tick>,
}

#[derive(Debug, Default)]
struct AutoMace {
    i_swap: i32,
    i_stun: i32,
    longest: ParamId,
    share: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "automace",
        "AutoMace",
        CheckCategory::Combat,
        "The mace is in the hand only for the hit",
        "A mace hits hardest after a fall, and is slow otherwise. Software fights with another weapon, takes the mace at the very moment of the hit, and is back at once. The server says when somebody was hit with a mace; Vigil looks how long it was in the attacker's hand.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(AutoMace::default()))
}

/// How many ticks the mace was in the hand around the hit; none when not every tick there was seen.
fn shown(t: &PlayerTrack, hit: Tick) -> Option<i32> {
    let held = |tick: Tick| t.exactly_at(tick).map(|k| t.back(k).held_item == MACE);
    let near = (hit - BESIDE..=hit + BESIDE).map(held).collect::<Option<Vec<bool>>>()?;
    let Some(first) = near.iter().position(|mace| *mace) else { return Some(0) };
    let first = hit - BESIDE + first as Tick;
    // (A tick that was not seen counts as one with it.)
    let more = |way: Tick| (1..=Tick::from(LONG)).take_while(|n| held(first + way * n).unwrap_or(true)).count() as i32;
    Some(1 + more(-1) + more(1))
}

/// How long after `down`, the first tick without the shield, the mace of the one whose axe took it down hurt the victim. None when there was no
/// shield against this attacker, when it was not their axe, when nothing followed, or when the ticks from there to the hit were not all seen.
///
/// The game tells nobody of that hit: the blocked one begins the victim's half second of protection, in which a harder blow hurts without the
/// news of a hit. What everybody sees is the shield, what is in the hands, and the victim's health.
fn after_axe(attacker: &PlayerTrack, victim: &PlayerTrack, down: Tick) -> Option<Tick> {
    let seen = |t: &PlayerTrack, tick: Tick| t.exactly_at(tick);
    let up = |tick: Tick| seen(victim, tick).map(|k| victim.back(k).blocking);
    // (On a slow computer not every tick is seen. None of those before may show them without it.)
    let guarded = up(down - 1) == Some(true) && (down - GUARDED..down).all(|tick| up(tick) != Some(false));
    if up(down) != Some(false) || !guarded {
        return None;
    }
    let holds = |what: i32, tick: Tick| seen(attacker, tick).is_some_and(|k| attacker.back(k).held_item == what);
    if !(down - 1..=down).any(|tick| holds(AXE, tick)) {
        return None;
    }
    let (from, to) = (victim.back(seen(victim, down - 1)?), attacker.back(seen(attacker, down - 1)?));
    let (dx, dz) = (to.pos[0] - from.pos[0], to.pos[2] - from.pos[2]);
    let (away, yaw) = (dx.hypot(dz), f64::from(from.yaw).to_radians());
    // A shield covers what is in front. (Sixty degrees to each side, of ninety: turns are seen late.)
    if away > NEAR || -yaw.sin() * dx + yaw.cos() * dz < 0.5 * away {
        return None;
    }
    let health = |tick: Tick| seen(victim, tick).map(|k| victim.back(k).health).filter(|h| *h >= 0.0);
    for after in 0..PROTECTED {
        let tick = down + after;
        if health(tick)? < health(tick - 1)? {
            return (tick - 1..=tick + 2).any(|tick| holds(MACE, tick)).then_some(after);
        }
    }
    None
}

impl CheckImpl for AutoMace {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(MaceState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }
    fn requirements(&self) -> Vec<&'static str> {
        vec!["Held items", "Hurt animations"]
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_swap = r.indicator(
            "swap",
            "Mace only for the hit",
            "Again and again somebody was hit with a mace that its owner held for no longer than the hit.",
            1.0,
        );
        self.i_stun = r.indicator(
            "stun",
            "Mace right after the axe",
            "Again and again an axe took somebody's shield down, and the mace hit within the same moment.",
            1.0,
        );
        self.longest = r.int(
            "maxTicks",
            "Time in the hand",
            1,
            range(0.0, 4.0, 1.0, 0, "ticks"),
            "A mace that was in the hand for no longer than this around the hit was not put there by hand.",
        );
        r.warn(self.longest, "Practiced players change to the mace and back within a fifth of a second.", |s| {
            s.value > 2.0
        });
        r.preset(self.longest, 0.0, 1.0, 2.0);
        self.share = r.float_in(
            "share",
            "Share of hits",
            0.75,
            range(0.5, 1.0, 0.05, 2, ""),
            "How many of the last hits with a mace, or attacks on a shield, must have been like that. A slow connection can bring two changes at once, but not every time.",
            "Detection",
            true,
        );
    }

    fn on_combat(
        &self,
        _ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        _attacker: &PlayerTrack,
        _victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        if ev.smash {
            state::<MaceState>(s).waiting.push_back(ev.tick);
        }
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        self.on_shields(ctx, t, s);
        let st = state::<MaceState>(s);
        let Some(&hit) = st.waiting.front() else { return };
        if ctx.tick() - hit < SETTLED + Tick::from(LONG) {
            return;
        }
        st.waiting.pop_front();
        let Some(shown) = shown(t, hit) else { return };
        let limit = ctx.config().i(self.longest);
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("a mace in the hand for %d ticks around a hit (limit %d)", shown, limit));
        }
        st.shown.push_back(shown);
        while st.shown.len() > REMEMBERED {
            st.shown.pop_front();
        }
        let short = st.shown.iter().filter(|n| **n <= limit).count() as i32;
        let all = st.shown.len() as i32;
        let share = f64::from(short) / f64::from(all);
        if shown > limit || all < 3 || share < ctx.config().value(self.share) {
            return;
        }
        let summary = if shown == 0 {
            text("Hit with a mace that nobody saw in their hand")
        } else {
            fmt!("Held the mace for %d ms around a hit", shown * 50)
        };
        ctx.emit(
            t,
            self.i_swap,
            if shown == 0 { 1.0 } else { 0.75 },
            summary,
            fmt!(
                "At %d of the last %d hits with a mace it was in the hand for %d ms at most. To take it, hit and change back by hand takes longer.",
                short,
                all,
                limit * 50
            ),
            vec![
                V::limited("Time in the hand", f64::from(shown) * 50.0, "ms", f64::from(limit) * 50.0),
                V::limited("Hits like this", share * 100.0, "%", ctx.config().value(self.share) * 100.0),
            ],
            none(),
        );
    }
}

impl AutoMace {
    fn on_shields(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        // (Everything around that tick has to be seen.)
        let down = ctx.tick() - PROTECTED - 2;
        let had_axe = (down - 1..=down).any(|n| t.exactly_at(n).is_some_and(|k| t.back(k).held_item == AXE));
        if !had_axe {
            return;
        }
        let mut others = ctx.everybody().filter(|v| v.entity_id() != t.entity_id());
        let Some(after) = others.find_map(|victim| after_axe(t, victim, down)) else { return };
        let st = state::<MaceState>(s);
        st.after_axe.push_back(after);
        while st.after_axe.len() > REMEMBERED {
            st.after_axe.pop_front();
        }
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!("a mace hurt %d ticks after an axe on the shield (limit %d)", after as i32, AT_ONCE as i32),
            );
        }
        let at_once = st.after_axe.iter().filter(|n| **n <= AT_ONCE).count() as i32;
        let all = st.after_axe.len() as i32;
        let share = f64::from(at_once) / f64::from(all);
        if after > AT_ONCE || all < 3 || share < ctx.config().value(self.share) {
            return;
        }
        ctx.emit(
            t,
            self.i_stun,
            0.85,
            fmt!("Hit with a mace %d ms after their axe took the shield down", after as i32 * 50),
            fmt!(
                "At %d of the last %d such attacks the mace came within %d ms. To change from the axe to the mace and hit by hand takes longer.",
                at_once,
                all,
                AT_ONCE as i32 * 50
            ),
            vec![
                V::limited("After the axe", after as f64 * 50.0, "ms", AT_ONCE as f64 * 50.0),
                V::limited("Attacks like this", share * 100.0, "%", ctx.config().value(self.share) * 100.0),
            ],
            none(),
        );
    }
}

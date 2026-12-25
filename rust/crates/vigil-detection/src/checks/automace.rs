//! Software that hits with a mace: the view jumps onto the target right before the blow, the mace follows the axe within the same tick, or the
//! spear of a lunge is in the hand for equally long each time. How long the mace is in the hand says nothing: to take it only for the hit is
//! a good way to fight by hand. Only from 1.21.11 on: 1.8.9 has no mace.

use super::latency::chance_of;
use super::prelude::*;
use crate::body::{AXE, MACE, SPEAR};

/// Of so many smashes it is remembered whether the view jumped, and of so many shields how soon the mace followed.
const SMASHES: usize = 24;
const REMEMBERED: usize = 6;
/// The view of so many ticks before a smash is looked at, and of so many after it: turns are told of late,
/// every other tick and after the hit.
const BEFORE: Tick = 4;
const AFTER: Tick = 3;
/// Closer than this (blocks) a small step changes the angle by as much as a turn does.
const TOO_NEAR: f64 = 2.0;
/// Such a jump ends on the target, or this close beside it (degrees).
const ON_IT: f64 = 4.0;
/// So often a person's view jumps like that before a smash, at the most, and so unlikely it must be that all of theirs were by hand.
/// (A person who plays well: at 0 of 18 smashes. The same person with Vape v4: at 14 of 39.)
const JUMPS_BY_HAND: f64 = 0.1;
const JUMPS_NOT_BY_HAND: f64 = 1e-2;
const JUMPS: i32 = 4;
/// A shield that was up for so long before the hit stood between them.
const GUARDED: Tick = 2;
/// So many ticks a blow after the blocked one hurts without the news of a hit.
const PROTECTED: Tick = 10;
/// Farther than this nobody's axe reaches (blocks, from middle to middle).
const NEAR: f64 = 6.0;
/// A mace that hits so soon after the shield went down was not taken by hand.
const AT_ONCE: Tick = 1;
/// Somebody who keeps the spear for longer than this (ticks) fights with it.
const KEPT: Tick = 20;
/// A spear that is in the hand for longer than this around a lunge may be there by hand, however evenly (ticks).
const LUNGE: i32 = 4;
/// Changes of the hand that are told of, and how many of them the next word needs anew.
const TOLD: usize = 12;
const ANEW: usize = 4;
/// Software takes equally long each time, to the tick. Of at least so many changes a person has so many alike by chance (Vape v4: 56 of 66, a
/// practiced player: 5 of 32); if it is less likely than this, no hand did it.
const TO_COMPARE: usize = 8;
const ALIKE_BY_CHANCE: f64 = 0.45;
const UNLIKELY: f64 = 3e-3;
/// So often a person hits with the mace right after the axe, at the most, and so unlikely it must be that all of theirs were by hand.
const AT_ONCE_BY_HAND: f64 = 0.15;
const NOT_BY_HAND: f64 = 5e-3;

#[derive(Default)]
struct MaceState {
    /// Whether the view jumped onto the target before each of the last smashes.
    jumps: VecDeque<bool>,
    /// How long after the axe took the shield down the mace hit (ticks).
    after_axe: VecDeque<Tick>,
    /// Since when a spear is in the hand, and whether the hand swung with it.
    spear: Option<(Tick, bool)>,
    /// How long it was there, the last times (ticks).
    lunges: VecDeque<i32>,
}

#[derive(Debug, Default)]
struct AutoMace {
    i_jump: i32,
    i_stun: i32,
    i_lunge: i32,
    jump: ParamId,
    share: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "automace",
        "AutoMace",
        CheckCategory::Combat,
        "The view snaps onto whoever the mace hits",
        "A mace hits hardest after a long fall, and for that everything has to be right in one moment. Software turns the view onto the target in one jump when it is in reach. Vigil looks at the last moments before each such hit: whoever falls onto somebody by hand has them in view on the way down and follows them in small steps. How long the mace is in the hand does not count: to take it only for the hit is a good way to fight.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 120.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(AutoMace::default()))
}

/// The angle (degrees) between where somebody looks and the nearest part of a box; the real one, as steeply as they may look down.
fn beside(eye: &Vec3, yaw: f32, pitch: f32, b: &BoxAabb) -> f64 {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let view = Vec3::new(-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos());
    let mut best = -1.0f64;
    let part = |low: f64, high: f64, n: i32, of: i32| low + (high - low) * f64::from(n) / f64::from(of);
    for (i, j, k) in (0..=4).flat_map(|i| (0..=8).flat_map(move |j| (0..=4).map(move |k| (i, j, k)))) {
        let at = Vec3::new(part(b.min.x, b.max.x, i, 4), part(b.min.y, b.max.y, j, 8), part(b.min.z, b.max.z, k, 4));
        let to = at - *eye;
        let away = (to.x * to.x + to.y * to.y + to.z * to.z).sqrt();
        if away < 1e-6 {
            return 0.0;
        }
        best = best.max((to.x * view.x + to.y * view.y + to.z * view.z) / away);
    }
    best.clamp(-1.0, 1.0).acos().to_degrees()
}

/// By how much (degrees) the largest single turn before the hit brought the view closer to the victim, if it ended on them. None when not
/// every tick there was seen.
fn jump_onto(attacker: &PlayerTrack, victim: &PlayerTrack, hit: Tick, before: Tick) -> Option<f64> {
    let mut best = 0.0f64;
    for tick in hit - before..=hit + AFTER {
        let (to, from) = (attacker.exactly_at(tick)?, attacker.exactly_at(tick - 1)?);
        let v = victim.exactly_at(tick)?;
        let (now, was) = (attacker.back(to), attacker.back(from));
        if now.yaw == was.yaw && now.pitch == was.pitch {
            continue;
        }
        let eye = pos(now) + Vec3::new(0.0, attacker.body(to).eye, 0.0);
        let target = BoxAabb::player(&pos(victim.back(v)), &victim.body(v), 0.0);
        let middle = target.center() - eye;
        if middle.x.hypot(middle.y).hypot(middle.z) < TOO_NEAR {
            continue;
        }
        let (new, old) = (beside(&eye, now.yaw, now.pitch, &target), beside(&eye, was.yaw, was.pitch, &target));
        if new <= ON_IT {
            best = best.max(old - new);
        }
    }
    Some(best)
}

/// Whether nearly all of the last changes lasted equally long, to the tick.
pub(super) fn all_alike(held: &VecDeque<i32>) -> bool {
    let most = held.iter().map(|x| held.iter().filter(|y| *y == x).count()).max().unwrap_or(0);
    held.len() >= TO_COMPARE && chance_of(most as i32, held.len() as i32, ALIKE_BY_CHANCE) <= UNLIKELY
}

/// Whether `down` is the first tick without the shield, which was up against this attacker's axe.
pub(super) fn shield_down(attacker: &PlayerTrack, victim: &PlayerTrack, down: Tick) -> bool {
    took_down(attacker, victim, down).is_some()
}

/// How long after `down`, the first tick without the shield, the mace of the one whose axe took it down hurt the victim. None when there was no
/// shield against this attacker, when it was not their axe, when nothing followed, or when the ticks from there to the hit were not all seen.
///
/// The game tells nobody of that hit: the blocked one begins the victim's half second of protection, in which a harder blow hurts without the
/// news of a hit. What everybody sees is the shield, what is in the hands, and the victim's health.
fn after_axe(attacker: &PlayerTrack, victim: &PlayerTrack, down: Tick) -> Option<Tick> {
    took_down(attacker, victim, down)?;
    let seen = |t: &PlayerTrack, tick: Tick| t.exactly_at(tick);
    let holds = |what: i32, tick: Tick| seen(attacker, tick).is_some_and(|k| attacker.back(k).held_item == what);
    let health = |tick: Tick| seen(victim, tick).map(|k| victim.back(k).health).filter(|h| *h >= 0.0);
    for after in 0..PROTECTED {
        let tick = down + after;
        if health(tick)? < health(tick - 1)? {
            return (tick - 1..=tick + 2).any(|tick| holds(MACE, tick)).then_some(after);
        }
    }
    None
}

fn took_down(attacker: &PlayerTrack, victim: &PlayerTrack, down: Tick) -> Option<()> {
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
    (away <= NEAR && -yaw.sin() * dx + yaw.cos() * dz >= 0.5 * away).then_some(())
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
        self.i_jump = r.indicator(
            "jump",
            "Snaps onto the target",
            "Again and again the view jumped onto somebody in the last moment before the mace hit them.",
            1.8,
        );
        self.i_stun = r.indicator(
            "stun",
            "Mace right after the axe",
            "Again and again an axe took somebody's shield down, and the mace hit within the same moment.",
            2.2,
        );
        self.i_lunge = r.indicator(
            "lunge",
            "Spear always for equally long",
            "The spear of a lunge is in the hand for the same few ticks, again and again.",
            1.4,
        );
        self.jump = r.float(
            "minJump",
            "Jump of the view",
            8.0,
            range(5.0, 30.0, 0.5, 1, "\u{b0}"),
            "How much closer to the target one single turn must bring the view to count as a jump.",
        );
        r.warn(self.jump, "Quick hands make smaller corrections as well.", |s| s.value < 7.0);
        r.preset(self.jump, 12.0, 8.0, 7.0);
        self.share = r.float_in(
            "share",
            "Share of hits",
            0.75,
            range(0.5, 1.0, 0.05, 2, ""),
            "How many of the last attacks on a shield must have been like that. A slow connection can bring two changes at once, but not every time.",
            "Detection",
            true,
        );
    }

    fn on_combat(
        &self,
        ctx: &mut Ctx<'_>,
        ev: &CombatEvent,
        attacker: &PlayerTrack,
        victim: &PlayerTrack,
        s: &mut dyn Any,
    ) {
        if !ev.smash || ev.candidates != 1 {
            return;
        }
        // (Of one's own hits the server tells as much later as the connection takes.)
        let later = if attacker.cur().is_local { Tick::from(attacker.cur().ping_ms.clamp(0, 500) / 50) } else { 0 };
        let Some(jump) = jump_onto(attacker, victim, ev.tick, BEFORE + later) else { return };
        let wanted = ctx.config().value(self.jump);
        if ctx.debug_enabled() {
            ctx.debug(
                attacker,
                fmt!("the view came %.1f degrees closer in one turn before a smash (limit %.1f)", jump, wanted),
            );
        }
        let st = state::<MaceState>(s);
        st.jumps.push_back(jump >= wanted);
        while st.jumps.len() > SMASHES {
            st.jumps.pop_front();
        }
        let (jumps, all) = (st.jumps.iter().filter(|j| **j).count() as i32, st.jumps.len() as i32);
        let likely = chance_of(jumps, all, JUMPS_BY_HAND);
        if jump < wanted || jumps < JUMPS || likely > JUMPS_NOT_BY_HAND {
            return;
        }
        ctx.emit(
            attacker,
            self.i_jump,
            if likely <= JUMPS_NOT_BY_HAND / 100.0 {
                1.0
            } else if likely <= JUMPS_NOT_BY_HAND / 10.0 {
                0.85
            } else {
                0.65
            },
            fmt!("View jumped %.0f\u{b0} onto the target right before the mace hit", jump),
            fmt!(
                "At %d of the last %d hits with a mace the view came onto the target in one jump. By hand the target is in view on the way down, and the view follows in small steps.",
                jumps,
                all
            ),
            vec![
                V::limited("Jump", jump, "\u{b0}", wanted),
                V::limited("Hits like this", f64::from(jumps), "", f64::from(all)),
            ],
            victim.name().to_vec(),
        );
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        self.on_shields(ctx, t, s);
        self.on_spear(ctx, t, s);
    }
}

impl AutoMace {
    /// A spear that is taken for a lunge. To do that quickly is a good way to move; to do it for equally long to the tick, every time, is not
    /// what a hand does. (Of a lunge the game tells nobody but by the hand.)
    fn on_spear(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<MaceState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 || t.cur().is_local {
            st.spear = None;
            return;
        }
        let (was, is, swings) = (t.back(1).held_item, t.cur().held_item, t.cur().swing_in_progress);
        if let Some((_, swung)) = &mut st.spear {
            *swung |= swings;
        }
        if was == is {
            return;
        }
        if is == SPEAR {
            st.spear = Some((now, swings));
            return;
        }
        let Some((since, swung)) = st.spear.take() else { return };
        if !swung || now - since > KEPT {
            return;
        }
        let lasted = (now - since) as i32;
        st.lunges.push_back(lasted);
        while st.lunges.len() > TOLD {
            st.lunges.pop_front();
        }
        if ctx.debug_enabled() {
            ctx.debug(t, fmt!("a spear in the hand for %d ticks", lasted));
        }
        let such = st.lunges.iter().filter(|n| **n == lasted).count() as i32;
        if lasted > LUNGE || !all_alike(&st.lunges) || such * 2 < st.lunges.len() as i32 {
            return;
        }
        let all = st.lunges.len() as i32;
        st.lunges.drain(..ANEW);
        ctx.emit(
            t,
            self.i_lunge,
            0.8,
            fmt!("Spear in the hand for exactly %d ms, again and again", lasted * 50),
            fmt!(
                "At %d of the last %d lunges the spear was in the hand for exactly as long. A quick hand is quick, but never equally quick every time.",
                such,
                all
            ),
            vec![V::plain("Time in the hand", f64::from(lasted) * 50.0, "ms"), V::limited("Lunges like this", f64::from(such), "", f64::from(all))],
            none(),
        );
    }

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
        let likely = chance_of(at_once, all, AT_ONCE_BY_HAND);
        if after > AT_ONCE || all < 3 || share < ctx.config().value(self.share) || likely > NOT_BY_HAND {
            return;
        }
        ctx.emit(
            t,
            self.i_stun,
            if likely <= NOT_BY_HAND / 50.0 {
                1.0
            } else if likely <= NOT_BY_HAND / 5.0 {
                0.85
            } else {
                0.6
            },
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

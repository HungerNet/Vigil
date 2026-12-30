//! Software that hits with a mace: the view jumps onto the target right before the blow, or the mace follows the axe within the same tick, or
//! the mace is in the hand for equally long every time. How short that is says nothing: to take it only for the hit is a good way to fight by hand.
//! Only from 1.21.11 on: 1.8.9 has no mace.

use super::latency::chance_of;
use super::prelude::*;
use crate::body::{AXE, MACE};

/// Of so many smashes it is remembered whether the view jumped, and of so many shields how soon the mace followed.
const SMASHES: usize = 24;
const REMEMBERED: usize = 6;
/// The view of so many ticks before a smash is looked at, and of so many after it: turns are told of late,
/// every other tick and after the hit.
const BEFORE: Tick = 4;
const AFTER: Tick = 3;
/// On a server that does not tell one's own ping it is not known how late the news of one's own hits come. Then the view is looked at from so many
/// ticks before the mace was taken, if that was not longer ago than the second (ticks).
const BEFORE_MACE: Tick = 3;
const MACE_WAS_TAKEN: Tick = 12;
/// Closer than this (blocks) a small step changes the angle by as much as a turn does.
const TOO_NEAR: f64 = 2.0;
/// Such a jump ends on the target, or this close beside it (degrees).
const ON_IT: f64 = 4.0;
/// So often a person's view jumps like that before a smash, at the most, and so unlikely it must be that all of theirs were by hand.
/// (A person who plays well: at 0 of 18 smashes. The same person with a cheat client: at 14 of 39.)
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
/// So often a person hits with the mace right after the axe, at the most, and so unlikely it must be that all of theirs were by hand.
const AT_ONCE_BY_HAND: f64 = 0.15;
const NOT_BY_HAND: f64 = 5e-3;
/// So many times that the mace was in the hand are remembered, and so many of them the next word needs anew.
const TIMES: usize = 24;
const ANEW: usize = 2;
/// Somebody who keeps the mace for longer than the first (ticks) fights with it; for longer than the second it is there by hand, however evenly.
const KEPT: Tick = 20;
const EVEN: i32 = 4;
/// How unlikely it must be that a hand was so even. (By hand, with every trick: 11 of 54 alike. The same person with a cheat client: 65 of 73, and 86 of
/// 90 in their own hand.)
const EVEN_BY_CHANCE: f64 = 3e-3;

/// How often a quick hand that aims at so many ticks gets exactly them, at the most: the fewer, the less a tick shows of how uneven it is.
fn alike_by_hand(ticks: i32) -> f64 {
    match ticks {
        ..=1 => 0.8,
        2 => 0.7,
        3 => 0.55,
        _ => 0.45,
    }
}

#[derive(Default)]
struct MaceState {
    /// Whether the view jumped onto the target before each of the last smashes.
    jumps: VecDeque<bool>,
    /// How long after the axe took the shield down the mace hit (ticks).
    after_axe: VecDeque<Tick>,
    /// Since when the mace is in the hand, and whether the hand swung with it.
    mace: Option<(Tick, bool)>,
    /// How long it was there, the last times (ticks).
    times: VecDeque<i32>,
    /// How many of them were there since the last word about them.
    anew: usize,
}

#[derive(Debug, Default)]
struct AutoMace {
    i_jump: i32,
    i_stun: i32,
    i_even: i32,
    jump: ParamId,
    share: ParamId,
    even: ParamId,
}

pub fn make() -> Check {
    let mut b = CheckBase::new(
        "automace",
        "AutoMace",
        CheckCategory::Combat,
        "The view snaps onto whoever the mace hits",
        "A mace hits hardest after a long fall, and for that everything has to be right in one moment. Software turns the view onto the target in one jump when it is in reach. Vigil looks at the last moments before each such hit: whoever falls onto somebody by hand has them in view on the way down and follows them in small steps. How short the mace is in the hand does not count: to take it only for the hit is a good way to fight. But a hand never needs exactly as long every time.",
    );
    b.def_alert = 75.0;
    b.def_half_life = 240.0;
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

/// How long before the news of a hit to begin looking, where nobody knows how late they come: a little before the mace of that hit was taken.
fn since_the_mace(attacker: &PlayerTrack, hit: Tick) -> Tick {
    let has = |ago: Tick| attacker.exactly_at(hit - ago).is_some_and(|k| attacker.back(k).held_item == MACE);
    let Some(last) = (0..=MACE_WAS_TAKEN).find(|&ago| has(ago)) else { return BEFORE };
    match (last..=MACE_WAS_TAKEN).find(|&ago| !has(ago)) {
        Some(without) => BEFORE.max(without - 1 + BEFORE_MACE),
        None => BEFORE,
    }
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
    fn remembers(&self, s: &mut dyn Any) -> bool {
        state::<MaceState>(s).mace = None;
        true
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
        self.i_even = r.indicator(
            "even",
            "Mace always for equally long",
            "The mace is taken, hits, and is put away after exactly the same few ticks, again and again.",
            2.4,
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
        self.even = r.float(
            "minEven",
            "Equal times",
            8.0,
            range(8.0, 20.0, 1.0, 0, "times"),
            "At how many of the last 24 times the mace must have been in the hand for exactly as long.",
        );
        r.preset(self.even, 12.0, 8.0, 8.0);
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
        let unknown = attacker.cur().is_local && attacker.cur().ping_ms < 0;
        let before = if unknown { since_the_mace(attacker, ev.tick) } else { BEFORE + later };
        let Some(jump) = jump_onto(attacker, victim, ev.tick, before) else { return };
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
        self.on_times(ctx, t, s);
        self.on_shields(ctx, t, s);
    }
}

impl AutoMace {
    /// As LungeSwap does with a spear.
    fn on_times(&self, ctx: &mut Ctx<'_>, t: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<MaceState>(s);
        let now = ctx.tick();
        if !t.has(1) || t.tick_at(1) != now - 1 {
            st.mace = None;
            return;
        }
        let (was, is, swings) = (t.back(1).held_item, t.cur().held_item, t.cur().swing_in_progress);
        // (One's own swing is seen the tick after.)
        if let Some((_, swung)) = &mut st.mace {
            *swung |= swings;
        }
        if was == is {
            return;
        }
        if is == MACE {
            st.mace = Some((now, swings));
            return;
        }
        let Some((since, swung)) = st.mace.take() else { return };
        if !swung || now - since > KEPT {
            return;
        }
        let lasted = (now - since) as i32;
        st.times.push_back(lasted);
        st.anew += 1;
        while st.times.len() > TIMES {
            st.times.pop_front();
        }
        let (such, all) = (st.times.iter().filter(|n| **n == lasted).count() as i32, st.times.len() as i32);
        let wanted = ctx.config().value(self.even);
        if ctx.debug_enabled() {
            ctx.debug(
                t,
                fmt!(
                    "a mace in the hand for %d ticks; so at %d of the last %d (limit %.0f)",
                    lasted,
                    such,
                    all,
                    wanted
                ),
            );
        }
        let likely = chance_of(such, all, alike_by_hand(lasted));
        if lasted > EVEN || st.anew < ANEW || f64::from(such) < wanted || likely > EVEN_BY_CHANCE {
            return;
        }
        st.anew = 0;
        ctx.emit(
            t,
            self.i_even,
            if likely <= EVEN_BY_CHANCE / 10.0 { 1.0 } else { 0.6 },
            fmt!("Mace in the hand for exactly %d ms, again and again", lasted * 50),
            fmt!(
                "At %d of the last %d times the mace was in the hand for exactly as long. A quick hand is quick, but never equally quick every time.",
                such,
                all
            ),
            vec![
                V::plain("Time in the hand", f64::from(lasted) * 50.0, "ms"),
                V::limited("Hits like this", f64::from(such), "", f64::from(all)),
            ],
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

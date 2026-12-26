//! Melee hit attribution.

use crate::body::HurtBy;
use crate::cpp;
use crate::rules::Game;
use crate::track::PlayerTrack;
use crate::types::{BoxAabb, Tick, Vec3, angle_outside_box, mc, pos, wrap_degrees, yaw_towards};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CombatEvent {
    pub id: u64,
    pub tick: Tick,
    pub time_ms: f64,
    pub attacker: i32,
    pub victim: i32,
    pub candidates: i32,
    /// The server said who it was; else it is worked out from the swings.
    pub said: bool,
    /// The server said that it was the blow of a mace after a fall.
    pub smash: bool,
    pub certainty: f32,
    pub reach: f64,
    pub reach_raw: f64,
    /// How far the attacker's weapon reaches.
    pub allowed: f64,
    pub aim_outside: f64,
    pub yaw_error: f64,
    pub attacker_yaw: f32,
    pub attacker_pitch: f32,
    pub attacker_eye: Vec3,
    pub victim_pos: Vec3,
    pub knockback_dir: Vec3,
    pub victim_on_ground: bool,
    pub attacker_sprinting: bool,
    pub attacker_item: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct CombatSettings {
    pub swing_window_ticks: i32,
    pub candidate_range: f64,
    pub settle_ticks: i32,
    pub compensation_ticks: i32,
    pub game: Game,
}

#[derive(Clone, Debug)]
struct Pending {
    ev: CombatEvent,
    resolve_at: Tick,
}

#[derive(Clone, Debug)]
pub struct CombatResolver {
    pending: Vec<Pending>,
    ready: Vec<CombatEvent>,
    next_id: u64,
}

impl Default for CombatResolver {
    fn default() -> Self {
        CombatResolver { pending: Vec::new(), ready: Vec::new(), next_id: 1 }
    }
}

fn find_track<'a>(tracks: &[&'a PlayerTrack], id: i32) -> Option<&'a PlayerTrack> {
    tracks.iter().copied().find(|t| t.entity_id() == id)
}

fn eye_of(t: &PlayerTrack, k: i32) -> Vec3 {
    let f = t.back(k);
    Vec3::new(f.pos[0], f.pos[1] + t.body(k).eye, f.pos[2])
}

/// Where a hit by `attacker`'s weapon still counts as one on the victim.
fn hittable(victim: &PlayerTrack, k: i32, attacker: &PlayerTrack, a: i32) -> BoxAabb {
    BoxAabb::player(&pos(victim.back(k)), &victim.body(k), attacker.body(a).margin)
}

/// How many ticks before the hit in tick `tick` the victim was last within reach of where the attacker stood when it landed; `None`: not within
/// `most` ticks, or not known.
pub fn ticks_back(attacker: &PlayerTrack, victim: &PlayerTrack, game: Game, tick: Tick, most: i32) -> Option<i32> {
    let (a, v) = (index_for_tick(attacker, game, tick), index_for_tick(victim, game, tick));
    let near = |k: i32, a: i32| {
        attacker.has(a)
            && hittable(victim, k, attacker, a).distance_to(&eye_of(attacker, a)) <= attacker.body(a).reach + ROUGH
    };
    // (Where they stood a moment before and after counts as well: positions of others come every second tick.)
    (0..=most).find(|&k| victim.has(v + k) && (cpp::max(0, a - 1)..=a + 2).any(|a| near(v + k, a)))
}

/// Positions of others are this inexact, at both ends (blocks).
const ROUGH: f64 = 0.05;

/// How far beside the one it hits a sword's sweep reaches (a block, and the width of two players).
const SWEEP: f64 = 1.7;

/// How far off the attacker's view the victim is; the smallest is who it is aimed at.
fn off_aim(attacker: &PlayerTrack, victim: &PlayerTrack) -> f64 {
    let (eye, f) = (eye_of(attacker, 0), attacker.cur());
    angle_outside_box(&eye, f64::from(f.yaw), f64::from(f.pitch), &hittable(victim, 0, attacker, 0))
}

/// The server said who hit. A sword sweeps over those who stand beside its target, and they are hurt without anybody aiming at them: then it
/// is open which one was meant, as with several attackers in 1.8.9.
fn told(attacker: &PlayerTrack, victim: &PlayerTrack, tracks: &[&PlayerTrack]) -> i32 {
    if !mc::is_sword(attacker.cur().held_item) {
        return 1;
    }
    let off = off_aim(attacker, victim);
    let place = pos(victim.cur());
    let beside = |t: &&&PlayerTrack| {
        let other = **t;
        !std::ptr::eq(other, victim)
            && !std::ptr::eq(other, attacker)
            && !other.is_empty()
            && (pos(other.cur()) - place).horizontal_length() <= SWEEP
            && off_aim(attacker, other) < off
    };
    1 + tracks.iter().filter(beside).count() as i32
}

fn index_for_tick(t: &PlayerTrack, game: Game, tick: Tick) -> i32 {
    cpp::clamp(t.back_to(game, tick), 0, cpp::max(0, t.size() - 1))
}

impl CombatResolver {
    pub fn ready(&self) -> &[CombatEvent] {
        &self.ready
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.ready.clear();
    }

    /// Once per tick after all tracks were updated; `tracks` holds every player, in the engine's order ([`crate::hashorder`]).
    pub fn update(&mut self, tick: Tick, time_ms: f64, tracks: &[&PlayerTrack], s: &CombatSettings) {
        self.ready.clear();

        // 1) New hurts become pending events with their attribution decided now.
        for &victim in tracks {
            if victim.is_empty() || !victim.hurt_started() {
                continue;
            }
            let vf = victim.cur();
            let mut best: Option<&PlayerTrack> = None;
            let mut best_angle = f64::MAX;
            let mut candidates = 0;
            let said = victim.body(0).hurt_by;
            if said == HurtBy::NoMelee {
                continue;
            }
            if let HurtBy::Melee(id) = said {
                // (The eyes of a rider are not where they would be on foot.)
                best = find_track(tracks, id)
                    .filter(|a| !std::ptr::eq(*a, victim) && !a.is_empty() && !a.cur().dead && !a.cur().riding);
                candidates = best.map_or(0, |a| told(a, victim, tracks));
            }
            for &att in tracks {
                if said != HurtBy::Unsaid {
                    break;
                }
                if std::ptr::eq(att, victim) || att.is_empty() {
                    continue;
                }
                if tick - att.last_swing_tick() > Tick::from(s.swing_window_ticks) {
                    continue;
                }
                let af = att.cur();
                if af.dead || af.riding {
                    continue;
                }
                if mc::is_ranged(af.held_item) {
                    continue;
                }
                let eye = eye_of(att, 0);
                let vbox = hittable(victim, 0, att, 0);
                if vbox.distance_to(&eye) > s.candidate_range + (att.body(0).reach - mc::VANILLA_REACH) {
                    continue;
                }
                candidates += 1;
                let angle = angle_outside_box(&eye, f64::from(af.yaw), f64::from(af.pitch), &vbox);
                let center_err = wrap_degrees(yaw_towards(&eye, &vbox.center()) - f64::from(af.yaw)).abs();
                let score = angle * 4.0 + center_err;
                if score < best_angle {
                    best_angle = score;
                    best = Some(att);
                }
            }
            let Some(best) = best else { continue };
            let id = self.next_id;
            self.next_id += 1;
            let ev = CombatEvent {
                id,
                tick,
                time_ms,
                attacker: best.entity_id(),
                victim: victim.entity_id(),
                candidates,
                said: said != HurtBy::Unsaid,
                smash: said != HurtBy::Unsaid && victim.body(0).smashed,
                certainty: if candidates == 1 { 1.0 } else { 0.45 },
                victim_on_ground: if victim.has(1) { victim.back(1).on_ground } else { vf.on_ground },
                attacker_sprinting: best.cur().sprinting,
                attacker_item: best.cur().held_item,
                ..CombatEvent::default()
            };
            self.pending.push(Pending { ev, resolve_at: tick + Tick::from(cpp::max(0, s.settle_ticks)) });
        }

        // 2) Finalize events whose settle window elapsed.
        let mut i = 0;
        while i < self.pending.len() {
            if tick >= self.pending[i].resolve_at {
                let mut p = self.pending.remove(i);
                finalize(&mut p, tracks, s);
                if p.ev.attacker >= 0 {
                    self.ready.push(p.ev);
                }
            } else {
                i += 1;
            }
        }
    }
}

/// Somebody whose connection holds things up sees the others where they were so long ago (ticks).
const BEHIND: i32 = 24;

/// How far off the victim the aim of somebody with a slow connection was at the nearest: the turns between two that arrived are not seen, so it
/// is looked at on its way from each to the next, and they see the victim where that was up to `behind` ticks ago.
fn swept(att: &PlayerTrack, vic: &PlayerTrack, turns: (i32, i32), v_hit: i32, behind: i32) -> f64 {
    let mut least = f64::MAX;
    for ka in turns.0..=cpp::min(att.size() - 2, turns.1) {
        let (to, from) = (att.back(ka), att.back(ka + 1));
        let (yaw, pitch) = (wrap_degrees(f64::from(to.yaw - from.yaw)), f64::from(to.pitch - from.pitch));
        for n in 0..STEPS {
            let part = f64::from(n) / f64::from(STEPS);
            let (yaw, pitch) = (f64::from(from.yaw) + yaw * part, f64::from(from.pitch) + pitch * part);
            for kv in cpp::max(0, v_hit - 1)..=cpp::min(vic.size() - 1, v_hit + behind) {
                for k in [ka, ka + 1] {
                    let aim = angle_outside_box(&eye_of(att, k), yaw, pitch, &hittable(vic, kv, att, k));
                    least = cpp::min(least, aim);
                }
            }
        }
    }
    least
}

/// So many turns are looked at between two.
const STEPS: i32 = 8;

/// Whose view goes where the victim was, for so many ticks, always equally late: how close on average and at the farthest (degrees), and how far it
/// must have turned meanwhile, for a view that rests fits many places.
const FOLLOWS: i32 = 8;
const CLOSE: (f64, f64) = (10.0, 20.0);
const TURNED: f64 = 12.0;

/// A connection can be slow without a pause, and the ping that the server tells comes late. Then the view follows the victim as any player's does,
/// but where that was a while ago. How far off it was at the most; none: it does not follow them.
fn follows_late(att: &PlayerTrack, vic: &PlayerTrack, a_hit: i32, v_hit: i32) -> Option<f64> {
    let error = |from: i32, late: i32| -> Option<f64> {
        let yaw = |k: i32| f64::from(att.back(from + k).yaw);
        if from < 0
            || !att.has(from + FOLLOWS - 1)
            || !vic.has(v_hit - a_hit + from + FOLLOWS - 1 + late)
            || (1..FOLLOWS).map(|k| wrap_degrees(yaw(k) - yaw(k - 1)).abs()).sum::<f64>() < TURNED
        {
            return None;
        }
        let (mut sum, mut most) = (0.0, 0.0f64);
        for k in 0..FOLLOWS {
            let there = pos(vic.back(cpp::max(0, v_hit - a_hit + from + k + late)));
            let off = wrap_degrees(yaw_towards(&eye_of(att, from + k), &there) - yaw(k)).abs();
            (sum, most) = (sum + off, most.max(off));
        }
        (sum / f64::from(FOLLOWS) <= CLOSE.0 && most <= CLOSE.1).then_some(most)
    };
    // (The turn made with the hit can come a tick after it.)
    (0..=BEHIND).flat_map(|late| [error(a_hit, late), error(a_hit - 1, late)]).flatten().min_by(f64::total_cmp)
}

fn finalize(p: &mut Pending, tracks: &[&PlayerTrack], s: &CombatSettings) {
    let (Some(att), Some(vic)) = (find_track(tracks, p.ev.attacker), find_track(tracks, p.ev.victim)) else {
        p.ev.attacker = -1;
        return;
    };
    if att.is_empty() || vic.is_empty() {
        p.ev.attacker = -1;
        return;
    }
    let a_hit = index_for_tick(att, s.game, p.ev.tick);
    let v_hit = index_for_tick(vic, s.game, p.ev.tick);
    let af_hit = att.back(a_hit);
    let vf_hit = vic.back(v_hit);

    p.ev.attacker_yaw = af_hit.yaw;
    p.ev.attacker_pitch = af_hit.pitch;
    p.ev.attacker_eye = eye_of(att, a_hit);
    p.ev.victim_pos = pos(vf_hit);
    p.ev.reach_raw = hittable(vic, v_hit, att, a_hit).distance_to(&p.ev.attacker_eye);
    p.ev.allowed = att.body(a_hit).reach;
    p.ev.yaw_error = wrap_degrees(
        yaw_towards(&p.ev.attacker_eye, &BoxAabb::player(&pos(vf_hit), &vic.body(v_hit), 0.0).center())
            - f64::from(af_hit.yaw),
    )
    .abs();

    // The news of the user's own hits come back later than they hit, by their connection. (Others' turns come the same way as the news.)
    let own = s.game != Game::V1_8_9 && att.cur().is_local;
    let since = if own { 2 + cpp::clamp(att.cur().ping_ms, 0, 1000) / 50 } else { 0 };
    let turns = (cpp::max(0, a_hit - s.settle_ticks), a_hit + 1 + since);
    let mut min_reach = f64::MAX;
    let mut min_aim = f64::MAX;
    let mut ka = turns.0;
    while ka <= cpp::min(att.size() - 1, turns.1) {
        let af = att.back(ka);
        let eye = eye_of(att, ka);
        p.ev.allowed = cpp::max(p.ev.allowed, att.body(ka).reach);
        let mut kv = cpp::max(0, v_hit - 1);
        while kv <= cpp::min(vic.size() - 1, v_hit + s.compensation_ticks) {
            let b = hittable(vic, kv, att, ka);
            min_reach = cpp::min(min_reach, b.distance_to(&eye));
            min_aim = cpp::min(min_aim, angle_outside_box(&eye, f64::from(af.yaw), f64::from(af.pitch), &b));
            kv += 1;
        }
        ka += 1;
    }
    if s.game != Game::V1_8_9 {
        let held = att.held_up(p.ev.tick - Tick::from(BEHIND), p.ev.tick + Tick::from(s.settle_ticks));
        let behind = if held { BEHIND } else { (af_hit.ping_ms / 50 + 3).min(BEHIND) };
        if behind > s.compensation_ticks {
            min_aim = min_aim.min(swept(att, vic, turns, v_hit, behind + since));
        }
        if min_aim > CLOSE.1
            && let Some(off) = follows_late(att, vic, a_hit, v_hit)
        {
            min_aim = min_aim.min(off);
        }
    }
    p.ev.reach = min_reach;
    p.ev.aim_outside = min_aim;

    let dir = (pos(vf_hit) - pos(af_hit)).horizontal();
    let len = dir.horizontal_length();
    p.ev.knockback_dir = if len > 1e-6 { dir * (1.0 / len) } else { Vec3::default() };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{self, Body};
    use crate::types::PlayerFrame;

    const SWORD: i32 = 276;

    /// Somebody at a place, who looks along +Z (the turn 0); `hurt`: a hit in the second tick, and what the server said of it.
    fn someone(id: i32, place: [f64; 3], item: i32, swings: bool, hurt: Option<HurtBy>) -> PlayerTrack {
        let mut t = PlayerTrack::default();
        for tick in 1..=2 {
            let now = tick == 2;
            let f = PlayerFrame {
                entity_id: id,
                pos: place,
                on_ground: true,
                held_item: item,
                swing_in_progress: swings && now,
                hurt_time: if now && hurt.is_some() { 10 } else { 0 },
                ..PlayerFrame::default()
            };
            let hurt_by = if now { hurt.unwrap_or_default() } else { HurtBy::Unsaid };
            t.push(&f, Body { hurt_by, ..body::of_1_8_9(&f) }, tick);
        }
        t
    }

    /// (attacker, victim, candidates) of every hit of the second tick.
    fn hits(tracks: &[PlayerTrack]) -> Vec<(i32, i32, i32)> {
        let said = |id: i32| tracks.iter().any(|t| t.entity_id() == id && t.body(0).hurt_by != HurtBy::Unsaid);
        let settings = CombatSettings {
            swing_window_ticks: 2,
            candidate_range: 4.5,
            settle_ticks: 0,
            compensation_ticks: 1,
            game: Game::V1_21_11,
        };
        let mut combat = CombatResolver::default();
        combat.update(2, 100.0, &tracks.iter().collect::<Vec<_>>(), &settings);
        assert!(combat.ready().iter().all(|e| e.said == said(e.victim)));
        combat.ready().iter().map(|e| (e.attacker, e.victim, e.candidates)).collect()
    }

    /// Two swing at the same one. Without a word from the server it is whoever aims better, and nobody is sure.
    #[test]
    fn the_server_says_who_it_was() {
        let fight = |said| {
            hits(&[
                someone(1, [0.0, 64.0, 0.0], SWORD, true, None),
                someone(2, [1.5, 64.0, 0.0], SWORD, true, None),
                someone(3, [0.0, 64.0, 2.5], 0, false, Some(said)),
            ])
        };
        assert_eq!(fight(HurtBy::Unsaid), [(1, 3, 2)]);
        assert_eq!(fight(HurtBy::Melee(1)), [(1, 3, 1)]);
        assert_eq!(fight(HurtBy::Melee(2)), [(2, 3, 1)], "not the one who aims better");
        assert_eq!(fight(HurtBy::NoMelee), [], "a fall, while two swing beside it");
        assert_eq!(fight(HurtBy::Melee(99)), [], "a zombie");
        assert_eq!(fight(HurtBy::Melee(3)), [], "itself");
    }

    #[test]
    fn a_hit_needs_no_swing_that_was_seen() {
        let fight = |said| {
            hits(&[
                someone(1, [0.0, 64.0, 0.0], SWORD, false, None),
                someone(3, [0.0, 64.0, 2.5], 0, false, Some(said)),
            ])
        };
        assert_eq!(fight(HurtBy::Unsaid), []);
        assert_eq!(fight(HurtBy::Melee(1)), [(1, 3, 1)]);
    }

    /// The user turned away before the news of their hit came back; somebody else's turns and hits come the same way.
    #[test]
    fn the_users_own_hits_are_told_of_later() {
        let off = |is_local: bool, ping_ms: i32| {
            let (mut a, mut v) = (PlayerTrack::default(), PlayerTrack::default());
            for tick in 1..=20 {
                let f = PlayerFrame {
                    entity_id: 1,
                    pos: [0.0, 64.0, 0.0],
                    yaw: if tick <= 6 { 0.0 } else { 120.0 },
                    is_local,
                    ping_ms,
                    ..PlayerFrame::default()
                };
                a.push(&f, body::of_1_8_9(&f), tick);
                let hurt = if tick >= 12 { 10 } else { 0 };
                let f = PlayerFrame { entity_id: 2, pos: [0.0, 64.0, 2.5], hurt_time: hurt, ..PlayerFrame::default() };
                v.push(&f, Body { hurt_by: HurtBy::Melee(1), ..body::of_1_8_9(&f) }, tick);
            }
            let settings = CombatSettings {
                swing_window_ticks: 2,
                candidate_range: 4.5,
                settle_ticks: 3,
                compensation_ticks: 1,
                game: Game::V1_21_11,
            };
            let ev = CombatEvent { tick: 12, attacker: 1, victim: 2, ..CombatEvent::default() };
            let mut p = Pending { ev, resolve_at: 15 };
            finalize(&mut p, &[&a, &v], &settings);
            p.ev.aim_outside
        };
        assert!(off(true, 150) < 1.0);
        assert!(off(true, 0) > 60.0, "without a delay that is a hit behind their back");
        assert!(off(false, 60) > 60.0);
    }

    /// Who stands beside the target of a sword is hurt too. That is not somebody hit without being looked at.
    #[test]
    fn a_sword_sweeps_over_those_beside_its_target() {
        let fight = |item, beside: [f64; 3], target_hurt: bool| {
            let said = Some(HurtBy::Melee(1));
            hits(&[
                someone(1, [0.0, 64.0, 0.0], item, true, None),
                someone(2, [0.0, 64.0, 2.5], 0, false, said.filter(|_| target_hurt)),
                someone(3, beside, 0, false, said),
            ])
        };
        let near = [1.4, 64.0, 2.5];
        assert_eq!(fight(SWORD, near, true), [(1, 2, 1), (1, 3, 2)]);
        assert_eq!(fight(SWORD, near, false), [(1, 3, 2)], "the target had a shield up");
        assert_eq!(fight(258, near, true), [(1, 2, 1), (1, 3, 1)], "an axe does not sweep");
        assert_eq!(fight(SWORD, [0.0, 64.0, -2.5], true), [(1, 2, 1), (1, 3, 1)], "nor does a sword behind its owner");
    }
}

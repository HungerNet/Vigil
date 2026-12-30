//! `checks/killaura.cpp` — automated aiming and target selection.

use super::habit::{Habit, Limits};
use super::prelude::*;
use crate::rules::{Game, TURN_ARRIVES_WITHIN};

struct Hit {
    tick: Tick,
    victim: i32,
    bearing: f64,
    victim_name: Text,
}

/// A hit whose attacker may have turned to its victim just before.
struct Snap {
    hit: Tick,
    bearing: f64,
    victim: Text,
}

struct KillAuraState {
    glances: VecDeque<Snap>,
    back_again: Habit,
    snaps: VecDeque<Snap>,
    hits: VecDeque<Hit>,
    track_victim: i32,
    track_until: Tick,
    samples: i32,
    err_sum: f64,
    motion_sum: f64,
    last_bearing: f64,
    have_bearing: bool,
    last_tracking_evidence: Tick,
}

impl Default for KillAuraState {
    fn default() -> Self {
        KillAuraState {
            glances: VecDeque::new(),
            back_again: Habit::default(),
            snaps: VecDeque::new(),
            hits: VecDeque::new(),
            track_victim: -1,
            track_until: 0,
            samples: 0,
            err_sum: 0.0,
            motion_sum: 0.0,
            last_bearing: 0.0,
            have_bearing: false,
            last_tracking_evidence: -10000,
        }
    }
}

#[derive(Debug, Default)]
struct KillAura {
    modern: bool,
    i_outside: i32,
    i_multi: i32,
    i_snap: i32,
    i_track: i32,
    i_back: i32,
    unambiguous: ParamId,
    outside_angle: ParamId,
    multi_window: ParamId,
    multi_separation: ParamId,
    snap_angle: ParamId,
    snap_error: ParamId,
    track_error: ParamId,
    track_motion: ParamId,
}

pub fn make(modern: bool) -> Check {
    let mut b = CheckBase::new(
        "killaura",
        "KillAura",
        CheckCategory::Combat,
        "Automated aiming and target selection",
        "For every attributed hit, Vigil reconstructs where the attacker was looking, allowing for latency and rotation precision, and looks for what a hand cannot do: hits outside the view, two targets in an instant, snaps that stop dead on the hitbox, and aim locked to a moving target.",
    );
    b.def_alert = 70.0;
    b.def_half_life = 45.0;
    b.def_min_evidence = 3;
    Check::new(b, Box::new(KillAura { modern, ..KillAura::default() }))
}

/// Newer than 1.8.9: a view that is this far beside the victim (degrees), this near them for the hit, and then back to within so much of where it
/// was. Its owner does not see any of it. It takes so many ticks at the most, and is looked for from a tick before the hit on.
const BESIDE: f64 = 20.0;
const ONTO: f64 = 10.0;
const JUMPED: f64 = 15.0;
const BACK: f64 = 2.5;
const FOR_THE_HIT: Tick = 5;
const LOOKED_AT_AFTER: Tick = TURN_ARRIVES_WITHIN as Tick + FOR_THE_HIT + 1;
/// A hand that flicks onto somebody and off again hardly ever ends where it began.
const BACK_AGAIN: Limits = Limits { told: 20, anew: 3, by_hand: 0.05, unlikely: 5e-4 };

/// How far beside the victim the view was, if it came onto them for this hit only and went back to where it was.
fn glanced(t: &PlayerTrack, snap: &Snap) -> Option<f64> {
    let view = |tick: Tick| t.exactly_at(tick).map(|k| (t.back(k).yaw, t.back(k).pitch));
    let error = |yaw: f32| wrap_degrees(snap.bearing - f64::from(yaw)).abs();
    let apart = |a: f32, b: f32| wrap_degrees(f64::from(a - b)).abs();
    (snap.hit - 1..=snap.hit + Tick::from(TURN_ARRIVES_WITHIN)).find_map(|onto| {
        // (The height of a view may arrive up to two ticks before its direction does.)
        let (before, there) = ((view(onto - 2)?.0, view(onto - 4)?.1), view(onto)?);
        if error(before.0) < BESIDE || error(there.0) > ONTO || apart(before.0, there.0) < JUMPED || catches_up(t, onto)
        {
            return None;
        }
        let back = |v: (f32, f32)| apart(v.0, before.0) <= BACK && f64::from((v.1 - before.1).abs()) <= BACK;
        (onto + 1..=onto + FOR_THE_HIT).filter_map(view).any(back).then(|| error(before.0))
    })
}

/// Newer than 1.8.9: whether somebody's connection had just been held up for this long (ticks) when the turn seen at `tick` arrived. They stood
/// still and then were somewhere else at once: what they turned meanwhile comes at once as well, and says nothing about how fast it was.
const HELD_UP: Tick = 5;

fn catches_up(t: &PlayerTrack, tick: Tick) -> bool {
    // (The game goes to a turn in three steps once it has heard of it, and the turn is measured over two ticks.)
    (tick - 5..=tick).filter_map(|n| t.exactly_at(n)).any(|k| {
        let (now, last) = (t.tick_at(k), t.update_tick_at(k + 1));
        t.has(k + 1)
            && t.update_tick_at(k) == now
            && now - last >= HELD_UP
            && (pos(t.back(k)) - pos(t.back(k + 1))).horizontal_length() > 0.5
    })
}

impl KillAura {
    /// A rotation in the two ticks before frame `k` (counted back; `sooner` and `later` are the frames two ticks away from it),
    /// ending `error` degrees from the victim, then a stop: evidence, and true. The yaw differences are float subtractions,
    /// promoted afterwards.
    fn judge_snap(
        &self,
        ctx: &mut Ctx<'_>,
        attacker: &PlayerTrack,
        snap: &Snap,
        (sooner, k, later): (i32, i32, i32),
        error: f64,
    ) -> bool {
        if !attacker.has(sooner) || later < 0 {
            return false;
        }
        let cfg = ctx.config();
        let before = wrap_degrees(f64::from(attacker.back(k).yaw - attacker.back(sooner).yaw)).abs();
        let after = wrap_degrees(f64::from(attacker.back(later).yaw - attacker.back(k).yaw)).abs();
        if before < cfg.value(self.snap_angle) || error > cfg.value(self.snap_error) || after > 3.0 {
            return false;
        }
        let sev = cpp::clamp(before / 120.0, 0.35, 1.0) as f32;
        ctx.emit(
            attacker,
            self.i_snap,
            sev,
            fmt!("Snapped %.0f° onto %s", before, &snap.victim),
            fmt!(
                "Turned %.0f° in 100 ms, landed %.1f° from the hitbox center, then stopped dead. Human flicks overshoot or keep moving.",
                before,
                error
            ),
            vec![
                V::limited("Rotation before hit", before, "°", cfg.value(self.snap_angle)),
                V::limited("Landing error", error, "°", cfg.value(self.snap_error)),
                V::plain("Rotation after hit", after, "°"),
            ],
            snap.victim.clone(),
        );
        true
    }
}

impl CheckImpl for KillAura {
    fn create_state(&self) -> Box<dyn Any + Send + Sync> {
        Box::new(KillAuraState::default())
    }
    fn supports_tick_sampling(&self) -> bool {
        false
    }

    fn register(&mut self, r: &mut Registrar<'_>) {
        self.i_outside = r.indicator(
            "outside_view",
            "Hit outside view",
            "The attacker's aim was far from the victim's hitbox when the hit landed.",
            2.0,
        );
        self.i_multi = r.indicator(
            "multi_target",
            "Multi-target",
            "Two different players were hit within a few ticks at widely separated angles.",
            2.0,
        );
        self.i_snap = r.indicator(
            "snap",
            "Snap to target",
            "A large rotation in the ticks before a hit that ends exactly on the target and stops.",
            0.8,
        );
        self.i_track = r.indicator(
            "tracking",
            "Robotic tracking",
            "Aim stays locked onto a moving target with near-zero error for a sustained period.",
            1.0,
        );
        if self.modern {
            self.i_back = r.indicator(
            "back",
            "Looks at them for the hit only",
            "The view is beside the victim, on them for the moment of the hit, and back where it was, hit after hit.",
            1.6,
        );
        }
        self.unambiguous = r.boolean(
            "unambiguous",
            "Unambiguous hits only",
            true,
            "Only judge hits where exactly one swinging player could have caused the damage.",
        );
        r.warn(self.unambiguous, "Ambiguous hits can be attributed to the wrong player in crowded fights.", |s| !s.b());
        self.outside_angle = r.float(
            "outsideAngle",
            "View angle limit",
            40.0,
            range(15.0, 90.0, 1.0, 0, "°"),
            "How far outside the victim's hitbox the attacker's aim may be at the moment of a hit before it counts as evidence.",
        );
        r.preset(self.outside_angle, 55.0, 40.0, 30.0);
        self.multi_window = r.int(
            "multiWindow",
            "Multi-target window",
            3,
            range(0.0, 10.0, 1.0, 0, "ticks"),
            "Two hits on different players within this many ticks are compared for multi-targeting.",
        );
        self.multi_separation = r.float(
            "multiSeparation",
            "Target separation",
            60.0,
            range(20.0, 180.0, 5.0, 0, "°"),
            "Minimum angle between two victims (as seen by the attacker) for near-simultaneous hits to count.",
        );
        r.preset(self.multi_separation, 75.0, 60.0, 45.0);
        self.snap_angle = r.float_in(
            "snapAngle",
            "Snap rotation",
            45.0,
            range(15.0, 180.0, 5.0, 0, "°"),
            "Rotation within two ticks before a hit that qualifies as a snap.",
            "Detection",
            true,
        );
        self.snap_error = r.float_in(
            "snapError",
            "Snap landing error",
            3.0,
            range(0.5, 10.0, 0.5, 1, "°"),
            "A snap must end within this angle of the victim's center.",
            "Detection",
            true,
        );
        self.track_error = r.float_in(
            "trackError",
            "Tracking error limit",
            1.6,
            range(0.5, 5.0, 0.1, 1, "°"),
            "Average aim error to the victim's center below which tracking is considered robotic. Rotation packets are 1.4° coarse, so perfect tracking reads as roughly 0.7°.",
            "Detection",
            true,
        );
        self.track_motion = r.float_in(
            "trackMotion",
            "Target motion",
            4.0,
            range(1.0, 20.0, 0.5, 1, "°/tick"),
            "The victim must move across the attacker's view at least this fast for tracking to be judged.",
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
        let st = state::<KillAuraState>(s);
        let cfg = ctx.config();
        if cfg.b(self.unambiguous) && ev.candidates != 1 {
            return;
        }
        let ex = ctx.exemptions(attacker);
        if ex.teleport || ex.riding || ex.dead {
            return;
        }

        // 1) Hit outside view.
        let limit = cfg.value(self.outside_angle);
        if ev.aim_outside > limit {
            let sev = cpp::clamp((ev.aim_outside - limit) / 40.0 + 0.5, 0.4, 1.0) as f32;
            ctx.emit(
                attacker,
                self.i_outside,
                sev,
                fmt!("Hit %s while aiming %.0f° away", victim.name(), ev.aim_outside),
                fmt!(
                    "A vanilla hit needs the crosshair on the hitbox. Across the whole latency window, the closest aim was still %.0f° off.",
                    ev.aim_outside
                ),
                vec![
                    V::limited("Aim outside hitbox", ev.aim_outside, "°", limit),
                    V::plain("Yaw error to center", ev.yaw_error, "°"),
                    V::plain("Distance", ev.reach, "blocks"),
                ],
                victim.name().to_vec(),
            );
        }

        // 2) Multi-target.
        let bearing = yaw_towards(&ev.attacker_eye, &ev.victim_pos);
        for h in &st.hits {
            if h.victim == ev.victim {
                continue;
            }
            let gap = ev.tick - h.tick;
            if gap < 0 || gap > Tick::from(cfg.i(self.multi_window)) {
                continue;
            }
            let sep = wrap_degrees(bearing - h.bearing).abs();
            if sep < cfg.value(self.multi_separation) {
                continue;
            }
            let sev = cpp::clamp(0.55 + sep / 360.0 + if gap == 0 { 0.25 } else { 0.0 }, 0.5, 1.0) as f32;
            ctx.emit(
                attacker,
                self.i_multi,
                sev,
                fmt!(
                    "Hit %s and %s %lld tick%s apart, %.0f° apart",
                    &h.victim_name,
                    victim.name(),
                    gap,
                    if gap == 1 { "" } else { "s" },
                    sep
                ),
                fmt!(
                    "Two players %.0f° apart were hit %.0f ms apart. Turning that far and landing both hits that quickly is not achievable by hand.",
                    sep,
                    gap as f64 * 50.0
                ),
                vec![
                    V::limited("Angle between targets", sep, "°", cfg.value(self.multi_separation)),
                    V::plain("Time between hits", gap as f64 * 50.0, "ms"),
                ],
                victim.name().to_vec(),
            );
            break;
        }
        st.hits.push_back(Hit { tick: ev.tick, victim: ev.victim, bearing, victim_name: victim.name().to_vec() });
        while st.hits.len() > 12 {
            st.hits.pop_front();
        }

        // 3) Snap to target. In the newer versions a turn that was made with the hit is seen after it.
        let snap = Snap { hit: ev.tick, bearing, victim: victim.name().to_vec() };
        if ctx.game() == Game::V1_8_9 {
            let k = (attacker.tick_at(0) - ev.tick) as i32;
            self.judge_snap(ctx, attacker, &snap, (k + 2, k, k - 2), ev.yaw_error);
        } else {
            if self.modern {
                st.glances.push_back(Snap { victim: snap.victim.clone(), ..snap });
            }
            st.snaps.push_back(snap);
        }

        // Arm tracking analysis on this victim.
        if st.track_victim != ev.victim {
            st.track_victim = ev.victim;
            st.samples = 0;
            st.err_sum = 0.0;
            st.motion_sum = 0.0;
            st.have_bearing = false;
        }
        st.track_until = ev.tick + 20;
    }

    fn on_tick(&self, ctx: &mut Ctx<'_>, subject: &PlayerTrack, s: &mut dyn Any) {
        let st = state::<KillAuraState>(s);
        let cfg = ctx.config();
        while let Some(snap) = st.snaps.front() {
            if subject.tick_at(0) - snap.hit < Tick::from(TURN_ARRIVES_WITHIN + 2) {
                break;
            }
            // A turn that is seen with the hit already was made some ticks before it, which a hand can do. How fast a turn was is known only
            // where Vigil saw the ticks it is measured between.
            for tick in snap.hit + 2..=snap.hit + Tick::from(TURN_ARRIVES_WITHIN) {
                let at = |tick| subject.exactly_at(tick);
                let (Some(sooner), Some(k), Some(later)) = (at(tick - 2), at(tick), at(tick + 2)) else { continue };
                if catches_up(subject, tick) {
                    continue;
                }
                let error = wrap_degrees(snap.bearing - f64::from(subject.back(k).yaw)).abs();
                if self.judge_snap(ctx, subject, snap, (sooner, k, later), error) {
                    break;
                }
            }
            st.snaps.pop_front();
        }
        while st.glances.front().is_some_and(|hit| subject.tick_at(0) - hit.hit >= LOOKED_AT_AFTER) {
            let Some(hit) = st.glances.pop_front() else { break };
            let glance = glanced(subject, &hit);
            let Some(again) = st.back_again.again(glance.is_some(), &BACK_AGAIN) else { continue };
            let aside = glance.unwrap_or_default();
            ctx.emit(
                subject,
                self.i_back,
                again.severity(),
                fmt!("Looked at %s for the hit only, %d times of %d", &hit.victim, again.such, again.all),
                fmt!(
                    "Their view was %.0f° beside %s, came onto them for the hit, and was back where it had been within %d ms. A hand that turns there and back ends somewhere else.",
                    aside,
                    &hit.victim,
                    FOR_THE_HIT as i32 * 50
                ),
                vec![
                    V::plain("Beside before and after", aside, "°"),
                    V::plain("Such hits", f64::from(again.such), ""),
                    V::plain("Of the last", f64::from(again.all), ""),
                ],
                hit.victim.clone(),
            );
        }
        if st.track_victim < 0 || ctx.tick() > st.track_until {
            st.track_victim = -1;
            return;
        }
        let Some(victim) = ctx.track(st.track_victim).filter(|v| !v.is_empty()) else {
            st.track_victim = -1;
            return;
        };
        let a = subject.cur();
        let eye = Vec3::new(a.pos[0], a.pos[1] + mc::EYE_HEIGHT, a.pos[2]);
        let center = BoxAabb::player(&pos(victim.cur()), &victim.body(0), 0.0).center();
        let dist = (center - eye).horizontal_length();
        if dist < 1.5 || dist > 6.0 {
            return;
        }
        let bearing = yaw_towards(&eye, &center);
        let err = wrap_degrees(bearing - f64::from(a.yaw)).abs();
        if st.have_bearing {
            st.err_sum += err;
            st.motion_sum += wrap_degrees(bearing - st.last_bearing).abs();
            st.samples += 1;
        }
        st.last_bearing = bearing;
        st.have_bearing = true;

        if st.samples >= 20 {
            let mean_err = st.err_sum / f64::from(st.samples);
            let mean_motion = st.motion_sum / f64::from(st.samples);
            if ctx.debug_enabled() {
                let line = fmt!(
                    "tracking %s meanErr=%.2f° motion=%.2f°/t n=%d",
                    victim.name(),
                    mean_err,
                    mean_motion,
                    st.samples
                );
                ctx.debug(subject, line);
            }
            if mean_motion >= cfg.value(self.track_motion)
                && mean_err <= cfg.value(self.track_error)
                && ctx.tick() - st.last_tracking_evidence > 40
            {
                st.last_tracking_evidence = ctx.tick();
                let te = cfg.value(self.track_error);
                let sev = cpp::clamp((te - mean_err) / te + 0.4, 0.4, 1.0) as f32;
                ctx.emit(
                    subject,
                    self.i_track,
                    sev,
                    fmt!("Locked onto %s (%.1f° average error)", victim.name(), mean_err),
                    fmt!(
                        "For a second, aim stayed within %.1f° of a target moving %.1f° per tick. Rotations are only 1.4° precise, so this is as close to perfect as the data can show.",
                        mean_err,
                        mean_motion
                    ),
                    vec![
                        V::limited("Average aim error", mean_err, "°", cfg.value(self.track_error)),
                        V::limited("Target angular speed", mean_motion, "°/tick", cfg.value(self.track_motion)),
                        V::plain("Samples", f64::from(st.samples), "ticks"),
                    ],
                    victim.name().to_vec(),
                );
            }
            st.samples = 0;
            st.err_sum = 0.0;
            st.motion_sum = 0.0;
        }
    }
}

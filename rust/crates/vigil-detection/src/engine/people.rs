//! The records of the session: one for each person, their figures and their history.

use super::Engine;
use crate::cpp;
use crate::lists::Series;
use crate::matchtracker::GamePhase;
use crate::session::{ConfidencePoint, PlayerRecord, TimelineEvent, TimelineKind};

impl Engine {
    /// Records of earlier scenes with nothing to show are dropped once the session grows large.
    pub(super) fn prune_records(&mut self) {
        if self.session.players().len() <= 400 {
            return;
        }
        let scene = self.match_.scene();
        let marks = &self.marks;
        self.stats.pruned_records += self.session.prune(|r| {
            !r.present
                && !r.local
                && r.scene < scene - 1
                && r.evidence.is_empty()
                && r.detections.is_empty()
                && marks.find(&r.key).is_none()
        });
    }

    fn refresh_suspicion(r: &mut PlayerRecord) {
        r.suspicion = r.combined_confidence();
    }

    /// `recordFor`: the record of a tracked entity, with relevance and presence bookkeeping.
    pub(super) fn record_for(&mut self, id: i32) -> usize {
        let (key, uuid, name) = {
            let f = self.tracked.get(&id).expect("tracked").track.cur();
            let key = if !f.uuid.is_empty() { f.uuid.clone() } else { cpp::cat(&[b"name:", &f.name]) };
            (key, f.uuid.clone(), f.name.clone())
        };
        self.tracked.get_mut(&id).expect("tracked").record_key = key.clone();
        let ri = self.session.record(&key, &uuid, &name, self.time_ms);
        let scene = self.match_.scene();
        let (time_ms, tick) = (self.time_ms, self.tick);
        let r = self.session.player_mut(ri);
        if r.scene != scene {
            // A queue and the match it became are one game.
            let same_game = r.scene >= 0 && r.scene == self.match_.queue_scene() && scene == self.match_.match_scene();
            if r.scene >= 0 {
                let mut carried = false;
                for cr in &mut r.checks {
                    if cr.model.value() > 0.0 {
                        carried = true;
                    }
                    cr.model.resume(time_ms, if same_game { 1.0 } else { 0.5 });
                }
                Self::refresh_suspicion(r);
                if carried && !same_game {
                    let s = r.suspicion;
                    r.timeline.push_back(TimelineEvent::new(
                        TimelineKind::Carried,
                        time_ms,
                        tick,
                        -1,
                        0,
                        s,
                        b"Carried over from an earlier game (halved)",
                    ));
                }
            }
            r.scene = scene;
            r.participant = false;
            r.scenes_seen += 1;
            // A player the user added by name before Vigil saw them: the mark now follows this account.
            self.marks.bind_name(&r.key, &r.name, &r.uuid);
            self.marks.remember_name(&r.key, &r.name);
        }
        if !r.present {
            r.present = true;
            r.timeline.push_back(TimelineEvent::new(TimelineKind::Seen, time_ms, tick, -1, 0, 0.0, b"Entered view"));
            for cr in &mut r.checks {
                cr.model.resume(time_ms, 1.0);
            }
        }
        let ph = self.match_.phase();
        if ph == GamePhase::Queue || ph == GamePhase::Match || ph == GamePhase::PostGame {
            r.participant = true;
            if ph != GamePhase::Queue {
                r.match_scene = scene;
            }
        }
        let f = self.tracked.get(&id).expect("tracked").track.cur();
        r.entity_id = f.entity_id;
        r.local = f.is_local;
        r.teammate = f.is_teammate;
        r.last_seen_ms = time_ms;
        ri
    }

    pub(super) fn update_stats(&mut self, id: i32, ri: usize) {
        let tick = self.tick;
        let t = self.tracked.get(&id).expect("tracked");
        let tr = &t.track;
        let s = &mut self.session.player_mut(ri).stats;
        s.ticks_observed += 1;
        if tick - tr.last_swing_tick() < 40 || tick - tr.last_hurt_tick() < 40 {
            s.ticks_in_combat += 1;
        }
        if tr.swing_started() {
            s.swings += 1;
            let count = tr.swing_ticks().iter().rev().take_while(|&&w| tick - w < 20).count() as i32;
            s.cps_recent = f64::from(count);
            s.cps_peak = cpp::max(s.cps_peak, f64::from(count));
        }
        if tr.landed() {
            let seg = tr.air_segments().back().expect("landed");
            if seg.jumped {
                s.jumps += 1;
                s.air_ticks_sum += f64::from(seg.air_ticks);
            }
        }
        if tick % 10 == 0 && tr.size() > 10 && !t.ex.movement() {
            let sp = tr.horizontal_speed(10);
            s.speed_peak = cpp::max(s.speed_peak, sp);
            s.speed_sum += sp;
            s.speed_samples += 1;
            s.speed_recent.push_back(sp as f32);
            while s.speed_recent.len() > 120 {
                s.speed_recent.pop_front();
            }
        }
    }

    fn push_point(h: &mut Series<ConfidencePoint>, t: f64, v: f32) {
        h.push(ConfidencePoint { time_ms: t, value: v });
        if h.len() > 720 {
            // Keep the whole session visible: halve resolution of the older half.
            let half = h.len() / 2;
            let compact: Vec<ConfidencePoint> =
                h.iter().enumerate().filter(|(i, _)| !(*i < half && i % 2 == 1)).map(|(_, p)| *p).collect();
            h.replace(compact);
        }
    }

    /// `observing`: checks judge this player, so time without evidence lets confidence decay.
    pub(super) fn sample_history(&mut self, ri: usize, observing: bool) {
        let (time_ms, tick) = (self.time_ms, self.tick);
        let half_lives: Vec<f32> =
            self.checks.iter().map(|c| c.base.confidence_params(&self.config).half_life_sec).collect();
        let trial: Vec<bool> = (0..self.checks.len()).map(|i| self.only_collects(i)).collect();
        let r = self.session.player_mut(ri);
        for (i, cr) in r.checks.iter_mut().enumerate() {
            cr.on_trial = trial[i];
            if observing {
                cr.model.decay_to(time_ms, half_lives[i]);
            } else {
                cr.model.resume(time_ms, 1.0);
            }
            let v = cr.model.value();
            if v > 0.0 || cr.last_sampled > 0.0 {
                if (v - cr.last_sampled).abs() > 0.2f32 || tick % 40 == 0 {
                    Self::push_point(&mut cr.history, time_ms, v);
                    cr.last_sampled = v;
                }
            }
        }
        Self::refresh_suspicion(r);
        r.peak_suspicion = cpp::max(r.peak_suspicion, r.suspicion);
        if r.suspicion > 0.0 || !r.suspicion_history.is_empty() {
            let s = r.suspicion;
            Self::push_point(&mut r.suspicion_history, time_ms, s);
        }
    }
}

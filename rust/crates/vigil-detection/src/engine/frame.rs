//! One tick of the game: who is in it, what may be judged in it, and the checks that judge it.

use super::{Engine, FilteredEntity, GlobalParams, Tracked, fresh_states, leaves};
use crate::body::{self, MACE, WIND_CHARGE};
use crate::check::{Action, Check, Ctx};
use crate::combat::{CombatEvent, CombatSettings};
use crate::config::ConfigRead;
use crate::cpp;
use crate::evidence::Text;
use crate::hashorder::{FastMap, HashOrder};
use crate::matchtracker::GamePhase;
use crate::roster::{EntityKind, EntityVerdict, UNLISTED_GRACE_TICKS, classify_entity};
use crate::rules::{Game, TURN_ARRIVES_WITHIN};
use crate::session::{TimelineEvent, TimelineKind};
use crate::track::PlayerTrack;
use crate::types::{GameContext, Tick, WorldFrame, pos};
use std::any::Any;
use std::path::PathBuf;
use std::time::Instant;
use vigil_formats::config::EngineConfig;

/// So far away a mace or a wind charge can still lift somebody (blocks): a charge flies on before it bursts.
const SMASHED: f64 = 8.0;
const CHARGED: f64 = 12.0;
/// And so long afterwards (ticks).
const BURST_ARRIVES: Tick = 10;

impl Engine {
    fn phase_analyzed(&self, p: GamePhase) -> bool {
        match p {
            GamePhase::Match => self.config.b(self.p.run_in_game),
            GamePhase::Replay => self.config.b(self.p.run_replay),
            GamePhase::Queue => self.config.b(self.p.run_pregame),
            GamePhase::Lobby => self.config.b(self.p.run_lobby),
            _ => false,
        }
    }

    fn phase_recorded(&self, p: GamePhase) -> bool {
        match p {
            GamePhase::Queue | GamePhase::Match | GamePhase::PostGame | GamePhase::Replay => true,
            GamePhase::Lobby => self.config.b(self.p.run_lobby),
            GamePhase::Idle => false,
        }
    }

    fn compute_exemptions(t: &mut Tracked, tick: Tick, cfg: &EngineConfig, p: &GlobalParams, stall_until: Tick) {
        let tr = &t.track;
        let f = tr.cur();
        let e = &mut t.ex;
        e.knockback = tick - tr.last_hurt_tick() <= Tick::from(cfg.i(p.kb_ticks));
        e.teleport = tick - tr.last_teleport_tick() <= Tick::from(cfg.i(p.teleport_ticks));
        e.riding = tick - tr.last_ride_tick() <= 10;
        e.launched = tick - tr.last_launch_tick() <= 20;
        e.liquid = tick - tr.last_liquid_tick() <= 10;
        e.climbing = tick - tr.last_climb_tick() <= 6;
        e.web = tick - tr.last_web_tick() <= 6;
        e.ice = tick - tr.last_ice_tick() <= Tick::from(cfg.i(p.ice_ticks));
        e.slime = tick - tr.last_slime_tick() <= 20;
        e.fresh = tick - tr.first_tick() < Tick::from(cfg.i(p.fresh_ticks));
        e.dead = f.dead || f.health == 0.0;
        e.stall = tick < stall_until;
        e.flying = false;
        let flight_ticks = if f.invisible { 10 } else { 40 };
        let look_back = if f.invisible { 10 } else { 20 };
        if tr.airborne() && tr.air_ticks() > flight_ticks && tr.size() > look_back {
            e.flying = tr.back(0).pos[1] >= tr.back(look_back).pos[1] - if f.invisible { 0.3 } else { 0.5 };
        }
    }

    /// A smash with a mace pushes away those beside whom it strikes, with Wind Burst also up, and so does a wind charge. It does not hurt them:
    /// nothing else says why somebody leaves the ground without a jump.
    fn follow_bursts(&mut self) {
        if self.rules.game == Game::V1_8_9 {
            return;
        }
        let tick = self.tick;
        self.bursts.retain(|b| b.0 <= tick && tick - b.0 <= BURST_ARRIVES);
        for t in self.tracked.values().filter(|t| t.last_seen == tick && t.is_player() && t.track.swing_started()) {
            let f = t.track.cur();
            let held = [f.held_item, if t.track.has(1) { t.track.back(1).held_item } else { 0 }];
            if held.contains(&MACE) && !f.on_ground {
                self.bursts.push((tick, pos(f), SMASHED));
            } else if held.contains(&WIND_CHARGE) {
                self.bursts.push((tick, pos(f), CHARGED));
            }
        }
    }

    /// World-level stall: nearly every moving player stops receiving positions at once, then jumps.
    fn detect_stall(&mut self) {
        let (mut movers, mut updated) = (0, 0);
        for t in self.tracked.values() {
            if t.last_seen != self.tick || !t.is_player() || t.track.cur().is_local || t.track.size() < 14 {
                continue;
            }
            if t.track.horizontal_speed(12) < 0.06 {
                continue;
            }
            movers += 1;
            if t.track.position_updated() {
                updated += 1;
            }
        }
        if movers < 2 {
            self.no_update_run = 0;
            return;
        }
        if updated == 0 {
            self.no_update_run += 1;
        } else {
            if self.no_update_run >= 4 {
                self.stall_until = cpp::max(self.stall_until, self.tick + 25);
                self.stats.stalls += 1;
            }
            self.no_update_run = 0;
        }
    }

    /// Who is a player: NPC rules per entity, then duplicates and name collisions.
    fn classify_all(&mut self, local_name: &[u8]) {
        let replay = self.context == GameContext::Replay;
        let tick = self.tick;
        let order = self.tracked.keys();
        for id in &order {
            let t = self.tracked.get_mut(id).expect("tracked");
            if t.last_seen != tick {
                continue;
            }
            let f = t.track.cur();
            t.verdict = classify_entity(f, &t.obs, local_name, replay);
            t.pending = !replay
                && !f.is_local
                && f.tab_known
                && !f.tab_listed
                && t.obs.ticks_unlisted < UNLISTED_GRACE_TICKS
                && t.verdict.kind == EntityKind::Player;
        }
        // Same UUID on several entities: the one updated most recently is the player.
        let mut by_uuid: FastMap<Text, i32> = FastMap::default();
        for &id in &order {
            let t = self.tracked.get(&id).expect("tracked");
            if t.last_seen != tick || !t.is_player() || t.track.uuid().is_empty() {
                continue;
            }
            let uuid = t.track.uuid().to_vec();
            let Some(&other) = by_uuid.get(&uuid) else {
                by_uuid.insert(uuid, id);
                continue;
            };
            let o = self.tracked.get(&other).expect("tracked");
            let newer = t.track.update_tick_at(0) > o.track.update_tick_at(0)
                || (t.track.update_tick_at(0) == o.track.update_tick_at(0)
                    && t.obs.ticks_tracked > o.obs.ticks_tracked);
            let loser = if newer { other } else { id };
            self.tracked.get_mut(&loser).expect("tracked").verdict =
                EntityVerdict::new(EntityKind::Duplicate, "Second entity for the same player");
            by_uuid.insert(uuid, if newer { id } else { other });
        }
        // Same name, different UUIDs: a listed player beats an unlisted entity wearing their name.
        let mut by_name: HashOrder<Text, Vec<i32>> = HashOrder::new();
        for &id in &order {
            let t = self.tracked.get(&id).expect("tracked");
            if t.last_seen != tick || !t.is_player() {
                continue;
            }
            by_name.entry_or_insert_with(cpp::lower(t.track.name()), Vec::new).push(id);
        }
        for (_, group) in by_name.iter() {
            if group.len() < 2 {
                if let Some(&first) = group.first() {
                    let key = &self.tracked.get(&first).expect("tracked").record_key;
                    if let Some(ri) = self.session.find(key) {
                        self.session.player_mut(ri).display_suffix.clear();
                    }
                }
                continue;
            }
            let any_listed = group.iter().any(|id| {
                let f = self.tracked.get(id).expect("tracked").track.cur();
                f.tab_known && f.tab_listed
            });
            for id in group {
                let (collides, key, suffix) = {
                    let t = self.tracked.get(id).expect("tracked");
                    let f = t.track.cur();
                    let suffix =
                        if f.uuid.len() >= 4 { f.uuid[..4].to_vec() } else { cpp::int_text(i64::from(f.entity_id)) };
                    (any_listed && f.tab_known && !f.tab_listed, t.record_key.clone(), suffix)
                };
                if collides {
                    self.tracked.get_mut(id).expect("tracked").verdict =
                        EntityVerdict::new(EntityKind::Npc, "Name collision with a listed player");
                } else if let Some(ri) = self.session.find(&key) {
                    // Two genuine players with one name (rare): keep both, tell them apart.
                    self.session.player_mut(ri).display_suffix = cpp::cat(&[" \u{B7} ".as_bytes(), &suffix]);
                }
            }
        }
        self.filtered.clear();
        for t in self.tracked.values() {
            if t.last_seen != tick || t.is_player() || t.pending {
                continue;
            }
            self.filtered.push(FilteredEntity {
                entity_id: t.track.entity_id(),
                name: t.track.name().to_vec(),
                kind: t.verdict.kind,
                reason: t.verdict.reason.clone(),
            });
        }
        self.stats.filtered_entities = self.filtered.len() as i32;
    }

    pub(super) fn judges_teammates(&self) -> bool {
        self.config.b(self.p.teammates)
    }

    fn should_analyze(&self, id: i32) -> bool {
        let t = self.tracked.get(&id).expect("tracked");
        let f = t.track.cur();
        if f.is_local && !self.config.b(self.p.analyze_self) {
            return false;
        }
        if f.is_teammate && !self.judges_teammates() && self.context != GameContext::Replay {
            return false;
        }
        if !t.record_key.is_empty() && self.marks.exempt(&t.record_key) {
            return false;
        }
        true
    }

    fn update_relay_floor(relay_floor: &mut i32, t: &PlayerTrack) {
        let sw = t.swing_ticks();
        if sw.len() < 2 || !t.swing_started() {
            return;
        }
        let interval = (sw[sw.len() - 1] - sw[sw.len() - 2]) as i32;
        if interval <= 0 {
            return;
        }
        if *relay_floor == 0 || interval < *relay_floor {
            *relay_floor = interval;
        }
    }

    /// Runs one check call with a fresh context and applies what it queued.
    fn run_check(&mut self, i: usize, call: impl FnOnce(&Check, &mut Ctx<'_>, &HashOrder<i32, Tracked>)) {
        let actions = {
            let c = &self.checks[i];
            let mut ctx = Ctx {
                tick: self.tick,
                time_ms: self.time_ms,
                config: &self.config,
                tracked: &self.tracked,
                local_id: self.local_id,
                relay_floor: self.relay_floor,
                debug_on: c.base.debug(&self.config),
                game: self.rules.game,
                combat: self.rules.combat,
                trial: self.rules.trial_alerts,
                crowd: &self.crowd,
                actions: Vec::new(),
            };
            call(c, &mut ctx, &self.tracked);
            ctx.actions
        };
        for a in actions {
            match a {
                Action::Emit { subject, indicator, severity, summary, detail, values, target } => {
                    self.emit(i, subject, indicator, severity, summary, detail, values, target);
                }
                Action::Hit { who, moved } => self.crowd.add(who, moved),
                Action::Ran { who, pace } => self.crowd.ran(who, pace),
                Action::Critical { who, flat } => self.crowd.critical(who, flat),
                Action::Debug { subject_name, line } => self.debug(i, &subject_name, line),
            }
        }
    }

    fn take_states(&mut self, id: i32) -> Vec<Box<dyn Any + Send + Sync>> {
        std::mem::take(&mut self.tracked.get_mut(&id).expect("tracked").states)
    }

    fn put_states(&mut self, id: i32, states: Vec<Box<dyn Any + Send + Sync>>) {
        self.tracked.get_mut(&id).expect("tracked").states = states;
    }

    pub fn on_frame(&mut self, frame: &WorldFrame) {
        let t0 = Instant::now();
        self.tick = frame.tick;
        self.time_ms = frame.time_ms;
        if self.session.start_ms() == 0.0 {
            self.session.reset(frame.time_ms, self.checks.len(), self.clock.now_ms());
        }
        match &self.journal_dir {
            Some(dir) if self.config.b(self.p.journal) => {
                let mut path = dir.clone();
                // snprintf(name, 64, "/session-%llu.jsonl", …)
                path.push(format!("/session-{}.jsonl", self.session.start_epoch_ms()));
                self.session.set_journal(Some(PathBuf::from(path)));
            }
            _ => self.session.set_journal(None),
        }

        if frame.world_changed {
            self.on_world_changed();
        }
        if frame.context != self.context {
            self.context = frame.context;
            self.session.bump();
        }
        self.context_detail = frame.context_detail.clone();
        let phase_update = self.match_.on_frame(frame.context, &frame.chat, self.time_ms);
        if phase_update.scene_changed {
            self.session.bump();
            self.prune_records();
        }
        let phase = self.match_.phase();
        self.recording = self.monitoring_enabled() && self.phase_recorded(phase);
        self.active = self.monitoring_enabled() && self.phase_analyzed(phase);
        self.stats.skipped_ticks += frame.skipped_ticks;
        if frame.skipped_ticks >= 5 {
            self.stall_until = cpp::max(self.stall_until, self.tick + 20);
        }

        // Update tracks (every entity in the player list; classification decides who is a player).
        self.local_id = -1;
        let mut local_name = Text::new();
        let (tick, time_ms) = (self.tick, self.time_ms);
        let bodies = std::mem::take(&mut self.bodies);
        for pf in &frame.players {
            if pf.entity_id < 0 {
                continue;
            }
            if pf.is_local {
                local_name = pf.name.clone();
            }
            let checks = &self.checks;
            // Somebody can come back with another number while the old one is still kept.
            if !pf.uuid.is_empty() && self.tracked.get(&pf.entity_id).is_none() {
                let gone = |id: &i32| !frame.players.iter().any(|p| p.entity_id == *id);
                let same = |id: &i32| {
                    self.tracked.get(id).is_some_and(|t| !t.track.is_empty() && t.track.cur().uuid == pf.uuid)
                        && gone(id)
                };
                if let Some(old) = self.tracked.keys().into_iter().find(same) {
                    leaves(self.tracked.get_mut(&old).expect("tracked"), checks, &mut self.left);
                }
            }
            let t = self.tracked.entry_or_insert_with(pf.entity_id, Tracked::default);
            if t.states.is_empty() {
                fresh_states(t, checks, &pf.uuid, &mut self.left);
            }
            // Entity id reuse with a different identity → start fresh.
            if !t.track.is_empty() && !pf.uuid.is_empty() && t.track.cur().uuid != pf.uuid {
                *t = Tracked::default();
                fresh_states(t, checks, &pf.uuid, &mut self.left);
            }
            if t.track.is_empty() {
                t.first_pos = pos(pf);
            }
            let body = bodies.get(&pf.entity_id).copied().unwrap_or_else(|| body::of_1_8_9(pf));
            t.track.push(pf, body, tick);
            t.last_seen = tick;
            t.obs.ticks_tracked += 1;
            if pf.tab_known {
                t.obs.ticks_unlisted = if pf.tab_listed { 0 } else { t.obs.ticks_unlisted + 1 };
            }
            t.obs.max_displacement = cpp::max(t.obs.max_displacement, (pos(pf) - t.first_pos).length());
            if pf.invisible {
                t.obs.ever_invisible = true;
            }
            if pf.is_local {
                self.local_id = pf.entity_id;
            }
        }
        // Drop entities no longer in the world.
        for id in self.tracked.keys() {
            let t = self.tracked.get(&id).expect("tracked");
            if tick - t.last_seen > 40 {
                if let Some(ri) = self.session.find(&t.record_key) {
                    let r = self.session.player_mut(ri);
                    if r.present {
                        r.present = false;
                        r.timeline.push_back(TimelineEvent::new(
                            TimelineKind::Left,
                            time_ms,
                            tick,
                            -1,
                            0,
                            0.0,
                            b"Left view",
                        ));
                        self.session.bump();
                    }
                }
                leaves(self.tracked.get_mut(&id).expect("tracked"), &self.checks, &mut self.left);
                self.tracked.remove(&id);
            }
        }
        self.classify_all(&local_name);
        // An entity reclassified as a non-player (e.g. a name collision) leaves the roster.
        for t in self.tracked.values() {
            if t.last_seen != tick || t.is_player() || t.record_key.is_empty() {
                continue;
            }
            if let Some(ri) = self.session.find(&t.record_key) {
                let r = self.session.player_mut(ri);
                if r.present && r.entity_id == t.track.entity_id() {
                    r.present = false;
                    self.session.bump();
                }
            }
        }
        self.stats.tracked_players =
            self.tracked.values().filter(|t| t.last_seen == tick && t.is_player()).count() as i32;

        if !self.recording {
            // Tracks keep updating (cheap, keeps history warm) but nothing is judged or recorded.
            self.recent_combat.clear();
            self.camera.cut();
            return;
        }

        self.detect_stall();
        self.follow_bursts();
        let all: Vec<i32> =
            self.tracked.iter().filter(|(_, t)| t.last_seen == tick && t.is_player()).map(|(&id, _)| id).collect();
        for &id in &all {
            let t = self.tracked.get_mut(&id).expect("tracked");
            let here = pos(t.track.cur());
            if self.bursts.iter().any(|(_, at, far)| (here - *at).length() <= *far) {
                t.track.beside_a_burst();
            }
            Self::compute_exemptions(t, tick, &self.config, &self.p, self.stall_until);
            // (1.8.9 has nothing that throws anybody like that.)
            t.ex.thrown = self.rules.game != Game::V1_8_9 && tick - t.track.last_throw_tick() <= 20;
            Self::update_relay_floor(&mut self.relay_floor, &t.track);
        }
        let nearest: Vec<f64> = all
            .iter()
            .map(|id| {
                let p = pos(self.tracked.get(id).expect("tracked").track.cur());
                let mut best = 1e9;
                for o in &all {
                    if o == id {
                        continue;
                    }
                    best = cpp::min(best, (pos(self.tracked.get(o).expect("tracked").track.cur()) - p).length());
                }
                best
            })
            .collect();
        for (id, best) in all.iter().zip(nearest) {
            self.tracked.get_mut(id).expect("tracked").ex.nearest_opponent = best;
        }

        // Records, then checks (only where the phase allows judging).
        for &id in &all {
            let ri = self.record_for(id);
            self.update_stats(id, ri);
            let judged = self.active && self.should_analyze(id);
            if judged {
                let mut states = self.take_states(id);
                for i in 0..self.checks.len() {
                    let c = &self.checks[i];
                    if !c.base.runs(&self.config) {
                        continue;
                    }
                    if c.base.sampling_on(&self.config) && c.imp.supports_tick_sampling() {
                        let t = &self.tracked.get(&id).expect("tracked").track;
                        if (tick + i64::from(t.entity_id())) % i64::from(c.base.sampling_interval(&self.config)) != 0 {
                            continue;
                        }
                        let local = if self.local_id >= 0 { self.track(self.local_id) } else { None };
                        if let Some(local) = local {
                            if (pos(t.cur()) - pos(local.cur())).length() > c.base.sampling_radius(&self.config) {
                                continue;
                            }
                        }
                    }
                    let state = states[i].as_mut();
                    self.run_check(i, |c, ctx, tracked| {
                        c.imp.on_tick(ctx, &tracked.get(&id).expect("tracked").track, state);
                    });
                }
                self.put_states(id, states);
            }
            if tick % 10 == 0 {
                self.sample_history(ri, judged);
            }
        }

        // Combat events (players only: an NPC never attacks, and hits on NPCs are not evidence).
        let settle = self.config.i(self.p.settle_ticks);
        let cs = CombatSettings {
            swing_window_ticks: self.config.i(self.p.swing_window),
            settle_ticks: if self.rules.game == Game::V1_8_9 { settle } else { settle.max(TURN_ARRIVES_WITHIN) },
            compensation_ticks: self.config.i(self.p.comp_ticks),
            candidate_range: self.config.value(self.p.combat_range),
            game: self.rules.game,
        };
        if self.active {
            let tracks: Vec<&PlayerTrack> =
                all.iter().map(|id| &self.tracked.get(id).expect("tracked").track).collect();
            self.combat.update(tick, time_ms, &tracks, &cs);
        } else {
            self.recent_combat.clear();
        }
        let events: Vec<CombatEvent> = if self.active { self.combat.ready().to_vec() } else { Vec::new() };
        for ev in events {
            if !self.tracked.contains_key(&ev.attacker) || !self.tracked.contains_key(&ev.victim) {
                continue;
            }
            self.stats.combat_events += 1;
            self.recent_combat.push(ev.clone());
            if self.recent_combat.len() > 64 {
                self.recent_combat.remove(0);
            }
            self.film_hit(&ev);
            let ra = self.record_for(ev.attacker);
            let rv = self.record_for(ev.victim);
            self.session.player_mut(ra).stats.hits_landed += 1;
            self.session.player_mut(rv).stats.hits_taken += 1;
            if ev.certainty >= 0.99 {
                let s = &mut self.session.player_mut(ra).stats;
                s.reach_sum += ev.reach;
                s.reach_samples += 1;
                s.reach_max = cpp::max(s.reach_max, ev.reach);
                s.aim_outside_sum += ev.aim_outside;
                s.reach_recent.push_back(ev.reach as f32);
                while s.reach_recent.len() > 120 {
                    s.reach_recent.pop_front();
                }
            }
            let victim_name = self.tracked.get(&ev.victim).expect("tracked").track.name().to_vec();
            let attacker_name = self.tracked.get(&ev.attacker).expect("tracked").track.name().to_vec();
            self.session.player_mut(ra).timeline.push_back(TimelineEvent::new(
                TimelineKind::Hit,
                ev.time_ms,
                ev.tick,
                -1,
                ev.id,
                ev.reach as f32,
                &cpp::cat(&[b"Hit ", &victim_name]),
            ));
            self.session.player_mut(rv).timeline.push_back(TimelineEvent::new(
                TimelineKind::Hurt,
                ev.time_ms,
                ev.tick,
                -1,
                ev.id,
                ev.reach as f32,
                &cpp::cat(&[b"Hit by ", &attacker_name]),
            ));
            let judge_attacker = self.should_analyze(ev.attacker);
            let judge_victim = self.should_analyze(ev.victim);
            let mut att_states = self.take_states(ev.attacker);
            let mut vic_states = self.take_states(ev.victim);
            for i in 0..self.checks.len() {
                if !self.checks[i].base.runs(&self.config) {
                    continue;
                }
                if judge_attacker {
                    let state = att_states[i].as_mut();
                    self.run_check(i, |c, ctx, tracked| {
                        let a = &tracked.get(&ev.attacker).expect("tracked").track;
                        let v = &tracked.get(&ev.victim).expect("tracked").track;
                        c.imp.on_combat(ctx, &ev, a, v, state);
                    });
                }
                // Some checks (Velocity) judge the victim's response to the hit.
                if judge_victim {
                    let state = vic_states[i].as_mut();
                    self.run_check(i, |c, ctx, tracked| {
                        let a = &tracked.get(&ev.attacker).expect("tracked").track;
                        let v = &tracked.get(&ev.victim).expect("tracked").track;
                        c.imp.on_hit_taken(ctx, &ev, a, v, state);
                    });
                }
            }
            self.put_states(ev.victim, vic_states);
            self.put_states(ev.attacker, att_states);
        }

        self.film_tick();

        // Bound timelines.
        for r in self.session.players_mut() {
            while r.timeline.len() > 1500 {
                r.timeline.pop_front();
            }
        }

        if self.time_ms - self.last_history_flush_ms > 60000.0 {
            self.last_history_flush_ms = self.time_ms;
            self.flush_history();
        }

        let micros = t0.elapsed().as_secs_f64() * 1e6;
        self.stats.ticks_processed += 1;
        self.stats.avg_tick_micros =
            if self.stats.avg_tick_micros == 0.0 { micros } else { self.stats.avg_tick_micros * 0.98 + micros * 0.02 };
        self.stats.peak_tick_micros = cpp::max(self.stats.peak_tick_micros * 0.999, micros);
    }
}

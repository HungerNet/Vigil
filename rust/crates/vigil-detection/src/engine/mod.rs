//! The per-frame pipeline.
//!
//! Per frame: phase & scene → tracks → who is a player (NPCs, duplicates) → records (relevance,
//! presence) → exemptions (incl. server stalls) → checks → combat → history. The engine reads
//! nothing but its frames and its `EngineConfig`; entities are visited in the order of [`HashOrder`], which decides ids and ties.
//!
//! Persistence sinks, set by the host: the user's marks file (`set_marks_path`),
//! the cross-session history (`set_history_path`, flushed at `reset_session` and every 60 s of
//! engine time), the session journal (`set_journal_directory`) and the "detections" log channel
//! (`set_log`). They never influence a decision. Wall-clock reads go through the injected
//! [`Clock`].

mod findings;
mod frame;
mod people;

use crate::body::Body;
use crate::check::{Check, Exemptions};
use crate::checks::{create_all_checks, create_modern_checks, create_newer_checks};
use crate::clock::Clock;
use crate::combat::{CombatEvent, CombatResolver};
use crate::config::{ConfigRead, NO_PARAM, ParamId, SchemaBuilder, WarnFn, range};
use crate::crowd::Crowd;
use crate::evidence::Text;
use crate::hashorder::{FastMap, HashOrder};
use crate::lists::Fifo;
use crate::marks::Marks;
use crate::matchtracker::{GamePhase, MatchTracker};
use crate::printf::Arg;
use crate::roster::{EntityKind, EntityObservation, EntityVerdict};
use crate::rules::{Game, Rules, Standing};
use crate::session::{Alert, DebugLine, PlayerRecord, Session, TimelineEvent, TimelineKind};
use crate::sinks::{LogSink, LogSlot, writef_message};
use crate::track::PlayerTrack;
use crate::types::{GameContext, Tick, Vec3};
use std::any::Any;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use vigil_formats::config::{EngineConfig, Schema};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStats {
    pub avg_tick_micros: f64,
    pub peak_tick_micros: f64,
    pub tracked_players: i32,
    pub filtered_entities: i32,
    pub ticks_processed: u64,
    pub skipped_ticks: i32,
    pub combat_events: i32,
    pub stalls: i32,
    pub pruned_records: i32,
}

/// How Vigil treats a listed player right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerState {
    pub listed: bool,
    pub local: bool,
    pub teammate: bool,
    pub exempt: bool,
    pub in_this_game: bool,
    pub judged: bool,
}

/// An entity in the player list that Vigil does not treat as a player.
#[derive(Clone, Debug, PartialEq)]
pub struct FilteredEntity {
    pub entity_id: i32,
    pub name: Text,
    pub kind: EntityKind,
    pub reason: Text,
}

/// One entity the engine tracks (`Engine::Tracked`).
#[derive(Debug, Default)]
pub struct Tracked {
    pub track: PlayerTrack,
    pub(crate) states: Vec<Box<dyn Any + Send + Sync>>,
    pub ex: Exemptions,
    pub last_seen: Tick,
    pub record_key: Text,
    pub obs: EntityObservation,
    pub first_pos: Vec3,
    pub verdict: EntityVerdict,
    pub pending: bool,
}

impl Tracked {
    pub fn is_player(&self) -> bool {
        self.verdict.kind == EntityKind::Player && !self.pending
    }
}

/// With the numbers of their checks.
type States = Vec<(usize, Box<dyn Any + Send + Sync>)>;
/// Of so many players who left something is remembered.
const LEFT: usize = 128;

/// What the checks know of a player who comes: of a new one nothing.
fn fresh_states(t: &mut Tracked, checks: &[Check], uuid: &Text, left: &mut VecDeque<(Text, States)>) {
    t.states = checks.iter().map(|c| c.imp.create_state()).collect();
    if let Some(at) = left.iter().rposition(|l| !uuid.is_empty() && l.0 == *uuid)
        && let Some((_, known)) = left.remove(at)
    {
        for (check, state) in known {
            t.states[check] = state;
        }
    }
}

/// What remains of a player who goes ([`CheckImpl::remembers`](crate::check::CheckImpl::remembers)).
fn leaves(t: &mut Tracked, checks: &[Check], left: &mut VecDeque<(Text, States)>) {
    if t.track.is_empty() || t.track.cur().uuid.is_empty() {
        return;
    }
    let states = std::mem::take(&mut t.states).into_iter().enumerate();
    let known: States = states.filter_map(|(i, mut s)| checks[i].imp.remembers(s.as_mut()).then_some((i, s))).collect();
    if known.is_empty() {
        return;
    }
    let uuid = t.track.cur().uuid.clone();
    left.retain(|l| l.0 != uuid);
    left.push_back((uuid, known));
    if left.len() > LEFT {
        left.pop_front();
    }
}

#[derive(Debug, Default)]
struct GlobalParams {
    monitoring: ParamId,
    run_in_game: ParamId,
    run_pregame: ParamId,
    run_lobby: ParamId,
    run_replay: ParamId,
    analyze_self: ParamId,
    /// Whether to judge teammates; [`Engine::new`] has the C++ engine's setting, which says the opposite.
    teammates: ParamId,
    teammates_as_cpp: bool,
    kb_ticks: ParamId,
    teleport_ticks: ParamId,
    ice_ticks: ParamId,
    fresh_ticks: ParamId,
    swing_window: ParamId,
    settle_ticks: ParamId,
    comp_ticks: ParamId,
    combat_range: ParamId,
    journal: ParamId,
    history: ParamId,
}

#[derive(Debug)]
pub struct Engine {
    checks: Vec<Check>,
    tracked: HashOrder<i32, Tracked>,
    combat: CombatResolver,
    session: Session,
    match_: MatchTracker,
    marks: Marks,
    alerts: VecDeque<Alert>,
    debug_log: Fifo<DebugLine>,
    recent_combat: Vec<CombatEvent>,
    /// What some checks still know of players who are not there any more, by their UUID; the one who left last is the last.
    left: VecDeque<(Text, States)>,
    filtered: Vec<FilteredEntity>,
    stats: EngineStats,
    tick: Tick,
    time_ms: f64,
    context: GameContext,
    context_detail: Text,
    active: bool,
    recording: bool,
    local_id: i32,
    alert_seq: u64,
    relay_floor: i32,
    crowd: Crowd,
    /// Newer than 1.8.9: where a mace or a wind charge has just thrown up whoever stood near.
    bursts: Vec<(Tick, Vec3, f64)>,
    last_history_flush_ms: f64,
    stall_until: Tick,
    no_update_run: i32,
    schema: SchemaBuilder,
    config: EngineConfig,
    p: GlobalParams,
    clock: Clock,
    history_path: Option<PathBuf>,
    journal_dir: Option<OsString>,
    log: LogSlot,
    rules: Rules,
    /// Of the next frame's players, where a newer version than 1.8.9 is played.
    bodies: FastMap<i32, Body>,
    careful: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Creates the checks, declares every parameter, starts on the
    /// schema's defaults. With the first engine's checks only, whose results are kept to compare with; what is played has
    /// [`Engine::of`].
    pub fn new() -> Engine {
        Self::with(create_all_checks(false, false), true)
    }

    /// The engine whose declaration (the bytes of its schema's document) this is.
    pub fn declared_as(document: &[u8]) -> Option<Engine> {
        let all = std::iter::once_with(Self::new).chain([Game::V1_8_9, Game::V1_21_11].into_iter().map(Self::of));
        all.into_iter().find(|e| e.schema().to_json() == document)
    }

    /// With the checks that this version of Minecraft has: 1.8.9's, and from 1.21.11 on those for what has come since. (How they judge is
    /// told by [`Engine::set_rules`].)
    pub fn of(game: Game) -> Engine {
        let mut checks = create_all_checks(true, game != Game::V1_8_9);
        if game != Game::V1_8_9 {
            checks.extend(create_modern_checks());
        } else {
            checks.extend(create_newer_checks());
        }
        Self::with(checks, false)
    }

    fn with(mut checks: Vec<Check>, as_cpp: bool) -> Engine {
        let mut schema = SchemaBuilder::default();
        let p = register_global_params(&mut schema, as_cpp);
        for (i, c) in checks.iter_mut().enumerate() {
            c.base.index = i as i32;
            c.register_all(&mut schema);
        }
        let config = EngineConfig::defaults(&schema.schema);
        let clock = Clock::system();
        let mut session = Session::default();
        session.reset(0.0, checks.len(), clock.now_ms());
        let mut engine = Engine {
            checks,
            tracked: HashOrder::new(),
            combat: CombatResolver::default(),
            session,
            match_: MatchTracker::default(),
            marks: Marks::default(),
            alerts: VecDeque::new(),
            debug_log: Fifo::new(),
            recent_combat: Vec::new(),
            left: VecDeque::new(),
            filtered: Vec::new(),
            stats: EngineStats::default(),
            tick: 0,
            time_ms: 0.0,
            context: GameContext::Unknown,
            context_detail: Text::new(),
            active: false,
            recording: false,
            local_id: -1,
            alert_seq: 0,
            relay_floor: 0,
            crowd: Crowd::default(),
            bursts: Vec::new(),
            last_history_flush_ms: 0.0,
            stall_until: -1,
            no_update_run: 0,
            schema,
            config,
            p,
            clock,
            history_path: None,
            journal_dir: None,
            log: LogSlot::default(),
            rules: Rules::default(),
            bodies: FastMap::default(),
            careful: true,
        };
        engine.follow_rules();
        engine
    }

    // ── Configuration ────────────────────────────────────────────────────────────────────────

    pub fn schema(&self) -> &Schema {
        &self.schema.schema
    }

    /// The warning predicate of each parameter (`ParamSpec::warnWhen`).
    pub fn warn_predicates(&self) -> &[Option<WarnFn>] {
        &self.schema.warn
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// `setConfig`: takes effect from the next frame; refuses a snapshot of another schema.
    pub fn set_config(&mut self, config: &EngineConfig) -> bool {
        if config.values.len() != self.schema.schema.params.len() {
            return false;
        }
        self.config = config.clone();
        true
    }

    /// The version that is played, and with it what each check may do; takes effect from the next frame.
    pub fn set_rules(&mut self, rules: Rules) {
        if rules == self.rules {
            return;
        }
        self.rules = rules;
        self.follow_rules();
    }
    fn follow_rules(&mut self) {
        let rules = self.rules;
        // (The C++ engine knew no beta.)
        let all_on = self.p.teammates_as_cpp && rules.game == Game::V1_8_9;
        for c in &mut self.checks {
            c.base.standing = if all_on { Standing::On } else { rules.game.standing_with(c.base.id, rules.combat) };
            for i in &mut c.base.indicators {
                i.unavailable = rules.game.missing(c.base.id, i.id);
            }
        }
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// The bodies that belong to the players of the next frame; whoever is not among them is as everyone was in 1.8.9.
    pub fn set_bodies(&mut self, bodies: Vec<(i32, Body)>) {
        self.bodies = bodies.into_iter().collect();
    }

    /// The check only collects evidence: it is in beta, and the user has not asked for alerts from such checks.
    pub fn only_collects(&self, check: usize) -> bool {
        matches!(self.checks[check].base.standing, Standing::Trial(_)) && !self.rules.trial_alerts
    }

    /// Whether positions are read with what they leave out ([`PlayerTrack::set_careful`]). On; off where the engine is compared
    /// with frozen results that are older.
    pub fn set_careful(&mut self, on: bool) {
        self.careful = on;
    }

    /// Replaces the user's marks (they take the engine's clock).
    pub fn set_marks(&mut self, mut marks: Marks) {
        marks.set_clock(self.clock.clone());
        self.marks = marks;
    }

    pub fn marks(&self) -> &Marks {
        &self.marks
    }

    pub fn marks_mut(&mut self) -> &mut Marks {
        &mut self.marks
    }

    // ── Persistence hooks (set by the host) ──────────────────────────────────────────────────

    /// The wall clock the engine and its marks read (default: the system clock).
    pub fn set_clock(&mut self, clock: Clock) {
        self.marks.set_clock(clock.clone());
        self.clock = clock;
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// `setMarksPath`: loads the marks file; every change is saved to it.
    pub fn set_marks_path(&mut self, path: &Path) {
        self.marks.set_path(path);
    }

    /// `setHistoryPath`: remembers the path and loads the history.
    pub fn set_history_path(&mut self, path: &Path) {
        self.history_path = Some(path.to_path_buf());
        self.session.load_history(std::fs::read(path).ok().as_deref());
    }

    /// The history a file with these bytes holds (`None`: no file), without a path: nothing is ever written back.
    pub fn load_history(&mut self, bytes: Option<&[u8]>) {
        self.session.load_history(bytes);
    }

    /// `setJournalDirectory`.
    pub fn set_journal_directory(&mut self, dir: &Path) {
        self.journal_dir = if dir.as_os_str().is_empty() { None } else { Some(dir.as_os_str().to_owned()) };
    }

    /// Where the "detections" log lines go (`None`: nowhere).
    pub fn set_log(&mut self, sink: Option<Box<dyn LogSink>>) {
        self.log = LogSlot(sink);
    }

    // ── Reads ────────────────────────────────────────────────────────────────────────────────

    pub fn checks(&self) -> &[Check] {
        &self.checks
    }

    pub fn check_by_id(&self, id: &str) -> Option<&Check> {
        self.checks.iter().find(|c| c.base.id == id)
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn alerts(&self) -> &VecDeque<Alert> {
        &self.alerts
    }

    pub fn alert_seq(&self) -> u64 {
        self.alert_seq
    }

    pub fn debug_log(&self) -> &Fifo<DebugLine> {
        &self.debug_log
    }

    pub fn stats(&self) -> &EngineStats {
        &self.stats
    }

    pub fn context(&self) -> GameContext {
        self.context
    }

    pub fn context_detail(&self) -> &[u8] {
        &self.context_detail
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn recording(&self) -> bool {
        self.recording
    }

    pub fn monitoring_enabled(&self) -> bool {
        self.monitoring_enabled_in(&self.config)
    }

    pub fn monitoring_enabled_in(&self, c: &EngineConfig) -> bool {
        self.p.monitoring != NO_PARAM && !c.values.is_empty() && c.b(self.p.monitoring)
    }

    pub fn last_tick(&self) -> Tick {
        self.tick
    }

    pub fn last_time_ms(&self) -> f64 {
        self.time_ms
    }

    pub fn recent_combat(&self) -> &[CombatEvent] {
        &self.recent_combat
    }

    pub fn match_tracker(&self) -> &MatchTracker {
        &self.match_
    }

    pub fn phase(&self) -> GamePhase {
        self.match_.phase()
    }

    pub fn scene(&self) -> i32 {
        self.match_.scene()
    }

    pub fn in_this_game(&self, r: &PlayerRecord) -> bool {
        r.scene == self.match_.scene()
    }

    pub fn filtered(&self) -> &[FilteredEntity] {
        &self.filtered
    }

    pub fn stalled(&self) -> bool {
        self.tick < self.stall_until
    }

    /// The tick until which the world is treated as stalled (`stalled()` compares it; a view of the
    /// engine carries the value itself).
    pub fn stall_until(&self) -> Tick {
        self.stall_until
    }

    /// What a check remembers of an entity.
    #[cfg(test)]
    pub(crate) fn remembered<S: Any>(&self, entity_id: i32, check: &str) -> &S {
        let k = self.checks.iter().position(|c| c.base.id == check).expect("a check of this engine");
        self.tracked.get(&entity_id).expect("an entity that is tracked").states[k]
            .downcast_ref()
            .expect("its own state")
    }
    pub fn track(&self, entity_id: i32) -> Option<&PlayerTrack> {
        self.tracked.get(&entity_id).map(|t| &t.track)
    }

    pub fn player_state(&self, r: &PlayerRecord) -> PlayerState {
        self.player_state_in(r, &self.config)
    }

    pub fn player_state_in(&self, r: &PlayerRecord, c: &EngineConfig) -> PlayerState {
        let exempt = self.marks.exempt(&r.key);
        PlayerState {
            listed: true,
            local: r.local,
            teammate: r.teammate,
            exempt,
            in_this_game: self.in_this_game(r),
            judged: !exempt
                && (!r.local || c.b(self.p.analyze_self))
                && (!r.teammate || self.judges_teammates() || self.context == GameContext::Replay),
        }
    }

    // ── Session lifecycle ────────────────────────────────────────────────────────────────────

    /// Entity ids become invalid; the session continues.
    pub fn on_world_changed(&mut self) {
        for id in self.tracked.keys() {
            leaves(self.tracked.get_mut(&id).expect("tracked"), &self.checks, &mut self.left);
        }
        self.tracked.clear();
        self.combat.reset();
        self.recent_combat.clear();
        self.crowd.clear();
        self.bursts.clear();
        self.filtered.clear();
        self.local_id = -1;
        self.no_update_run = 0;
        self.stall_until = -1;
        self.match_.on_world_changed();
        let (t, tick) = (self.time_ms, self.tick);
        for r in self.session.players_mut() {
            if r.present {
                r.present = false;
                r.timeline.push_back(TimelineEvent::new(
                    TimelineKind::Left,
                    t,
                    tick,
                    -1,
                    0,
                    0.0,
                    b"Left view (world changed)",
                ));
            }
        }
        self.session.bump();
    }

    pub fn reset_session(&mut self, now_ms: f64) {
        self.flush_history();
        self.session.reset(now_ms, self.checks.len(), self.clock.now_ms());
        self.tracked.clear();
        self.left.clear();
        self.combat.reset();
        self.alerts.clear();
        self.debug_log.clear();
        self.recent_combat.clear();
        self.stats = EngineStats::default();
        self.relay_floor = 0;
        self.crowd.clear();
        self.bursts.clear();
    }

    /// `flushHistory`: writes history/players.json (`data.history` on and a path set).
    pub fn flush_history(&mut self) {
        if self.p.history != NO_PARAM && self.config.b(self.p.history) {
            if let Some(path) = &self.history_path {
                self.session.save_history(path, self.clock.now_ms());
            }
        }
    }

    fn log_line(&mut self, f: &str, args: &[Arg<'_>]) {
        if let Some(sink) = self.log.0.as_mut() {
            sink.write("detections", &writef_message(f, args));
        }
    }
}

/// `Engine::registerGlobalParams`; `as_cpp`: with whom the C++ engine judged, else everybody, the user and their team as well.
fn register_global_params(s: &mut SchemaBuilder, as_cpp: bool) -> GlobalParams {
    let mut p = GlobalParams {
        monitoring: s.add_bool(
            "general.monitoring",
            "Monitoring",
            true,
            "Master switch. When off, Vigil observes nothing and all checks are idle.",
            "Monitoring",
            false,
        ),
        run_in_game: s.add_bool(
            "general.runIn.game",
            "In games",
            true,
            "Analyze players during matches (Bed Wars, Duels, SkyWars and similar).",
            "Where checks run",
            false,
        ),
        run_replay: s.add_bool(
            "general.runIn.replay",
            "Replays & Atlas",
            true,
            "Analyze players while watching Hypixel replays or reviewing Atlas reports.",
            "Where checks run",
            false,
        ),
        ..GlobalParams::default()
    };
    p.run_pregame = s.add_bool(
        "general.runIn.pregame",
        "Pre-game queues",
        false,
        "Analyze players while waiting for a match to start. They are always listed under This game; this decides whether checks judge them before the match.",
        "Where checks run",
        false,
    );
    p.run_lobby = s.add_bool(
        "general.runIn.lobby",
        "Main lobbies",
        false,
        "Analyze players in main lobbies. Lobbies contain parkour, launch pads and other mechanics that resemble cheats.",
        "Where checks run",
        false,
    );
    s.warn(
        p.run_lobby,
        "Lobby mechanics (launch pads, parkour, double jump) produce movement that resembles cheats.",
        |v| v.b(),
    );
    p.teammates_as_cpp = as_cpp;
    if as_cpp {
        p.analyze_self = s.add_bool(
            "general.analyzeSelf",
            "Analyze yourself",
            false,
            "Runs every check on your own player. Use it to calibrate thresholds: anything Vigil reports about you while playing legitimately is a false positive.",
            "Calibration",
            false,
        );
        p.teammates = s.add_bool(
            "exempt.teammates",
            "Ignore teammates",
            true,
            "Skip players on your team (resolved from scoreboard team colors).",
            "Exemptions",
            false,
        );
    } else {
        // (Keys of their own: the old ones are in every configuration file, with the old defaults.)
        p.analyze_self = s.add_bool(
            "general.judge.self",
            "Analyze yourself",
            true,
            "Runs every check on your own player as well. What Vigil reports about you while you play by hand is a false alarm.",
            "Who is analyzed",
            false,
        );
        p.teammates = s.add_bool(
            "general.judge.teammates",
            "Analyze teammates",
            true,
            "Runs every check on the players of your team as well (known by the colors of the scoreboard).",
            "Who is analyzed",
            false,
        );
    }
    p.kb_ticks = s.add_int(
        "exempt.knockbackTicks",
        "Knockback grace",
        30,
        range(0.0, 100.0, 1.0, 0, "ticks"),
        "After a player takes damage, movement checks ignore them for this long. Fireballs and TNT can launch players far beyond normal speed.",
        "Exemptions",
        false,
    );
    s.warn(p.kb_ticks, "A short grace lets fireball/TNT knockback count as speed.", |v| v.i() < 15);
    p.teleport_ticks = s.add_int(
        "exempt.teleportTicks",
        "Teleport grace",
        20,
        range(0.0, 100.0, 1.0, 0, "ticks"),
        "Movement checks ignore a player for this long after a teleport (respawn, pearl, server correction).",
        "Exemptions",
        true,
    );
    p.ice_ticks = s.add_int(
        "exempt.iceTicks",
        "Ice grace",
        40,
        range(0.0, 200.0, 1.0, 0, "ticks"),
        "Speed-related checks ignore a player for this long after touching ice or packed ice.",
        "Exemptions",
        true,
    );
    p.fresh_ticks = s.add_int(
        "exempt.freshTicks",
        "Warm-up",
        20,
        range(0.0, 100.0, 1.0, 0, "ticks"),
        "Players are observed for this long before any check judges them.",
        "Exemptions",
        true,
    );
    p.swing_window = s.add_int(
        "combat.swingWindow",
        "Swing \u{2192} hurt window",
        2,
        range(0.0, 6.0, 1.0, 0, "ticks"),
        "How many ticks may separate an attacker's swing from the victim's hurt animation for the hit to be attributed.",
        "Hit attribution",
        true,
    );
    p.settle_ticks = s.add_int(
        "combat.settleTicks",
        "Settle delay",
        3,
        range(0.0, 10.0, 1.0, 0, "ticks"),
        "Hits are evaluated after this delay so late position and rotation packets are included.",
        "Hit attribution",
        true,
    );
    p.comp_ticks = s.add_int(
        "combat.compensationTicks",
        "Latency compensation",
        5,
        range(0.0, 12.0, 1.0, 0, "ticks"),
        "How far back the victim's positions are considered when measuring reach and aim. Covers the attacker's ping and entity interpolation.",
        "Hit attribution",
        true,
    );
    s.warn(
        p.comp_ticks,
        "Low compensation measures against positions the attacker may never have seen; laggy players will look like they reach.",
        |v| v.i() < 3,
    );
    p.combat_range = s.add_float(
        "combat.range",
        "Candidate range",
        6.0,
        range(3.5, 10.0, 0.5, 1, "blocks"),
        "Swinging players farther than this from the victim are not considered as the attacker.",
        "Hit attribution",
        true,
    );
    p.journal = s.add_bool(
        "data.journal",
        "Session journal",
        true,
        "Write every detection and its evidence to sessions/ as JSON lines.",
        "Data",
        false,
    );
    p.history = s.add_bool(
        "data.history",
        "Player history",
        true,
        "Remember players with evidence across sessions (name, sessions, detections, peak suspicion) in history/players.json.",
        "Data",
        false,
    );
    p
}

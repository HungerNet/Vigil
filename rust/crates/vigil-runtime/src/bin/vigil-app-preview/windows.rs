//! vigil-app-preview — the interface through this runtime's own host and drivers, outside the game: a simulated arena (legitimate
//! players and players who cheat in known ways) under the engine host, and the interface behind the UI driver, as in Vigil.dll. The
//! interface's instruments run it (`page_parity.py`, `ui_workflows.py`, `ui_switch.py`): their frozen
//! references depend on its arena, demo data, command line and printed lines.
//!
//!   vigil-app-preview                       an interactive window (Esc closes and opens the interface)
//!   vigil-app-preview --shot … --soft       in memory, without a graphics card
//!   vigil-app-preview --shot … --both       in memory and on the graphics card: the first is written, the second must be close
//!   vigil-app-preview … --core V            with modern OpenGL of version V (32 for 3.2), in a context that has only that
//!   vigil-app-preview --shot out.png [--page P] [--theme 0..8] [--size WxH] [--script file] [--trace probe] …
//!   vigil-app-preview … --game G            as in that game, and not as a preview: "inject lunar none 1.8.9", "mod vanilla fabric 26.4.1"
//!   vigil-app-preview … --newer V[=fetch|fetching|failed|ready]   with a newer version of Vigil, as the mod tells of it
//!   vigil-app-preview … --rules R           with the checks and the combat of a version as it is played: "26.4.1 modern", "1.21.11 1.8",
//!                                           "1.8.9 1.8" (without it: those of 1.8.9)
//!
//! Exit codes: 0 written or closed, 1 an output error, 2 usage, 77 no OpenGL framebuffer objects (CTest skips).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use vigil_app::compatibility;
use vigil_app::host::{
    ActivityKind, FaceTexture, FilmInfo, FilmsInfo, LiveState, RuntimeStatus, SignalStatus, TraceInfo,
};
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_detection::types::{GameContext, PlayerFrame, Vec3, WorldFrame, pitch_towards, yaw_towards};
use vigil_formats::json::format_g;
use vigil_runtime::declarations::{
    register_combat_setting, register_engine_settings, register_film_settings, register_interface_settings,
    register_mod_settings, register_runtime_settings, register_storage_settings, register_trial_setting,
};
use vigil_runtime::host::{EngineHost, EngineState, HostFiles, HostOptions};
use vigil_runtime::host_parity::fnv;
use vigil_runtime::parts::services::IdentityHooks;
use vigil_runtime::registry::{SettingType, Settings};
use vigil_runtime::services::{ServicesDriver, identity_config};
use vigil_runtime::support::SettingsSync;
use vigil_runtime::ui_driver::{Cursor, EngineRef, UiDriver};
use vigil_runtime::ui_host::{self, Host};
use vigil_runtime::{clock, log, utilities};
use vigil_services::service::{Config, FetchResult};
use vigil_ui::draw::{Backend, DrawList, Frame, Shape, Texture, Vertex};
use vigil_ui::gl::Gl;
use vigil_ui::soft::Soft;
use vigil_ui::stage::{Place, Stage};
use vigil_ui::sys::*;
use vigil_ui::{png, sys};

// ── The simulated arena ──────────────────────────────────────────────────────────────────────────

/// `std::mt19937`.
struct Mt19937 {
    s: [u32; 624],
    i: usize,
}

impl Mt19937 {
    fn new(seed: u32) -> Self {
        let mut s = [0u32; 624];
        s[0] = seed;
        for i in 1..624 {
            s[i] = 1_812_433_253u32.wrapping_mul(s[i - 1] ^ (s[i - 1] >> 30)).wrapping_add(i as u32);
        }
        Mt19937 { s, i: 624 }
    }
    fn next(&mut self) -> u32 {
        if self.i == 624 {
            for k in 0..624 {
                let y = (self.s[k] & 0x8000_0000) | (self.s[(k + 1) % 624] & 0x7FFF_FFFF);
                self.s[k] = self.s[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_B0DF } else { 0 };
            }
            self.i = 0;
        }
        let mut y = self.s[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }
}

/// `Sim`: one player.
struct Sim {
    f: PlayerFrame,
    pos: Vec3,
    motion: Vec3,
    move_yaw: f64,
    swing_ticks: i32,
}

impl Sim {
    fn new(id: i32, name: &str, x: f64, z: f64) -> Self {
        let f = PlayerFrame {
            entity_id: id,
            name: name.into(),
            uuid: format!("5f1c{id:04x}-7a2b-4c3d-9e8f-{:012}", id * 7919).into(),
            on_ground: true,
            server_position: true,
            potions_known: true,
            block_below: 2,
            block_above_head: 0,
            held_item: 276,
            health: 20.0,
            ..PlayerFrame::default()
        };
        Sim { f, pos: Vec3::new(x, 64.0, z), motion: Vec3::default(), move_yaw: 0.0, swing_ticks: -1 }
    }
    fn anim(&mut self) {
        if self.swing_ticks >= 0 {
            self.swing_ticks += 1;
            if self.swing_ticks >= 6 {
                self.swing_ticks = -1;
                self.f.swing_in_progress = false;
                self.f.swing_progress = 0;
            } else {
                self.f.swing_progress = self.swing_ticks;
            }
        }
        if self.f.hurt_time > 0 {
            self.f.hurt_time -= 1;
        }
    }
    fn swing(&mut self) {
        self.swing_ticks = 0;
        self.f.swing_in_progress = true;
        self.f.swing_progress = 0;
    }
    fn hurt(&mut self) {
        self.f.hurt_time = 10;
    }
    fn look_at(&mut self, o: Vec3) {
        let eye = Vec3::new(self.pos.x, self.pos.y + 1.62, self.pos.z);
        let c = Vec3::new(o.x, o.y + 0.9, o.z);
        self.f.yaw = yaw_towards(&eye, &c) as f32;
        self.f.pitch = pitch_towards(&eye, &c) as f32;
    }
    fn physics(&mut self, input: f64, jump: bool, speed_override: f64) {
        let rad = self.move_yaw * std::f64::consts::PI / 180.0;
        let fwd = Vec3::new(-rad.sin(), 0.0, rad.cos());
        self.f.sprinting = input > 0.0;
        if speed_override > 0.0 {
            self.pos = self.pos + fwd * speed_override;
            if self.f.on_ground && jump {
                self.motion.y = 0.25;
                self.f.on_ground = false;
                self.pos.y += 0.01;
            }
        } else {
            let (push, drag) = if self.f.on_ground {
                if jump {
                    self.motion.y = 0.42;
                    if self.f.sprinting {
                        self.motion = self.motion + fwd * 0.2;
                    }
                }
                (0.13, 0.546)
            } else {
                (0.026, 0.91)
            };
            self.motion = self.motion + fwd * (push * input);
            self.pos = self.pos + self.motion.horizontal();
            self.motion.x *= drag;
            self.motion.z *= drag;
        }
        self.pos.y += self.motion.y;
        self.fall(0.0);
    }
    /// The ground at y 64, and gravity above it.
    fn fall(&mut self, landed: f64) {
        if self.pos.y <= 64.0 {
            self.pos.y = 64.0;
            self.motion.y = landed;
            self.f.on_ground = true;
        } else {
            self.f.on_ground = false;
            self.motion.y = (self.motion.y - 0.08) * 0.98;
        }
    }
    fn frame(&self) -> PlayerFrame {
        let grid = |v: f64| (v * 32.0).round() / 32.0;
        let angle = |v: f32| ((f64::from(v) / 1.40625).round() * 1.40625) as f32;
        PlayerFrame {
            pos: [grid(self.pos.x), grid(self.pos.y), grid(self.pos.z)],
            yaw: angle(self.f.yaw),
            pitch: angle(self.f.pitch),
            ..self.f.clone()
        }
    }
}

const BRIGHTWATER: usize = 1;
const TIDEWALKER: usize = 2;
const KESTREL: usize = 3;
const NIMBUS: usize = 4;
const VALE: usize = 5;
const MORROW: usize = 6;
const FENNICK: usize = 7;
const LOWHOP: usize = 8;
const QUILL: usize = 9;
const SORREL: usize = 10;
const HARROW: usize = 11;
const ASHEN: usize = 12;
const WREN: usize = 13;

/// `Arena`: legitimate players and players running specific cheats, in bursts.
struct Arena {
    sims: Vec<Sim>,
    earlier: Vec<Sim>,
    previous_game: bool,
    world_change_pending: bool,
    rng: Mt19937,
}

fn phase(t: i32, seed: i32) -> bool {
    ((t / 400) + seed) % 3 != 0
}

impl Arena {
    fn new() -> Self {
        let players: [(&str, f64, f64); 16] = [
            ("You", 5.0, -10.0),
            ("Brightwater", 0.0, 0.0),
            ("tidewalker", 0.0, 2.6),
            ("Kestrel", 20.0, 0.0),
            ("Nimbus", 17.8, 0.6),
            ("Vale", 22.2, 0.6),
            ("Morrow", 0.0, 20.0),
            ("Fennick", 0.0, 24.3),
            ("Lowhop_", 40.0, 40.0),
            ("Quill", -20.0, 0.0),
            ("Sorrel", -20.0, 3.0),
            ("Harrow", -20.0, 17.4),
            ("Ashen", -20.0, 20.0),
            ("Wren", 60.0, -30.0),
            ("Disguised", 64.0, -26.0),
            ("Item_Shop", 70.0, -20.0),
        ];
        let mut sims: Vec<Sim> =
            players.iter().enumerate().map(|(i, &(n, x, z))| Sim::new(i as i32 + 1, n, x, z)).collect();
        sims[0].f.is_local = true;
        sims[14].f.uuid = "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b".into(); // a nicked player (version 1)
        sims[15].f.uuid = "3c4d5e6f-1a2b-2c3d-8e9f-0a1b2c3d4e5f".into(); // a shopkeeper (version 2)
        let earlier = vec![
            Sim::new(31, "Ember", 30.0, 60.0),
            Sim::new(32, "Thistle", 34.0, 60.0),
            Sim::new(33, "Corvid", 38.0, 60.0),
        ];
        Arena { sims, earlier, previous_game: true, world_change_pending: false, rng: Mt19937::new(42) }
    }

    fn end_previous_game(&mut self) {
        self.previous_game = false;
        self.world_change_pending = true;
    }

    fn step(&mut self, tick: i64) {
        let t = (tick % 100_000) as i32;
        // A legitimate duel: alternate hits, real knockback.
        self.duel(BRIGHTWATER, TIDEWALKER, t, 2.6, true, false);
        // A multi-target aura.
        let target = if (t / 6) % 2 != 0 { NIMBUS } else { VALE };
        let at = self.sims[target].pos;
        self.sims[KESTREL].look_at(at);
        if t % 12 == 0 {
            for (v, x) in [(NIMBUS, 17.8), (VALE, 22.2)] {
                let v = &mut self.sims[v];
                v.pos = Vec3::new(x, 64.0, 0.6);
                v.motion = Vec3::default();
                v.f.on_ground = true;
            }
        }
        if t % 12 == 0 && phase(t, 3) {
            self.sims[KESTREL].swing();
        }
        if t % 12 == 1 && phase(t, 3) {
            let a = self.sims[KESTREL].pos;
            for v in [NIMBUS, VALE] {
                let v = &mut self.sims[v];
                v.hurt();
                let away = (v.pos - a).horizontal();
                let len = away.horizontal_length().max(1e-6);
                v.motion = away * (0.4 / len);
                v.motion.y = 0.3608;
                v.f.on_ground = false;
                v.pos.y += 0.0001;
            }
        }
        for v in [NIMBUS, VALE] {
            let v = &mut self.sims[v];
            if !v.f.on_ground {
                v.pos = v.pos + v.motion;
                v.motion.x *= 0.91;
                v.motion.z *= 0.91;
                if v.pos.y <= 64.0 {
                    v.pos.y = 64.0;
                    v.motion = Vec3::default();
                    v.f.on_ground = true;
                } else {
                    v.motion.y = (v.motion.y - 0.08) * 0.98;
                }
            }
            v.pos.x += if t % 2 == 0 { 0.03 } else { -0.03 };
        }
        // Reach.
        self.duel(MORROW, FENNICK, t, 4.3, phase(t, 2), false);
        // Low-hop speed.
        {
            let b = &mut self.sims[LOWHOP];
            b.move_yaw += 0.6;
            b.physics(1.0, true, if phase(t, 4) { 0.55 } else { 0.0 });
        }
        // An autoclicker.
        {
            let at = self.sims[SORREL].pos;
            self.sims[QUILL].look_at(at);
            let click = if phase(t, 5) { t % 4 == 0 } else { self.rng.next() % 5 == 0 };
            if click {
                self.sims[QUILL].swing();
            }
        }
        // An anti-knockback victim.
        self.duel(HARROW, ASHEN, t, 2.6, true, phase(t, 6));
        // A wanderer.
        {
            let w = &mut self.sims[WREN];
            w.move_yaw += 2.0;
            w.physics(1.0, (t % 30) < 15, 0.0);
        }
        for (i, s) in self.sims.iter_mut().enumerate() {
            if i != LOWHOP && i != WREN {
                s.f.sprinting = false;
            }
            s.anim();
        }
        // The relay's cadence: some player swinging at it.
        if t < 60 && t % 3 == 0 {
            self.sims[WREN].swing();
        }
    }

    fn frame(&mut self, tick: i64, time_ms: f64) -> WorldFrame {
        let mut w = WorldFrame {
            tick,
            time_ms,
            context: GameContext::InGame,
            context_detail: "BED WARS".into(),
            players: self.sims.iter().map(Sim::frame).collect(),
            ..WorldFrame::default()
        };
        if self.previous_game {
            for s in &mut self.earlier {
                s.move_yaw += 1.0;
                s.physics(0.6, false, 0.0);
                w.players.push(s.frame());
            }
        }
        w.world_changed = std::mem::take(&mut self.world_change_pending);
        w
    }

    fn duel(&mut self, a: usize, v: usize, t: i32, dist: f64, active: bool, anti_kb: bool) {
        let k = t % 12;
        let from = self.sims[a].pos;
        if k == 0 {
            let v = &mut self.sims[v];
            v.pos = Vec3::new(from.x + 0.03 * (f64::from(t) * 0.1).sin(), 64.0, from.z + dist);
            v.f.on_ground = true;
            v.motion = Vec3::default();
        }
        let at = self.sims[v].pos;
        self.sims[a].look_at(at);
        if !active {
            return;
        }
        if k == 0 {
            self.sims[a].swing();
        }
        let v = &mut self.sims[v];
        if k == 1 {
            v.hurt();
            if !anti_kb {
                v.motion.y = 0.3608;
                v.motion.z += 0.4;
                v.f.on_ground = false;
                v.pos.y += 0.0001;
            }
        }
        if !v.f.on_ground || v.motion.horizontal_length() > 0.0 {
            v.pos = v.pos + v.motion;
            let drag = if v.f.on_ground { 0.546 } else { 0.91 };
            v.motion.x *= drag;
            v.motion.z *= drag;
            v.fall(0.0);
        }
        v.pos.x += if k % 2 == 0 { 0.04 } else { -0.04 };
    }
}

// ── The host ─────────────────────────────────────────────────────────────────────────────────────

/// `makeFaceTexture`: a deterministic pixel-art face (8×8 in the skin layout).
fn make_face_texture(name: &[u8], stage: Option<&mut Stage>) -> u32 {
    let h = name.iter().fold(2_166_136_261u32, |h, &c| (h ^ u32::from(c)).wrapping_mul(16_777_619));
    let pick = |shift: u32, n: u32| ((h >> shift) % n) as usize;
    const SKINS: [[u8; 3]; 5] = [[236, 188, 156], [214, 160, 120], [170, 120, 84], [120, 82, 58], [246, 210, 182]];
    const HAIRS: [[u8; 3]; 6] =
        [[40, 28, 20], [92, 60, 36], [196, 152, 82], [20, 20, 24], [150, 62, 40], [210, 210, 200]];
    const EYES: [[u8; 3]; 4] = [[60, 90, 160], [60, 120, 70], [90, 60, 40], [40, 40, 40]];
    let (sk, hr, ey) = (SKINS[pick(0, 5)], HAIRS[pick(3, 6)], EYES[pick(7, 4)]);
    let fringe = 1 + pick(10, 2);
    let mut px = vec![0u8; 64 * 64 * 4];
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        px[(y * 64 + x) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
    };
    for y in 0..8usize {
        for x in 0..8usize {
            let hair = y < fringe || ((x == 0 || x == 7) && y < 4);
            let shade = ((x * 7 + y * 3) as i32).wrapping_add(h as i32) % 5 - 2;
            let c = if hair { hr } else { sk };
            put(8 + x, 8 + y, c.map(|v| (i32::from(v) + shade * 4).clamp(0, 255) as u8));
        }
    }
    let white = [240, 240, 240];
    put(9, 12, white);
    put(10, 12, ey);
    put(13, 12, ey);
    put(14, 12, white);
    let mouth = [(f64::from(sk[0]) * 0.6) as u8, (f64::from(sk[1]) * 0.45) as u8, (f64::from(sk[2]) * 0.45) as u8];
    put(11, 14, mouth);
    put(12, 14, mouth);
    match stage {
        Some(s) => s.texture(64, 64, &px),
        None => vigil_ui::gl1::create_texture_rgba(64, 64, &px),
    }
}

/// The interface's host in the preview, with the settings and the services it needs.
struct Preview {
    settings: Settings,
    services: ServicesDriver,
    engine: EngineHost,
    marks: PathBuf,
    faces: HashMap<Vec<u8>, u32>,
    /// What is drawn on; None: the window.
    stage: Option<Stage>,
    /// The host actions the workflows compare (report, folders, new session, trace).
    actions: Vec<Vec<u8>>,
    /// Whom the interface reported (in every match: the preview has one).
    reported: Vec<(Vec<u8>, f64)>,
    /// The server's address, as the script says it.
    server: String,
    /// The game the pages are to believe they are in; empty: none, and they say that this is a preview.
    game: String,
}

const DATA_DIR: &str = "C:\\Users\\you\\AppData\\Local\\Vigil";

impl Host for Preview {
    fn settings(&mut self) -> &mut Settings {
        &mut self.settings
    }
    fn services(&self) -> &ServicesDriver {
        &self.services
    }
    fn marks_path(&self) -> PathBuf {
        self.marks.clone()
    }
    fn report_player(&mut self, name: &[u8], reason: &[u8]) {
        println!("[preview] report {}", String::from_utf8_lossy(name));
        let because: &[u8] = if reason.is_empty() { b"" } else { b": " };
        self.actions.push([b"report ", name, because, reason].concat());
        self.reported.push((name.to_ascii_lowercase(), f64::MAX));
    }
    fn reported(&self) -> Vec<(Vec<u8>, f64)> {
        self.reported.clone()
    }
    fn open_folder(&mut self, path: &[u8]) {
        let path = String::from_utf8_lossy(path).into_owned();
        println!("[preview] open {path}");
        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.actions.push(format!("open {name}").into_bytes());
    }
    fn data_directory(&self) -> PathBuf {
        DATA_DIR.into()
    }
    fn connected_to_hypixel(&self) -> bool {
        true
    }
    fn signal_summary(&self) -> String {
        "All signals available (simulated arena)".into()
    }
    fn new_session(&mut self) {
        self.actions.push(b"new session".to_vec());
    }
    fn runtime_status(&self) -> RuntimeStatus {
        let names = [
            "Server positions",
            "Head rotation",
            "Movement attribute",
            "Potion effects",
            "Block probes",
            "Held items",
            "Arm swings",
            "Hurt animations",
            "Player list",
            "Player latency",
        ];
        let signal = |n: &str| SignalStatus { name: n.into(), available: true, feeds: String::new() };
        let in_game = !self.game.is_empty();
        RuntimeStatus {
            hosted: in_game,
            uptime_sec: if in_game { 754.0 } else { 0.0 },
            jvm_attached: in_game,
            client_pump: in_game,
            pumps_per_second: if in_game { 120.0 } else { 0.0 },
            present_hook: in_game,
            present_slots: i32::from(in_game) * 2,
            frames_per_second: if in_game { 144.0 } else { 0.0 },
            input_hook: in_game,
            menu_host: in_game,
            place: place_of(&self.game),
            hypixel: true,
            server: self.server.clone(),
            sampler_resolved: true,
            signals: names.iter().map(|n| signal(n)).collect(),
            data_dir: DATA_DIR.into(),
            ..RuntimeStatus::default()
        }
    }
    fn player_face(&mut self, key: &[u8]) -> Option<FaceTexture> {
        let name = self.engine.query_players().iter().find(|p| p.key == key)?.name.clone();
        let texture = *self.faces.entry(key.to_vec()).or_insert_with(|| make_face_texture(&name, self.stage.as_mut()));
        Some(FaceTexture { texture, ..FaceTexture::default() })
    }
    fn trace_info(&self) -> TraceInfo {
        TraceInfo { supported: true, ..TraceInfo::default() }
    }
    fn films(&mut self) -> FilmsInfo {
        // (Three matches of an evening, where the version can record them.)
        let names = ["Hypixel Bed Wars 01-01 20.24", "Clutch against three", "Hypixel Skywars 01-03 19.05"];
        let of = |n: u64, mode: &str, minutes: f64| FilmInfo {
            file: format!("{}.vreplay", names[n as usize - 1]),
            kept: n == 2,
            server: "Hypixel".into(),
            mode: mode.into(),
            when: vigil_app::common::epoch_now_ms() - (n * n * 1_500_000) as f64,
            length_ms: minutes * 60_000.0,
            bytes: n * 7_300_000,
        };
        let list = vec![of(1, "BED WARS", 14.2), of(2, "BED WARS", 21.6), of(3, "SKYWARS", 6.4)];
        FilmsInfo { supported: true, leaves: true, list, ..FilmsInfo::default() }
    }
    fn watch_film(&mut self, file: &str) -> bool {
        self.actions.push(format!("watch {file}").into_bytes());
        true
    }
    fn delete_film(&mut self, file: &str) -> bool {
        self.actions.push(format!("delete {file}").into_bytes());
        true
    }
    fn rename_film(&mut self, file: &str, name: &str) -> bool {
        self.actions.push(format!("rename {file} to {name}").into_bytes());
        true
    }
    fn keep_film(&mut self, file: &str, stays: bool) -> bool {
        self.actions.push(format!("keep {file} {stays}").into_bytes());
        true
    }
    fn set_trace_recording(&mut self, on: bool) -> bool {
        self.actions.push(if on { b"trace on".to_vec() } else { b"trace off".to_vec() });
        false
    }
    fn package(&mut self, parts: i32, _: &[u8]) -> bool {
        self.actions.push(format!("package {parts}").into_bytes());
        false
    }
}

impl Preview {
    fn set(&mut self, key: &str, v: f64) {
        if let Some(i) = self.settings.index(key) {
            self.settings.set(i, v);
        }
    }
    /// The key of the session player named `name` (the last one), through the queries.
    fn player_key(&mut self, name: &[u8]) -> Vec<u8> {
        self.engine.query_players().iter().rev().find(|p| p.name == name).map(|p| p.key.clone()).unwrap_or_default()
    }
}

/// `seedDemoServices`: the services with a fake transport, a nicked player and some activity.
/// `--game`: edition, client, loader and version, by their names in compatibility.json.
fn place_of(game: &str) -> compatibility::Place {
    let words: Vec<&str> = game.split(' ').collect();
    let [edition, client, loader, minecraft] = words[..] else { return compatibility::Place::default() };
    let loader = compatibility::Loader::ALL.into_iter().find(|l| l.id() == loader).unwrap_or_default();
    compatibility::Place { by_mod: edition == "mod", lunar: client == "lunar", loader, minecraft: minecraft.into() }
}

fn seed_demo_services(p: &Preview, config: &Arc<Mutex<Config>>) {
    let config = Arc::clone(config);
    let hooks = IdentityHooks {
        config: Some(Arc::new(move || config.lock().unwrap_or_else(PoisonError::into_inner).clone())),
        fetch: Some(Arc::new(|url: &[u8]| {
            let body: &[u8] = if String::from_utf8_lossy(url).contains("sessionserver") {
                br#"{"id":"7d3c2e1f0a9b48c7b6d5e4f3a2b1c0d9","name":"Halcyon"}"#
            } else {
                br#"{"success":true,"data":[{"name":"Halcyon","distance":0}]}"#
            };
            FetchResult { ok: true, status: 200, body: body.to_vec(), error: Vec::new() }
        })),
        ..IdentityHooks::default()
    };
    if !p.services.start(hooks) {
        println!("the Rust services could not start: {}", p.services.status().reason);
    }
    // {"profileId":"7d3c2e1f0a9b48c7b6d5e4f3a2b1c0d9","profileName":"Halcyon","textures":{"SKIN":{"url":
    //  "http://textures.minecraft.net/texture/9f2e"}}}
    let textures = b"eyJwcm9maWxlSWQiOiI3ZDNjMmUxZjBhOWI0OGM3YjZkNWU0ZjNhMmIxYzBkOSIsInByb2ZpbGVOYW1lIjoiSGFsY3lvbiIsInRleHR1cmVzIjp7IlNLSU4iOnsidXJsIjoiaHR0cDovL3RleHR1cmVzLm1pbmVjcmFmdC5uZXQvdGV4dHVyZS85ZjJlIn19fQ==";
    let uuid = b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";
    p.services.observe(uuid, b"Disguised", uuid, textures);

    utilities::add(ActivityKind::AutoWho, "Sent /who as the game started".into(), false);
    utilities::add(ActivityKind::PartyChat, "Party of 3 joined: Kestrel, Nimbus, Vale".into(), true);
    utilities::add(ActivityKind::PartyQueue, "Queue party of 2 (ids 4601\u{2013}4602)".into(), true);
    utilities::add(ActivityKind::FastBuy, "Bought from Quick Buy slot 19".into(), false);
    utilities::set_live_state(LiveState {
        hypixel: true,
        chat_reader: true,
        bedwars_pregame: true,
        mode: "Doubles".into(),
        queue_max_party: 2,
        ..LiveState::default()
    });
}

/// Four corners with their colours.
type Quad = [([f32; 2], [f32; 3]); 4];

/// `drawWorld`: a procedural world behind the interface, so the backdrop blur has something to work with.
fn world(w: i32, h: i32, t_sec: f64) -> Vec<Quad> {
    let (fw, fh) = (w as f32, h as f32);
    let mut out = Vec::new();
    let (above, below) = ([0.42, 0.62, 0.92], [0.75, 0.86, 0.98]);
    out.push([([0.0, 0.0], above), ([fw, 0.0], above), ([fw, fh * 0.62], below), ([0.0, fh * 0.62], below)]);
    let mut quad = |c: [f32; 3], x0: f32, y0: f32, x1: f32, y1: f32| {
        out.push([([x0, y0], c), ([x1, y0], c), ([x1, y1], c), ([x0, y1], c)]);
    };
    // The sun.
    let (sx, sy, ss) = (fw * 0.72, fh * 0.18, fh * 0.06);
    quad([1.0, 0.96, 0.82], sx - ss, sy - ss, sx + ss, sy + ss);
    // Blocky terrain.
    const COLS: i32 = 48;
    let bw = fw / COLS as f32;
    for i in 0..COLS {
        let i = i as f32;
        let hh = fh * (0.22 + 0.08 * (i * 0.45).sin() + 0.05 * (i * 1.7 + 1.3).sin());
        let top = ((fh - hh) / bw).floor() * bw;
        quad([0.36, 0.62, 0.25], i * bw, top, (i + 1.0) * bw, top + bw);
        quad([0.48, 0.34, 0.22], i * bw, top + bw, (i + 1.0) * bw, fh);
    }
    // A few "players".
    for i in 0..4 {
        let f = i as f32;
        let px = fw * (0.2 + 0.18 * f) + 20.0 * ((t_sec + f64::from(i)).sin() as f32);
        let py = fh * 0.58;
        quad([0.2 + 0.15 * f, 0.25, 0.55 - 0.1 * f], px, py, px + 18.0, py + 54.0);
    }
    out
}

fn draw_world(w: i32, h: i32, t_sec: f64, clear: bool, place: Place, soft: Option<&Soft>, card: &mut Gl) {
    let mut list = DrawList::default();
    for q in world(w, h, t_sec) {
        list.open();
        list.vertices.extend(q.map(|(pos, [r, g, b])| Vertex { pos, uv: [0.0; 2], color: [r, g, b, 1.0] }));
        list.close(Shape::Quads, Texture::None, None);
    }
    let frame = Frame { width: w, height: h, to_window: false, list: &list, textures: &[] };
    if let Some(s) = soft.filter(|_| place.memory()) {
        let mut canvas = s.canvas();
        canvas.clear([0, 0, 0, 255]);
        canvas.draw(&frame);
    }
    if place.card() {
        if clear {
            glClearColor(0.0, 0.0, 0.0, 1.0);
            glClear(COLOR_BUFFER_BIT);
        }
        card.draw(&frame);
    }
}

/// `glState`: the state the interface must leave as it found it (the failure tests).
fn gl_state() -> String {
    let g = get_integer;
    let vp = get_viewport();
    format!(
        "modelview {} projection {} texture {} attrib {} client {} tex2d {} blend {} scissor {} depth {} viewport {} {} {} {} program {} fbo {}",
        g(0x0BA3),
        g(0x0BA4),
        g(0x0BA5),
        g(0x0BB0),
        g(0x0BB1),
        g(0x8069),
        g(BLEND),
        g(SCISSOR_TEST),
        g(DEPTH_TEST),
        vp[0],
        vp[1],
        vp[2],
        vp[3],
        g(0x8B8D),
        g(0x8CA6)
    )
}

// ── The command line and the scripts ─────────────────────────────────────────────────────────────

/// `std::atoi`.
fn atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let n =
        digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |n, c| (n * 10 + i64::from(c - b'0')).min(1 << 40));
    (if neg { -n } else { n }) as i32
}

/// `std::atof` for the numbers the scripts and options hold.
fn atof(s: &str) -> f64 {
    let s = s.trim();
    (1..=s.len()).rev().filter(|&n| s.is_char_boundary(n)).find_map(|n| s[..n].parse::<f64>().ok()).unwrap_or(0.0)
}

/// `sscanf("%dx%d")` and its kind: the integers between `sep`s.
fn ints(s: &str, sep: char) -> Vec<i32> {
    s.split(sep).map(atoi).collect()
}

struct ScriptLine {
    frame: i32,
    action: String,
    args: Vec<String>,
}

impl ScriptLine {
    fn arg(&self, i: usize) -> &str {
        self.args.get(i).map_or("", String::as_str)
    }
    fn int(&self, i: usize) -> i32 {
        atoi(self.arg(i))
    }
}

/// `readScript`: "F action args", the arguments separated by '|' when they can hold spaces.
fn read_script(path: &str) -> Vec<ScriptLine> {
    let text = String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()).into_owned();
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let rest = line.trim_start();
        let Some((frame, rest)) = rest.split_once(' ') else { continue };
        let rest = rest.trim_start();
        let (action, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let args = if rest.contains('|') {
            rest.split('|').map(|a| a.trim_start_matches(' ').to_string()).collect()
        } else {
            rest.split_whitespace().map(str::to_string).collect()
        };
        out.push(ScriptLine { frame: atoi(frame), action: action.to_string(), args });
    }
    out
}

#[derive(Default)]
struct Options {
    shot: String,
    page: String,
    tab: String,
    player: String,
    search: Vec<u8>,
    section: String,
    theme: i32,
    accent: i32,
    size: (i32, i32),
    mouse: Option<(i32, i32)>,
    hud: bool,
    activation: bool,
    onboarding: Option<i32>,
    frames: i32,
    click: bool,
    scale: f64,
    wheel: f32,
    drag: Option<[i32; 4]>,
    release: bool,
    options: Vec<String>,
    transition_to: Option<i32>,
    transition_frames: i32,
    script: String,
    dump: String,
    traces: Vec<Vec<u8>>,
    fail_at: Vec<i32>,
    fail_place: u32,
    unavailable: bool,
    game: String,
    /// A version that the pages are to believe is out.
    newer: String,
    rules: String,
    fixed_clock: bool,
    data: String,
    restart_at: i32,
    place: Place,
    core: Option<i32>,
    reference: bool,
}

/// The options, or the exit code of a refused command line.
fn parse_options() -> Result<Options, u8> {
    let mut o = Options {
        page: "overview".into(),
        size: (1600, 1000),
        frames: 150,
        scale: 1.0,
        transition_frames: 8,
        fail_place: 1,
        restart_at: -1,
        ..Options::default()
    };
    // In the ANSI code page, as the frozen search corpus was given ("é" and "—").
    let mut args = std::env::args_os().skip(1).map(|a| vigil_runtime::sys::ansi(Path::new(&a)));
    while let Some(a) = args.next() {
        let mut bytes = || args.next().unwrap_or_default();
        let a = String::from_utf8_lossy(&a).into_owned();
        if a == "--search" {
            o.search = bytes();
            continue;
        }
        if a == "--trace" {
            o.traces.push(bytes());
            continue;
        }
        let mut next = || String::from_utf8_lossy(&bytes()).into_owned();
        match a.as_str() {
            "--shot" => o.shot = next(),
            "--page" => o.page = next(),
            "--tab" => o.tab = next(),
            "--player" => o.player = next(),
            "--section" => o.section = next(),
            "--theme" => o.theme = atoi(&next()),
            "--accent" => o.accent = atoi(&next()),
            "--size" => {
                if let [w, h] = ints(&next(), 'x')[..] {
                    o.size = (w, h);
                }
            }
            "--mouse" => {
                if let [x, y] = ints(&next(), ',')[..] {
                    o.mouse = Some((x, y));
                }
            }
            "--click" => o.click = true,
            "--hud" => o.hud = true,
            "--activation" => o.activation = true,
            "--onboarding" => o.onboarding = Some(atoi(&next())),
            "--frames" => o.frames = atoi(&next()),
            "--scale" => o.scale = atof(&next()),
            "--wheel" => o.wheel = atof(&next()) as f32,
            "--drag" => {
                if let [a, b, c, d] = ints(&next(), ',')[..] {
                    o.drag = Some([a, b, c, d]);
                }
            }
            "--release" => o.release = true,
            "--option" => o.options.push(next()),
            "--transition-to" => o.transition_to = Some(atoi(&next())),
            "--transition-frames" => o.transition_frames = atoi(&next()),
            "--script" => o.script = next(),
            "--dump" => o.dump = next(),
            "--fail-at" => {
                // F[,F…]:P — the interface panics at each frame F, in place P (the second failure stops it).
                let v = next();
                let (frames, place) = v.split_once(':').map_or((v.as_str(), None), |(f, p)| (f, Some(p)));
                o.fail_at.extend(frames.split(',').filter(|f| !f.is_empty()).map(atoi));
                if let Some(p) = place {
                    o.fail_place = atoi(p) as u32;
                }
            }
            "--unavailable" => o.unavailable = true,
            "--game" => o.game = next(),
            "--newer" => o.newer = next(),
            "--rules" => o.rules = next(),
            "--fixed-clock" => o.fixed_clock = true,
            "--data" => o.data = next(),
            "--restart-at" => o.restart_at = atoi(&next()),
            "--soft" => o.place = Place::Memory,
            "--both" => o.place = Place::Both,
            "--core" => o.core = Some(atoi(&next())),
            "--reference" => {
                o.reference = true;
                o.fixed_clock = true;
            }
            _ => {}
        }
    }
    Ok(o)
}

// ── Seeds, probes and dumps ──────────────────────────────────────────────────────────────────────

fn read_seed(name: &str) -> Option<Vec<u8>> {
    std::fs::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/preview")).join(name)).ok()
}

/// The saved profile's `"vigil"` (the version that saved it): this build's.
fn set_profile_version(profile: &[u8], version: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(profile).ok()?;
    let from = text.find("\"vigil\": \"")? + "\"vigil\": \"".len();
    let to = from + text[from..].find('"')?;
    Some([&text[..from], version, &text[to..]].concat().into_bytes())
}

fn run_script_line(ui: &mut UiDriver, p: &mut Preview, s: &ScriptLine, records: &Path) {
    match s.action.as_str() {
        "move" => ui.on_mouse_move(p, s.int(0), s.int(1)),
        "down" => ui.on_mouse_button(p, 0, true, s.int(0), s.int(1)),
        "up" => ui.on_mouse_button(p, 0, false, s.int(0), s.int(1)),
        "wheel" => ui.on_mouse_wheel(p, atof(s.arg(0)) as f32),
        "key" => {
            let has = |m: &str| s.args.iter().any(|a| a == m);
            ui.on_key(p, s.int(0), true, has("ctrl"), has("shift"));
            ui.on_key(p, s.int(0), false, false, false);
        }
        "char" => {
            for ch in s.arg(0).bytes() {
                ui.on_char(p, u32::from(ch));
            }
        }
        "open" => {
            let key = if s.args.len() > 1 { p.player_key(s.arg(1).as_bytes()) } else { Vec::new() };
            let page = if s.args.is_empty() { "overview" } else { s.arg(0) };
            ui.open_to(p, page.as_bytes(), &key, s.arg(2).as_bytes(), s.arg(3).as_bytes());
        }
        "option" => ui.preview_option(p, s.arg(0).as_bytes()),
        "search" => ui.open_search(p, s.arg(0).as_bytes()),
        "notify" => ui.notify(p, s.arg(0).as_bytes(), s.arg(1).as_bytes()),
        "server" => p.server = s.arg(0).into(),
        "set" if s.args.len() > 1 => {
            // A setting changed outside the interface (as a settings file reload would).
            if let Some(i) = p.settings.index(s.arg(0)) {
                if p.settings.get(i).kind == SettingType::Text {
                    p.settings.set_text(i, s.arg(1).as_bytes());
                } else {
                    p.settings.set(i, atof(s.arg(1)));
                }
            }
        }
        "close" => ui.request_close(p),
        // What somebody has copied: a text, a file's text, or files (as Explorer copies them).
        "copied" => sys::use_own_clipboard(ClipboardImport { files: Vec::new(), text: s.arg(0).into() }),
        "copied-text-of" => {
            let text = std::fs::read(s.arg(0)).unwrap_or_default();
            sys::use_own_clipboard(ClipboardImport { files: Vec::new(), text });
        }
        "copied-files" => {
            let files = s.args.iter().filter(|a| !a.is_empty()).map(PathBuf::from).collect();
            sys::use_own_clipboard(ClipboardImport { files, text: Vec::new() });
        }
        "place" if !s.args.is_empty() => {
            // A file put in the records' imports folder (the import workflows).
            let dir = records.join("imports");
            let _ = std::fs::create_dir_all(&dir);
            if let Some(name) = Path::new(s.arg(0)).file_name() {
                let _ = std::fs::copy(s.arg(0), dir.join(name));
            }
        }
        _ => {}
    }
}

/// A probe of the interface, printed between "trace rust <probe>" and "end trace".
fn emit_trace(ui: &mut UiDriver, p: &mut Preview, probe: &[u8]) {
    let (kind, arg) = match probe {
        b"focus" => (1, &b""[..]),
        b"labels" => (4, &b""[..]),
        b"cuts" => (5, &b""[..]),
        _ => probe.strip_prefix(b"search:").map_or((3, &b""[..]), |q| (2, q)),
    };
    let engine = EngineRef::of(&mut p.engine).engine;
    let body = ui.trace(p, &engine, kind, arg);
    let _ = std::io::stdout().lock().write_all(&[b"trace rust ", probe, b"\n", &body, b"end trace\n"].concat());
}

/// What a workflow left behind: the marks file, every setting, the records folders, the host's actions, the clipboard.
fn dump_state(dir: &Path, p: &Preview, records: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("clipboard.txt"), sys::own_clipboard().unwrap_or_default().text);
    let _ = std::fs::copy(&p.marks, dir.join("marks.json"));
    let mut settings = Vec::new();
    for s in p.settings.all() {
        settings.extend_from_slice(format!("{} = {}", s.key, format_g(s.value, 17)).as_bytes());
        if s.kind == SettingType::Text {
            settings.extend_from_slice(b" text ");
            settings.extend_from_slice(&s.text);
        }
        settings.push(b'\n');
    }
    let _ = std::fs::write(dir.join("settings.txt"), settings);
    let mut files: Vec<PathBuf> = ["profiles", "exports", "imports", "cards", "history"]
        .iter()
        .filter_map(|sub| std::fs::read_dir(records.join(sub)).ok())
        .flat_map(|d| d.flatten().map(|e| e.path()))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let name = |x: Option<&std::ffi::OsStr>| x.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = name(f.parent().and_then(Path::file_name));
        out.extend_from_slice(format!("== {folder}/{}\n", name(f.file_name())).as_bytes());
        let content = std::fs::read(&f).unwrap_or_default();
        if folder == "cards" {
            // A picture: that it is one is enough here.
            out.extend_from_slice(if content.starts_with(b"\x89PNG") { b"a picture" } else { b"no picture" });
        } else {
            out.extend_from_slice(&content);
        }
        out.push(b'\n');
    }
    let _ = std::fs::write(dir.join("records.txt"), out);
    let _ = std::fs::write(
        dir.join("actions.txt"),
        p.actions.iter().flat_map(|a| [a, &b"\n"[..]].concat()).collect::<Vec<u8>>(),
    );
}

/// One wall-clock value per frame for the interface's "ago" labels (command 15).
fn set_epoch(ui: &mut UiDriver, p: &mut Preview, epoch_ms: f64) {
    if ui.available() && ui.rust().exists() {
        ui.rust().command(p, 15, &[format_g(epoch_ms, 17).as_bytes()]);
    }
}

fn qpc_ms() -> f64 {
    clock::perf_counter() as f64 * 1000.0 / clock::perf_frequency() as f64
}

/// The interactive window's input, as the runtime's window procedure gives it to the interface.
fn window_event(ui: &mut UiDriver, p: &mut Preview, event: WindowEvent) {
    const VK_ESCAPE: i32 = 0x1B;
    match event {
        WindowEvent::Close => {}
        WindowEvent::MouseMove(x, y) => ui.on_mouse_move(p, x, y),
        WindowEvent::Button(down, x, y) => ui.on_mouse_button(p, 0, down, x, y),
        WindowEvent::Wheel(notches) => ui.on_mouse_wheel(p, notches),
        WindowEvent::Char(c) => ui.on_char(p, c),
        WindowEvent::KeyDown { vk: VK_ESCAPE, .. } if !ui.text_input_active(p) => {
            if ui.is_open(p) {
                ui.request_close(p);
            } else {
                ui.open(p);
            }
        }
        WindowEvent::KeyDown { vk, ctrl, shift } => ui.on_key(p, vk, true, ctrl, shift),
    }
}

/// The interface's frame as the runtime draws it (`Runtime::render_frame`): the engine as it is now, then its
/// marks edits noted.
fn render_interface(ui: &mut UiDriver, p: &mut Preview, (w, h): (i32, i32), now: f64) {
    let engine = EngineRef::of(&mut p.engine);
    let available = ui.available();
    ui.render(p, &engine, w, h, now, true);
    if available {
        p.engine.note_external_change();
    }
}

// ── Main ─────────────────────────────────────────────────────────────────────────────────────────

pub fn main() -> ExitCode {
    sys::limit_memory(1024);
    let o = match parse_options() {
        Ok(o) => o,
        Err(code) => return ExitCode::from(code),
    };
    vigil_runtime::replay::set_fonts([
        include_bytes!("../../../../../../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../../../../../../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../../../../../../assets/fonts/Inter-SemiBold.ttf"),
        include_bytes!("../../../../../../assets/fonts/InterDisplay-SemiBold.ttf"),
    ]);
    // A folder of its own (--data: the instruments run several at once), so no real data is touched.
    let tmp = if o.data.is_empty() { std::env::temp_dir().join("vigil-app-preview") } else { PathBuf::from(&o.data) };
    let _ = std::fs::create_dir_all(&tmp);
    log::init(&tmp);
    log::write(b"vigil", b"Vigil preview starting");
    log::write(
        b"runtime",
        b"sampler: resolved=1 serverPos=1 head=1 potions=1 attribute=1 blocks=1 item=1 swing=1 hurt=1",
    );
    log::write(b"runtime", b"present hook: 1 import slots patched");
    log::write(b"runtime", b"window procedure hooked");
    let mut rules = Rules::default();
    if let Some((game, combat)) = o.rules.split_once(' ') {
        let Some(game) = Game::of_version(game.as_bytes()) else {
            eprintln!("--rules needs a version that Vigil knows");
            return ExitCode::from(2);
        };
        rules = Rules {
            game,
            trial_alerts: false,
            combat: if combat == "modern" { Combat::Modern } else { Combat::OneEight },
        };
    }
    let mut p = Preview {
        settings: Settings::new(ui_host::version().as_bytes()),
        services: ServicesDriver::new(),
        engine: EngineHost::new(),
        marks: tmp.join("marks.json"),
        faces: HashMap::new(),
        stage: None,
        actions: Vec::new(),
        reported: Vec::new(),
        server: "mc.hypixel.net".into(),
        game: o.game.clone(),
    };
    p.engine.set_rules(rules);
    p.engine.initialize();
    // The registry in Vigil.dll's order: the engine's settings, the runtime's, then the interface's.
    let schema = p.engine.schema().clone();
    register_engine_settings(&mut p.settings, &schema);
    register_runtime_settings(&mut p.settings);
    if !o.rules.is_empty() {
        register_trial_setting(&mut p.settings);
    }
    if !o.rules.is_empty() && !o.rules.starts_with("1.8.9 ") {
        register_combat_setting(&mut p.settings);
    }
    register_film_settings(&mut p.settings);
    register_trial_setting(&mut p.settings);
    register_storage_settings(&mut p.settings);
    register_interface_settings(&mut p.settings);
    if place_of(&o.game).by_mod {
        register_mod_settings(&mut p.settings);
    }
    if !o.newer.is_empty() {
        use vigil_app::new_version::How;
        let (version, how) = o.newer.split_once('=').unwrap_or((&o.newer, ""));
        let how = match how {
            "fetch" => How::Fetch,
            "fetching" => How::Fetching,
            "failed" => How::Failed("GitHub answers 503".into()),
            "ready" => How::Ready,
            "back" => How::DidNotWork,
            _ => How::ByHand,
        };
        vigil_app::new_version::set(version, how);
    }
    let mut settings_sync = SettingsSync::default();
    let identity: Arc<Mutex<Config>> = Arc::default();
    // Like the runtime: the engine and the identity tools receive the registry's values between frames.
    let mut sync = |p: &mut Preview| {
        if let Some(config) = settings_sync.sync(&schema, &p.settings) {
            p.engine.set_config(&config);
            let trial_alerts = p.settings.find("alerts.trial").is_some_and(|s| s.b());
            p.engine.set_rules(Rules { trial_alerts, ..rules });
            p.engine.set_replays(vigil_runtime::declarations::replays(&p.settings));
        }
        *identity.lock().unwrap_or_else(PoisonError::into_inner) = identity_config(&p.settings);
    };
    if o.reference {
        ui_host::set_reference_mode(true);
    }
    p.set("ui.theme", f64::from(o.theme));
    p.set("ui.accent", f64::from(o.accent));
    p.set("ui.onboarded", if o.onboarding.is_some() { 0.0 } else { 1.0 });
    p.set("ui.hintsSeen", 511.0);
    p.set("ui.discordSeen", if o.onboarding.is_some() { 0.0 } else { 1.0 });
    p.set("ui.scale", o.scale);
    // Off by default since 1.0-dev.37; the references were recorded with it on, and show its cards at work.
    p.set("identity.skinDenick", 1.0);
    // The frozen seeds (tests/fixtures/preview), stamped at 1 700 000 000 000 ms.
    let seed_epoch = 1.7e12;
    if read_seed("seed-marks.json").and_then(|m| std::fs::write(&p.marks, m).ok()).is_none() {
        println!("[preview] the seed marks could not be written to {}", p.marks.display());
    }
    let records = tmp.join("records");
    let _ = std::fs::remove_dir_all(&records);

    let (w, h) = o.size;
    let window = if o.place.card() { GlWindow::with_version(w, h, o.core) } else { None };
    if o.place.card() {
        if window.is_none() {
            eprintln!("no OpenGL context");
            return ExitCode::from(77);
        }
        ext_load();
        println!("renderer {} | {} | {}", get_string(VENDOR), get_string(RENDERER), get_string(sys::VERSION));
    }
    let mut card = Gl::default();
    if !o.shot.is_empty() {
        p.stage = Stage::new(o.place, w, h);
        let Some(stage) = &p.stage else {
            eprintln!("no framebuffer objects");
            return ExitCode::from(77);
        };
        // In memory only the last frame is drawn: it is the one that is looked at.
        let (place, soft) = (o.place, stage.soft().clone());
        soft.canvas().drawing = false;
        vigil_ui::gfx::set_backend(move || Stage::backend(place, &soft));
    }

    // Fast-forward the arena, so the session has history; its first minute is an earlier game.
    let mut arena = Arena::new();
    sync(&mut p);
    seed_demo_services(&p, &identity);
    const WARM_TICKS: i64 = 20 * 240;
    let start = (if o.fixed_clock { 1.0e6 } else { qpc_ms() }) - WARM_TICKS as f64 * 50.0;
    let files = HostFiles { marks: p.marks.clone(), ..HostFiles::default() };
    p.engine.start(files, HostOptions::default(), start);
    if !p.engine.running() {
        println!("[preview] {}", p.engine.status().reason);
    }
    let mut tick = 0i64;
    let mut step = |p: &mut Preview, arena: &mut Arena, said: &[u8]| {
        if tick == 20 * 60 {
            arena.end_previous_game();
        }
        arena.step(tick);
        let mut f = arena.frame(tick, start + tick as f64 * 50.0);
        if !said.is_empty() {
            f.chat.push(said.to_vec());
        }
        sync(p);
        p.engine.frame(&f);
        tick += 1;
    };
    for _ in 0..WARM_TICKS {
        step(&mut p, &mut arena, b"");
    }
    // A saved profile for Records → Saved, as an earlier game start would have written it. Its name holds a local
    // time, and the frozen references hold the name: the one where they were recorded (UTC−6), in every time zone.
    let profile = records.join("profiles").join("Kestrel-20231114-161320.json");
    let _ = std::fs::create_dir_all(records.join("profiles"));
    let seeded = read_seed("seed-profile-kestrel.json")
        .and_then(|b| set_profile_version(&b, ui_host::version()))
        .and_then(|b| std::fs::write(&profile, b).ok());
    if seeded.is_none() {
        println!("[preview] the saved profile could not be written");
    }
    // Past matches; the profile that was kept with the latest is the same one.
    let put = |path: PathBuf, content: Option<Vec<u8>>| {
        let _ = path.parent().map(std::fs::create_dir_all);
        if content.and_then(|c| std::fs::write(&path, c).ok()).is_none() {
            println!("[preview] {} could not be written", path.display());
        }
    };
    put(records.join("history").join("matches.json"), read_seed("seed-matches.json"));
    put(records.join("matches").join("1699998680000-Kestrel.json"), std::fs::read(&profile).ok());

    // The interface: the driver as the runtime runs it.
    let mut ui = UiDriver::default();
    if o.unavailable {
        ui.fail_next_start();
    }
    ui.start(&mut p);
    ui.configure_records(&mut p, records.to_string_lossy().as_bytes());
    if !ui.available() {
        println!("[preview] {}", ui.status().reason);
    }
    // The measured tick cost differs from run to run: the references show it as 0 (command 16).
    if o.reference && ui.available() {
        ui.rust().command(&mut p, 16, &[b"1"]);
    }
    let script = if o.script.is_empty() { Vec::new() } else { read_script(&o.script) };
    if !o.shot.is_empty() {
        // A test neither reads the clipboard of the person at this computer nor replaces it.
        sys::use_own_clipboard(ClipboardImport::default());
    }
    let menu = !o.hud && !o.activation;
    if menu {
        ui.open(&mut p);
    }
    if o.shot.is_empty() {
        let Some(window) = window else {
            eprintln!("--soft and --both need --shot");
            return ExitCode::from(2);
        };
        // The interactive window: the simulation in real time, 20 ticks a second, until it is closed.
        ui.open_to(&mut p, o.page.as_bytes(), b"", b"", b"");
        window.show();
        let mut next_tick = qpc_ms();
        loop {
            let events = window.events();
            for &e in &events {
                window_event(&mut ui, &mut p, e);
            }
            if events.contains(&WindowEvent::Close) {
                break;
            }
            window.set_cursor(match ui.cursor(&mut p) {
                Cursor::Arrow => IDC_ARROW,
                Cursor::Hand => IDC_HAND,
                Cursor::IBeam => IDC_IBEAM,
                Cursor::Resize => IDC_SIZEWE,
            });
            let now = qpc_ms();
            while now >= next_tick {
                step(&mut p, &mut arena, b"");
                next_tick += 50.0;
            }
            let size = window.size();
            draw_world(size.0, size.1, now / 1000.0, false, Place::Card, None, &mut card);
            render_interface(&mut ui, &mut p, size, now);
            window.swap_buffers();
            p.settings.tick(now);
        }
        for t in &o.traces {
            emit_trace(&mut ui, &mut p, t);
        }
        p.services.shutdown();
        return ExitCode::SUCCESS;
    }
    ui.set_preview_mode(&mut p, true);
    let now_start = if o.fixed_clock { 2.0e6 } else { qpc_ms() };
    let mut now = now_start;
    let epoch_start = if o.fixed_clock { seed_epoch + 90000.0 } else { clock::epoch_ms() };
    if o.activation {
        ui.show_activation(&mut p);
    }
    // --restart-at: the engine panics once inside its guard; the host restarts it.
    let restart_now = Arc::new(AtomicBool::new(false));
    {
        let restart_now = Arc::clone(&restart_now);
        p.engine.after_rust_call = Some(Box::new(move |r| {
            if restart_now.swap(false, Ordering::SeqCst) {
                r.selftest_panic();
            }
        }));
    }
    for f in 0..o.frames {
        // The simulation keeps running during the capture.
        step(&mut p, &mut arena, b"");
        now += 1000.0 / 60.0;
        set_epoch(&mut ui, &mut p, epoch_start + (now - now_start));
        if f == 1 && menu {
            let key = if o.player.is_empty() { Vec::new() } else { p.player_key(o.player.as_bytes()) };
            ui.open_to(&mut p, o.page.as_bytes(), &key, o.tab.as_bytes(), o.section.as_bytes());
            if !o.search.is_empty() {
                ui.open_search(&mut p, if o.search == b"-" { b"" } else { &o.search });
            }
            for opt in &o.options {
                ui.preview_option(&mut p, opt.as_bytes());
            }
        }
        for s in script.iter().filter(|s| s.frame == f) {
            if s.action == "trace" {
                emit_trace(&mut ui, &mut p, if s.args.is_empty() { b"state" } else { s.arg(0).as_bytes() });
            } else if s.action == "said" {
                // A line of the server's in the chat, with the next tick.
                step(&mut p, &mut arena, s.arg(0).as_bytes());
            } else {
                run_script_line(&mut ui, &mut p, s, &records);
            }
        }
        if let Some(to) = o.transition_to
            && f == o.frames - 1 - o.transition_frames
        {
            p.set("ui.theme", f64::from(to));
        }
        let (mx, my) = o.mouse.unwrap_or((-1, -1));
        if mx >= 0 && (o.drag.is_none() || f < o.frames / 3) {
            ui.on_mouse_move(&mut p, mx, my);
        }
        if o.wheel != 0.0 && f == 3 {
            ui.on_mouse_wheel(&mut p, o.wheel);
        }
        if o.click && f == o.frames / 2 {
            ui.on_mouse_button(&mut p, 0, true, mx, my);
        }
        if o.click && f == o.frames / 2 + 1 {
            ui.on_mouse_button(&mut p, 0, false, mx, my);
        }
        if let Some([x0, y0, x1, y1]) = o.drag {
            // Press at the start point, glide to the end point over 40 frames, keep holding.
            let (f0, f1, fr) = (o.frames / 3, o.frames / 3 + 40, o.frames - 20);
            if f == f0 {
                ui.on_mouse_button(&mut p, 0, true, x0, y0);
            }
            if f > f0 && f <= f1 {
                let k = (f - f0) as f32 / (f1 - f0) as f32;
                let at = |a: i32, b: i32| (a as f32 + (b - a) as f32 * k) as i32;
                ui.on_mouse_move(&mut p, at(x0, x1), at(y0, y1));
            }
            if o.release && f == fr {
                ui.on_mouse_button(&mut p, 0, false, x1, y1);
            }
        }
        const VK_RIGHT: i32 = 0x27;
        if let Some(step) = o.onboarding
            && step > 0
            && f > 2
            && f <= 2 + step
        {
            ui.on_key(&mut p, VK_RIGHT, true, false, false);
        }
        // The failure tests: the interface panics at this frame (in its frame, input, command or marks
        // application); the GL state around that frame must not change. The first failure restarts it, the
        // second stops it.
        if f == o.restart_at {
            restart_now.store(true, Ordering::SeqCst);
        }
        if f == 60 {
            ui.reset_timing();
        }
        let failing = o.fail_at.contains(&f);
        if o.fail_place == 4 && o.fail_at.contains(&(f + 1)) {
            ui.on_mouse_button(&mut p, 0, true, 1112, 234);
        }
        if failing && ui.available() {
            ui.rust().selftest_panic(o.fail_place);
            match o.fail_place {
                // The failing input is Ctrl+3 (Records): it is not replayed to the fresh interface.
                2 => {
                    ui.on_key(&mut p, i32::from(b'3'), true, true, false);
                    ui.on_key(&mut p, i32::from(b'3'), false, false, false);
                }
                3 => ui.preview_option(&mut p, b"details"),
                // A marks edit in this frame (the watch button of the open profile, pressed the frame before).
                4 => ui.on_mouse_button(&mut p, 0, false, 1112, 234),
                _ => {}
            }
        }
        let soft = p.stage.as_ref().map(Stage::soft);
        if let Some(s) = soft
            && f == o.frames - 1
        {
            s.canvas().drawing = true;
        }
        draw_world(w, h, now / 1000.0, o.reference, o.place, soft, &mut card);
        let before = if failing && o.place.card() { gl_state() } else { String::new() };
        render_interface(&mut ui, &mut p, (w, h), now);
        if failing {
            let after = if o.place.card() { gl_state() } else { String::new() };
            let equal = if before == after { "yes" } else { "no" };
            println!("glstate before {before}\nglstate after  {after}\nglstate equal {equal}");
        }
    }
    let Some(picture) = p.stage.as_ref().map(Stage::picture) else {
        return ExitCode::from(2);
    };
    println!("digest ui {:016x}", fnv(&picture.rgba));
    let write = |path: &str, px: &[u8]| {
        let ok = std::fs::write(path, png::encode(w as usize, h as usize, px)).is_ok();
        println!("{} {path} ({w}x{h})", if ok { "wrote" } else { "FAILED" });
        ok
    };
    let mut ok = write(&o.shot, &picture.rgba);
    if let (Some((close, how)), Some(card)) = (picture.verdict(), &picture.card) {
        println!("{how}");
        if !close {
            write(&format!("{}.card.png", o.shot.trim_end_matches(".png")), card);
            ok = false;
        }
    }
    let ii = ui.status();
    println!("interface: {}", ii.mode);
    if !ii.reason.is_empty() {
        println!("interface reason: {}", ii.reason);
    }
    println!("interface cost: avg {:.2} us, peak {:.2} us over {} frames", ii.avg_micros, ii.peak_micros, ii.frames);
    if let Some(s) = p.stage.as_ref().filter(|_| o.place.memory()) {
        println!("corners {}", s.soft().canvas().corners);
    }
    println!("memory {} MB at most", sys::peak_memory_mb());
    println!("interface open: {}", if ui.is_open(&mut p) { "yes" } else { "no" });
    for t in &o.traces {
        emit_trace(&mut ui, &mut p, t);
    }
    // The engine ran throughout (restarted only where --restart-at asked).
    let hs = p.engine.status();
    let state = match hs.state {
        EngineState::Unavailable => "unavailable",
        EngineState::Running => "running",
        EngineState::Restarted => "restarted",
        EngineState::Stopped => "stopped",
    };
    let why = if hs.reason.is_empty() { String::new() } else { format!("; {}", hs.reason) };
    println!(
        "engine host: {state}, {} frames, {} runtime queries, {} restarts{why}",
        hs.frames, hs.queries, hs.restarts
    );
    if !o.dump.is_empty() {
        dump_state(Path::new(&o.dump), &p, &records);
    }
    if let Some(s) = &mut p.stage {
        s.close();
    }
    p.services.shutdown();
    ExitCode::from(u8::from(!ok))
}

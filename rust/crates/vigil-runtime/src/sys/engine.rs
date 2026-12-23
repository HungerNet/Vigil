//! The engine behind vigil-ffi (`src/shadow/rust_engine.{h,cpp}`), ported call for call: the runtime calls the
//! `vigil_rs_*` functions the C++ runtime called, with the same arguments, so the tape has the same `abi` records
//! (P9_PLAN.md §4.2) and the engine's failure semantics stay at the same boundary (G15; P9_COMPLETION_PLAN.md C3).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use vigil_detection::body::{self, Body};
use vigil_detection::rules::Rules;
use vigil_formats::config::{EngineConfig, Schema};
use vigil_formats::json::Value;
use vigil_formats::trace::WorldFrame;
use vigil_rs::abi::{
    self as ffi, VigilRsBuffer, VigilRsEngine, VigilRsFrame, VigilRsPlayerFrame, VigilRsStr, VigilRsWStr,
};
use vigil_rs::{ABI_VERSION, STATUS_OK, STATUS_PANICKED, STATUS_POISONED};

fn fold_all(v: &[u64]) -> u64 {
    let mut h: u64 = 1_469_598_103_934_665_603;
    for &x in v {
        h = (h ^ x).wrapping_mul(1_099_511_628_211);
        h ^= h >> 32;
    }
    h
}

pub(super) fn s(b: &[u8]) -> VigilRsStr {
    VigilRsStr::of(b)
}

pub(super) fn take(buf: &mut VigilRsBuffer) -> Vec<u8> {
    let out = if buf.ptr.is_null() {
        Vec::new()
    } else {
        // SAFETY: a buffer the library filled: `ptr` holds `len` bytes until it is freed below.
        unsafe { std::slice::from_raw_parts(buf.ptr, buf.len) }.to_vec()
    };
    let b = std::mem::replace(buf, VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 });
    // SAFETY: released once (a null buffer is accepted).
    unsafe { ffi::vigil_rs_buffer_free(b) };
    out
}

fn free(buf: VigilRsBuffer) {
    // SAFETY: released once (a null buffer is accepted).
    unsafe { ffi::vigil_rs_buffer_free(buf) };
}

pub(super) fn empty() -> VigilRsBuffer {
    VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }
}

/// What `checkRustLibrary` reports: the ABI version and the build information (with the failure, if any).
pub type LibraryInfo = (u32, Vec<u8>);

/// `checkRustLibrary`: the ABI version, the struct layout, unwinding panics.
pub fn check_rust_library() -> Result<LibraryInfo, (String, LibraryInfo)> {
    let abi = ffi::vigil_rs_abi_version();
    let info = ffi::vigil_rs_build_info();
    let build = if info.ptr.is_null() {
        Vec::new()
    } else {
        // SAFETY: a static string of the library.
        unsafe { std::slice::from_raw_parts(info.ptr, info.len) }.to_vec()
    };
    if abi != ABI_VERSION {
        return Err((format!("C ABI version {abi}, this build expects {ABI_VERSION}"), (abi, build)));
    }
    if ffi::vigil_rs_layout_digest() != fold_all(&ffi::layout()) {
        return Err((
            "the C and Rust declarations of the boundary structs differ (layout digest)".into(),
            (abi, build),
        ));
    }
    if ffi::vigil_rs_panic_unwinds() != 1 {
        return Err((
            "the Rust library was built with panic = \"abort\"; a panic could not be caught".into(),
            (abi, build),
        ));
    }
    Ok((abi, build))
}

/// `rustDeclaration`: the engine's declaration document.
pub fn rust_declaration() -> Result<Vec<u8>, String> {
    check_rust_library().map_err(|e| e.0)?;
    let mut buf = empty();
    // SAFETY: `buf` is valid for one write.
    if unsafe { ffi::vigil_rs_schema_document(&mut buf) } != STATUS_OK {
        free(buf);
        return Err("the Rust library did not give its declaration".into());
    }
    Ok(take(&mut buf))
}

/// `rustWarns(index, value)`.
pub fn rust_warns(index: usize, value: f64) -> bool {
    let Ok(i) = u32::try_from(index) else { return false };
    let mut shows = 0u8;
    // SAFETY: `shows` is valid for one write.
    (unsafe { ffi::vigil_rs_schema_warns(i, value, &mut shows) }) == STATUS_OK && shows == 1
}

/// `RustEngine::MarkEdit`.
#[derive(Clone, Debug, Default)]
pub struct MarkEdit {
    pub op: u32,
    pub key: Vec<u8>,
    pub name: Vec<u8>,
    pub on: bool,
    pub reasons: Vec<Vec<u8>>,
    pub confidence: f32,
    pub note: Vec<u8>,
    pub kind: u32,
    pub known_key: Vec<u8>,
}

/// `RustEngine::LogLine`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogLine {
    pub channel: Vec<u8>,
    pub message: Vec<u8>,
}

/// `RustEngine`.
#[derive(Debug, Default)]
pub struct RustEngine {
    engine: Option<std::ptr::NonNull<VigilRsEngine>>,
    exists: bool,
    abi: u32,
    build_info: Vec<u8>,
    failure: String,
    panicked: bool,
}

// SAFETY: the handle is only used through the library's exports, which serialize on the handle.
unsafe impl Send for RustEngine {}

impl Drop for RustEngine {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl RustEngine {
    pub fn exists(&self) -> bool {
        self.exists
    }
    pub fn abi(&self) -> u32 {
        self.abi
    }
    pub fn build_info(&self) -> &[u8] {
        &self.build_info
    }
    pub fn failure(&self) -> &str {
        &self.failure
    }
    pub fn panicked(&self) -> bool {
        self.panicked
    }
    fn h(&self) -> *mut VigilRsEngine {
        self.engine.map_or(std::ptr::null_mut(), std::ptr::NonNull::as_ptr)
    }
    /// The handle (null when none), for the interface's engine readout.
    pub fn handle(&self) -> *mut VigilRsEngine {
        self.h()
    }

    fn check(&mut self, st: i32, what: &str) -> bool {
        if st == STATUS_OK {
            return true;
        }
        let mut msg = Vec::new();
        if !self.h().is_null() {
            msg = vec![0u8; 512];
            // SAFETY: a live handle and a 512-byte buffer.
            let n = unsafe { ffi::vigil_rs_engine_message(self.h(), msg.as_mut_ptr(), msg.len()) };
            msg.truncate(n.min(512));
        }
        let msg = String::from_utf8_lossy(&msg);
        if st == STATUS_PANICKED || st == STATUS_POISONED {
            self.panicked = true;
            self.failure = format!("the Rust engine panicked in {what} (caught; the game is unaffected): {msg}");
        } else {
            self.failure = format!("the Rust engine refused {what}: {msg}");
        }
        false
    }

    pub fn create(&mut self) -> bool {
        self.destroy();
        self.failure.clear();
        self.panicked = false;
        match check_rust_library() {
            Ok((abi, info)) => (self.abi, self.build_info) = (abi, info),
            Err((f, (abi, info))) => {
                (self.failure, self.abi, self.build_info) = (f, abi, info);
                return false;
            }
        }
        let mut out: *mut VigilRsEngine = std::ptr::null_mut();
        // SAFETY: `out` is valid for one write.
        let st = unsafe { ffi::vigil_rs_engine_new(&mut out) };
        self.engine = std::ptr::NonNull::new(out);
        if !self.check(st, "engine creation") || self.engine.is_none() {
            if self.failure.is_empty() {
                self.failure = "the Rust engine could not be created".into();
            }
            return false;
        }
        self.exists = true;
        true
    }

    pub fn destroy(&mut self) {
        if let Some(e) = self.engine.take() {
            // SAFETY: a handle from vigil_rs_engine_new, freed once.
            unsafe { ffi::vigil_rs_engine_free(e.as_ptr()) };
        }
        self.exists = false;
    }

    pub fn check_schema(&mut self, schema: &Schema) -> bool {
        let doc = schema.to_json();
        // SAFETY: a live (or null: refused) handle; `doc` outlives the call.
        let st = unsafe { ffi::vigil_rs_engine_check_schema(self.h(), s(&doc)) };
        self.check(st, "the engine schema")
    }

    /// `careful`: on but in a comparison with the C++ engine, which knew 1.8.9 only.
    pub fn set_config(&mut self, config: &EngineConfig, schema: &Schema, rules: Rules, careful: bool) -> bool {
        let doc = match rules.to_value() {
            _ if !careful => config.to_json_with(schema, -1, "careful", Value::Bool(false)),
            None => config.to_json(schema, -1),
            Some(rules) => config.to_json_with(schema, -1, "rules", rules),
        };
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_set_config(self.h(), s(&doc)) };
        self.check(st, "a configuration document")
    }

    pub fn set_paths(&mut self, history: &Path, marks: &Path, journal: &Path) -> bool {
        let w = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().collect() };
        let (h, m, j) = (w(history), w(marks), w(journal));
        let ws =
            |v: &[u16]| VigilRsWStr { ptr: if v.is_empty() { std::ptr::null() } else { v.as_ptr() }, len: v.len() };
        // SAFETY: the three ranges outlive the call.
        let st = unsafe { ffi::vigil_rs_engine_set_paths(self.h(), ws(&h), ws(&m), ws(&j)) };
        self.check(st, "the file paths")
    }

    pub fn edit_marks(&mut self, e: &MarkEdit) -> bool {
        let mut rec = Vec::new();
        let u32b = |rec: &mut Vec<u8>, v: u32| rec.extend_from_slice(&v.to_le_bytes());
        let text = |rec: &mut Vec<u8>, t: &[u8]| {
            rec.extend_from_slice(&(t.len() as u32).to_le_bytes());
            rec.extend_from_slice(t);
        };
        u32b(&mut rec, e.op);
        text(&mut rec, &e.key);
        text(&mut rec, &e.name);
        rec.push(u8::from(e.on));
        u32b(&mut rec, e.reasons.len() as u32);
        for r in &e.reasons {
            text(&mut rec, r);
        }
        rec.extend_from_slice(&e.confidence.to_le_bytes());
        text(&mut rec, &e.note);
        u32b(&mut rec, e.kind);
        text(&mut rec, &e.known_key);
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_edit_marks(self.h(), s(&rec)) };
        self.check(st, "a marks edit")
    }

    pub fn parity(&mut self, kind: u32, arg: &[u8]) -> Option<Vec<u8>> {
        let mut buf = empty();
        // SAFETY: as above; `buf` is valid for one write.
        let st = unsafe { ffi::vigil_rs_engine_parity(self.h(), kind, s(arg), &mut buf) };
        if !self.check(st, "a parity readout") {
            free(buf);
            return None;
        }
        Some(take(&mut buf))
    }

    pub fn flush_history(&mut self) -> bool {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_flush_history(self.h()) };
        self.check(st, "a history flush")
    }

    pub fn reset_session(&mut self, now_ms: f64) -> bool {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_reset_session(self.h(), now_ms) };
        self.check(st, "a session reset")
    }

    pub fn world_changed(&mut self) -> bool {
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_world_changed(self.h()) };
        self.check(st, "a world change")
    }

    /// The bodies of the next frame's players; without any (1.8.9) the engine is not asked.
    pub fn bodies(&mut self, bodies: &[(i32, Body)]) -> bool {
        if bodies.is_empty() {
            return true;
        }
        let rec = body::encode(bodies);
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_bodies(self.h(), s(&rec)) };
        self.check(st, "the players' bodies")
    }

    pub fn frame(&mut self, f: &WorldFrame) -> bool {
        let players: Vec<VigilRsPlayerFrame> = f
            .players
            .iter()
            .map(|p| VigilRsPlayerFrame {
                entity_id: p.entity_id,
                held_item: p.held_item,
                swing_progress: p.swing_progress,
                hurt_time: p.hurt_time,
                potion_speed: p.potions.speed,
                potion_slowness: p.potions.slowness,
                potion_jump_boost: p.potions.jump_boost,
                potion_count: p.potions.count,
                block_below: p.block_below,
                block_above_head: p.block_above_head,
                ping_ms: p.ping_ms,
                yaw: p.yaw,
                pitch: p.pitch,
                health: p.health,
                pos: p.pos,
                move_speed_attribute: p.move_speed_attribute,
                uuid: s(&p.uuid),
                name: s(&p.name),
                is_local: u8::from(p.is_local),
                is_teammate: u8::from(p.is_teammate),
                server_position: u8::from(p.server_position),
                on_ground: u8::from(p.on_ground),
                sprinting: u8::from(p.sprinting),
                sneaking: u8::from(p.sneaking),
                using_item: u8::from(p.using_item),
                blocking: u8::from(p.blocking),
                invisible: u8::from(p.invisible),
                riding: u8::from(p.riding),
                in_water: u8::from(p.in_water),
                in_lava: u8::from(p.in_lava),
                on_ladder: u8::from(p.on_ladder),
                in_web: u8::from(p.in_web),
                dead: u8::from(p.dead),
                swing_in_progress: u8::from(p.swing_in_progress),
                potions_known: u8::from(p.potions_known),
                potion_particles: u8::from(p.potion_particles),
                sprint_modifier: u8::from(p.sprint_modifier),
                wall_near: u8::from(p.wall_near),
                wall_mask: p.wall_mask,
                burning: u8::from(p.burning),
                tab_known: u8::from(p.tab_known),
                tab_listed: u8::from(p.tab_listed),
            })
            .collect();
        let chat: Vec<VigilRsStr> = f.chat.iter().map(|c| s(c)).collect();
        let frame = VigilRsFrame {
            tick: f.tick,
            time_ms: f.time_ms,
            skipped_ticks: f.skipped_ticks,
            context: f.context as u8,
            world_changed: u8::from(f.world_changed),
            context_detail: s(&f.context_detail),
            players: if players.is_empty() { std::ptr::null() } else { players.as_ptr() },
            player_count: players.len(),
            chat: if chat.is_empty() { std::ptr::null() } else { chat.as_ptr() },
            chat_count: chat.len(),
        };
        // SAFETY: `frame` and everything it points into outlive the call.
        let st = unsafe { ffi::vigil_rs_engine_frame(self.h(), &frame) };
        self.check(st, "a frame")
    }

    pub fn digest(&mut self, kind: u32, slot: u64) -> Option<u64> {
        let mut out = 0u64;
        // SAFETY: as above; `out` is valid for one write.
        let st = unsafe { ffi::vigil_rs_engine_digest(self.h(), kind, slot, &mut out) };
        self.check(st, "a digest").then_some(out)
    }

    /// `takeLog`: the queued lines and the number dropped.
    pub fn take_log(&mut self) -> Option<(Vec<LogLine>, u64)> {
        let mut buf = empty();
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_take_log(self.h(), &mut buf) };
        if !self.check(st, "the log queue") {
            return None;
        }
        let bytes = take(&mut buf);
        let parsed = (|| {
            let mut at = 0usize;
            let mut get = |n: usize| -> Option<&[u8]> {
                let r = bytes.get(at..at.checked_add(n)?)?;
                at += n;
                Some(r)
            };
            let dropped = u64::from_le_bytes(get(8)?.try_into().ok()?);
            let count = u32::from_le_bytes(get(4)?.try_into().ok()?);
            let mut out = Vec::new();
            for _ in 0..count {
                let n = u32::from_le_bytes(get(4)?.try_into().ok()?) as usize;
                let channel = get(n)?.to_vec();
                let n = u32::from_le_bytes(get(4)?.try_into().ok()?) as usize;
                let message = get(n)?.to_vec();
                out.push(LogLine { channel, message });
            }
            Some((out, dropped))
        })();
        if parsed.is_none() {
            self.failure = "the Rust engine's log queue was malformed".into();
        }
        parsed
    }

    pub fn query(&mut self, kind: u32, arg: u64) -> Option<Vec<u8>> {
        let mut buf = empty();
        // SAFETY: as above.
        let st = unsafe { ffi::vigil_rs_engine_query(self.h(), kind, arg, &mut buf) };
        if !self.check(st, "a runtime query") {
            free(buf);
            return None;
        }
        Some(take(&mut buf))
    }

    pub fn dump(&mut self) -> Vec<u8> {
        let mut buf = empty();
        // SAFETY: as above.
        if unsafe { ffi::vigil_rs_engine_dump(self.h(), &mut buf) } != STATUS_OK {
            free(buf);
            return Vec::new();
        }
        take(&mut buf)
    }

    /// `selftestPanic` (instruments only): a panic caught inside the library, which poisons the engine.
    pub fn selftest_panic(&mut self) -> bool {
        // SAFETY: a live handle, or null (refused).
        let st = unsafe { ffi::vigil_rs_engine_selftest_panic(self.h()) };
        self.check(st, "a self-test")
    }
}

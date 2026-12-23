//! The C ABI from the Rust side (P4_PLAN.md V6): the boundary layout, that a frame crossing the ABI
//! is the frame (every field, bit for bit, including NaN and −0), that hostile inputs are refused
//! and never panic, and that a panic is caught and poisons the handle. ABI 3 (P6): the services
//! handle runs scripts exactly as the native runner does, refuses hostile scripts atomically and
//! contains panics. ABI 4 (P7A): the identity service behind its handle calls the host's callbacks,
//! hands the tap a complete, exact stream, refuses hostile input, contains a panic in a call and
//! reports one on its worker, and is freed without waiting for a request in flight. ABI 8 (the P7D
//! completion): a marks edit through the ABI is the interface's own edit, and the parity readouts are
//! `vigil-parity`'s.

#![allow(unsafe_code)] // calling the exported `unsafe extern "C"` functions, as the runtime does

use std::marker::PhantomData;
use std::path::Path;

use vigil_detection::digest;
use vigil_detection::engine::Engine;
use vigil_formats::trace::{self, PlayerFrame, WorldFrame};
use vigil_rs::abi::*;
use vigil_rs::{STATUS_OK, STATUS_PANICKED, STATUS_POISONED, STATUS_REFUSED};

fn golden() -> Vec<WorldFrame> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/traces/golden-arena.vtrace");
    let bytes = std::fs::read(&p).expect("golden trace");
    trace::read(&bytes).expect("golden trace parses").frames
}

/// A frame laid out as the runtime lays it out. Its raw ranges point into the frame it was made from: the
/// lifetime makes the compiler refuse one that is gone.
struct Marshalled<'a> {
    players: Vec<VigilRsPlayerFrame>,
    chat: Vec<VigilRsStr>,
    frame: VigilRsFrame,
    of: PhantomData<&'a WorldFrame>,
}

fn player(p: &PlayerFrame) -> VigilRsPlayerFrame {
    VigilRsPlayerFrame {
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
        uuid: VigilRsStr::of(&p.uuid),
        name: VigilRsStr::of(&p.name),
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
    }
}

fn marshal(f: &WorldFrame) -> Marshalled<'_> {
    let players: Vec<_> = f.players.iter().map(player).collect();
    let chat: Vec<_> = f.chat.iter().map(|c| VigilRsStr::of(c)).collect();
    let mut m = Marshalled {
        players,
        chat,
        frame: VigilRsFrame {
            tick: f.tick,
            time_ms: f.time_ms,
            skipped_ticks: f.skipped_ticks,
            context: f.context as u8,
            world_changed: u8::from(f.world_changed),
            context_detail: VigilRsStr::of(&f.context_detail),
            players: std::ptr::null(),
            player_count: 0,
            chat: std::ptr::null(),
            chat_count: 0,
        },
        of: PhantomData,
    };
    m.frame.players = if m.players.is_empty() { std::ptr::null() } else { m.players.as_ptr() };
    m.frame.player_count = m.players.len();
    m.frame.chat = if m.chat.is_empty() { std::ptr::null() } else { m.chat.as_ptr() };
    m.frame.chat_count = m.chat.len();
    m
}

fn new_engine() -> *mut VigilRsEngine {
    let mut h = std::ptr::null_mut();
    // SAFETY: `h` is a valid out pointer.
    assert_eq!(unsafe { vigil_rs_engine_new(&mut h) }, STATUS_OK);
    assert!(!h.is_null());
    h
}

fn digest_of(h: *mut VigilRsEngine, kind: u32, slot: u64) -> u64 {
    let mut out = 0u64;
    // SAFETY: live handle, valid out pointer.
    assert_eq!(unsafe { vigil_rs_engine_digest(h, kind, slot, &mut out) }, STATUS_OK);
    out
}

#[test]
fn boundary_layout_is_stable() {
    use std::mem::size_of;
    // The sizes the C header implies on x86_64 (all fields naturally aligned, no surprises).
    assert_eq!(size_of::<VigilRsStr>(), 16);
    assert_eq!(size_of::<VigilRsPlayerFrame>(), 144);
    assert_eq!(size_of::<VigilRsFrame>(), 72);
    assert_eq!(size_of::<VigilRsBuffer>(), 16);
    assert_eq!(size_of::<VigilRsWStr>(), 16);
    assert_eq!(size_of::<VigilRsIdentityHost>(), 56);
    assert_eq!(size_of::<VigilRsUiHost>(), 88);
    assert_eq!(size_of::<VigilRsUiState>(), 16);
    let mut d = digest::Digest::default();
    for v in layout() {
        d.uint(v);
    }
    assert_eq!(vigil_rs_layout_digest(), d.value());
    assert_eq!(vigil_rs_abi_version(), 8);
    assert_eq!(vigil_rs_panic_unwinds(), 1, "the workspace builds with panic = unwind");
    let info = vigil_rs_build_info();
    // SAFETY: a static string.
    let text = unsafe { std::slice::from_raw_parts(info.ptr, info.len) };
    assert!(String::from_utf8_lossy(text).ends_with("(Vigil Rust engine, C ABI 8)"));
}

// ── ABI 3: the services (P6_PLAN.md §3.4, V8) ────────────────────────────────────────────────

fn new_services() -> *mut VigilRsServices {
    let mut h = std::ptr::null_mut();
    // SAFETY: `h` is a valid out pointer.
    assert_eq!(unsafe { vigil_rs_services_new(&mut h) }, STATUS_OK);
    assert!(!h.is_null());
    h
}

/// Runs a script through the ABI: the status and the results.
fn services_run(h: *mut VigilRsServices, script: &[u8]) -> (i32, Vec<u8>) {
    let mut out = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
    // SAFETY: live (or null) handle, a valid range, a valid out pointer.
    let st = unsafe { vigil_rs_services_run(h, VigilRsStr::of(script), &mut out) };
    let bytes = if out.ptr.is_null() {
        Vec::new()
    } else {
        // SAFETY: a buffer handed out by vigil_rs_services_run, read before it is freed.
        unsafe { std::slice::from_raw_parts(out.ptr, out.len) }.to_vec()
    };
    // SAFETY: released exactly once (a null buffer is ignored).
    unsafe { vigil_rs_buffer_free(out) };
    (st, bytes)
}

fn services_message(h: *mut VigilRsServices) -> String {
    let mut buf = [0u8; 512];
    // SAFETY: live handle, a writable buffer of that size.
    let n = unsafe { vigil_rs_services_message(h, buf.as_mut_ptr(), buf.len()) };
    String::from_utf8_lossy(&buf[..n.min(buf.len())]).into_owned()
}

#[test]
fn services_through_the_abi_equal_the_native_runner() {
    let script = b"aw.enable 1\naw.chat 50726f7465637420796f757220626564 x408f400000000000 x4079000000000000\n\
aw.due x4097700000000000\nqp.active 1 x0000000000000000\nqp.max 2 x0000000000000000\n\
qp.spawn 4601 x4024000000000000\nqp.spawn 4602 x4024000000000000\nqp.poll x4086e00000000000\n\
fn.mode 446f75626c6573\nid.reset\nid.final\n";
    let h = new_services();
    let (st, through) = services_run(h, script);
    assert_eq!(st, STATUS_OK, "{}", services_message(h));
    let native = vigil_services::script::Services::default().run(script).expect("native");
    assert_eq!(through, native, "the ABI path is the native runner");
    assert_eq!(through.split(|&c| c == b'\n').filter(|l| !l.is_empty()).count(), 11, "one result per event");
    // State persists across calls on one handle: the same chunk again is a different session state.
    let (st, again) = services_run(h, b"aw.due x4097700000000000\n");
    assert_eq!(st, STATUS_OK);
    assert!(again.starts_with(b"aw.due 1 d"), "{}", String::from_utf8_lossy(&again));
    // SAFETY: freed once.
    unsafe { vigil_rs_services_free(h) };
}

#[test]
fn services_refuse_hostile_scripts_without_changing_anything() {
    let h = new_services();
    let (st, _) = services_run(h, b"aw.enable 1\n");
    assert_eq!(st, STATUS_OK);
    let before = services_run(h, b"aw.due x0000000000000000\n").1;
    for bad in [
        &b"aw.enable 2\n"[..],
        b"nope\n",
        b"aw.chat zz x0 x0\n",
        b"aw.reset extra\n",
        b"qp.spawn 99999999999 x0000000000000000\n",
        b"act.count 7\n",
        b"aw.reset\naw.enable\n", // the second line is refused, so the first is not applied either
        b"id.observe - - - - 1 1 1 1 - x123\n",
    ] {
        let (st, out) = services_run(h, bad);
        assert_eq!(st, STATUS_REFUSED, "{}", String::from_utf8_lossy(bad));
        assert!(out.is_empty());
        assert!(!services_message(h).is_empty());
    }
    assert_eq!(services_run(h, b"aw.due x0000000000000000\n").1, before, "refusals changed nothing");
    // Null handle and null output are refused.
    // A null handle is allowed by the contract (and refused).
    assert_eq!(services_run(std::ptr::null_mut(), b"aw.reset\n").0, STATUS_REFUSED);
    // SAFETY: a null out pointer is refused before anything is read.
    let st = unsafe { vigil_rs_services_run(h, VigilRsStr::of(b"aw.reset\n"), std::ptr::null_mut()) };
    assert_eq!(st, STATUS_REFUSED);
    // A null pointer with a length is refused, not read.
    let mut out = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
    // SAFETY: the range is invalid on purpose; the function must refuse it without reading.
    let st = unsafe { vigil_rs_services_run(h, VigilRsStr { ptr: std::ptr::null(), len: 5 }, &mut out) };
    assert_eq!(st, STATUS_REFUSED);
    // SAFETY: freed once.
    unsafe { vigil_rs_services_free(h) };
}

#[test]
fn a_services_panic_is_caught_and_poisons_the_handle() {
    let h = new_services();
    // SAFETY: live handle.
    assert_eq!(unsafe { vigil_rs_services_selftest_panic(h) }, STATUS_PANICKED);
    assert!(services_message(h).contains("self-test panic"));
    assert_eq!(services_run(h, b"aw.reset\n").0, STATUS_POISONED);
    // SAFETY: freed once; null is ignored.
    unsafe {
        vigil_rs_services_free(h);
        vigil_rs_services_free(std::ptr::null_mut());
    }
}

fn utf16(p: &Path) -> Vec<u16> {
    p.to_string_lossy().encode_utf16().collect()
}

fn take(h: *mut VigilRsEngine, f: unsafe extern "C" fn(*mut VigilRsEngine, *mut VigilRsBuffer) -> i32) -> Vec<u8> {
    let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
    // SAFETY: live handle, valid out pointer; the buffer is copied and released once.
    unsafe {
        assert_eq!(f(h, &mut buf), STATUS_OK);
        let v = std::slice::from_raw_parts(buf.ptr, buf.len).to_vec();
        vigil_rs_buffer_free(buf);
        v
    }
}

/// An ABI 8 marks edit record (`vigil_rs::handle::decode_edit`).
#[allow(clippy::too_many_arguments)]
fn edit_record(
    op: u32,
    key: &[u8],
    name: &[u8],
    on: bool,
    reasons: &[&[u8]],
    confidence: f32,
    note: &[u8],
    kind: u32,
    known_key: &[u8],
) -> Vec<u8> {
    let mut b = Vec::new();
    let text = |b: &mut Vec<u8>, s: &[u8]| {
        b.extend_from_slice(&(s.len() as u32).to_le_bytes());
        b.extend_from_slice(s);
    };
    b.extend_from_slice(&op.to_le_bytes());
    text(&mut b, key);
    text(&mut b, name);
    b.push(u8::from(on));
    b.extend_from_slice(&(reasons.len() as u32).to_le_bytes());
    for r in reasons {
        text(&mut b, r);
    }
    b.extend_from_slice(&confidence.to_bits().to_le_bytes());
    text(&mut b, note);
    b.extend_from_slice(&kind.to_le_bytes());
    text(&mut b, known_key);
    b
}

fn edit(h: *mut VigilRsEngine, record: &[u8]) -> i32 {
    // SAFETY: live (or null) handle; `record` outlives the call.
    unsafe { vigil_rs_engine_edit_marks(h, VigilRsStr::of(record)) }
}

/// ABI 2, the primary role (P5_PLAN.md §3.3): with paths the engine writes the user's files and queues
/// its log messages; since ABI 8 a marks edit through the ABI is saved to the marks file.
#[test]
fn primary_role_owns_the_files() {
    let dir = std::env::temp_dir().join(format!("vigil-ffi-primary-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("history")).unwrap();
    let (history, marks, journal) =
        (dir.join("history/players.json"), dir.join("history/marks.json"), dir.join("sessions"));
    let (wh, wm, wj) = (utf16(&history), utf16(&marks), utf16(&journal));
    let frames = golden();
    let h = new_engine();
    // SAFETY: live handle; every range outlives its call.
    unsafe {
        assert_eq!(
            vigil_rs_engine_set_paths(h, VigilRsWStr::of(&wh), VigilRsWStr::of(&wm), VigilRsWStr::of(&wj)),
            STATUS_OK
        );
        assert_eq!(vigil_rs_engine_reset_session(h, frames[0].time_ms), STATUS_OK);
    }
    for f in &frames {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
    }
    // The golden arena's hopper is detected: its evidence went to the journal, its detection to the
    // log queue.
    let log = take(h, vigil_rs_engine_take_log);
    let count = u32::from_le_bytes([log[8], log[9], log[10], log[11]]);
    assert!(count > 0, "detections queued for the host's log");
    assert!(log.windows(9).any(|w| w == b"DETECTION"), "a detection line");
    assert_eq!(take(h, vigil_rs_engine_take_log)[8..12], [0, 0, 0, 0], "taken once");
    assert!(std::fs::read_dir(&journal).map(|d| d.count()).unwrap_or(0) == 1, "one journal file");
    // A marks edit (ABI 8) is saved to the marks file.
    assert_eq!(edit(h, &edit_record(4, b"name:Friend", b"Friend", true, &[], -1.0, b"", 0, b"")), STATUS_OK);
    // SAFETY: live handle, then freed once.
    unsafe {
        assert_eq!(vigil_rs_engine_flush_history(h), STATUS_OK);
        vigil_rs_engine_free(h);
    }
    let saved = std::fs::read_to_string(&marks).expect("marks saved");
    assert!(saved.contains("\"name:Friend\"") && saved.contains("\"exempt\": true"), "{saved}");
    assert!(std::fs::read_to_string(&history).expect("history flushed").contains("\"players\""));
    let _ = std::fs::remove_dir_all(&dir);
}

/// ABI 2 entry points refuse what they must and never panic; a poisoned engine refuses them all.
#[test]
fn abi2_hostile_inputs_are_refused() {
    let h = new_engine();
    let nul: Vec<u16> = "C:\\a\0b".encode_utf16().collect();
    let long = vec![u16::from(b'a'); vigil_rs::MAX_PATH_UNITS + 1];
    // SAFETY: live handle; null pointers and bad lengths are what the functions must refuse.
    unsafe {
        let null_len = VigilRsWStr { ptr: std::ptr::null(), len: 4 };
        assert_eq!(vigil_rs_engine_set_paths(h, null_len, VigilRsWStr::EMPTY, VigilRsWStr::EMPTY), STATUS_REFUSED);
        assert_eq!(
            vigil_rs_engine_set_paths(h, VigilRsWStr::of(&nul), VigilRsWStr::EMPTY, VigilRsWStr::EMPTY),
            STATUS_REFUSED
        );
        assert_eq!(
            vigil_rs_engine_set_paths(h, VigilRsWStr::EMPTY, VigilRsWStr::of(&long), VigilRsWStr::EMPTY),
            STATUS_REFUSED
        );
        assert_eq!(vigil_rs_engine_take_log(h, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_flush_history(std::ptr::null_mut()), STATUS_REFUSED);
        // Without paths: nothing is written and nothing queued.
        assert_eq!(take(h, vigil_rs_engine_take_log), [0u8; 12]);
        assert_eq!(vigil_rs_engine_flush_history(h), STATUS_OK);
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        assert_eq!(
            vigil_rs_engine_set_paths(h, VigilRsWStr::EMPTY, VigilRsWStr::EMPTY, VigilRsWStr::EMPTY),
            STATUS_POISONED
        );
        assert_eq!(vigil_rs_engine_flush_history(h), STATUS_POISONED);
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 7 };
        assert_eq!(vigil_rs_engine_take_log(h, &mut buf), STATUS_POISONED);
        assert!(buf.ptr.is_null() && buf.len == 0, "no buffer from a poisoned engine");
        vigil_rs_engine_free(h);
    }
}

/// The log queue keeps at most `MAX_QUEUED_LOG_LINES` messages and counts what it dropped.
#[test]
fn log_queue_is_bounded() {
    use vigil_detection::sinks::LogSink;
    let max = vigil_rs::handle::MAX_QUEUED_LOG_LINES;
    let mut q = vigil_rs::handle::LogQueue::default();
    for i in 0..max + 25 {
        q.write("detections", format!("line {i}").as_bytes());
    }
    let (lines, dropped) = q.take();
    assert_eq!((lines.len(), dropped), (max, 25));
    assert_eq!(lines[0].1, b"line 25", "the oldest are dropped");
    assert_eq!(q.take(), (Vec::new(), 0), "taking empties the queue and its count");
}

/// A frame through the ABI drives the engine exactly as the frame itself: every digest equal after
/// every frame of the golden trace, and for frames full of NaN, −0 and extreme values.
#[test]
fn a_frame_through_the_abi_is_the_frame() {
    let mut frames = golden();
    // Hostile values the trace format cannot carry (it writes non-finite numbers as 0).
    let mut odd = frames[100].clone();
    for (i, p) in odd.players.iter_mut().enumerate() {
        p.pos[0] = [f64::NAN, -0.0, f64::INFINITY, 1e308][i % 4];
        p.yaw = [f32::NAN, -0.0, f32::NEG_INFINITY, f32::MIN_POSITIVE][i % 4];
        p.health = f32::from_bits(0x7fc0_1234); // a NaN with a payload
        p.move_speed_attribute = -0.0;
        p.wall_mask = 0xA5;
        p.ping_ms = i32::MIN;
        p.name.extend_from_slice(&[0xff, 0x00, 0xc3]); // not UTF-8, with a NUL
    }
    odd.chat.push(vec![0xe2, 0x82, 0x00, 0xff]);
    odd.tick = i64::MAX - 3;
    frames.insert(101, odd);
    let h = new_engine();
    let mut direct = Engine::new();
    // SAFETY: live handle.
    assert_eq!(unsafe { vigil_rs_engine_reset_session(h, frames[0].time_ms) }, STATUS_OK);
    direct.reset_session(frames[0].time_ms);
    for f in &frames {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
        direct.on_frame(f);
        assert_eq!(digest_of(h, 1, 0), digest::pulse(&direct), "pulse at tick {}", f.tick);
        let slots = digest_of(h, 2, 0);
        assert_eq!(slots, digest::sweep_slots(&direct));
        for s in 0..slots {
            assert_eq!(digest_of(h, 3, s), digest::sweep(&direct, s), "sweep slot {s} at tick {}", f.tick);
        }
    }
    // SAFETY: freed once.
    unsafe { vigil_rs_engine_free(h) };
}

/// A small deterministic generator (xorshift64*), as properties.rs uses.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// Random frames, broken documents and invalid ranges never panic: each call is either accepted or
/// refused, and the engine keeps working.
#[test]
fn hostile_inputs_are_refused_never_panic() {
    let h = new_engine();
    let mut r = Rng(0x5EED_0FF1);
    let names: Vec<Vec<u8>> = (0..8).map(|i| format!("P{i}").into_bytes()).collect();
    let (mut accepted, mut refused) = (0, 0);
    for _ in 0..4000 {
        let n = (r.next() % 6) as usize;
        let mut players = Vec::new();
        for _ in 0..n {
            let mut p = PlayerFrame {
                entity_id: (r.next() % 12) as i32 - 2,
                name: names[(r.next() % 8) as usize].clone(),
                ..PlayerFrame::default()
            };
            p.pos = [f64::from_bits(r.next()), (r.next() % 300) as f64, f64::from_bits(r.next())];
            p.yaw = f32::from_bits(r.next() as u32);
            p.on_ground = r.next() % 2 == 0;
            p.hurt_time = (r.next() % 12) as i32;
            players.push(p);
        }
        let f = WorldFrame {
            tick: r.next() as i64,
            time_ms: f64::from_bits(r.next()),
            context: vigil_formats::trace::GameContext::InGame,
            players,
            ..WorldFrame::default()
        };
        let mut m = marshal(&f);
        match r.next() % 10 {
            0 => m.frame.context = (r.next() % 256) as u8,
            1 => m.frame.player_count = m.frame.player_count.wrapping_add(1 << 40),
            2 => m.frame.players = std::ptr::null(),
            3 => m.frame.chat_count = 7,
            4 => {
                if let Some(p) = m.players.first_mut() {
                    p.name.len = usize::MAX;
                }
            }
            5 => {
                // flags that are neither 0 nor 1 are still booleans
                for p in &mut m.players {
                    p.on_ground = 0xFE;
                }
            }
            _ => {}
        }
        // SAFETY: every pointer is null or valid for its length; invalid combinations are exactly
        // what the function must refuse.
        let st = unsafe { vigil_rs_engine_frame(h, &m.frame) };
        assert!(st == STATUS_OK || st == STATUS_REFUSED, "status {st}");
        if st == STATUS_OK { accepted += 1 } else { refused += 1 }
    }
    assert!(accepted > 1000 && refused > 1000, "both paths exercised ({accepted} accepted, {refused} refused)");
    for doc in [&b"{"[..], b"", b"[]", b"{\"kind\":\"vigil-engine-config\",\"format\":99,\"values\":{}}", &[0xff; 64]] {
        // SAFETY: live handle; `doc` outlives the calls.
        unsafe {
            assert_eq!(vigil_rs_engine_set_config(h, VigilRsStr::of(doc)), STATUS_REFUSED);
            assert_eq!(vigil_rs_engine_edit_marks(h, VigilRsStr::of(doc)), STATUS_REFUSED);
            assert_eq!(vigil_rs_engine_check_schema(h, VigilRsStr::of(doc)), STATUS_REFUSED);
        }
    }
    // SAFETY: live handle, null pointers are refused.
    unsafe {
        assert_eq!(vigil_rs_engine_set_config(h, VigilRsStr { ptr: std::ptr::null(), len: 3 }), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_frame(h, std::ptr::null()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_digest(h, 1, 0, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_world_changed(std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_reset_session(h, 0.0), STATUS_OK);
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
        assert_eq!(vigil_rs_engine_dump(h, &mut buf), STATUS_OK);
        assert!(!buf.ptr.is_null() && buf.len > 0);
        vigil_rs_buffer_free(buf);
        vigil_rs_engine_free(h);
    }
}

#[test]
fn a_panic_is_caught_and_poisons_the_engine() {
    let h = new_engine();
    // SAFETY: live handle; `msg` is writable for its length.
    unsafe {
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        let mut msg = vec![0u8; 256];
        let n = vigil_rs_engine_message(h, msg.as_mut_ptr(), msg.len());
        msg.truncate(n.min(256));
        assert!(String::from_utf8_lossy(&msg).contains("self-test panic"), "{}", String::from_utf8_lossy(&msg));
        assert_eq!(vigil_rs_engine_reset_session(h, 0.0), STATUS_POISONED);
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_POISONED);
        let mut out = 0;
        assert_eq!(vigil_rs_engine_digest(h, 1, 0, &mut out), STATUS_POISONED);
        let frames = golden();
        let m = marshal(&frames[0]);
        assert_eq!(vigil_rs_engine_frame(h, &m.frame), STATUS_POISONED, "a poisoned engine is never run again");
        vigil_rs_engine_free(h);
        // A second engine is unaffected.
        let second = new_engine();
        assert_eq!(vigil_rs_engine_reset_session(second, 0.0), STATUS_OK);
        assert_eq!(vigil_rs_engine_frame(second, &m.frame), STATUS_OK);
        vigil_rs_engine_free(second);
    }
}

/// Each refusal says why and changes nothing the next call needs: a valid frame still runs after them all.
#[test]
fn refusals_say_why_and_leave_the_engine_usable() {
    let h = new_engine();
    let config = digest_of(h, digest::KIND_CONFIG, 0);
    let refused = |st: i32| {
        assert_eq!(st, STATUS_REFUSED);
        let mut msg = [0u8; 256];
        // SAFETY: live handle; `msg` is writable for its length.
        let n = unsafe { vigil_rs_engine_message(h, msg.as_mut_ptr(), msg.len()) };
        String::from_utf8_lossy(&msg[..n.min(256)]).into_owned()
    };
    let f = WorldFrame { context: trace::GameContext::InGame, ..WorldFrame::default() };
    let mut m = marshal(&f);
    // SAFETY: live (or null) handle; every range outlives its call; null ranges with a count are what the
    // function must refuse; freed once (a null handle and an empty buffer are ignored).
    unsafe {
        // A document that leaves parameters out: the host always writes all of them.
        let empty = br#"{"kind":"vigil-engine-config","format":1,"values":{}}"#;
        for doc in [&b"{ not json"[..], empty] {
            assert!(!refused(vigil_rs_engine_set_config(h, VigilRsStr::of(doc))).is_empty());
        }
        assert!(!refused(vigil_rs_engine_check_schema(h, VigilRsStr::of(b"{}"))).is_empty());
        assert!(!refused(vigil_rs_engine_frame(h, std::ptr::null())).is_empty());
        m.frame.context = 9;
        assert!(refused(vigil_rs_engine_frame(h, &m.frame)).contains("context"));
        m.frame.context = 3;
        m.frame.player_count = 3; // players null
        m.frame.players = std::ptr::null();
        assert!(!refused(vigil_rs_engine_frame(h, &m.frame)).is_empty());
        m.frame.player_count = 0;
        m.frame.context_detail = VigilRsStr { ptr: std::ptr::null(), len: 5 };
        assert!(!refused(vigil_rs_engine_frame(h, &m.frame)).is_empty());
        m.frame.context_detail = VigilRsStr::EMPTY;
        let mut d = 0;
        assert!(!refused(vigil_rs_engine_digest(h, 99, 0, &mut d)).is_empty());
        assert_eq!(vigil_rs_engine_digest(h, 1, 0, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_reset_session(std::ptr::null_mut(), 0.0), STATUS_REFUSED);
        assert_eq!(digest_of(h, digest::KIND_CONFIG, 0), config, "the configuration is the one before");
        assert_eq!(vigil_rs_engine_frame(h, &m.frame), STATUS_OK, "a valid frame still runs");
        vigil_rs_engine_free(h);
        vigil_rs_engine_free(std::ptr::null_mut());
        vigil_rs_buffer_free(VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 });
    }
}

// ── ABI 7: the runtime's queries (P7D_PLAN.md §3.1, V1) ──────────────────────────────────────

/// Reads a query record (little-endian; text as `u32` length + bytes), as `engine_queries.cpp` does.
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> &[u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes(4).try_into().unwrap())
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.bytes(8).try_into().unwrap())
    }
    fn i32(&mut self) -> i32 {
        self.u32() as i32
    }
    fn f32(&mut self) -> u32 {
        self.u32() // compared bit for bit
    }
    fn f64(&mut self) -> u64 {
        self.u64()
    }
    fn flag(&mut self) -> bool {
        let v = self.bytes(1)[0];
        assert!(v <= 1, "a flag is 0 or 1");
        v == 1
    }
    fn text(&mut self) -> Vec<u8> {
        let n = self.u32() as usize;
        self.bytes(n).to_vec()
    }
}

fn query(h: *mut VigilRsEngine, kind: u32, arg: u64) -> Vec<u8> {
    let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
    // SAFETY: live handle, valid out pointer; the buffer is copied and released once.
    unsafe {
        assert_eq!(vigil_rs_engine_query(h, kind, arg, &mut buf), STATUS_OK);
        let v = if buf.ptr.is_null() { Vec::new() } else { std::slice::from_raw_parts(buf.ptr, buf.len).to_vec() };
        vigil_rs_buffer_free(buf);
        v
    }
}

/// Every query, decoded, equals the engine it reads — field by field, bit for bit.
fn check_queries(h: *mut VigilRsEngine, e: &Engine) {
    use vigil_rs::handle::{QUERY_ALERTS, QUERY_PLAYERS, QUERY_STATE};
    let state = query(h, QUERY_STATE, 0);
    let mut r = Reader(&state);
    let m = e.match_tracker();
    assert_eq!(r.u64(), e.alert_seq());
    assert_eq!(r.u64(), m.match_count());
    assert_eq!(r.f64(), m.match_started_ms().to_bits());
    assert_eq!(r.f64(), e.last_time_ms().to_bits());
    assert_eq!(r.flag(), m.in_match());
    assert_eq!(r.flag(), e.marks().read_only());
    assert_eq!(r.text(), e.marks().load_note());
    assert!(r.0.is_empty(), "nothing after the state");

    for after in [0, 1, e.alert_seq().saturating_sub(1), e.alert_seq(), u64::MAX] {
        let alerts = query(h, QUERY_ALERTS, after);
        let mut r = Reader(&alerts);
        let want: Vec<_> = e.alerts().iter().filter(|a| a.seq > after).collect();
        assert_eq!(r.u32() as usize, want.len(), "alerts after {after}");
        for a in want {
            assert_eq!(r.u64(), a.seq);
            assert_eq!(r.text(), a.player_key);
            assert_eq!(r.text(), a.name);
            assert_eq!(r.i32(), a.check);
            let name = e.checks().get(a.check as usize).map_or("Check", |c| c.base.name);
            assert_eq!(r.text(), name.as_bytes());
            assert_eq!(r.f32(), a.confidence.to_bits());
            let n = r.u32() as usize;
            assert_eq!(n, a.reasons.len());
            for reason in &a.reasons {
                assert_eq!(&r.text(), reason);
            }
            assert_eq!(r.flag(), e.marks().confirmed(&a.player_key));
            assert_eq!(r.flag(), e.marks().watched(&a.player_key));
        }
        assert!(r.0.is_empty(), "nothing after the alerts");
    }

    let players = query(h, QUERY_PLAYERS, 0);
    let mut r = Reader(&players);
    assert_eq!(r.u32() as usize, e.session().players().len());
    for p in e.session().players() {
        assert_eq!(r.text(), p.key);
        assert_eq!(r.text(), p.name);
        assert_eq!(r.i32(), p.entity_id);
        assert_eq!(r.flag(), p.present);
        assert_eq!(r.flag(), p.local);
        assert_eq!(r.flag(), p.participant);
        assert_eq!(r.flag(), e.in_this_game(p));
        assert_eq!(r.f32(), p.suspicion.to_bits());
        assert_eq!(r.f32(), p.peak_suspicion.to_bits());
        assert_eq!(r.i32(), p.scenes_seen);
        assert_eq!(r.i32(), p.prior_detections);
        assert_eq!(r.flag(), e.marks().watched(&p.key));
        assert_eq!(r.flag(), e.marks().confirmed(&p.key));
        assert_eq!(r.flag(), e.marks().exempt(&p.key));
        let reason = e.marks().find(&p.key).and_then(|m| m.reasons.first()).cloned().unwrap_or_default();
        assert_eq!(r.text(), reason);
    }
    assert!(r.0.is_empty(), "nothing after the players");
}

/// The queries through the ABI read exactly the engine over the golden trace, before and after the
/// user's marks change; the extras digest folds what it names.
#[test]
fn queries_through_the_abi_read_the_engine() {
    let frames = golden();
    let h = new_engine();
    let mut direct = Engine::new();
    check_queries(h, &direct); // a fresh engine: no players, no alerts
    // SAFETY: live handle.
    assert_eq!(unsafe { vigil_rs_engine_reset_session(h, frames[0].time_ms) }, STATUS_OK);
    direct.reset_session(frames[0].time_ms);
    let mut marked = false;
    for (i, f) in frames.iter().enumerate() {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
        direct.on_frame(f);
        if i % 37 == 0 || i + 1 == frames.len() {
            check_queries(h, &direct);
            assert_eq!(digest_of(h, digest::KIND_EXTRAS, 0), digest::extras(&direct), "extras at tick {}", f.tick);
        }
        // Halfway: the user confirms, watches and exempts three players (ABI 8 marks edits, applied to
        // the direct engine by the interface's own code).
        if !marked && i == frames.len() / 2 {
            let keys: Vec<_> = direct.session().players().iter().filter(|p| !p.local).map(|p| p.key.clone()).collect();
            assert!(keys.len() >= 3, "the golden arena has players");
            let records = [
                edit_record(2, &keys[0], b"Someone", true, &[b"KillAura", b"Reach"], 72.5, b"", 0, b""),
                edit_record(1, &keys[1], b"Someone", true, &[], -1.0, b"", 0, b""),
                edit_record(4, &keys[2], b"Someone", true, &[], -1.0, b"", 0, b""),
            ];
            for r in &records {
                assert_eq!(edit(h, r), STATUS_OK);
                vigil_app::state::apply_edits(&mut direct, vec![vigil_rs::handle::decode_edit(r).unwrap()]);
            }
            check_queries(h, &direct);
            marked = true;
        }
    }
    assert!(direct.alert_seq() > 0, "the golden arena raises alerts");
    assert!(direct.session().players().iter().any(|p| direct.marks().confirmed(&p.key)));
    // The extras digest changes with what it folds.
    let before = digest::extras(&direct);
    direct.reset_session(frames[0].time_ms + 1.0);
    assert_ne!(digest::extras(&direct), before, "a new session start changes the extras digest");
    // SAFETY: freed once.
    unsafe { vigil_rs_engine_free(h) };
}

/// Queries refuse an unknown kind and a null output, and a poisoned engine answers none.
#[test]
fn queries_refuse_what_they_must() {
    let h = new_engine();
    // SAFETY: live (or null) handle; null outputs are what the function must refuse.
    unsafe {
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 3 };
        for kind in [0, 4, 99, u32::MAX] {
            assert_eq!(vigil_rs_engine_query(h, kind, 0, &mut buf), STATUS_REFUSED, "kind {kind}");
            assert!(buf.ptr.is_null() && buf.len == 0);
        }
        assert_eq!(vigil_rs_engine_query(h, 1, 0, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_query(std::ptr::null_mut(), 1, 0, &mut buf), STATUS_REFUSED);
        let mut out = 0;
        assert_eq!(vigil_rs_engine_digest(h, 7, 0, &mut out), STATUS_REFUSED, "no digest kind 7");
        // An unknown kind does not poison the engine.
        assert_eq!(query(h, 1, 0).len(), 8 + 8 + 8 + 8 + 1 + 1 + 4);
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        for kind in 1..=3 {
            buf.len = 5;
            assert_eq!(vigil_rs_engine_query(h, kind, 0, &mut buf), STATUS_POISONED);
            assert!(buf.ptr.is_null() && buf.len == 0, "no record from a poisoned engine");
        }
        vigil_rs_engine_free(h);
    }
}

/// ABI 8: every marks edit through the ABI is the interface's own edit — applied to a direct engine with
/// `vigil_app::state::apply_edits`, the marks (digest, read-only state, every query) are the same after
/// each; malformed records are refused and change nothing; a poisoned engine refuses edits.
#[test]
fn abi8_marks_edits_are_the_interfaces_edits() {
    let frames = golden();
    let h = new_engine();
    let mut direct = Engine::new();
    // SAFETY: live handle.
    assert_eq!(unsafe { vigil_rs_engine_reset_session(h, frames[0].time_ms) }, STATUS_OK);
    direct.reset_session(frames[0].time_ms);
    for f in frames.iter().take(200) {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
        direct.on_frame(f);
    }
    let keys: Vec<_> = direct.session().players().iter().map(|p| p.key.clone()).collect();
    assert!(keys.len() >= 3);
    let mut records = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        let k = k.as_slice();
        records.push(edit_record(1, k, b"Watched", true, &[], -1.0, b"", 0, b""));
        records.push(edit_record(2, k, b"Confirmed", false, &[b"Reach", b"KillAura"], 55.5, b"", 0, b""));
        records.push(edit_record(5, k, b"", false, &[], -1.0, b"seen in a party", 0, b""));
        records.push(edit_record(6, k, b"", false, &[b"Speed"], -1.0, b"", 0, b""));
        records.push(edit_record(4, k, b"Exempted", i % 2 == 0, &[], -1.0, b"", 0, b""));
        records.push(edit_record(3, k, b"", false, &[], -1.0, b"", 0, b""));
        if i % 3 == 0 {
            records.push(edit_record(7, k, b"", false, &[], -1.0, b"", 0, b""));
        }
    }
    for (kind, name) in [(0u32, &b"Kestrel"[..]), (1, b"Vale"), (2, b"Quill_9"), (0, b"not a name!")] {
        records.push(edit_record(8, b"", name, false, &[], -1.0, b"", kind, b""));
    }
    records.push(edit_record(8, b"", b"Known", false, &[], -1.0, b"", 0, &keys[0]));
    for r in &records {
        assert_eq!(edit(h, r), STATUS_OK);
        vigil_app::state::apply_edits(&mut direct, vec![vigil_rs::handle::decode_edit(r).unwrap()]);
        assert_eq!(digest_of(h, digest::KIND_MARKS, 0), digest::marks(direct.marks()), "after an edit");
    }
    check_queries(h, &direct);
    // Malformed records: refused, nothing changes.
    let marks_before = digest_of(h, digest::KIND_MARKS, 0);
    let good = edit_record(1, b"k", b"n", true, &[], -1.0, b"", 0, b"");
    let mut trailing = good.clone();
    trailing.push(0);
    let mut bad_op = good.clone();
    bad_op[0] = 9;
    let bad_kind = edit_record(8, b"", b"n", false, &[], -1.0, b"", 3, b"");
    for bad in [&b""[..], &good[..good.len() - 1], &trailing, &bad_op, &bad_kind, &[0xff; 64]] {
        assert_eq!(edit(h, bad), STATUS_REFUSED, "{bad:?}");
    }
    // SAFETY: null ranges with a length are what the function must refuse.
    unsafe {
        assert_eq!(vigil_rs_engine_edit_marks(h, VigilRsStr { ptr: std::ptr::null(), len: 4 }), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_edit_marks(std::ptr::null_mut(), VigilRsStr::of(&good)), STATUS_REFUSED);
    }
    assert_eq!(digest_of(h, digest::KIND_MARKS, 0), marks_before, "a refusal changes nothing");
    // SAFETY: live handle, then freed once.
    unsafe {
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        assert_eq!(vigil_rs_engine_edit_marks(h, VigilRsStr::of(&good)), STATUS_POISONED);
        vigil_rs_engine_free(h);
    }
}

/// What each marks edit means, read from the saved file. The test above decodes a record on both sides
/// with the same function, so an operation mapped to the wrong edit would agree with itself there.
#[test]
fn abi8_what_each_marks_edit_means_in_the_saved_file() {
    let dir = std::env::temp_dir().join(format!("vigil-ffi-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("marks.json");
    let wide = utf16(&path);
    let store = || {
        let h = new_engine();
        // SAFETY: live handle; the ranges outlive the call.
        let st =
            unsafe { vigil_rs_engine_set_paths(h, VigilRsWStr::EMPTY, VigilRsWStr::of(&wide), VigilRsWStr::EMPTY) };
        assert_eq!(st, STATUS_OK);
        h
    };
    const ALPHA: &str = "00000000-0000-4000-8000-000000000001";
    const BRAVO: &str = "00000000-0000-4000-8000-000000000002";
    const FOXTROT: &str = "00000000-0000-4000-8000-000000000003";
    let of =
        |op: u32, key: &str, name: &str| edit_record(op, key.as_bytes(), name.as_bytes(), true, &[], -1.0, b"", 0, b"");
    let by_name = |name: &str, kind: u32| edit_record(8, b"", name.as_bytes(), false, &[], -1.0, b"", kind, b"");
    let h = store();
    for record in [
        of(1, ALPHA, "Alpha"),
        edit_record(2, BRAVO.as_bytes(), b"Bravo", true, &[b"Reach", b"KillAura"], 81.25, b"", 0, b""),
        edit_record(5, BRAVO.as_bytes(), b"", true, &[], -1.0, &[b'n'; 600], 0, b""),
        edit_record(6, BRAVO.as_bytes(), b"", true, &[b"Speed"], -1.0, b"", 0, b""),
        of(4, "name:Charlie", "Charlie"),
        by_name("Delta", 0),
        by_name("Echo", 2),
        of(2, FOXTROT, "Foxtrot"),
        of(3, FOXTROT, ""),
        of(7, ALPHA, ""),
        of(1, "name:Golf", "Golf"),
    ] {
        assert_eq!(edit(h, &record), STATUS_OK);
    }
    let held = digest_of(h, digest::KIND_MARKS, 0);
    let fresh = store();
    assert_eq!(digest_of(fresh, digest::KIND_MARKS, 0), held, "a fresh store reads the same marks");
    let root = vigil_formats::json::parse(&std::fs::read(&path).expect("saved")).expect("valid JSON");
    let players = root.get("players");
    // (watched, confirmed, exempt) of a mark.
    let marks = |m: &vigil_formats::json::Value| ["watch", "confirmed", "exempt"].map(|k| m.get(k).as_bool());
    let named = |name: &str| {
        let m = players.members().iter().find(|(_, m)| m.get("name").as_bytes() == name.as_bytes());
        marks(&m.unwrap_or_else(|| panic!("no mark for {name}")).1)
    };
    assert!(players.find(ALPHA).is_none(), "removed");
    let bravo = players.get(BRAVO);
    assert_eq!(marks(bravo), [true, true, false], "confirm, which also watches");
    let reasons: Vec<_> = bravo.get("reasons").items().iter().map(|r| r.as_text()).collect();
    assert_eq!(reasons, [b"Speed".to_vec()], "the reasons replaced");
    let note = bravo.get("note").as_text();
    assert!(!note.is_empty() && note.iter().all(|&c| c == b'n'), "the note");
    assert_eq!(marks(players.get("name:Charlie")), [false, false, true], "exempt is exempt");
    assert_eq!(marks(players.get("name:Golf")), [true, false, false], "watch is watch");
    assert!(!players.get(FOXTROT).get("confirmed").as_bool(), "unconfirm clears the confirmation");
    assert_eq!(named("Delta"), [true, false, false], "added by name: watched");
    assert_eq!(named("Echo"), [false, false, true], "added by name: exempt");
    // SAFETY: each freed once.
    unsafe {
        vigil_rs_engine_free(h);
        vigil_rs_engine_free(fresh);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn parity(h: *mut VigilRsEngine, kind: u32, arg: &[u8]) -> (i32, Vec<u8>) {
    let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 9 };
    // SAFETY: live (or null) handle; the buffer is copied and released once.
    unsafe {
        let st = vigil_rs_engine_parity(h, kind, VigilRsStr::of(arg), &mut buf);
        let v = if buf.ptr.is_null() { Vec::new() } else { std::slice::from_raw_parts(buf.ptr, buf.len).to_vec() };
        vigil_rs_buffer_free(buf);
        (st, v)
    }
}

/// ABI 8: the parity readouts through the ABI are `vigil-parity`'s (the summary line and the records'
/// profiles and history fields of the same engine state, byte for byte); unknown kinds and null outputs
/// are refused; a poisoned engine answers none.
#[test]
fn abi8_parity_readouts_are_vigil_paritys() {
    use vigil_detection::parity::{records_text, summary_line};
    let frames = golden();
    let h = new_engine();
    let mut direct = Engine::new();
    // SAFETY: live handle.
    assert_eq!(unsafe { vigil_rs_engine_reset_session(h, frames[0].time_ms) }, STATUS_OK);
    direct.reset_session(frames[0].time_ms);
    for (i, f) in frames.iter().enumerate() {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
        direct.on_frame(f);
        if i % 150 != 0 && i + 1 != frames.len() {
            continue;
        }
        let (st, summary) = parity(h, 1, b"golden");
        assert_eq!(st, STATUS_OK);
        assert_eq!(summary, summary_line(&direct, b"golden"), "summary at frame {i}");
        let (st, rec) = parity(h, 2, b"");
        assert_eq!(st, STATUS_OK);
        let t = records_text(&direct);
        let mut want = Vec::new();
        want.extend_from_slice(&t.captured.to_le_bytes());
        want.extend_from_slice(&t.round_trip_failures.to_le_bytes());
        want.extend_from_slice(&(t.profiles.len() as u32).to_le_bytes());
        want.extend_from_slice(&t.profiles);
        want.extend_from_slice(&t.with_history.to_le_bytes());
        want.extend_from_slice(&(t.prior.len() as u32).to_le_bytes());
        want.extend_from_slice(&t.prior);
        assert_eq!(rec, want, "records at frame {i}");
        let (st, line) = parity(h, 3, b"");
        assert_eq!(st, STATUS_OK);
        let mut o = vigil_detection::parity::Out::default();
        vigil_detection::parity::dump_engine(&direct, &mut o);
        assert!(!line.is_empty() && o.s.starts_with(&line) && line.ends_with(b"\n"), "the engine line at frame {i}");
    }
    assert!(records_text(&direct).captured > 0, "the golden arena's records are captured");
    for kind in [0, 4, 99, u32::MAX] {
        assert_eq!(parity(h, kind, b"x"), (STATUS_REFUSED, Vec::new()), "kind {kind}");
    }
    // SAFETY: null outputs and handles are what the function must refuse; then poisoned and freed.
    unsafe {
        assert_eq!(vigil_rs_engine_parity(h, 1, VigilRsStr::EMPTY, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(parity(std::ptr::null_mut(), 1, b"x").0, STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        assert_eq!(parity(h, 1, b"x"), (STATUS_POISONED, Vec::new()));
        vigil_rs_engine_free(h);
    }
}

/// The declaration without a handle: the schema document is the engine's, byte for byte, and every
/// warning predicate answers through the ABI exactly as the engine's own.
#[test]
fn the_declaration_crosses_the_abi_exactly() {
    let e = Engine::new();
    let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
    // SAFETY: valid out pointers; the buffer is copied and released once.
    let doc = unsafe {
        assert_eq!(vigil_rs_schema_document(&mut buf), STATUS_OK);
        let v = std::slice::from_raw_parts(buf.ptr, buf.len).to_vec();
        vigil_rs_buffer_free(buf);
        assert_eq!(vigil_rs_schema_document(std::ptr::null_mut()), STATUS_REFUSED);
        v
    };
    assert_eq!(doc, e.schema().to_json());
    let preds = e.warn_predicates();
    assert!(preds.iter().any(Option::is_some), "some parameters warn");
    let mut grid = vec![f64::NAN, -0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY, -1e9, 1e9];
    for i in -400..=400 {
        grid.push(f64::from(i) * 0.25);
    }
    let mut answered = 0;
    for index in 0..preds.len() as u32 + 3 {
        for &v in &grid {
            let mut shows = 7u8;
            // SAFETY: a valid out pointer.
            let st = unsafe { vigil_rs_schema_warns(index, v, &mut shows) };
            match preds.get(index as usize).copied().flatten() {
                Some(f) => {
                    assert_eq!(st, STATUS_OK);
                    assert_eq!(
                        shows,
                        u8::from(f(vigil_detection::config::ParamView { value: v })),
                        "param {index} at {v}"
                    );
                    answered += 1;
                }
                None => {
                    assert_eq!(st, STATUS_REFUSED, "param {index} has no predicate");
                    assert_eq!(shows, 7, "nothing written");
                }
            }
        }
    }
    assert!(answered > 0);
    // SAFETY: a null out pointer is refused.
    assert_eq!(unsafe { vigil_rs_schema_warns(0, 1.0, std::ptr::null_mut()) }, STATUS_REFUSED);
}

// ── ABI 4: the identity service drives (P7_PLAN.md §3.3, §3.9, V8) ───────────────────────────

mod identity_host {
    use std::ffi::c_void;
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, Instant};

    use vigil_rs::abi::*;
    use vigil_rs::{STATUS_OK, STATUS_PANICKED, STATUS_POISONED, STATUS_REFUSED};
    use vigil_services::digest;
    use vigil_services::service::{Job, State};
    use vigil_services::view;

    const NOTCH_TEXTURES: &[u8] =
        b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6\
eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";

    /// Only a hang takes this long; a slow machine does not.
    const HANG: Duration = Duration::from_secs(60);

    /// What the host saw: the tap's sections, the requests, the log lines, the clock reads. While `held`, a
    /// request does not return.
    #[derive(Default)]
    pub struct Seen {
        pub sections: Mutex<Vec<(String, String, String)>>,
        pub urls: Mutex<Vec<Vec<u8>>>,
        pub logs: Mutex<Vec<Vec<u8>>>,
        pub clock: Mutex<f64>,
        pub held: Mutex<bool>,
        pub released: Condvar,
    }

    /// The host's context, kept for good, as the runtime keeps an abandoned service's: the worker may call it
    /// after the handle is freed, until its request in flight is done (`VigilRsIdentityHost`).
    fn seen() -> &'static Seen {
        Box::leak(Box::default())
    }

    fn text(s: VigilRsStr) -> Vec<u8> {
        if s.len == 0 {
            return Vec::new();
        }
        // SAFETY: the library passes valid ranges for the duration of the callback.
        unsafe { std::slice::from_raw_parts(s.ptr, s.len) }.to_vec()
    }

    // Every callback: `ctx` is the test's `Seen`, which is never freed.
    unsafe extern "C" fn config(_ctx: *mut c_void, out: *mut VigilRsIdentityConfigOut) {
        let key = b"test-key";
        // SAFETY: `out` is the pointer this callback received.
        unsafe { vigil_rs_identity_config_put(out, 1, 1, 1, 1, VigilRsStr::of(key)) };
    }
    unsafe extern "C" fn fetch(ctx: *mut c_void, url: VigilRsStr, out: *mut VigilRsFetchOut) {
        // SAFETY: see above.
        let seen = unsafe { &*(ctx as *const Seen) };
        drop(seen.released.wait_timeout_while(seen.held.lock().unwrap(), HANG, |held| *held).unwrap());
        let u = text(url);
        seen.urls.lock().unwrap().push(u.clone());
        let body: &[u8] = if String::from_utf8_lossy(&u).contains("sessionserver") {
            br#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#
        } else {
            br#"{"success":true,"data":[{"name":"Alpha","distance":0}]}"#
        };
        // SAFETY: `out` is the pointer this callback received.
        unsafe { vigil_rs_fetch_put(out, 1, 200, VigilRsStr::of(body), VigilRsStr::EMPTY) };
    }
    unsafe extern "C" fn log(ctx: *mut c_void, line: VigilRsStr) {
        // SAFETY: see above.
        unsafe { &*(ctx as *const Seen) }.logs.lock().unwrap().push(text(line));
    }
    unsafe extern "C" fn tap(ctx: *mut c_void, e: VigilRsStr, r: VigilRsStr, v: VigilRsStr) {
        let s = |x| String::from_utf8(text(x)).unwrap();
        // SAFETY: see above.
        unsafe { &*(ctx as *const Seen) }.sections.lock().unwrap().push((s(e), s(r), s(v)));
    }
    unsafe extern "C" fn clock(ctx: *mut c_void) -> f64 {
        // SAFETY: see above.
        let mut c = unsafe { &*(ctx as *const Seen) }.clock.lock().unwrap();
        *c += 1.0;
        *c
    }

    pub fn host(seen: &'static Seen) -> VigilRsIdentityHost {
        VigilRsIdentityHost {
            context: seen as *const Seen as *mut c_void,
            config: Some(config),
            fetch: Some(fetch),
            log: Some(log),
            tap: Some(tap),
            clock: Some(clock),
            pause_ms: 1,
        }
    }

    pub fn new_identity(seen: &'static Seen) -> *mut VigilRsIdentity {
        let h = host(seen);
        let mut out = std::ptr::null_mut();
        // SAFETY: valid host and out pointer.
        assert_eq!(unsafe { vigil_rs_identity_new(&h, &mut out) }, STATUS_OK);
        assert!(!out.is_null());
        out
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !done() {
            assert!(t0.elapsed() < HANG, "never saw {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_for(seen: &Seen, what: &str, n: usize) {
        let count = || seen.sections.lock().unwrap().iter().filter(|x| x.0.starts_with(what)).count();
        wait_until(&format!("{n} x {what}"), || count() >= n);
    }

    fn digest_of(result: &str) -> u64 {
        u64::from_str_radix(result.rsplit(' ').next().unwrap().strip_prefix('d').unwrap(), 16).unwrap()
    }

    #[test]
    fn identity_through_the_abi_calls_the_host_and_its_view_is_exact() {
        let seen = seen();
        let h = new_identity(seen);
        let s = |b: &[u8]| VigilRsStr::of(b);
        // SAFETY: every call below gets a live handle and valid ranges.
        unsafe {
            assert_eq!(
                vigil_rs_identity_observe(
                    h,
                    s(b"nick"),
                    s(b"Disguised"),
                    s(b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
                    s(NOTCH_TEXTURES)
                ),
                STATUS_OK
            );
            assert_eq!(vigil_rs_identity_chat(h, s(b"Victim was Disguised's final #100. FINAL KILL!")), STATUS_OK);
            assert_eq!(vigil_rs_identity_chat(h, s(b"[MVP+] Someone: gg")), STATUS_OK);
        }
        wait_for(seen, "id.done", 2);
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
        // SAFETY: a live handle and a valid out pointer.
        assert_eq!(unsafe { vigil_rs_identity_take(h, &mut buf) }, STATUS_OK);
        // SAFETY: the buffer came from the library.
        let taken = unsafe { std::slice::from_raw_parts(buf.ptr, buf.len) }.to_vec();
        // SAFETY: released once.
        unsafe { vigil_rs_buffer_free(buf) };
        assert_eq!(&taken[..4], &1u32.to_le_bytes(), "one announcement (the skin owner)");
        assert!(taken.ends_with(b"Disguised|Notch"));
        // SAFETY: as above.
        unsafe {
            assert_eq!(vigil_rs_identity_reset(h), STATUS_OK);
            assert_eq!(vigil_rs_identity_request(h, s(b"missing")), STATUS_OK);
            assert_eq!(vigil_rs_identity_stop(h), STATUS_OK);
        }
        let sections = seen.sections.lock().unwrap().clone();
        // Requests went through the host's transport, as the sections say.
        let urls = seen.urls.lock().unwrap().clone();
        assert_eq!(urls.len(), 2);
        assert!(urls[0].starts_with(b"https://sessionserver.mojang.com/session/minecraft/profile/069a79f4"));
        assert!(urls[1].starts_with(b"https://bordic.xyz/api/v2/resources/lookup/finals?key=test-key&value=100"));
        let begins: Vec<_> = sections.iter().filter(|x| x.0.starts_with("id.begin")).collect();
        assert_eq!(begins.len(), 2);
        assert_eq!(seen.logs.lock().unwrap().len(), 1, "one identity log line (the skin owner)");
        // Every section's view gives a copy whose digest is the result's.
        let mut copy = State::default();
        let mut in_flight: Option<Job> = None;
        for (e, r, v) in &sections {
            let (touched, entry, full) = view::apply(v.as_bytes(), &mut copy, &mut in_flight).unwrap();
            let d = if full {
                digest::identity_full(&copy)
            } else {
                digest::identity_event(&copy, &touched, entry.as_deref())
            };
            assert_eq!(d, digest_of(r), "{e}");
        }
        let mut all = 0u64;
        // SAFETY: as above.
        assert_eq!(unsafe { vigil_rs_identity_digest(h, &mut all) }, STATUS_OK);
        assert_eq!(digest::identity_full(&copy), all);
        // The clock the sections read is the host's.
        assert!(sections.iter().any(|x| x.0.starts_with("id.observe") && x.1.starts_with("id.observe r1")));
        // SAFETY: freed once.
        unsafe { vigil_rs_identity_free(h) };
    }

    #[test]
    fn identity_refuses_hostile_input_and_contains_panics() {
        let seen = seen();
        let h = new_identity(seen);
        let big = vec![b'x'; (1 << 20) + 1];
        let mut out = std::ptr::null_mut();
        // SAFETY: null and oversized arguments are what is being tested; every range is valid.
        unsafe {
            assert_eq!(vigil_rs_identity_new(std::ptr::null(), &mut out), STATUS_REFUSED);
            assert!(out.is_null());
            assert_eq!(
                vigil_rs_identity_observe(
                    std::ptr::null(),
                    VigilRsStr::EMPTY,
                    VigilRsStr::EMPTY,
                    VigilRsStr::EMPTY,
                    VigilRsStr::EMPTY
                ),
                STATUS_REFUSED
            );
            assert_eq!(vigil_rs_identity_chat(h, VigilRsStr::of(&big)), STATUS_REFUSED);
            assert_eq!(vigil_rs_identity_chat(h, VigilRsStr { ptr: std::ptr::null(), len: 3 }), STATUS_REFUSED);
            assert_eq!(vigil_rs_identity_take(h, std::ptr::null_mut()), STATUS_REFUSED);
            assert_eq!(vigil_rs_identity_status(h), STATUS_OK, "a refusal changes nothing");
            // A panic in a call poisons the handle.
            assert_eq!(vigil_rs_identity_selftest_panic(h, 0), STATUS_PANICKED);
            assert_eq!(vigil_rs_identity_status(h), STATUS_POISONED);
            assert_eq!(vigil_rs_identity_reset(h), STATUS_POISONED);
            let mut m = [0u8; 200];
            let n = vigil_rs_identity_message(h, m.as_mut_ptr(), m.len());
            assert!(String::from_utf8_lossy(&m[..n.min(200)]).contains("self-test panic"));
            vigil_rs_identity_free(h);
        }
        // A panic on the worker is reported by the status, which then poisons the handle.
        let h = new_identity(seen);
        // SAFETY: as above.
        unsafe {
            assert_eq!(vigil_rs_identity_selftest_panic(h, 1), STATUS_OK);
            assert_eq!(
                vigil_rs_identity_observe(
                    h,
                    VigilRsStr::of(b"nick"),
                    VigilRsStr::of(b"N"),
                    VigilRsStr::of(b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
                    VigilRsStr::of(NOTCH_TEXTURES)
                ),
                STATUS_OK
            );
            let mut status = STATUS_OK;
            let t0 = Instant::now();
            while status == STATUS_OK && t0.elapsed() < HANG {
                std::thread::sleep(Duration::from_millis(1));
                status = vigil_rs_identity_status(h);
            }
            assert_eq!(status, STATUS_PANICKED);
            assert_eq!(vigil_rs_identity_status(h), STATUS_POISONED);
            // The view still holds the job the worker had taken (the host queues it again).
            let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
            assert_eq!(vigil_rs_identity_view(h, &mut buf), STATUS_POISONED);
            vigil_rs_identity_free(h);
        }
    }

    #[test]
    fn free_never_waits_for_a_request_in_flight() {
        let seen = seen();
        *seen.held.lock().unwrap() = true;
        let h = new_identity(seen);
        // SAFETY: a live handle and valid ranges.
        unsafe {
            vigil_rs_identity_observe(
                h,
                VigilRsStr::of(b"nick"),
                VigilRsStr::of(b"N"),
                VigilRsStr::of(b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
                VigilRsStr::of(NOTCH_TEXTURES),
            );
        }
        wait_for(seen, "id.begin", 1);
        // SAFETY: freed once; no other call in progress.
        unsafe { vigil_rs_identity_free(h) };
        // The request is held until the line below: a free that waited for it would have found it given up.
        assert!(seen.urls.lock().unwrap().is_empty(), "free returned with the request still in flight");
        let n = seen.sections.lock().unwrap().len();
        *seen.held.lock().unwrap() = false;
        seen.released.notify_all();
        // The worker finishes its request (its last call to the host is the log line) and exits; it hands the
        // tap nothing more.
        wait_until("the abandoned request's log line", || !seen.logs.lock().unwrap().is_empty());
        assert_eq!(seen.urls.lock().unwrap().len(), 1);
        assert_eq!(seen.sections.lock().unwrap().len(), n, "no section after the free");
    }
}

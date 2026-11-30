//! The C ABI from the Rust side (P4_PLAN.md V6): the boundary layout, that a frame crossing the ABI
//! is the frame (every field, bit for bit, including NaN and −0), that hostile inputs are refused
//! and never panic, and that a panic is caught and poisons the handle.

#![allow(unsafe_code)] // calling the exported `unsafe extern "C"` functions, as the C++ host does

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

/// A frame laid out as the C++ host lays it out (`shadow.cpp`), borrowing `f`.
struct Marshalled {
    players: Vec<VigilRsPlayerFrame>,
    chat: Vec<VigilRsStr>,
    frame: VigilRsFrame,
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

fn marshal(f: &WorldFrame) -> Marshalled {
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
    let mut d = digest::Digest::default();
    for v in layout() {
        d.uint(v);
    }
    assert_eq!(vigil_rs_layout_digest(), d.value());
    assert_eq!(vigil_rs_abi_version(), 2);
    assert_eq!(vigil_rs_panic_unwinds(), 1, "the workspace builds with panic = unwind");
    let info = vigil_rs_build_info();
    // SAFETY: a static string.
    let text = unsafe { std::slice::from_raw_parts(info.ptr, info.len) };
    assert!(String::from_utf8_lossy(text).ends_with("(Vigil Rust engine, C ABI 2)"));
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

unsafe extern "C" fn view_delta(h: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    // SAFETY: forwarded unchanged.
    unsafe { vigil_rs_engine_view(h, 0, out) }
}

unsafe extern "C" fn view_full(h: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    // SAFETY: forwarded unchanged.
    unsafe { vigil_rs_engine_view(h, 1, out) }
}

/// ABI 2, the primary role (P5_PLAN.md §3.3): with paths the engine writes the user's files, queues
/// its log messages, and its view updates are framed, incremental and complete on request.
#[test]
fn primary_role_owns_the_files_and_sends_views() {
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
    let first = take(h, view_delta);
    assert!(first.starts_with(b"VGVW") && first.ends_with(b"VEND"), "framed");
    assert_eq!(first[8], 1, "the first update is a full one");
    for f in &frames {
        let m = marshal(f);
        // SAFETY: live handle; `m` keeps every range alive for the call.
        assert_eq!(unsafe { vigil_rs_engine_frame(h, &m.frame) }, STATUS_OK);
        let v = take(h, view_delta);
        assert_eq!(v[8], 0, "later updates are deltas");
    }
    let quiet = take(h, view_delta);
    let full = take(h, view_full);
    assert!(quiet.len() < 600, "nothing changed: a small update ({} bytes)", quiet.len());
    assert!(full.len() > 10 * quiet.len(), "a full update carries every record ({} bytes)", full.len());
    assert_eq!(full[8], 1);
    // The golden arena's hopper is detected: its evidence went to the journal, its detection to the
    // log queue.
    let log = take(h, vigil_rs_engine_take_log);
    let count = u32::from_le_bytes([log[8], log[9], log[10], log[11]]);
    assert!(count > 0, "detections queued for the host's log");
    assert!(log.windows(9).any(|w| w == b"DETECTION"), "a detection line");
    assert_eq!(take(h, vigil_rs_engine_take_log)[8..12], [0, 0, 0, 0], "taken once");
    assert!(std::fs::read_dir(&journal).map(|d| d.count()).unwrap_or(0) == 1, "one journal file");
    // A UI edit (the view's marks encoding) is saved to the marks file.
    let mut user = std::collections::BTreeMap::new();
    user.insert(
        b"name:Friend".to_vec(),
        vigil_formats::marks::Mark {
            key: b"name:Friend".to_vec(),
            name: b"Friend".to_vec(),
            exempt: true,
            ..Default::default()
        },
    );
    let bytes = vigil_detection::view::encode_marks(&user);
    // SAFETY: live handle; `bytes` outlives the calls.
    unsafe {
        assert_eq!(vigil_rs_engine_set_user_marks(h, VigilRsStr::of(&bytes)), STATUS_OK);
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
        for bad in [&b"x"[..], &[1, 0, 0, 0], &[0xff, 0xff, 0xff, 0x7f], &[0, 0, 0, 0, 9]] {
            assert_eq!(vigil_rs_engine_set_user_marks(h, VigilRsStr::of(bad)), STATUS_REFUSED);
        }
        assert_eq!(vigil_rs_engine_set_user_marks(h, VigilRsStr { ptr: std::ptr::null(), len: 1 }), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_view(h, 0, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_take_log(h, std::ptr::null_mut()), STATUS_REFUSED);
        assert_eq!(vigil_rs_engine_flush_history(std::ptr::null_mut()), STATUS_REFUSED);
        // Without paths: the shadow role writes nothing and queues nothing.
        assert_eq!(take(h, vigil_rs_engine_take_log), [0u8; 12]);
        assert_eq!(vigil_rs_engine_flush_history(h), STATUS_OK);
        // Empty marks are valid; the engine still works.
        assert_eq!(vigil_rs_engine_set_user_marks(h, VigilRsStr::of(&[0, 0, 0, 0])), STATUS_OK);
        assert_eq!(vigil_rs_engine_selftest_panic(h), STATUS_PANICKED);
        assert_eq!(
            vigil_rs_engine_set_paths(h, VigilRsWStr::EMPTY, VigilRsWStr::EMPTY, VigilRsWStr::EMPTY),
            STATUS_POISONED
        );
        assert_eq!(vigil_rs_engine_set_user_marks(h, VigilRsStr::of(&[0, 0, 0, 0])), STATUS_POISONED);
        assert_eq!(vigil_rs_engine_flush_history(h), STATUS_POISONED);
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 7 };
        assert_eq!(vigil_rs_engine_view(h, 1, &mut buf), STATUS_POISONED);
        assert!(buf.ptr.is_null() && buf.len == 0, "no buffer from a poisoned engine");
        assert_eq!(vigil_rs_engine_take_log(h, &mut buf), STATUS_POISONED);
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
            let st = vigil_rs_engine_set_marks(h, VigilRsStr::of(doc));
            assert!(st == STATUS_OK || st == STATUS_REFUSED);
            assert_eq!(vigil_rs_engine_load_history(h, VigilRsStr::of(doc), 1), STATUS_OK);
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
        vigil_rs_engine_free(h);
    }
}

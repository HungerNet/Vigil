//! The exported C functions and the boundary structs (`src/shadow/vigil_rs.h`).
//!
//! The only module of the workspace with unsafe code (P4_PLAN.md §3.2). Unsafe operations here are
//! exactly: reading the boundary structs and the byte ranges they point to, writing an `out`
//! argument, taking back ownership of what [`vigil_rs_engine_new`] and [`vigil_rs_engine_dump`]
//! handed out, and the `no_mangle` exports. Everything else is the safe [`Shadow`].
//!
//! **Contract with the caller** (the C++ host, `src/shadow/shadow.cpp`):
//!
//! * a pointer argument is null or valid for the duration of the call; `{ptr, len}` ranges are
//!   readable for `len` bytes (`ptr` may be null when `len` is 0);
//! * an engine handle comes from [`vigil_rs_engine_new`], is used by one thread at a time and is
//!   passed to [`vigil_rs_engine_free`] exactly once; a buffer from [`vigil_rs_engine_dump`] is
//!   passed to [`vigil_rs_buffer_free`] exactly once;
//! * nothing is freed across the boundary in either direction.
//!
//! Every function that does work runs it inside `catch_unwind` (see the audit table in the P4
//! report): a panic is caught here, recorded, and turned into [`STATUS_PANICKED`].

#![allow(unsafe_code)]

use std::panic::{self, AssertUnwindSafe};
use std::sync::{Mutex, Once};

use vigil_detection::digest::Digest;
use vigil_formats::trace::{GameContext, PlayerFrame, Potions, WorldFrame};

use crate::shadow::Shadow;
use crate::{
    ABI_VERSION, BUILD_INFO, MAX_CHAT_LINES, MAX_DOCUMENT, MAX_PLAYERS, MAX_STRING, STATUS_OK, STATUS_PANICKED,
    STATUS_POISONED, STATUS_REFUSED,
};

// ── Boundary structs ─────────────────────────────────────────────────────────────────────────

/// A byte range owned by the caller (`VigilRsStr`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl VigilRsStr {
    pub const EMPTY: VigilRsStr = VigilRsStr { ptr: std::ptr::null(), len: 0 };
    /// A range over `s` (tests and Rust callers).
    pub fn of(s: &[u8]) -> VigilRsStr {
        VigilRsStr { ptr: s.as_ptr(), len: s.len() }
    }
}

/// `PlayerFrame`, flat (`VigilRsPlayerFrame`). Booleans are `0`/non-zero bytes, never Rust `bool`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsPlayerFrame {
    pub entity_id: i32,
    pub held_item: i32,
    pub swing_progress: i32,
    pub hurt_time: i32,
    pub potion_speed: i32,
    pub potion_slowness: i32,
    pub potion_jump_boost: i32,
    pub potion_count: i32,
    pub block_below: i32,
    pub block_above_head: i32,
    pub ping_ms: i32,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub pos: [f64; 3],
    pub move_speed_attribute: f64,
    pub uuid: VigilRsStr,
    pub name: VigilRsStr,
    pub is_local: u8,
    pub is_teammate: u8,
    pub server_position: u8,
    pub on_ground: u8,
    pub sprinting: u8,
    pub sneaking: u8,
    pub using_item: u8,
    pub blocking: u8,
    pub invisible: u8,
    pub riding: u8,
    pub in_water: u8,
    pub in_lava: u8,
    pub on_ladder: u8,
    pub in_web: u8,
    pub dead: u8,
    pub swing_in_progress: u8,
    pub potions_known: u8,
    pub potion_particles: u8,
    pub sprint_modifier: u8,
    pub wall_near: u8,
    pub wall_mask: u8,
    pub burning: u8,
    pub tab_known: u8,
    pub tab_listed: u8,
}

/// `WorldFrame`, flat (`VigilRsFrame`). `context` is a `GameContext` value (0–4).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsFrame {
    pub tick: i64,
    pub time_ms: f64,
    pub skipped_ticks: i32,
    pub context: u8,
    pub world_changed: u8,
    pub context_detail: VigilRsStr,
    pub players: *const VigilRsPlayerFrame,
    pub player_count: usize,
    pub chat: *const VigilRsStr,
    pub chat_count: usize,
}

/// A Rust-owned byte buffer (`VigilRsBuffer`), released with [`vigil_rs_buffer_free`].
#[repr(C)]
#[derive(Debug)]
pub struct VigilRsBuffer {
    pub ptr: *mut u8,
    pub len: usize,
}

/// One engine (`VigilRsEngine`, opaque to C).
#[derive(Debug)]
pub struct VigilRsEngine {
    shadow: Shadow,
    poisoned: bool,
    message: Vec<u8>,
}

// ── Layout check ─────────────────────────────────────────────────────────────────────────────

/// Size, alignment and every field offset of the four boundary structs, in declaration order —
/// the C++ side computes the same list with `sizeof`/`alignof`/`offsetof` (`shadow.cpp`).
pub fn layout() -> Vec<u64> {
    use std::mem::{align_of, offset_of, size_of};
    macro_rules! of {
        ($t:ty; $($f:ident),*) => {{
            let mut v = vec![size_of::<$t>() as u64, align_of::<$t>() as u64];
            $(v.push(offset_of!($t, $f) as u64);)*
            v
        }};
    }
    let mut all = of!(VigilRsStr; ptr, len);
    all.extend(of!(VigilRsPlayerFrame; entity_id, held_item, swing_progress, hurt_time, potion_speed,
        potion_slowness, potion_jump_boost, potion_count, block_below, block_above_head, ping_ms, yaw, pitch, health,
        pos, move_speed_attribute, uuid, name, is_local, is_teammate, server_position, on_ground, sprinting, sneaking,
        using_item, blocking, invisible, riding, in_water, in_lava, on_ladder, in_web, dead, swing_in_progress,
        potions_known, potion_particles, sprint_modifier, wall_near, wall_mask, burning, tab_known, tab_listed));
    all.extend(of!(VigilRsFrame; tick, time_ms, skipped_ticks, context, world_changed, context_detail, players,
        player_count, chat, chat_count));
    all.extend(of!(VigilRsBuffer; ptr, len));
    all
}

// ── Panics ───────────────────────────────────────────────────────────────────────────────────

static HOOK: Once = Once::new();
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// Replaces the default panic hook (which prints to the game's stderr) with one that only records
/// the message and location; installed once, before the first engine exists.
fn install_hook() {
    HOOK.call_once(|| {
        panic::set_hook(Box::new(|info| {
            let mut last = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner());
            *last = info.to_string();
        }));
    });
}

fn panic_text() -> Vec<u8> {
    let last = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner());
    let text = if last.is_empty() { "panic (no message)" } else { last.as_str() };
    text.as_bytes().to_vec()
}

/// Runs `f` on the engine behind `handle`, inside `catch_unwind`.
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_engine_new`], not used by another thread.
unsafe fn call(handle: *mut VigilRsEngine, f: impl FnOnce(&mut Shadow) -> Result<(), String>) -> i32 {
    // SAFETY: the caller guarantees `handle` is null or live and exclusively ours for this call.
    let Some(h) = (unsafe { handle.as_mut() }) else { return STATUS_REFUSED };
    if h.poisoned {
        return STATUS_POISONED;
    }
    let shadow = &mut h.shadow;
    match panic::catch_unwind(AssertUnwindSafe(|| f(shadow))) {
        Ok(Ok(())) => {
            h.message.clear();
            STATUS_OK
        }
        Ok(Err(m)) => {
            h.message = m.into_bytes();
            STATUS_REFUSED
        }
        Err(_) => {
            // The engine may be half-way through a frame: it is never used again.
            h.poisoned = true;
            h.message = panic_text();
            STATUS_PANICKED
        }
    }
}

/// The bytes of a `{ptr, len}` range, or why they are refused.
///
/// # Safety
/// A non-null `s.ptr` is readable for `s.len` bytes for the lifetime `'a`.
unsafe fn bytes<'a>(s: &VigilRsStr, max: usize, what: &str) -> Result<&'a [u8], String> {
    if s.len == 0 {
        return Ok(&[]);
    }
    if s.ptr.is_null() {
        return Err(format!("{what}: null pointer with length {}", s.len));
    }
    if s.len > max {
        return Err(format!("{what}: {} bytes (at most {max})", s.len));
    }
    // SAFETY: non-null and readable for `len` bytes (the caller's contract); `len <= max` keeps the
    // range far below isize::MAX.
    Ok(unsafe { std::slice::from_raw_parts(s.ptr, s.len) })
}

/// A `{ptr, count}` array, or why it is refused.
///
/// # Safety
/// A non-null `ptr` points to `count` initialized values readable for the lifetime `'a`.
unsafe fn array<'a, T>(ptr: *const T, count: usize, max: usize, what: &str) -> Result<&'a [T], String> {
    if count == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(format!("{what}: null pointer with {count} entries"));
    }
    if count > max {
        return Err(format!("{what}: {count} entries (at most {max})"));
    }
    if !ptr.is_aligned() {
        return Err(format!("{what}: misaligned pointer"));
    }
    // SAFETY: non-null, aligned, `count` initialized values (the caller's contract), bounded.
    Ok(unsafe { std::slice::from_raw_parts(ptr, count) })
}

/// The frame a `VigilRsFrame` describes, copied into Rust-owned memory.
///
/// # Safety
/// `f` and every range it points to satisfy the caller's contract (module documentation).
unsafe fn world_frame(f: &VigilRsFrame) -> Result<WorldFrame, String> {
    let context = match f.context {
        0 => GameContext::Unknown,
        1 => GameContext::Lobby,
        2 => GameContext::Pregame,
        3 => GameContext::InGame,
        4 => GameContext::Replay,
        v => return Err(format!("frame: game context {v} out of range")),
    };
    // SAFETY: the range comes from the caller's frame, valid for this call (the contract).
    let detail = unsafe { bytes(&f.context_detail, MAX_STRING, "context detail") }?;
    // SAFETY: as above, for the player array.
    let players = unsafe { array(f.players, f.player_count, MAX_PLAYERS, "players") }?;
    // SAFETY: as above, for the chat array.
    let chat = unsafe { array(f.chat, f.chat_count, MAX_CHAT_LINES, "chat") }?;
    let mut out = WorldFrame {
        tick: f.tick,
        time_ms: f.time_ms,
        skipped_ticks: f.skipped_ticks,
        context,
        context_detail: detail.to_vec(),
        players: Vec::with_capacity(players.len()),
        chat: Vec::with_capacity(chat.len()),
        world_changed: f.world_changed != 0,
    };
    for line in chat {
        // SAFETY: as above.
        out.chat.push(unsafe { bytes(line, MAX_STRING, "chat line") }?.to_vec());
    }
    for p in players {
        // SAFETY: as above.
        let uuid = unsafe { bytes(&p.uuid, MAX_STRING, "uuid") }?;
        // SAFETY: as above.
        let name = unsafe { bytes(&p.name, MAX_STRING, "name") }?;
        out.players.push(PlayerFrame {
            entity_id: p.entity_id,
            uuid: uuid.to_vec(),
            name: name.to_vec(),
            is_local: p.is_local != 0,
            is_teammate: p.is_teammate != 0,
            pos: p.pos,
            server_position: p.server_position != 0,
            yaw: p.yaw,
            pitch: p.pitch,
            on_ground: p.on_ground != 0,
            sprinting: p.sprinting != 0,
            sneaking: p.sneaking != 0,
            using_item: p.using_item != 0,
            blocking: p.blocking != 0,
            invisible: p.invisible != 0,
            riding: p.riding != 0,
            in_water: p.in_water != 0,
            in_lava: p.in_lava != 0,
            on_ladder: p.on_ladder != 0,
            in_web: p.in_web != 0,
            dead: p.dead != 0,
            held_item: p.held_item,
            swing_progress: p.swing_progress,
            swing_in_progress: p.swing_in_progress != 0,
            hurt_time: p.hurt_time,
            health: p.health,
            potions: Potions {
                speed: p.potion_speed,
                slowness: p.potion_slowness,
                jump_boost: p.potion_jump_boost,
                count: p.potion_count,
            },
            potions_known: p.potions_known != 0,
            potion_particles: p.potion_particles != 0,
            move_speed_attribute: p.move_speed_attribute,
            sprint_modifier: p.sprint_modifier != 0,
            block_below: p.block_below,
            block_above_head: p.block_above_head,
            wall_near: p.wall_near != 0,
            wall_mask: p.wall_mask,
            burning: p.burning != 0,
            tab_known: p.tab_known != 0,
            tab_listed: p.tab_listed != 0,
            ping_ms: p.ping_ms,
        });
    }
    Ok(out)
}

// ── Exported functions ───────────────────────────────────────────────────────────────────────

/// `VIGIL_RS_ABI_VERSION` of this library. Returns a constant; cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_abi_version() -> u32 {
    ABI_VERSION
}

/// The digest of [`layout`] (0 if computing it panicked).
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_layout_digest() -> u64 {
    panic::catch_unwind(|| {
        let mut d = Digest::default();
        for v in layout() {
            d.uint(v);
        }
        d.value()
    })
    .unwrap_or(0)
}

/// The library's build information (a static string, not NUL-terminated). Cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_build_info() -> VigilRsStr {
    VigilRsStr::of(BUILD_INFO.as_bytes())
}

/// 1 when the library was built with `panic = "unwind"` (the only build in which a panic can be
/// caught); the host refuses to start the shadow otherwise. Returns a constant; cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn vigil_rs_panic_unwinds() -> u32 {
    u32::from(cfg!(panic = "unwind"))
}

/// Creates an engine; `*out` receives the handle (null on failure).
///
/// # Safety
/// `out` is null or valid for one pointer write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_new(out: *mut *mut VigilRsEngine) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    let made = panic::catch_unwind(|| {
        Box::into_raw(Box::new(VigilRsEngine { shadow: Shadow::new(), poisoned: false, message: Vec::new() }))
    });
    let (handle, status) = match made {
        Ok(h) => (h, STATUS_OK),
        Err(_) => (std::ptr::null_mut(), STATUS_PANICKED),
    };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(handle) };
    status
}

/// Destroys an engine (null is ignored).
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_engine_new`], freed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_free(handle: *mut VigilRsEngine) {
    if handle.is_null() {
        return;
    }
    // SAFETY: the handle came from Box::into_raw in vigil_rs_engine_new and is freed once.
    let boxed = unsafe { Box::from_raw(handle) };
    // Dropping the engine cannot reasonably panic; if it does, the panic stays on this side.
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(boxed)));
}

/// Compares the C++ schema document with this engine's.
///
/// # Safety
/// `handle` as for [`vigil_rs_engine_free`] (live); `document` satisfies the range contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_check_schema(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `document`.
    unsafe {
        call(handle, |s| {
            let doc = bytes(&document, MAX_DOCUMENT, "schema document")?;
            s.check_schema(doc)
        })
    }
}

/// Replaces the configuration (a `vigil-engine-config` document); takes effect from the next frame.
///
/// # Safety
/// As [`vigil_rs_engine_check_schema`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_set_config(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `document`.
    unsafe {
        call(handle, |s| {
            let doc = bytes(&document, MAX_DOCUMENT, "configuration document")?;
            s.set_config(doc)
        })
    }
}

/// Replaces the user's marks (a format-2 marks document); they are never saved.
///
/// # Safety
/// As [`vigil_rs_engine_check_schema`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_set_marks(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `document`.
    unsafe {
        call(handle, |s| {
            let doc = bytes(&document, MAX_DOCUMENT, "marks document")?;
            s.set_marks(doc)
        })
    }
}

/// Loads the cross-session history from the bytes of its file (`present` 0: there was no file).
///
/// # Safety
/// As [`vigil_rs_engine_check_schema`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_load_history(
    handle: *mut VigilRsEngine,
    document: VigilRsStr,
    present: u8,
) -> i32 {
    // SAFETY: the caller's contract for `handle` and `document`.
    unsafe {
        call(handle, |s| {
            let doc = bytes(&document, MAX_DOCUMENT, "history document")?;
            s.load_history(if present != 0 { Some(doc) } else { None });
            Ok(())
        })
    }
}

/// `Engine::resetSession(nowMs)`.
///
/// # Safety
/// `handle` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_reset_session(handle: *mut VigilRsEngine, now_ms: f64) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call(handle, |s| {
            s.reset_session(now_ms);
            Ok(())
        })
    }
}

/// `Engine::onWorldChanged()`.
///
/// # Safety
/// `handle` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_world_changed(handle: *mut VigilRsEngine) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call(handle, |s| {
            s.world_changed();
            Ok(())
        })
    }
}

/// `Engine::onFrame(frame)`. A frame that is refused is not run (the engine is unchanged).
///
/// # Safety
/// `handle` is null or live; `frame` is null or points to a frame that satisfies the contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_frame(handle: *mut VigilRsEngine, frame: *const VigilRsFrame) -> i32 {
    // SAFETY: the caller's contract for `handle` and `frame`.
    unsafe {
        call(handle, |s| {
            let Some(f) = frame.as_ref() else { return Err("frame: null pointer".into()) };
            let wf = world_frame(f)?;
            s.frame(&wf);
            Ok(())
        })
    }
}

/// One digest of the engine's state (`vigil_detection::digest`: 1 pulse, 2 sweep slot count,
/// 3 sweep slot `slot`, 4 marks, 5 configuration) into `*out`.
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_digest(
    handle: *mut VigilRsEngine,
    kind: u32,
    slot: u64,
    out: *mut u64,
) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut value = 0u64;
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call(handle, |s| {
            value = s.digest(kind, slot).ok_or_else(|| format!("unknown digest kind {kind}"))?;
            Ok(())
        })
    };
    if status == STATUS_OK {
        // SAFETY: `out` is non-null and writable (the caller's contract).
        unsafe { out.write(value) };
    }
    status
}

/// The full state in the `VigilParity` format, in a buffer the caller releases with
/// [`vigil_rs_buffer_free`].
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_dump(handle: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut text = Vec::new();
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call(handle, |s| {
            text = s.dump();
            Ok(())
        })
    };
    let buffer = if status == STATUS_OK {
        let boxed = text.into_boxed_slice();
        let len = boxed.len();
        VigilRsBuffer { ptr: Box::into_raw(boxed).cast::<u8>(), len }
    } else {
        VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }
    };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

/// Releases a buffer from [`vigil_rs_engine_dump`] (a null buffer is ignored).
///
/// # Safety
/// `buffer` came from [`vigil_rs_engine_dump`] and is released exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_buffer_free(buffer: VigilRsBuffer) {
    if buffer.ptr.is_null() {
        return;
    }
    // SAFETY: `ptr`/`len` are exactly what Box::into_raw of a boxed slice produced in
    // vigil_rs_engine_dump; released once.
    let boxed = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(buffer.ptr, buffer.len)) };
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(boxed)));
}

/// Copies the last refusal or panic message (UTF-8, not NUL-terminated) into `buf` (at most `cap`
/// bytes) and returns its full length. Works on a poisoned engine.
///
/// # Safety
/// `handle` is null or live; a non-null `buf` is writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_message(handle: *mut VigilRsEngine, buf: *mut u8, cap: usize) -> usize {
    // SAFETY: the caller's contract for `handle` (read only).
    let Some(h) = (unsafe { handle.as_ref() }) else { return 0 };
    let n = h.message.len().min(cap);
    if n > 0 && !buf.is_null() {
        // SAFETY: `buf` is writable for `cap >= n` bytes and cannot overlap the engine's own vector.
        unsafe { std::ptr::copy_nonoverlapping(h.message.as_ptr(), buf, n) };
    }
    h.message.len()
}

/// Test entry: panics inside the guard, so a host can prove that a panic is caught, poisons the
/// engine and never reaches it (`tests/shadow_tests.cpp`). Never called by the DLL.
///
/// # Safety
/// `handle` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vigil_rs_engine_selftest_panic(handle: *mut VigilRsEngine) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe { call(handle, |_| panic!("vigil_rs self-test panic (expected)")) }
}

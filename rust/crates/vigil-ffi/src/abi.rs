//! The boundary's functions and structs.
//!
//! The only module of the workspace with unsafe code (P4_PLAN.md §3.2). Unsafe operations here are
//! exactly: reading the boundary structs and the byte ranges they point to, writing an `out`
//! argument, taking back ownership of what [`vigil_rs_engine_new`] and the buffer functions
//! ([`vigil_rs_engine_dump`], [`vigil_rs_engine_take_log`], [`vigil_rs_engine_query`],
//! [`vigil_rs_engine_parity`]) handed out. Everything else is the safe
//! [`Handle`].
//!
//! ABI 2 (P5_PLAN.md §3.3) adds the primary role: file paths (UTF-16, exactly the paths the C++
//! host opens), a history flush and the log queue. Every ABI 1 function is unchanged.
//!
//! ABI 3 (P6_PLAN.md §3.4) adds the services: a second opaque handle ([`VigilRsServices`]) that runs
//! services scripts. No struct changes, so the layout digest is ABI 2's. Every ABI 2 function is
//! unchanged.
//!
//! ABI 4 (P7_PLAN.md §3.3, §3.9: the services switch) adds the Rust identity service that drives:
//! a third handle ([`VigilRsIdentity`]) around the threaded service, with the host's callbacks
//! ([`VigilRsIdentityHost`]: settings, transport, log, tap, clock) — the only place where Rust calls
//! into the host. The new struct joins the layout digest. Every ABI 3 function and struct is
//! unchanged.
//!
//! ABI 5 and 6 (P7C, P7C-1) add the Rust interface (`vigil_rs_ui_*`) and the world highlight's colors.
//!
//! ABI 7 (P7D_PLAN.md §3.1: the runtime reads the Rust engine) adds the runtime's queries
//! ([`vigil_rs_engine_query`]: the state, the alerts after a sequence, the players), the engine's
//! declaration without a handle ([`vigil_rs_schema_document`], [`vigil_rs_schema_warns`]) and the
//! `extras` digest kind. No struct changes. Every ABI 6 function is unchanged.
//!
//! ABI 8 (P7D_COMPLETION_PLAN.md §3.1: the C++ view and the engine model removed) removes what only fed
//! the C++ view or stood in for the C++ engine — `vigil_rs_engine_view`, `vigil_rs_engine_set_user_marks`
//! (the view's marks pushed whole), and the P4 shadow role's `vigil_rs_engine_set_marks` and
//! `vigil_rs_engine_load_history` — and adds two functions for the offline host harness:
//! [`vigil_rs_engine_edit_marks`] (one marks edit, applied by the interface's own code) and
//! [`vigil_rs_engine_parity`] (the parity readouts the harness took from the C++ model). No struct
//! changes; every other function is unchanged.
//!
//! **Contract with the caller** (vigil-runtime `sys/{engine,services,ui}.rs`):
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

use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};

use vigil_services::service::{Config, FetchResult, Section, Service};

use vigil_detection::digest::Digest;
use vigil_formats::trace::{GameContext, PlayerFrame, Potions, WorldFrame};

use std::path::PathBuf;

use crate::handle::Handle;

use crate::{
    ABI_VERSION, BUILD_INFO, MAX_CHAT_LINES, MAX_DOCUMENT, MAX_PATH_UNITS, MAX_PLAYERS, MAX_STRING, STATUS_OK,
    STATUS_PANICKED, STATUS_POISONED, STATUS_REFUSED,
};
use vigil_jni::record::{self, Handles};
use vigil_jni::tape::{Value, tag};
use vigil_jni::taps::{abi as ops, callback as cb, mask_url};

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

/// A UTF-16 range owned by the caller (`VigilRsWStr`): a Windows path exactly as the C++ host
/// opens it (`std::filesystem::path::wstring()`), so both sides can only mean the same file.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsWStr {
    pub ptr: *const u16,
    pub len: usize,
}

impl VigilRsWStr {
    pub const EMPTY: VigilRsWStr = VigilRsWStr { ptr: std::ptr::null(), len: 0 };
    /// A range over `s` (tests and Rust callers).
    pub fn of(s: &[u16]) -> VigilRsWStr {
        VigilRsWStr { ptr: s.as_ptr(), len: s.len() }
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
    handle: Handle,
    poisoned: bool,
    message: Vec<u8>,
}

// ── Layout check ─────────────────────────────────────────────────────────────────────────────

/// Size, alignment and every field offset of the boundary structs, in declaration order. The frozen tapes hold
/// its digest, so the structs cannot change.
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
    all.extend(of!(VigilRsWStr; ptr, len));
    // ABI 4.
    all.extend(of!(VigilRsIdentityHost; context, config, fetch, log, tap, clock, pause_ms));
    // ABI 5.
    all.extend(of!(VigilRsUiHost; context, query, action, fonts));
    all.extend(of!(VigilRsUiState; frames, open, close_finished, text_input_active, cursor));
    all
}

// ── Panics ───────────────────────────────────────────────────────────────────────────────────

static HOOK: Once = Once::new();
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// Replaces the default panic hook (which prints to the game's stderr) with one that only records
/// the message and location; installed once, before the first engine exists.
pub fn install_hook() {
    HOOK.call_once(|| {
        panic::set_hook(Box::new(|info| {
            let mut last = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner());
            *last = info.to_string();
        }));
    });
}

pub fn panic_text() -> Vec<u8> {
    let last = LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner());
    let text = if last.is_empty() { "panic (no message)" } else { last.as_str() };
    text.as_bytes().to_vec()
}

/// Runs `f` on the engine behind `handle`, inside `catch_unwind`.
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_engine_new`], not used by another thread.
unsafe fn call(handle: *mut VigilRsEngine, f: impl FnOnce(&mut Handle) -> Result<(), String>) -> i32 {
    // SAFETY: the caller guarantees `handle` is null or live and exclusively ours for this call.
    let Some(h) = (unsafe { handle.as_mut() }) else { return STATUS_REFUSED };
    if h.poisoned {
        return STATUS_POISONED;
    }
    let engine = &mut h.handle;
    match panic::catch_unwind(AssertUnwindSafe(|| f(engine))) {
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

/// The path a `{ptr, len}` UTF-16 range names, or why it is refused. An empty range is an empty
/// path (that sink is not used); unpaired surrogates are kept (Windows file names may hold them).
///
/// # Safety
/// A non-null `s.ptr` is readable for `s.len` UTF-16 units for the duration of the call.
unsafe fn wide(s: &VigilRsWStr, what: &str) -> Result<PathBuf, String> {
    if s.len == 0 {
        return Ok(PathBuf::new());
    }
    // SAFETY: as for `array` (the caller's contract).
    let units = unsafe { array(s.ptr, s.len, MAX_PATH_UNITS, what) }?;
    if units.contains(&0) {
        return Err(format!("{what}: a NUL inside the path"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        Ok(PathBuf::from(std::ffi::OsString::from_wide(units)))
    }
    #[cfg(not(windows))]
    {
        Ok(PathBuf::from(String::from_utf16_lossy(units)))
    }
}

/// A Rust-owned buffer holding `v` (released by [`vigil_rs_buffer_free`]).
pub fn into_buffer(v: Vec<u8>) -> VigilRsBuffer {
    let boxed = v.into_boxed_slice();
    let len = boxed.len();
    VigilRsBuffer { ptr: Box::into_raw(boxed).cast::<u8>(), len }
}

/// Runs `produce` inside the guard and hands its bytes out through `out` (a null buffer when the
/// call did not succeed).
///
/// # Safety
/// `handle` is null or live; `out` is non-null and valid for one write.
unsafe fn buffer_call(
    handle: *mut VigilRsEngine,
    out: *mut VigilRsBuffer,
    produce: impl FnOnce(&mut Handle) -> Vec<u8>,
) -> i32 {
    let mut bytes = Vec::new();
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call(handle, |h| {
            bytes = produce(h);
            Ok(())
        })
    };
    let buffer =
        if status == STATUS_OK { into_buffer(bytes) } else { VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 } };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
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
pub unsafe fn world_frame(f: &VigilRsFrame) -> Result<WorldFrame, String> {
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

// ── Strict replay (P9_PLAN.md §4.2, `vigil-runtime-harness replay`) ──────────────────────────
// While a thread replays a tape, every export answers from it (record::replayed): the tape's END values
// become the result and the outputs, and the body does not run. Handles are their replay identities.

fn rp_i32(ins: &[Value]) -> i32 {
    ins.first().map_or(-1, |v| v.as_i64() as i32)
}

fn rp_u64(ins: &[Value]) -> u64 {
    ins.first().map_or(0, Value::as_u64)
}

fn rp_str(ins: &[Value]) -> VigilRsStr {
    // Leaked: the build information is read once per component (a static string otherwise).
    let b: &'static [u8] = Box::leak(ins.first().map_or_else(Vec::new, |v| v.as_bytes().to_vec()).into_boxed_slice());
    VigilRsStr::of(b)
}

/// # Safety
/// `out` is null or valid for one write.
unsafe fn rp_put<T>(out: *mut T, v: Option<T>) {
    if let (false, Some(v)) = (out.is_null(), v) {
        // SAFETY: the caller's contract.
        unsafe { out.write(v) };
    }
}

/// # Safety
/// `out` is null or valid for one write.
unsafe fn rp_buf(out: *mut VigilRsBuffer, v: Option<&Value>) {
    if let Some(Value::Bytes(b)) = v {
        // SAFETY: the caller's contract.
        unsafe { rp_put(out, Some(into_buffer(b.clone()))) };
    }
}

/// # Safety
/// `out` is null or valid for one write.
unsafe fn rp_handle<T>(out: *mut *mut T, v: Option<&Value>) {
    if let Some(Value::Obj(id)) = v {
        // SAFETY: the caller's contract.
        unsafe { rp_put(out, Some(vigil_jni::replay::obj_of(*id).0 as *mut T)) };
    }
}

/// # Safety
/// `buf` is null or writable for `cap` bytes.
unsafe fn rp_msg(buf: *mut u8, cap: usize, ins: &[Value]) -> usize {
    let n = rp_u64(ins) as usize;
    if let Some(Value::Bytes(b)) = ins.get(1)
        && !buf.is_null()
    {
        let k = b.len().min(cap);
        // SAFETY: `buf` is writable for `cap` >= `k` bytes (the caller's contract).
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), buf, k) };
    }
    n
}

/// # Safety
/// `out` is null or valid for one write.
unsafe fn rp_ui_state(out: *mut VigilRsUiState, v: Option<&Value>) {
    if let Some(Value::Bytes(b)) = v
        && b.len() == 12
    {
        let mut f = [0u8; 8];
        f.copy_from_slice(&b[..8]);
        let s = VigilRsUiState {
            frames: u64::from_le_bytes(f),
            open: b[8],
            close_finished: b[9],
            text_input_active: b[10],
            cursor: b[11],
        };
        // SAFETY: the caller's contract.
        unsafe { rp_put(out, Some(s)) };
    }
}

// ── Exported functions ───────────────────────────────────────────────────────────────────────

/// `VIGIL_RS_ABI_VERSION` of this library. Returns a constant; cannot panic.
pub extern "C" fn vigil_rs_abi_version() -> u32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ABI_VERSION, |_| vec![]) {
        return rp_u64(&ins) as u32;
    }
    record::begin_with(tag::ABI, ops::ABI_VERSION, |_| vec![]);
    let r = vigil_rs_abi_version_body();
    record::end_with(tag::ABI, |_| vec![Value::U64(u64::from(r))]);
    r
}

/// The body of [`vigil_rs_abi_version`] (unchanged since ABI 8; the export records it on the tape).
fn vigil_rs_abi_version_body() -> u32 {
    ABI_VERSION
}

/// The digest of [`layout`] (0 if computing it panicked).
pub extern "C" fn vigil_rs_layout_digest() -> u64 {
    if let Some(ins) = record::replayed(tag::ABI, ops::LAYOUT_DIGEST, |_| vec![]) {
        return rp_u64(&ins);
    }
    record::begin_with(tag::ABI, ops::LAYOUT_DIGEST, |_| vec![]);
    let r = vigil_rs_layout_digest_body();
    record::end_with(tag::ABI, |_| vec![Value::U64(r)]);
    r
}

/// The body of [`vigil_rs_layout_digest`] (unchanged since ABI 8; the export records it on the tape).
fn vigil_rs_layout_digest_body() -> u64 {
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
pub extern "C" fn vigil_rs_build_info() -> VigilRsStr {
    if let Some(ins) = record::replayed(tag::ABI, ops::BUILD_INFO, |_| vec![]) {
        return rp_str(&ins);
    }
    record::begin_with(tag::ABI, ops::BUILD_INFO, |_| vec![]);
    let r = vigil_rs_build_info_body();
    record::end_with(tag::ABI, |_| vec![tv_str(&r)]);
    r
}

/// The body of [`vigil_rs_build_info`] (unchanged since ABI 8; the export records it on the tape).
fn vigil_rs_build_info_body() -> VigilRsStr {
    VigilRsStr::of(BUILD_INFO.as_bytes())
}

/// 1 when the library was built with `panic = "unwind"` (the only build in which a panic can be
/// caught); the host refuses to start the engine otherwise. Returns a constant; cannot panic.
pub extern "C" fn vigil_rs_panic_unwinds() -> u32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::PANIC_UNWINDS, |_| vec![]) {
        return rp_u64(&ins) as u32;
    }
    record::begin_with(tag::ABI, ops::PANIC_UNWINDS, |_| vec![]);
    let r = vigil_rs_panic_unwinds_body();
    record::end_with(tag::ABI, |_| vec![Value::U64(u64::from(r))]);
    r
}

/// The body of [`vigil_rs_panic_unwinds`] (unchanged since ABI 8; the export records it on the tape).
fn vigil_rs_panic_unwinds_body() -> u32 {
    u32::from(cfg!(panic = "unwind"))
}

/// Creates an engine; `*out` receives the handle (null on failure).
///
/// # Safety
/// `out` is null or valid for one pointer write.
pub unsafe extern "C" fn vigil_rs_engine_new(out: *mut *mut VigilRsEngine) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_NEW, |_| vec![]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_handle(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_NEW, |_| vec![]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_new_body(out) };
    record::end_with(tag::ABI, |h| vec![Value::Int(r), tv_handle_out(h, out)]);
    r
}

/// The body of [`vigil_rs_engine_new`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_new_body(out: *mut *mut VigilRsEngine) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    let made = panic::catch_unwind(|| {
        Box::into_raw(Box::new(VigilRsEngine { handle: Handle::new(), poisoned: false, message: Vec::new() }))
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
pub unsafe extern "C" fn vigil_rs_engine_free(handle: *mut VigilRsEngine) {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_FREE, |h| vec![h.obj_arg(handle as usize)]) {
        let _ = ins;
        return;
    }
    record::begin_with(tag::ABI, ops::ENGINE_FREE, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    unsafe { vigil_rs_engine_free_body(handle) };
    record::end_with(tag::ABI, |_| vec![]);
}

/// The body of [`vigil_rs_engine_free`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_free_body(handle: *mut VigilRsEngine) {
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
pub unsafe extern "C" fn vigil_rs_engine_check_schema(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_CHECK_SCHEMA, |h| vec![h.obj_arg(handle as usize), tv_str(&document)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_CHECK_SCHEMA, |h| vec![h.obj_arg(handle as usize), tv_str(&document)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_check_schema_body(handle, document) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_check_schema`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_check_schema_body(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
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
pub unsafe extern "C" fn vigil_rs_engine_set_config(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_SET_CONFIG, |h| vec![h.obj_arg(handle as usize), tv_str(&document)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_SET_CONFIG, |h| vec![h.obj_arg(handle as usize), tv_str(&document)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_set_config_body(handle, document) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_set_config`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_set_config_body(handle: *mut VigilRsEngine, document: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `document`.
    unsafe {
        call(handle, |s| {
            let doc = bytes(&document, MAX_DOCUMENT, "configuration document")?;
            s.set_config(doc)
        })
    }
}

/// `Engine::resetSession(nowMs)`.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_engine_reset_session(handle: *mut VigilRsEngine, now_ms: f64) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_RESET_SESSION, |h| vec![h.obj_arg(handle as usize), Value::f64(now_ms)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_RESET_SESSION, |h| vec![h.obj_arg(handle as usize), Value::f64(now_ms)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_reset_session_body(handle, now_ms) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_reset_session`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_reset_session_body(handle: *mut VigilRsEngine, now_ms: f64) -> i32 {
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
pub unsafe extern "C" fn vigil_rs_engine_world_changed(handle: *mut VigilRsEngine) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_WORLD_CHANGED, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_WORLD_CHANGED, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_world_changed_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_world_changed`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_world_changed_body(handle: *mut VigilRsEngine) -> i32 {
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
pub unsafe extern "C" fn vigil_rs_engine_frame(handle: *mut VigilRsEngine, frame: *const VigilRsFrame) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_FRAME, |h| vec![h.obj_arg(handle as usize), tv_frame(frame)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_FRAME, |h| vec![h.obj_arg(handle as usize), tv_frame(frame)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_frame_body(handle, frame) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_frame`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_frame_body(handle: *mut VigilRsEngine, frame: *const VigilRsFrame) -> i32 {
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
/// 3 sweep slot `slot`, 4 marks, 5 configuration, and since ABI 7: 6 extras) into `*out`.
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_engine_digest(
    handle: *mut VigilRsEngine,
    kind: u32,
    slot: u64,
    out: *mut u64,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_DIGEST, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), Value::U64(slot)]
    }) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_put(out, ins.get(1).map(Value::as_u64)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_DIGEST, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), Value::U64(slot)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_digest_body(handle, kind, slot, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_u64(out, r)]);
    r
}

/// The body of [`vigil_rs_engine_digest`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_digest_body(handle: *mut VigilRsEngine, kind: u32, slot: u64, out: *mut u64) -> i32 {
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
pub unsafe extern "C" fn vigil_rs_engine_dump(handle: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_DUMP, |h| vec![h.obj_arg(handle as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_DUMP, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_dump_body(handle, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_engine_dump`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_dump_body(handle: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract for `handle`; `out` is non-null.
    unsafe { buffer_call(handle, out, |h| h.dump()) }
}

// ── ABI 2: the primary role (P5_PLAN.md §3.3) ────────────────────────────────────────────────

/// Makes this engine the writer of the user's files: loads the history and the marks from their
/// files, takes the journal directory, and queues its log messages from now on.
///
/// # Safety
/// `handle` is null or live; each range satisfies the UTF-16 range contract.
pub unsafe extern "C" fn vigil_rs_engine_set_paths(
    handle: *mut VigilRsEngine,
    history: VigilRsWStr,
    marks: VigilRsWStr,
    journal: VigilRsWStr,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_SET_PATHS, |h| {
        vec![h.obj_arg(handle as usize), tv_wstr(&history), tv_wstr(&marks), tv_wstr(&journal)]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_SET_PATHS, |h| {
        vec![h.obj_arg(handle as usize), tv_wstr(&history), tv_wstr(&marks), tv_wstr(&journal)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_set_paths_body(handle, history, marks, journal) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_set_paths`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_set_paths_body(
    handle: *mut VigilRsEngine,
    history: VigilRsWStr,
    marks: VigilRsWStr,
    journal: VigilRsWStr,
) -> i32 {
    // SAFETY: the caller's contract for `handle` and the three ranges.
    unsafe {
        call(handle, |h| {
            let history = wide(&history, "history path")?;
            let marks = wide(&marks, "marks path")?;
            let journal = wide(&journal, "journal directory")?;
            h.set_paths(&history, &marks, &journal);
            Ok(())
        })
    }
}

/// `Engine::flushHistory()` (the host's shutdown).
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_engine_flush_history(handle: *mut VigilRsEngine) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_FLUSH_HISTORY, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_FLUSH_HISTORY, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_flush_history_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_flush_history`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_flush_history_body(handle: *mut VigilRsEngine) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call(handle, |h| {
            h.flush_history();
            Ok(())
        })
    }
}

/// The log messages queued since the last call, in a buffer the caller releases with
/// [`vigil_rs_buffer_free`] (see `Handle::take_log` for the encoding).
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_engine_take_log(handle: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_TAKE_LOG, |h| vec![h.obj_arg(handle as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_TAKE_LOG, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_take_log_body(handle, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_engine_take_log`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_take_log_body(handle: *mut VigilRsEngine, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract for `handle`; `out` is non-null.
    unsafe { buffer_call(handle, out, |h| h.take_log()) }
}

/// Releases a buffer from [`vigil_rs_engine_dump`], [`vigil_rs_engine_take_log`],
/// [`vigil_rs_engine_query`], [`vigil_rs_engine_parity`] or [`vigil_rs_schema_document`] (a null buffer
/// is ignored).
///
/// # Safety
/// `buffer` came from one of those functions and is released exactly once.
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
pub unsafe extern "C" fn vigil_rs_engine_message(handle: *mut VigilRsEngine, buf: *mut u8, cap: usize) -> usize {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)])
    {
        // SAFETY: the export's contract for `buf` and `cap`.
        return unsafe { rp_msg(buf, cap, &ins) };
    }
    record::begin_with(tag::ABI, ops::ENGINE_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_message_body(handle, buf, cap) };
    record::end_with(tag::ABI, |_| vec![Value::U64(r as u64), tv_msg(buf, r, cap)]);
    r
}

/// The body of [`vigil_rs_engine_message`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_message_body(handle: *mut VigilRsEngine, buf: *mut u8, cap: usize) -> usize {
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
/// engine and never reaches it (vigil-runtime's tests). Never called by the DLL.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_engine_selftest_panic(handle: *mut VigilRsEngine) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_SELFTEST_PANIC, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_SELFTEST_PANIC, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_selftest_panic_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_selftest_panic`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_selftest_panic_body(handle: *mut VigilRsEngine) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe { call(handle, |_| panic!("vigil_rs self-test panic (expected)")) }
}

// ── ABI 3: the services (P6_PLAN.md §3.4) ────────────────────────────────────────────────────

/// The services (`VigilRsServices`, opaque to C): utilities and identity tools, driven by services
/// scripts (`vigil_services::script`).
#[derive(Debug)]
pub struct VigilRsServices {
    services: vigil_services::script::Services,
    poisoned: bool,
    message: Vec<u8>,
}

/// Runs `f` on the services behind `handle`, inside `catch_unwind` (as [`call`] for an engine).
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_services_new`], not used by another thread.
unsafe fn call_services(
    handle: *mut VigilRsServices,
    f: impl FnOnce(&mut vigil_services::script::Services) -> Result<(), String>,
) -> i32 {
    // SAFETY: the caller guarantees `handle` is null or live and exclusively ours for this call.
    let Some(h) = (unsafe { handle.as_mut() }) else { return STATUS_REFUSED };
    if h.poisoned {
        return STATUS_POISONED;
    }
    let services = &mut h.services;
    match panic::catch_unwind(AssertUnwindSafe(|| f(services))) {
        Ok(Ok(())) => {
            h.message.clear();
            STATUS_OK
        }
        Ok(Err(m)) => {
            h.message = m.into_bytes();
            STATUS_REFUSED
        }
        Err(_) => {
            // The services may be half-way through an event: they are never used again.
            h.poisoned = true;
            h.message = panic_text();
            STATUS_PANICKED
        }
    }
}

/// Creates the services; `*out` receives the handle (null on failure).
///
/// # Safety
/// `out` is null or valid for one pointer write.
pub unsafe extern "C" fn vigil_rs_services_new(out: *mut *mut VigilRsServices) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::SERVICES_NEW, |_| vec![]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_handle(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::SERVICES_NEW, |_| vec![]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_services_new_body(out) };
    record::end_with(tag::ABI, |h| vec![Value::Int(r), tv_handle_out(h, out)]);
    r
}

/// The body of [`vigil_rs_services_new`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_services_new_body(out: *mut *mut VigilRsServices) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    let made = panic::catch_unwind(|| {
        Box::into_raw(Box::new(VigilRsServices {
            services: vigil_services::script::Services::default(),
            poisoned: false,
            message: Vec::new(),
        }))
    });
    let (handle, status) = match made {
        Ok(h) => (h, STATUS_OK),
        Err(_) => (std::ptr::null_mut(), STATUS_PANICKED),
    };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(handle) };
    status
}

/// Destroys the services (null is ignored).
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_services_new`], freed exactly once.
pub unsafe extern "C" fn vigil_rs_services_free(handle: *mut VigilRsServices) {
    if let Some(ins) = record::replayed(tag::ABI, ops::SERVICES_FREE, |h| vec![h.obj_arg(handle as usize)]) {
        let _ = ins;
        return;
    }
    record::begin_with(tag::ABI, ops::SERVICES_FREE, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    unsafe { vigil_rs_services_free_body(handle) };
    record::end_with(tag::ABI, |_| vec![]);
}

/// The body of [`vigil_rs_services_free`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_services_free_body(handle: *mut VigilRsServices) {
    if handle.is_null() {
        return;
    }
    // SAFETY: the handle came from Box::into_raw in vigil_rs_services_new and is freed once.
    let boxed = unsafe { Box::from_raw(handle) };
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(boxed)));
}

/// Runs a services script (events) and hands out the results, one line per event, in a buffer the
/// caller releases with [`vigil_rs_buffer_free`]. The whole script is parsed before anything is
/// applied: a refused script changes nothing.
///
/// # Safety
/// `handle` is null or live; `script` satisfies the range contract; `out` is null or valid for one
/// write.
pub unsafe extern "C" fn vigil_rs_services_run(
    handle: *mut VigilRsServices,
    script: VigilRsStr,
    out: *mut VigilRsBuffer,
) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::SERVICES_RUN, |h| vec![h.obj_arg(handle as usize), tv_str(&script)])
    {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::SERVICES_RUN, |h| vec![h.obj_arg(handle as usize), tv_str(&script)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_services_run_body(handle, script, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_services_run`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_services_run_body(handle: *mut VigilRsServices, script: VigilRsStr, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut results = Vec::new();
    // SAFETY: the caller's contract for `handle` and `script`.
    let status = unsafe {
        call_services(handle, |s| {
            let doc = bytes(&script, MAX_DOCUMENT, "services script")?;
            results = s.run(doc)?;
            Ok(())
        })
    };
    let buffer =
        if status == STATUS_OK { into_buffer(results) } else { VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 } };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

/// Copies the last refusal or panic message of the services (UTF-8, not NUL-terminated) into `buf`
/// (at most `cap` bytes) and returns its full length. Works on poisoned services.
///
/// # Safety
/// `handle` is null or live; a non-null `buf` is writable for `cap` bytes.
pub unsafe extern "C" fn vigil_rs_services_message(handle: *mut VigilRsServices, buf: *mut u8, cap: usize) -> usize {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::SERVICES_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)])
    {
        // SAFETY: the export's contract for `buf` and `cap`.
        return unsafe { rp_msg(buf, cap, &ins) };
    }
    record::begin_with(tag::ABI, ops::SERVICES_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_services_message_body(handle, buf, cap) };
    record::end_with(tag::ABI, |_| vec![Value::U64(r as u64), tv_msg(buf, r, cap)]);
    r
}

/// The body of [`vigil_rs_services_message`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_services_message_body(handle: *mut VigilRsServices, buf: *mut u8, cap: usize) -> usize {
    // SAFETY: the caller's contract for `handle` (read only).
    let Some(h) = (unsafe { handle.as_ref() }) else { return 0 };
    let n = h.message.len().min(cap);
    if n > 0 && !buf.is_null() {
        // SAFETY: `buf` is writable for `cap >= n` bytes and cannot overlap the handle's own vector.
        unsafe { std::ptr::copy_nonoverlapping(h.message.as_ptr(), buf, n) };
    }
    h.message.len()
}

/// Test entry: panics inside the services' guard (vigil-runtime's tests). Never called
/// by the DLL.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_services_selftest_panic(handle: *mut VigilRsServices) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::SERVICES_SELFTEST_PANIC, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::SERVICES_SELFTEST_PANIC, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_services_selftest_panic_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_services_selftest_panic`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_services_selftest_panic_body(handle: *mut VigilRsServices) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe { call_services(handle, |_| panic!("vigil_rs services self-test panic (expected)")) }
}

// ── ABI 4: the identity service drives (P7_PLAN.md §3.3, §3.9) ──────────────────────────────

/// The settings a section reads, written by the host's `config` callback through
/// [`vigil_rs_identity_config_put`] (opaque to C).
#[derive(Debug, Default)]
pub struct VigilRsIdentityConfigOut {
    cfg: Config,
}

/// A request's result, written by the host's `fetch` callback through [`vigil_rs_fetch_put`]
/// (opaque to C).
#[derive(Debug, Default)]
pub struct VigilRsFetchOut {
    r: FetchResult,
    set: bool,
}

/// The host side of the Rust identity service (`VigilRsIdentityHost`). A callback may be null (no
/// settings: everything off; no transport: every request fails; no log; no tap; no clock: the system
/// clock). Callbacks are called from any thread — the game's, the UI's, the Rust worker's — for as
/// long as the handle lives and, after [`vigil_rs_identity_free`], until a request in flight has
/// returned; `config`, `clock` and `tap` are called under the service's lock and must not call it.
/// None may unwind.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsIdentityHost {
    pub context: *mut c_void,
    pub config: Option<unsafe extern "C" fn(*mut c_void, *mut VigilRsIdentityConfigOut)>,
    pub fetch: Option<unsafe extern "C" fn(*mut c_void, VigilRsStr, *mut VigilRsFetchOut)>,
    pub log: Option<unsafe extern "C" fn(*mut c_void, VigilRsStr)>,
    pub tap: Option<unsafe extern "C" fn(*mut c_void, VigilRsStr, VigilRsStr, VigilRsStr)>,
    pub clock: Option<unsafe extern "C" fn(*mut c_void) -> f64>,
    pub pause_ms: u32,
}

/// The host, as the service's closures hold it (whole: its methods are the only way in).
#[derive(Clone, Copy)]
struct Host(VigilRsIdentityHost);

// SAFETY: the host's contract (above): its callbacks and their context may be used from any thread
// for as long as the service can call them.
unsafe impl Send for Host {}
// SAFETY: as for Send; the callbacks are only ever called, never mutated.
unsafe impl Sync for Host {}

/// `std::chrono::system_clock` in milliseconds, as C++'s `epochMs` (both read
/// `GetSystemTimePreciseAsFileTime`; both truncate).
/// The identity service's clock when the host gives none: the system clock, on the tape (`clock` epoch).
pub fn identity_clock_now() -> f64 {
    let ins = record::exchange(tag::CLOCK, vigil_jni::taps::clock::EPOCH_MS, vec![], || {
        vec![Value::Double(system_ms().to_bits())]
    });
    ins.first().map_or(0.0, Value::as_f64)
}

fn system_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

impl Host {
    fn config(&self) -> Config {
        record::begin(tag::CALLBACK, cb::IDENTITY_CONFIG, vec![]);
        let mut out = VigilRsIdentityConfigOut::default();
        if let Some(f) = self.0.config {
            // SAFETY: the host's contract: a live callback, `out` valid for the call.
            unsafe { f(self.0.context, &mut out) };
        }
        record::end_with(tag::CALLBACK, |_| tv_config(&out.cfg));
        out.cfg
    }
    fn clock(&self) -> f64 {
        record::begin(tag::CALLBACK, cb::IDENTITY_CLOCK, vec![]);
        let t = match self.0.clock {
            // SAFETY: the host's contract.
            Some(f) => unsafe { f(self.0.context) },
            None => identity_clock_now(),
        };
        record::end(tag::CALLBACK, vec![Value::f64(t)]);
        t
    }
    fn log(&self, line: &[u8]) {
        record::begin_with(tag::CALLBACK, cb::IDENTITY_LOG, |_| vec![Value::bytes(line)]);
        if let Some(f) = self.0.log {
            // SAFETY: the host's contract; `line` outlives the call.
            unsafe { f(self.0.context, VigilRsStr::of(line)) };
        }
        record::end(tag::CALLBACK, vec![]);
    }
    fn fetch(&self, url: &[u8]) -> FetchResult {
        record::begin_with(tag::CALLBACK, cb::IDENTITY_FETCH, |_| vec![Value::Bytes(mask_url(url))]);
        let mut out = VigilRsFetchOut::default();
        if let Some(f) = self.0.fetch {
            // SAFETY: the host's contract; `url` and `out` outlive the call.
            unsafe { f(self.0.context, VigilRsStr::of(url), &mut out) };
        }
        let r = if out.set {
            out.r
        } else {
            FetchResult { ok: false, status: 0, body: Vec::new(), error: b"no transport".to_vec() }
        };
        record::end_with(tag::CALLBACK, |_| {
            vec![Value::Bool(r.ok), Value::Int(r.status), Value::bytes(&r.body), Value::bytes(&r.error)]
        });
        r
    }
    fn tap(&self, x: &Section) {
        let (e, r, v) = (x.event.as_bytes(), x.result.as_bytes(), x.view.as_bytes());
        record::begin_with(tag::CALLBACK, cb::IDENTITY_TAP, |_| {
            vec![Value::bytes(e), Value::bytes(r), Value::bytes(v)]
        });
        if let Some(f) = self.0.tap {
            // SAFETY: the host's contract; the three ranges outlive the call.
            unsafe { f(self.0.context, VigilRsStr::of(e), VigilRsStr::of(r), VigilRsStr::of(v)) };
        }
        record::end(tag::CALLBACK, vec![]);
    }
}

/// The Rust identity service (`VigilRsIdentity`, opaque to C): the threaded
/// `vigil_services::service::Service` with the host's callbacks. Unlike an engine handle it is used
/// from several threads at once (its service is internally synchronized).
#[derive(Debug)]
pub struct VigilRsIdentity {
    service: Service,
    poisoned: AtomicBool,
    message: Mutex<Vec<u8>>,
}

impl VigilRsIdentity {
    fn set_message(&self, m: Vec<u8>) {
        *self.message.lock().unwrap_or_else(|e| e.into_inner()) = m;
    }
}

/// Runs `f` on the identity service behind `handle`, inside `catch_unwind`.
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_identity_new`].
unsafe fn call_identity(handle: *const VigilRsIdentity, f: impl FnOnce(&Service) -> Result<(), String>) -> i32 {
    // SAFETY: the caller guarantees `handle` is null or live (shared use is allowed).
    let Some(h) = (unsafe { handle.as_ref() }) else { return STATUS_REFUSED };
    if h.poisoned.load(Ordering::SeqCst) {
        return STATUS_POISONED;
    }
    match panic::catch_unwind(AssertUnwindSafe(|| f(&h.service))) {
        Ok(Ok(())) => STATUS_OK,
        Ok(Err(m)) => {
            h.set_message(m.into_bytes());
            STATUS_REFUSED
        }
        Err(_) => {
            // The service may be half-way through a section: it is never used again.
            h.poisoned.store(true, Ordering::SeqCst);
            h.set_message(panic_text());
            STATUS_PANICKED
        }
    }
}

/// Writes the settings a section reads (from the host's `config` callback). Null is ignored.
///
/// # Safety
/// `out` is null or the pointer the `config` callback received, during that call; `bordic_key`
/// satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_identity_config_put(
    out: *mut VigilRsIdentityConfigOut,
    skin_denick: u8,
    auto_lookup: u8,
    number_denick: u8,
    announce: u8,
    bordic_key: VigilRsStr,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's contract for `out`.
        let Some(o) = (unsafe { out.as_mut() }) else { return };
        o.cfg.skin_denick = skin_denick != 0;
        o.cfg.auto_lookup = auto_lookup != 0;
        o.cfg.number_denick = number_denick != 0;
        o.cfg.announce = announce != 0;
        // SAFETY: the caller's contract for the range. A key too long to be real is refused (empty).
        o.cfg.bordic_key =
            unsafe { bytes(&bordic_key, MAX_STRING, "Bordic key") }.map(<[u8]>::to_vec).unwrap_or_default();
    }));
}

/// Writes a request's result (from the host's `fetch` callback). Null is ignored; a body or error
/// that cannot be read is a failed request.
///
/// # Safety
/// `out` is null or the pointer the `fetch` callback received, during that call; `body` and `error`
/// satisfy the range contract.
pub unsafe extern "C" fn vigil_rs_fetch_put(
    out: *mut VigilRsFetchOut,
    ok: u8,
    status: i32,
    body: VigilRsStr,
    error: VigilRsStr,
) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's contract for `out`.
        let Some(o) = (unsafe { out.as_mut() }) else { return };
        // SAFETY: the caller's contract for the two ranges.
        let (b, e) = unsafe { (bytes(&body, MAX_DOCUMENT, "body"), bytes(&error, MAX_STRING, "error")) };
        o.r = match (b, e) {
            (Ok(b), Ok(e)) => FetchResult { ok: ok != 0, status, body: b.to_vec(), error: e.to_vec() },
            (Err(m), _) | (_, Err(m)) => FetchResult { ok: false, status: 0, body: Vec::new(), error: m.into_bytes() },
        };
        o.set = true;
    }));
}

/// Creates the identity service with the host's callbacks; `*out` receives the handle (null on
/// failure). Nothing runs until the first call: the worker starts with the first lookup.
///
/// # Safety
/// `host` is null or valid for one read; its callbacks satisfy their contract (see
/// [`VigilRsIdentityHost`]); `out` is null or valid for one pointer write.
pub unsafe extern "C" fn vigil_rs_identity_new(
    host: *const VigilRsIdentityHost,
    out: *mut *mut VigilRsIdentity,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_NEW, |_| vec![tv_identity_host(host)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_handle(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_NEW, |_| vec![tv_identity_host(host)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_new_body(host, out) };
    record::end_with(tag::ABI, |h| vec![Value::Int(r), tv_handle_out(h, out)]);
    r
}

/// The body of [`vigil_rs_identity_new`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_new_body(host: *const VigilRsIdentityHost, out: *mut *mut VigilRsIdentity) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract for `host`.
    let Some(host) = (unsafe { host.as_ref() }).copied() else {
        // SAFETY: `out` is non-null and writable.
        unsafe { out.write(std::ptr::null_mut()) };
        return STATUS_REFUSED;
    };
    install_hook();
    let made = panic::catch_unwind(|| {
        let h = Host(host);
        let service = Service::new(
            move || h.config(),
            move || h.clock(),
            move |line: &[u8]| h.log(line),
            std::time::Duration::from_millis(u64::from(host.pause_ms)),
        );
        if host.fetch.is_some() {
            service.set_fetcher(Arc::new(move |url: &[u8]| h.fetch(url)));
        }
        if host.tap.is_some() {
            service.set_tap(Some(Box::new(move |x: &Section| h.tap(x))));
        }
        Box::into_raw(Box::new(VigilRsIdentity {
            service,
            poisoned: AtomicBool::new(false),
            message: Mutex::new(Vec::new()),
        }))
    });
    let (handle, status) = match made {
        Ok(h) => (h, STATUS_OK),
        Err(_) => (std::ptr::null_mut(), STATUS_PANICKED),
    };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(handle) };
    status
}

/// Destroys the identity service (null is ignored). **Never waits** for the worker: a request in
/// flight finishes, the worker finds the stop flag and exits, and calls nothing but `fetch`'s return
/// and `log` on the way (the tap is removed first).
///
/// # Safety
/// `handle` is null or a live handle from [`vigil_rs_identity_new`], freed exactly once, with no
/// other call on it in progress or to come.
pub unsafe extern "C" fn vigil_rs_identity_free(handle: *mut VigilRsIdentity) {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_FREE, |h| vec![h.obj_arg(handle as usize)]) {
        let _ = ins;
        return;
    }
    record::begin_with(tag::ABI, ops::IDENTITY_FREE, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    unsafe { vigil_rs_identity_free_body(handle) };
    record::end_with(tag::ABI, |_| vec![]);
}

/// The body of [`vigil_rs_identity_free`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_free_body(handle: *mut VigilRsIdentity) {
    if handle.is_null() {
        return;
    }
    // SAFETY: the handle came from Box::into_raw in vigil_rs_identity_new and is freed once.
    let boxed = unsafe { Box::from_raw(handle) };
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(boxed)));
}

/// `identity::Service::observe`.
///
/// # Safety
/// `handle` is null or live; the four ranges satisfy the range contract.
pub unsafe extern "C" fn vigil_rs_identity_observe(
    handle: *const VigilRsIdentity,
    key: VigilRsStr,
    name: VigilRsStr,
    uuid: VigilRsStr,
    textures: VigilRsStr,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_OBSERVE, |h| {
        vec![h.obj_arg(handle as usize), tv_str(&key), tv_str(&name), tv_str(&uuid), tv_str(&textures)]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_OBSERVE, |h| {
        vec![h.obj_arg(handle as usize), tv_str(&key), tv_str(&name), tv_str(&uuid), tv_str(&textures)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_observe_body(handle, key, name, uuid, textures) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_observe`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_observe_body(
    handle: *const VigilRsIdentity,
    key: VigilRsStr,
    name: VigilRsStr,
    uuid: VigilRsStr,
    textures: VigilRsStr,
) -> i32 {
    // SAFETY: the caller's contract for `handle` and the ranges.
    unsafe {
        call_identity(handle, |s| {
            let k = bytes(&key, MAX_STRING, "key")?;
            let n = bytes(&name, MAX_STRING, "name")?;
            let u = bytes(&uuid, MAX_STRING, "uuid")?;
            let t = bytes(&textures, MAX_STRING, "textures")?;
            s.observe(k, n, u, t);
            Ok(())
        })
    }
}

/// `identity::Service::requestSkinLookup`.
///
/// # Safety
/// `handle` is null or live; `key` satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_identity_request(handle: *const VigilRsIdentity, key: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::IDENTITY_REQUEST, |h| vec![h.obj_arg(handle as usize), tv_str(&key)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_REQUEST, |h| vec![h.obj_arg(handle as usize), tv_str(&key)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_request_body(handle, key) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_request`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_request_body(handle: *const VigilRsIdentity, key: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `key`.
    unsafe {
        call_identity(handle, |s| {
            s.request_skin_lookup(bytes(&key, MAX_STRING, "key")?);
            Ok(())
        })
    }
}

/// `identity::Service::onChatLine`.
///
/// # Safety
/// `handle` is null or live; `line` satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_identity_chat(handle: *const VigilRsIdentity, line: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::IDENTITY_CHAT, |h| vec![h.obj_arg(handle as usize), tv_str(&line)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_CHAT, |h| vec![h.obj_arg(handle as usize), tv_str(&line)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_chat_body(handle, line) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_chat`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_chat_body(handle: *const VigilRsIdentity, line: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `line`.
    unsafe {
        call_identity(handle, |s| {
            s.on_chat_line(bytes(&line, MAX_STRING, "chat line")?);
            Ok(())
        })
    }
}

/// `identity::Service::resetGame`.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_identity_reset(handle: *const VigilRsIdentity) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_RESET, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_RESET, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_reset_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_reset`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_reset_body(handle: *const VigilRsIdentity) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call_identity(handle, |s| {
            s.reset_game();
            Ok(())
        })
    }
}

/// `identity::Service::stop`: drops the queue and **joins** the worker (a request in flight is
/// waited for). The service can be used again.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_identity_stop(handle: *const VigilRsIdentity) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_STOP, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_STOP, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_stop_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_stop`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_stop_body(handle: *const VigilRsIdentity) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call_identity(handle, |s| {
            s.stop();
            Ok(())
        })
    }
}

/// Encodes byte strings: `u32` count, then each as `u32` length and bytes (little endian).
fn encode_list(v: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&(v.len() as u32).to_le_bytes());
    for x in v {
        b.extend_from_slice(&(x.len() as u32).to_le_bytes());
        b.extend_from_slice(x);
    }
    b
}

/// Runs `f` on the identity service and hands its bytes out through `out` (a null buffer when the
/// call did not succeed).
///
/// # Safety
/// `handle` is null or live; `out` is non-null and valid for one write.
unsafe fn identity_buffer(
    handle: *const VigilRsIdentity,
    out: *mut VigilRsBuffer,
    f: impl FnOnce(&Service) -> Vec<u8>,
) -> i32 {
    let mut bytes = Vec::new();
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call_identity(handle, |s| {
            bytes = f(s);
            Ok(())
        })
    };
    let buffer =
        if status == STATUS_OK { into_buffer(bytes) } else { VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 } };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

/// `identity::Service::takeAnnouncements`: the "nick|real" lines, encoded as `u32` count then each
/// as `u32` length and bytes, in a buffer the caller releases with [`vigil_rs_buffer_free`].
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_identity_take(handle: *const VigilRsIdentity, out: *mut VigilRsBuffer) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_TAKE, |h| vec![h.obj_arg(handle as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_TAKE, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_take_body(handle, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_identity_take`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_take_body(handle: *const VigilRsIdentity, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract; `out` is non-null.
    unsafe { identity_buffer(handle, out, |s| encode_list(&s.take_announcements())) }
}

/// The whole state as a full view (`vigil_services::view`), in a buffer the caller releases with
/// [`vigil_rs_buffer_free`]: the host's first copy, and tests.
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_identity_view(handle: *const VigilRsIdentity, out: *mut VigilRsBuffer) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_VIEW, |h| vec![h.obj_arg(handle as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_VIEW, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_view_body(handle, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_identity_view`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_view_body(handle: *const VigilRsIdentity, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract; `out` is non-null.
    unsafe { identity_buffer(handle, out, |s| s.view_full().into_bytes()) }
}

/// The digest of the whole state (`id.final`) into `*out`.
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_identity_digest(handle: *const VigilRsIdentity, out: *mut u64) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_DIGEST, |h| vec![h.obj_arg(handle as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_put(out, ins.get(1).map(Value::as_u64)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_DIGEST, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_digest_body(handle, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_u64(out, r)]);
    r
}

/// The body of [`vigil_rs_identity_digest`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_digest_body(handle: *const VigilRsIdentity, out: *mut u64) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut value = 0u64;
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call_identity(handle, |s| {
            value = s.digest_full();
            Ok(())
        })
    };
    if status == STATUS_OK {
        // SAFETY: `out` is non-null and writable.
        unsafe { out.write(value) };
    }
    status
}

/// Whether the service is still sound: [`STATUS_OK`]; [`STATUS_POISONED`] after a panic in a call;
/// [`STATUS_PANICKED`] when a panic ended the worker thread (caught there; the message says why; the
/// handle is poisoned from now on).
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_identity_status(handle: *const VigilRsIdentity) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_STATUS, |h| vec![h.obj_arg(handle as usize)]) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_STATUS, |h| vec![h.obj_arg(handle as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_status_body(handle) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_status`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_status_body(handle: *const VigilRsIdentity) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    let Some(h) = (unsafe { handle.as_ref() }) else { return STATUS_REFUSED };
    if h.poisoned.load(Ordering::SeqCst) {
        return STATUS_POISONED;
    }
    match panic::catch_unwind(AssertUnwindSafe(|| h.service.failure())) {
        Ok(None) => STATUS_OK,
        Ok(Some(m)) => {
            h.poisoned.store(true, Ordering::SeqCst);
            h.set_message(m.into_bytes());
            STATUS_PANICKED
        }
        Err(_) => {
            h.poisoned.store(true, Ordering::SeqCst);
            h.set_message(panic_text());
            STATUS_PANICKED
        }
    }
}

/// Copies the last refusal or panic message (UTF-8, not NUL-terminated) into `buf` (at most `cap`
/// bytes) and returns its full length.
///
/// # Safety
/// `handle` is null or live; a non-null `buf` is writable for `cap` bytes.
pub unsafe extern "C" fn vigil_rs_identity_message(handle: *const VigilRsIdentity, buf: *mut u8, cap: usize) -> usize {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::IDENTITY_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)])
    {
        // SAFETY: the export's contract for `buf` and `cap`.
        return unsafe { rp_msg(buf, cap, &ins) };
    }
    record::begin_with(tag::ABI, ops::IDENTITY_MESSAGE, |h| vec![h.obj_arg(handle as usize), Value::U64(cap as u64)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_message_body(handle, buf, cap) };
    record::end_with(tag::ABI, |_| vec![Value::U64(r as u64), tv_msg(buf, r, cap)]);
    r
}

/// The body of [`vigil_rs_identity_message`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_message_body(handle: *const VigilRsIdentity, buf: *mut u8, cap: usize) -> usize {
    // SAFETY: the caller's contract for `handle` (read only).
    let Some(h) = (unsafe { handle.as_ref() }) else { return 0 };
    let m = h.message.lock().unwrap_or_else(|e| e.into_inner());
    let n = m.len().min(cap);
    if n > 0 && !buf.is_null() {
        // SAFETY: `buf` is writable for `cap >= n` bytes and cannot overlap the handle's vector.
        unsafe { std::ptr::copy_nonoverlapping(m.as_ptr(), buf, n) };
    }
    m.len()
}

/// Test entry (vigil-runtime's tests): `0` panics inside the guard of this call (the
/// handle is poisoned); `1` makes the worker panic when it takes its next job (reported by
/// [`vigil_rs_identity_status`]). Never called by the DLL.
///
/// # Safety
/// `handle` is null or live.
pub unsafe extern "C" fn vigil_rs_identity_selftest_panic(handle: *const VigilRsIdentity, place: u32) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::IDENTITY_SELFTEST_PANIC, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(place))]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::IDENTITY_SELFTEST_PANIC, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(place))]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_identity_selftest_panic_body(handle, place) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_identity_selftest_panic`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_identity_selftest_panic_body(handle: *const VigilRsIdentity, place: u32) -> i32 {
    // SAFETY: the caller's contract for `handle`.
    unsafe {
        call_identity(handle, |s| {
            if place == 0 {
                panic!("vigil_rs identity self-test panic (expected)");
            }
            s.inject_worker_panic();
            Ok(())
        })
    }
}

// ── The interface (ABI 5, P7C_PLAN.md §2.5) ───────────────────────────────────────────────────

/// A host's answer (opaque to C), written through [`vigil_rs_out_put`] during a `query` callback.
#[derive(Debug, Default)]
pub struct VigilRsOut {
    data: Vec<u8>,
}

/// The host side of the Rust interface (`VigilRsUiHost`). `query` answers with a `wire` record
/// (`vigil_app::wire`) through [`vigil_rs_out_put`]; `action` performs an action and returns its
/// result. Both are called only from inside a `vigil_rs_ui_*` call, on its thread, and must not
/// unwind or call back into the interface. `fonts` are the four faces (Regular, Medium, SemiBold,
/// Display SemiBold) as the module's resources hold them: they must stay valid for the life of the
/// process (an empty range: that face is not registered).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VigilRsUiHost {
    pub context: *mut c_void,
    pub query: Option<unsafe extern "C" fn(*mut c_void, u32, VigilRsStr, *mut VigilRsOut)>,
    pub action: Option<unsafe extern "C" fn(*mut c_void, u32, VigilRsStr, f64) -> i32>,
    pub fonts: [VigilRsStr; 4],
}

/// The interface's state as the host polls it (`VigilRsUiState`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VigilRsUiState {
    pub frames: u64,
    pub open: u8,
    pub close_finished: u8,
    pub text_input_active: u8,
    pub cursor: u8,
}

/// The host, as the interface calls it.
struct UiHost(VigilRsUiHost);

impl vigil_app::host::Host for UiHost {
    fn query(&mut self, q: vigil_app::host::Query, arg: &[u8]) -> Vec<u8> {
        record::begin(tag::CALLBACK, cb::UI_QUERY, vec![Value::U64(q as u64), Value::bytes(arg)]);
        let mut out = VigilRsOut::default();
        if let Some(f) = self.0.query {
            // SAFETY: the host's contract: a live callback; `arg` and `out` outlive the call.
            unsafe { f(self.0.context, q as u32, VigilRsStr::of(arg), &mut out) };
        }
        record::end_with(tag::CALLBACK, |_| vec![Value::bytes(&out.data)]);
        out.data
    }
    fn action(&mut self, a: vigil_app::host::Action, arg: &[u8], number: f64) -> i32 {
        record::begin(tag::CALLBACK, cb::UI_ACTION, vec![Value::U64(a as u64), Value::bytes(arg), Value::f64(number)]);
        let r = match self.0.action {
            // SAFETY: the host's contract; `arg` outlives the call.
            Some(f) => unsafe { f(self.0.context, a as u32, VigilRsStr::of(arg), number) },
            None => 0,
        };
        record::end(tag::CALLBACK, vec![Value::Int(r)]);
        r
    }
}

/// The Rust interface (`VigilRsUi`, opaque to C): `vigil_app::App` with the host. Used by one thread
/// (the game's client thread, which also runs the engine and renders).
pub struct VigilRsUi {
    app: vigil_app::App,
    host: UiHost,
    poisoned: bool,
    message: Vec<u8>,
    frames: u64,
    /// Fault injection: 2 the next input panics, 3 the next command panics, 4 the next marks
    /// application panics.
    panic_next: u32,
}

impl std::fmt::Debug for VigilRsUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VigilRsUi")
    }
}

/// Runs `f` on the interface behind `ui`, inside `catch_unwind`; a panic poisons the interface and
/// restores the GL state a frame in progress saved.
///
/// # Safety
/// `ui` is null or a live handle from [`vigil_rs_ui_new`], not used by another thread.
unsafe fn call_ui(ui: *mut VigilRsUi, f: impl FnOnce(&mut VigilRsUi) -> Result<(), String>) -> i32 {
    // SAFETY: the caller guarantees `ui` is null or live and exclusively ours for this call.
    let Some(u) = (unsafe { ui.as_mut() }) else { return STATUS_REFUSED };
    if u.poisoned {
        return STATUS_POISONED;
    }
    match panic::catch_unwind(AssertUnwindSafe(|| f(u))) {
        Ok(Ok(())) => STATUS_OK,
        Ok(Err(m)) => {
            u.message = m.into_bytes();
            STATUS_REFUSED
        }
        Err(_) => {
            u.poisoned = true;
            u.message = panic_text();
            // The game's GL state must be what it was before the frame (P7C_PLAN.md §2.9).
            let _ = panic::catch_unwind(AssertUnwindSafe(|| u.app.abort_frame()));
            STATUS_PANICKED
        }
    }
}

/// Writes a host's answer (from a `query` callback). Null is ignored; an answer beyond
/// [`MAX_DOCUMENT`] is dropped (the interface then uses its default).
///
/// # Safety
/// `out` is null or the pointer the `query` callback received, during that call; `data` satisfies
/// the range contract.
pub unsafe extern "C" fn vigil_rs_out_put(out: *mut VigilRsOut, data: VigilRsStr) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller's contract for `out`.
        let Some(o) = (unsafe { out.as_mut() }) else { return };
        // SAFETY: the caller's contract for the range.
        o.data = unsafe { bytes(&data, MAX_DOCUMENT, "answer") }.map(<[u8]>::to_vec).unwrap_or_default();
    }));
}

/// Creates the interface with the host's callbacks; `*out` receives the handle (null on failure).
///
/// # Safety
/// `host` is null or valid for one read and satisfies [`VigilRsUiHost`]'s contract; `out` is null or
/// valid for one pointer write.
pub unsafe extern "C" fn vigil_rs_ui_new(host: *const VigilRsUiHost, out: *mut *mut VigilRsUi) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_NEW, |_| vec![tv_ui_host(host)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_handle(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_NEW, |_| vec![tv_ui_host(host)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_new_body(host, out) };
    record::end_with(tag::ABI, |h| vec![Value::Int(r), tv_handle_out(h, out)]);
    r
}

/// The body of [`vigil_rs_ui_new`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_new_body(host: *const VigilRsUiHost, out: *mut *mut VigilRsUi) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    // SAFETY: `host` is null or readable (the caller's contract).
    let Some(h) = (unsafe { host.as_ref() }).copied() else {
        // SAFETY: `out` is non-null and writable.
        unsafe { out.write(std::ptr::null_mut()) };
        return STATUS_REFUSED;
    };
    let made = panic::catch_unwind(AssertUnwindSafe(|| {
        let mut faces: [&'static [u8]; 4] = [&[]; 4];
        for (i, f) in h.fonts.iter().enumerate() {
            // SAFETY: the host's contract: the fonts live as long as the process (module resources).
            faces[i] = unsafe { bytes(f, MAX_DOCUMENT, "font") }.unwrap_or(&[]);
        }
        if faces.iter().all(|f| !f.is_empty()) {
            vigil_ui::font::set_font_data(faces);
        }
        Box::into_raw(Box::new(VigilRsUi {
            app: vigil_app::App::new(),
            host: UiHost(h),
            poisoned: false,
            message: Vec::new(),
            frames: 0,
            panic_next: 0,
        }))
    }));
    let (handle, status) = match made {
        Ok(p) => (p, STATUS_OK),
        Err(_) => (std::ptr::null_mut(), STATUS_PANICKED),
    };
    // SAFETY: `out` is non-null and writable.
    unsafe { out.write(handle) };
    status
}

/// Destroys the interface (null is ignored). The GL objects it made should be released first
/// ([`vigil_rs_ui_command`] 11) while the context is current.
///
/// # Safety
/// `ui` is null or a live handle from [`vigil_rs_ui_new`], freed exactly once.
pub unsafe extern "C" fn vigil_rs_ui_free(ui: *mut VigilRsUi) {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_FREE, |h| vec![h.obj_arg(ui as usize)]) {
        let _ = ins;
        return;
    }
    record::begin_with(tag::ABI, ops::UI_FREE, |h| vec![h.obj_arg(ui as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    unsafe { vigil_rs_ui_free_body(ui) };
    record::end_with(tag::ABI, |_| vec![]);
}

/// The body of [`vigil_rs_ui_free`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_free_body(ui: *mut VigilRsUi) {
    if ui.is_null() {
        return;
    }
    // SAFETY: the handle came from Box::into_raw in vigil_rs_ui_new and is freed once.
    let boxed = unsafe { Box::from_raw(ui) };
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(boxed)));
}

/// One frame with the GL context current: the menu when open, the HUD otherwise. `engine` is the
/// running Rust engine (null, or a poisoned one: the interface's own marks store); the frame reads it
/// and the user's marks edits are applied to it afterwards — a panic while applying them poisons the
/// engine (the host restarts it) and not the interface.
///
/// # Safety
/// `ui` as for [`vigil_rs_ui_free`] (live); `engine` is null or a live engine handle not used by
/// another thread during the call.
pub unsafe extern "C" fn vigil_rs_ui_render(
    ui: *mut VigilRsUi,
    engine: *mut VigilRsEngine,
    generation: u64,
    width: i32,
    height: i32,
    now_ms: f64,
    in_game_hud: u32,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_RENDER, |h| {
        vec![
            h.obj_arg(ui as usize),
            h.obj_arg(engine as usize),
            Value::U64(generation),
            Value::Int(width),
            Value::Int(height),
            Value::f64(now_ms),
            Value::U64(u64::from(in_game_hud)),
        ]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_RENDER, |h| {
        vec![
            h.obj_arg(ui as usize),
            h.obj_arg(engine as usize),
            Value::U64(generation),
            Value::Int(width),
            Value::Int(height),
            Value::f64(now_ms),
            Value::U64(u64::from(in_game_hud)),
        ]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_render_body(ui, engine, generation, width, height, now_ms, in_game_hud) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_ui_render`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_render_body(
    ui: *mut VigilRsUi,
    engine: *mut VigilRsEngine,
    generation: u64,
    width: i32,
    height: i32,
    now_ms: f64,
    in_game_hud: u32,
) -> i32 {
    // SAFETY: the caller's contract for `engine`.
    let eng = unsafe { engine.as_mut() }.filter(|e| !e.poisoned);
    let mut edits = Vec::new();
    // SAFETY: the caller's contract for `ui`.
    let status = unsafe {
        call_ui(ui, |u| {
            let e = eng.as_deref().map(|e| e.handle.engine());
            edits = u.app.render(&mut u.host, e, generation, width, height, now_ms, in_game_hud != 0);
            u.frames += 1;
            Ok(())
        })
    };
    if status != STATUS_OK || edits.is_empty() {
        return status;
    }
    // SAFETY: the caller's contract for `ui` (live, ours); read only for the injected fault.
    // Each injected fault is consumed only by its own place (an input in between must not clear it).
    let inject = unsafe { ui.as_mut() }.is_some_and(|u| {
        u.panic_next == 4 && {
            u.panic_next = 0;
            true
        }
    });
    if let Some(e) = eng {
        let applied = panic::catch_unwind(AssertUnwindSafe(|| {
            if inject {
                panic!("vigil_rs UI self-test panic while applying marks edits (expected)");
            }
            vigil_app::state::apply_edits(e.handle.engine_mut(), edits)
        }));
        if applied.is_err() {
            // The engine may be half-way through an edit: it is never used again (the host restarts it).
            e.poisoned = true;
            e.message = panic_text();
        }
    }
    STATUS_OK
}

/// Window input, in client pixels: `kind` 1 mouse move (`a`, `b`), 2 button (`a` button, `b` down,
/// `c`, `d` position), 3 wheel (`f` notches), 4 character (`a` code point), 5 key (`a` virtual key,
/// `b` down, `c` ctrl, `d` shift).
///
/// # Safety
/// `ui` as for [`vigil_rs_ui_free`] (live).
pub unsafe extern "C" fn vigil_rs_ui_input(
    ui: *mut VigilRsUi,
    kind: u32,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    f: f64,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_INPUT, |h| {
        vec![
            h.obj_arg(ui as usize),
            Value::U64(u64::from(kind)),
            Value::Int(a),
            Value::Int(b),
            Value::Int(c),
            Value::Int(d),
            Value::f64(f),
        ]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_INPUT, |h| {
        vec![
            h.obj_arg(ui as usize),
            Value::U64(u64::from(kind)),
            Value::Int(a),
            Value::Int(b),
            Value::Int(c),
            Value::Int(d),
            Value::f64(f),
        ]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_input_body(ui, kind, a, b, c, d, f) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_ui_input`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_input_body(ui: *mut VigilRsUi, kind: u32, a: i32, b: i32, c: i32, d: i32, f: f64) -> i32 {
    // SAFETY: the caller's contract for `ui`.
    unsafe {
        call_ui(ui, |u| {
            if u.panic_next == 2 {
                u.panic_next = 0;
                panic!("vigil_rs UI self-test panic in input (expected)");
            }
            match kind {
                1 => u.app.on_mouse_move(a, b),
                2 => u.app.on_mouse_button(a, b != 0, c, d),
                3 => u.app.on_mouse_wheel(f as f32),
                4 => u.app.on_char(a as u32),
                5 => u.app.on_key(a, b != 0, c != 0, d != 0),
                _ => return Err(format!("unknown input kind {kind}")),
            }
            Ok(())
        })
    }
}

/// A command (the C++ `App` interface): 1 open, 2 request close, 3 force close, 4 acknowledge
/// closed, 5 focus player (`s1` key), 6 open to (`s1` page, `s2` player key, `s3` tab, `s4`
/// section), 7 open search (`s1` query), 8 preview option (`s1`), 9 show activation, 10 notify (`s1`
/// title, `s2` body), 11 release graphics, 12 preview framebuffer (`s1` "1" or "0"), 13 records
/// folder (`s1`), 14 initialize (settings, records folder, version from the host), 15 the wall clock the
/// labels read (`s1` epoch ms, "0": the system clock; the preview harness, never the game).
///
/// # Safety
/// `ui` as for [`vigil_rs_ui_free`] (live); every range satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_ui_command(
    ui: *mut VigilRsUi,
    kind: u32,
    s1: VigilRsStr,
    s2: VigilRsStr,
    s3: VigilRsStr,
    s4: VigilRsStr,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_COMMAND, |h| {
        vec![h.obj_arg(ui as usize), Value::U64(u64::from(kind)), tv_str(&s1), tv_str(&s2), tv_str(&s3), tv_str(&s4)]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_COMMAND, |h| {
        vec![h.obj_arg(ui as usize), Value::U64(u64::from(kind)), tv_str(&s1), tv_str(&s2), tv_str(&s3), tv_str(&s4)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_command_body(ui, kind, s1, s2, s3, s4) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_ui_command`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_command_body(
    ui: *mut VigilRsUi,
    kind: u32,
    s1: VigilRsStr,
    s2: VigilRsStr,
    s3: VigilRsStr,
    s4: VigilRsStr,
) -> i32 {
    // SAFETY: the caller's contract for `ui` and the ranges.
    unsafe {
        call_ui(ui, |u| {
            if u.panic_next == 3 {
                u.panic_next = 0;
                panic!("vigil_rs UI self-test panic in a command (expected)");
            }
            // The ranges are read under the enclosing unsafe block (the caller's contract).
            let text = |s: &VigilRsStr| -> Result<String, String> {
                Ok(String::from_utf8_lossy(bytes(s, MAX_STRING, "argument")?).into_owned())
            };
            let raw = |s: &VigilRsStr| -> Result<Vec<u8>, String> { Ok(bytes(s, MAX_STRING, "argument")?.to_vec()) };
            match kind {
                1 => u.app.open(),
                2 => u.app.request_close(),
                3 => u.app.force_close(),
                4 => u.app.acknowledge_closed(),
                5 => u.app.focus_player(&raw(&s1)?),
                6 => u.app.open_to(&text(&s1)?, &raw(&s2)?, &text(&s3)?, &text(&s4)?),
                7 => u.app.open_search_with(&text(&s1)?),
                8 => u.app.preview_option(&text(&s1)?),
                9 => u.app.show_activation(),
                10 => u.app.notify(&text(&s1)?, &text(&s2)?),
                11 => u.app.release_graphics(),
                12 => u.app.set_preview_mode(text(&s1)? == "1"),
                13 => u.app.records.configure(&text(&s1)?),
                14 => u.app.initialize(&mut u.host),
                15 => vigil_app::common::set_epoch_override(text(&s1)?.parse::<f64>().map_err(|e| e.to_string())?),
                16 => vigil_app::common::set_fixed_tick_cost(text(&s1)? == "1"),
                17 => u.app.resume(),
                18 => {
                    u.app.marked = vigil_app::marked::decode(&raw(&s1)?).map_err(|_| "a bad record of the suspects")?
                }
                _ => return Err(format!("unknown command {kind}")),
            }
            Ok(())
        })
    }
}

/// The interface's state (open, close finished, text input active, cursor: 0 arrow, 1 hand, 2 text,
/// 3 resize; frames rendered). A poisoned interface reports closed and returns
/// [`STATUS_POISONED`].
///
/// # Safety
/// `ui` as for [`vigil_rs_ui_free`] (live); `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_ui_state(ui: *mut VigilRsUi, out: *mut VigilRsUiState) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_STATE, |h| vec![h.obj_arg(ui as usize)]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_ui_state(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_STATE, |h| vec![h.obj_arg(ui as usize)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_state_body(ui, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_ui_state(out, r)]);
    r
}

/// The body of [`vigil_rs_ui_state`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_state_body(ui: *mut VigilRsUi, out: *mut VigilRsUiState) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut st = VigilRsUiState::default();
    // SAFETY: the caller's contract for `ui`.
    let status = unsafe {
        call_ui(ui, |u| {
            st.frames = u.frames;
            st.open = u8::from(u.app.is_open());
            st.close_finished = u8::from(u.app.close_finished());
            st.text_input_active = u8::from(u.app.text_input_active());
            st.cursor = match u.app.cursor() {
                vigil_ui::widgets::Cursor::Arrow => 0,
                vigil_ui::widgets::Cursor::Hand => 1,
                vigil_ui::widgets::Cursor::IBeam => 2,
                vigil_ui::widgets::Cursor::Resize => 3,
            };
            Ok(())
        })
    };
    // SAFETY: `out` is non-null and writable.
    unsafe { out.write(st) };
    status
}

/// The test harness's probes (`vigil_app::App::trace`): `kind` 1 focus, 2 search results for `arg`,
/// 3 navigation state; the text goes out as a Rust-owned buffer ([`vigil_rs_buffer_free`]).
///
/// # Safety
/// `ui` as for [`vigil_rs_ui_free`] (live); `engine` as for [`vigil_rs_ui_render`]; `arg` satisfies the
/// range contract; `out` is non-null and valid for one write.
pub unsafe extern "C" fn vigil_rs_ui_trace(
    ui: *mut VigilRsUi,
    engine: *mut VigilRsEngine,
    kind: u32,
    arg: VigilRsStr,
    out: *mut VigilRsBuffer,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_TRACE, |h| {
        vec![h.obj_arg(ui as usize), h.obj_arg(engine as usize), Value::U64(u64::from(kind)), tv_str(&arg)]
    }) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_TRACE, |h| {
        vec![h.obj_arg(ui as usize), h.obj_arg(engine as usize), Value::U64(u64::from(kind)), tv_str(&arg)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_trace_body(ui, engine, kind, arg, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_ui_trace`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_trace_body(
    ui: *mut VigilRsUi,
    engine: *mut VigilRsEngine,
    kind: u32,
    arg: VigilRsStr,
    out: *mut VigilRsBuffer,
) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    // SAFETY: the caller's contract for `engine`.
    let eng = unsafe { engine.as_ref() }.filter(|e| !e.poisoned);
    let mut text = String::new();
    // SAFETY: the caller's contract for `ui` and `arg`.
    let status = unsafe {
        call_ui(ui, |u| {
            let a = String::from_utf8_lossy(bytes(&arg, MAX_STRING, "argument")?).into_owned();
            text = u.app.trace(&mut u.host, eng.map(|e| e.handle.engine()), kind, &a);
            Ok(())
        })
    };
    let buffer = if status == STATUS_OK {
        into_buffer(text.into_bytes())
    } else {
        VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }
    };
    // SAFETY: `out` is non-null and writable.
    unsafe { out.write(buffer) };
    status
}

/// Copies the last refusal or panic message (UTF-8, not NUL-terminated) into `buf` (at most `cap`
/// bytes) and returns its full length.
///
/// # Safety
/// `ui` is null or live; a non-null `buf` is writable for `cap` bytes.
pub unsafe extern "C" fn vigil_rs_ui_message(ui: *const VigilRsUi, buf: *mut u8, cap: usize) -> usize {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::UI_MESSAGE, |h| vec![h.obj_arg(ui as usize), Value::U64(cap as u64)])
    {
        // SAFETY: the export's contract for `buf` and `cap`.
        return unsafe { rp_msg(buf, cap, &ins) };
    }
    record::begin_with(tag::ABI, ops::UI_MESSAGE, |h| vec![h.obj_arg(ui as usize), Value::U64(cap as u64)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_message_body(ui, buf, cap) };
    record::end_with(tag::ABI, |_| vec![Value::U64(r as u64), tv_msg(buf, r, cap)]);
    r
}

/// The body of [`vigil_rs_ui_message`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_message_body(ui: *const VigilRsUi, buf: *mut u8, cap: usize) -> usize {
    // SAFETY: the caller's contract for `ui` (read only).
    let Some(u) = (unsafe { ui.as_ref() }) else { return 0 };
    let n = u.message.len().min(cap);
    if n > 0 && !buf.is_null() {
        // SAFETY: `buf` is writable for `cap >= n` bytes and cannot overlap the handle's vector.
        unsafe { std::ptr::copy_nonoverlapping(u.message.as_ptr(), buf, n) };
    }
    u.message.len()
}

/// Test entry (the take-over tests): `1` the next menu frame panics after GL `begin` (the GL state
/// is restored); `2` the next input, `3` the next command panics (the interface is poisoned); `4`
/// applying the next frame's marks edits panics (the engine is poisoned, not the interface). Never
/// called by the DLL.
///
/// # Safety
/// `ui` is null or live.
pub unsafe extern "C" fn vigil_rs_ui_selftest_panic(ui: *mut VigilRsUi, place: u32) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::UI_SELFTEST_PANIC, |h| {
        vec![h.obj_arg(ui as usize), Value::U64(u64::from(place))]
    }) {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::UI_SELFTEST_PANIC, |h| {
        vec![h.obj_arg(ui as usize), Value::U64(u64::from(place))]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_ui_selftest_panic_body(ui, place) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_ui_selftest_panic`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_ui_selftest_panic_body(ui: *mut VigilRsUi, place: u32) -> i32 {
    // SAFETY: the caller's contract for `ui`.
    let Some(u) = (unsafe { ui.as_mut() }) else { return STATUS_REFUSED };
    if u.poisoned {
        return STATUS_POISONED;
    }
    match place {
        1 => u.app.test_panic_in_frame = true,
        2..=4 => u.panic_next = place,
        _ => return STATUS_REFUSED,
    }
    STATUS_OK
}

// ── ABI 6: the world highlight's colors (RUST_PLAN.md P7C-1) ────────────────────────────────────

/// 0xRRGGBB of a color's channels, each rounded from 0..1 (the C++ runtime's `rgbOf` until ABI 5).
pub fn rgb_of(c: &vigil_ui::gfx::Color) -> u32 {
    let ch = |v: f32| ((v * 255.0 + 0.5) as i32) as u32 & 0xFF;
    (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
}

/// The severity color of `confidence` and the verdict color of the interface's theme (the library's
/// theme state, kept current by the interface's frames), each 0xRRGGBB. No handle; any thread.
///
/// # Safety
/// `severity_rgb` and `verdict_rgb` are null or valid for one `u32` write each.
pub unsafe extern "C" fn vigil_rs_theme_highlight(
    confidence: f32,
    severity_rgb: *mut u32,
    verdict_rgb: *mut u32,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::THEME_HIGHLIGHT, |_| vec![Value::f32(confidence)]) {
        // SAFETY: the export's contract for the outputs.
        unsafe {
            rp_put(severity_rgb, ins.get(1).map(|v| v.as_u64() as u32));
            rp_put(verdict_rgb, ins.get(2).map(|v| v.as_u64() as u32));
        }
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::THEME_HIGHLIGHT, |_| vec![Value::f32(confidence)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_theme_highlight_body(confidence, severity_rgb, verdict_rgb) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_u32(severity_rgb, r), tv_u32(verdict_rgb, r)]);
    r
}

/// The body of [`vigil_rs_theme_highlight`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_theme_highlight_body(confidence: f32, severity_rgb: *mut u32, verdict_rgb: *mut u32) -> i32 {
    if severity_rgb.is_null() || verdict_rgb.is_null() || !confidence.is_finite() {
        return STATUS_REFUSED;
    }
    let Ok((s, v)) = panic::catch_unwind(|| {
        let t = vigil_ui::theme::theme();
        (rgb_of(&t.severity(confidence)), rgb_of(&t.verdict))
    }) else {
        return STATUS_PANICKED;
    };
    // SAFETY: both pointers are non-null (checked above) and valid for one write (the caller's contract).
    unsafe {
        severity_rgb.write(s);
        verdict_rgb.write(v);
    }
    STATUS_OK
}

// ── ABI 7: the runtime's queries of the engine (RUST_PLAN.md P7D, P7D_PLAN.md §3.1) ──────────────

/// One of the runtime's queries (`QUERY_STATE`, `QUERY_ALERTS` after sequence `arg`, `QUERY_PLAYERS`;
/// [`crate::handle`] documents the records) in a buffer the caller releases with
/// [`vigil_rs_buffer_free`]. An unknown kind is refused. Inside the handle's guard: a panic poisons the
/// engine, as in any other call.
///
/// # Safety
/// `handle` is null or live; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_engine_query(
    handle: *mut VigilRsEngine,
    kind: u32,
    arg: u64,
    out: *mut VigilRsBuffer,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_QUERY, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), Value::U64(arg)]
    }) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_QUERY, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), Value::U64(arg)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_query_body(handle, kind, arg, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_engine_query`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_query_body(handle: *mut VigilRsEngine, kind: u32, arg: u64, out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut bytes = Vec::new();
    // SAFETY: the caller's contract for `handle`.
    let status = unsafe {
        call(handle, |h| {
            bytes = h.query(kind, arg).ok_or_else(|| format!("unknown query kind {kind}"))?;
            Ok(())
        })
    };
    let buffer =
        if status == STATUS_OK { into_buffer(bytes) } else { VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 } };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

/// The engine's declaration as this build makes it: the `vigil-engine-schema` document (the bytes of
/// the C++ `schemaToJson(…, 2)`) and the warning predicate of each parameter. A fixed fact of the build,
/// made once.
fn declaration() -> &'static (Vec<u8>, Vec<Option<vigil_detection::config::WarnFn>>) {
    static DECLARATION: std::sync::OnceLock<(Vec<u8>, Vec<Option<vigil_detection::config::WarnFn>>)> =
        std::sync::OnceLock::new();
    DECLARATION.get_or_init(|| {
        let e = vigil_detection::engine::Engine::new();
        (e.schema().to_json(), e.warn_predicates().to_vec())
    })
}

/// The engine's declaration (the `vigil-engine-schema` document) in a buffer the caller releases with
/// [`vigil_rs_buffer_free`]. No handle; any thread.
///
/// # Safety
/// `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_schema_document(out: *mut VigilRsBuffer) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::SCHEMA_DOCUMENT, |_| vec![]) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::SCHEMA_DOCUMENT, |_| vec![]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_schema_document_body(out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_schema_document`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_schema_document_body(out: *mut VigilRsBuffer) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    let (status, buffer) = match panic::catch_unwind(|| declaration().0.clone()) {
        Ok(doc) => (STATUS_OK, into_buffer(doc)),
        Err(_) => (STATUS_PANICKED, VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 }),
    };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

/// Whether parameter `index`'s warning shows at `value` (`*shows` 1 or 0): its predicate, as the
/// settings registry calls it. Refused (nothing written) for an index without a predicate or a null
/// `shows`. No handle; any thread.
///
/// # Safety
/// `shows` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_schema_warns(index: u32, value: f64, shows: *mut u8) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::SCHEMA_WARNS, |_| vec![Value::U64(u64::from(index)), Value::f64(value)])
    {
        // SAFETY: the export's contract for `shows`.
        unsafe { rp_put(shows, ins.get(1).map(|v| v.as_u64() as u8)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::SCHEMA_WARNS, |_| vec![Value::U64(u64::from(index)), Value::f64(value)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_schema_warns_body(index, value, shows) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_u8(shows, r)]);
    r
}

/// The body of [`vigil_rs_schema_warns`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_schema_warns_body(index: u32, value: f64, shows: *mut u8) -> i32 {
    if shows.is_null() {
        return STATUS_REFUSED;
    }
    install_hook();
    let answer = panic::catch_unwind(|| {
        let preds = &declaration().1;
        preds.get(index as usize).copied().flatten().map(|f| f(vigil_detection::config::ParamView { value }))
    });
    match answer {
        Ok(Some(v)) => {
            // SAFETY: `shows` is non-null (checked above) and valid for one write (the caller's contract).
            unsafe { shows.write(u8::from(v)) };
            STATUS_OK
        }
        Ok(None) => STATUS_REFUSED,
        Err(_) => STATUS_PANICKED,
    }
}

// ── ABI 8: the offline host harness without the C++ engine model (P7D_COMPLETION_PLAN.md §3.1) ───

/// One of the user's marks edits (the record of `crate::handle::decode_edit`), applied by the
/// interface's own code (`vigil_app::state::apply_edits`) and saved as any change is. A malformed record
/// is refused (the marks are unchanged).
///
/// # Safety
/// `handle` is null or live; `edit` satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_engine_edit_marks(handle: *mut VigilRsEngine, edit: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_EDIT_MARKS, |h| vec![h.obj_arg(handle as usize), tv_str(&edit)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_EDIT_MARKS, |h| vec![h.obj_arg(handle as usize), tv_str(&edit)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_edit_marks_body(handle, edit) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_edit_marks`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_edit_marks_body(handle: *mut VigilRsEngine, edit: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `edit`.
    unsafe {
        call(handle, |h| {
            let record = bytes(&edit, MAX_STRING, "marks edit")?;
            h.edit_marks(record)
        })
    }
}

/// The bodies of the next frame's players (the record of `vigil_detection::body::encode`), from a game newer than 1.8.9. A malformed
/// record is refused (the next frame's players are then as everyone was in 1.8.9).
///
/// # Safety
/// `handle` is null or live; `bodies` satisfies the range contract.
pub unsafe extern "C" fn vigil_rs_engine_bodies(handle: *mut VigilRsEngine, bodies: VigilRsStr) -> i32 {
    if let Some(ins) =
        record::replayed(tag::ABI, ops::ENGINE_BODIES, |h| vec![h.obj_arg(handle as usize), tv_str(&bodies)])
    {
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_BODIES, |h| vec![h.obj_arg(handle as usize), tv_str(&bodies)]);
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_bodies_body(handle, bodies) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r)]);
    r
}

/// The body of [`vigil_rs_engine_bodies`] (the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_bodies_body(handle: *mut VigilRsEngine, bodies: VigilRsStr) -> i32 {
    // SAFETY: the caller's contract for `handle` and `bodies`.
    unsafe {
        call(handle, |h| {
            let record = bytes(&bodies, MAX_STRING, "bodies")?;
            h.set_bodies(record)
        })
    }
}

/// A parity readout of the engine (`crate::handle::PARITY_SUMMARY`: the summary line of a run named
/// `arg`; `PARITY_RECORDS`: the records' profiles and history fields; `PARITY_ENGINE`: the dump's first
/// line, the engine's flags) in a buffer the caller releases
/// with [`vigil_rs_buffer_free`]. An unknown kind is refused. Never called by the DLL (host_parity.py).
///
/// # Safety
/// `handle` is null or live; `arg` satisfies the range contract; `out` is null or valid for one write.
pub unsafe extern "C" fn vigil_rs_engine_parity(
    handle: *mut VigilRsEngine,
    kind: u32,
    arg: VigilRsStr,
    out: *mut VigilRsBuffer,
) -> i32 {
    if let Some(ins) = record::replayed(tag::ABI, ops::ENGINE_PARITY, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), tv_str(&arg)]
    }) {
        // SAFETY: the export's contract for `out`.
        unsafe { rp_buf(out, ins.get(1)) };
        return rp_i32(&ins);
    }
    record::begin_with(tag::ABI, ops::ENGINE_PARITY, |h| {
        vec![h.obj_arg(handle as usize), Value::U64(u64::from(kind)), tv_str(&arg)]
    });
    // SAFETY: the caller's contract, passed on unchanged.
    let r = unsafe { vigil_rs_engine_parity_body(handle, kind, arg, out) };
    record::end_with(tag::ABI, |_| vec![Value::Int(r), tv_buf(out, r)]);
    r
}

/// The body of [`vigil_rs_engine_parity`] (unchanged since ABI 8; the export records it on the tape).
///
/// # Safety
/// As for the export.
unsafe fn vigil_rs_engine_parity_body(
    handle: *mut VigilRsEngine,
    kind: u32,
    arg: VigilRsStr,
    out: *mut VigilRsBuffer,
) -> i32 {
    if out.is_null() {
        return STATUS_REFUSED;
    }
    let mut out_bytes = Vec::new();
    // SAFETY: the caller's contract for `handle` and `arg`.
    let status = unsafe {
        call(handle, |h| {
            let a = bytes(&arg, MAX_STRING, "parity argument")?;
            out_bytes = h.parity(kind, a).ok_or_else(|| format!("unknown parity kind {kind}"))?;
            Ok(())
        })
    };
    let buffer =
        if status == STATUS_OK { into_buffer(out_bytes) } else { VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 } };
    // SAFETY: `out` is non-null and writable (the caller's contract).
    unsafe { out.write(buffer) };
    status
}

// ── The tape (P9_PLAN.md §4.2) ───────────────────────────────────────────────────────────────────
//
// While a recording runs, every export above records its arguments (the runtime's outputs) and its
// result and out-values (the runtime's inputs) on the `abi` channel, and the host bridges record the
// components' callbacks on the `callback` channel. With no recording, each record is one relaxed load.
// These helpers turn the boundary's raw values into tape values. They are called only by the exports, with
// the exports' own arguments: they read only what each export's contract already makes readable (the
// `# Safety` lines below), and never fail.

/// A caller's byte range (its length alone when it is unreadable or over the document bound).
///
/// Contract (the callers are the exports, which pass their own arguments):
/// The range contract of [`VigilRsStr`].
fn tv_str(s: &VigilRsStr) -> Value {
    if s.len == 0 {
        return Value::Bytes(Vec::new());
    }
    if s.ptr.is_null() || s.len > MAX_DOCUMENT {
        return Value::U64(s.len as u64);
    }
    // SAFETY: the range contract: `ptr` is readable for `len` bytes.
    Value::Bytes(unsafe { std::slice::from_raw_parts(s.ptr, s.len) }.to_vec())
}

/// A caller's UTF-16 range, as little-endian bytes.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// The range contract of [`VigilRsWStr`].
fn tv_wstr(s: &VigilRsWStr) -> Value {
    if s.len == 0 {
        return Value::Bytes(Vec::new());
    }
    if s.ptr.is_null() || s.len > MAX_PATH_UNITS {
        return Value::U64(s.len as u64);
    }
    // SAFETY: the range contract: `ptr` is readable for `len` units.
    let units = unsafe { std::slice::from_raw_parts(s.ptr, s.len) };
    Value::Bytes(units.iter().flat_map(|u| u.to_le_bytes()).collect())
}

/// The buffer an export handed out (after it returned `status`).
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `out` is null or the export's `out` argument.
fn tv_buf(out: *const VigilRsBuffer, status: i32) -> Value {
    if out.is_null() || status != STATUS_OK {
        return Value::Void;
    }
    // SAFETY: the export wrote `*out`; a non-empty buffer is readable for `len` bytes.
    let b = unsafe { &*out };
    if b.ptr.is_null() || b.len == 0 {
        return Value::Bytes(Vec::new());
    }
    // SAFETY: as above.
    Value::Bytes(unsafe { std::slice::from_raw_parts(b.ptr, b.len) }.to_vec())
}

/// A scalar out-value (after the export returned `status`).
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `out` is null or the export's `out` argument.
fn tv_u64(out: *const u64, status: i32) -> Value {
    // SAFETY: the export's `out` argument, written when it succeeded.
    if out.is_null() || status != STATUS_OK { Value::Void } else { Value::U64(unsafe { out.read() }) }
}

/// Contract (the callers are the exports, which pass their own arguments):
/// As [`tv_u64`].
fn tv_u32(out: *const u32, status: i32) -> Value {
    // SAFETY: as for tv_u64.
    if out.is_null() || status != STATUS_OK { Value::Void } else { Value::U64(u64::from(unsafe { out.read() })) }
}

/// Contract (the callers are the exports, which pass their own arguments):
/// As [`tv_u64`].
fn tv_u8(out: *const u8, status: i32) -> Value {
    // SAFETY: as for tv_u64.
    if out.is_null() || status != STATUS_OK { Value::Void } else { Value::U64(u64::from(unsafe { out.read() })) }
}

/// The message an export copied into `buf` (`n` its full length, at most `cap` bytes written).
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `buf` is null or writable for `cap` bytes (the export's contract), and the export wrote `min(n, cap)`.
fn tv_msg(buf: *const u8, n: usize, cap: usize) -> Value {
    let n = n.min(cap);
    if buf.is_null() || n == 0 {
        return Value::Bytes(Vec::new());
    }
    // SAFETY: the export wrote these bytes.
    Value::Bytes(unsafe { std::slice::from_raw_parts(buf, n) }.to_vec())
}

/// A handle an export made (`*out`), as a new tape identity.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `out` is null or the export's `out` argument, which it wrote.
fn tv_handle_out<T>(h: &mut Handles, out: *const *mut T) -> Value {
    if out.is_null() {
        return Value::Void;
    }
    // SAFETY: as above.
    h.obj_ret(unsafe { out.read() } as usize)
}

/// A frame as the engine receives it (the decoded `WorldFrame`, its `Debug` text: exact for every
/// field, floating point values included), or why it was refused.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `frame` is null or valid (the export's contract).
fn tv_frame(frame: *const VigilRsFrame) -> Value {
    if frame.is_null() {
        return Value::Void;
    }
    // SAFETY: the export's contract.
    match unsafe { world_frame(&*frame) } {
        Ok(f) => Value::Bytes(format!("{f:?}").into_bytes()),
        Err(e) => Value::Bytes(format!("refused: {e}").into_bytes()),
    }
}

/// The interface's state as the export wrote it.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `out` is null or the export's `out` argument.
fn tv_ui_state(out: *const VigilRsUiState, status: i32) -> Value {
    if out.is_null() || status != STATUS_OK {
        return Value::Void;
    }
    // SAFETY: the export wrote `*out`.
    let s = unsafe { out.read() };
    let mut b = s.frames.to_le_bytes().to_vec();
    b.extend_from_slice(&[s.open, s.close_finished, s.text_input_active, s.cursor]);
    Value::Bytes(b)
}

/// Which callbacks the identity host gives, and its pause.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `host` is null or valid (the export's contract).
fn tv_identity_host(host: *const VigilRsIdentityHost) -> Value {
    // SAFETY: as above.
    let Some(x) = (unsafe { host.as_ref() }) else { return Value::Void };
    let flags = u64::from(x.config.is_some())
        | u64::from(x.fetch.is_some()) << 1
        | u64::from(x.log.is_some()) << 2
        | u64::from(x.tap.is_some()) << 3
        | u64::from(x.clock.is_some()) << 4;
    Value::U64(flags | u64::from(x.pause_ms) << 8)
}

/// Which callbacks the interface host gives, and the fonts' sizes.
///
/// Contract (the callers are the exports, which pass their own arguments):
/// `host` is null or valid (the export's contract).
fn tv_ui_host(host: *const VigilRsUiHost) -> Value {
    // SAFETY: as above.
    let Some(x) = (unsafe { host.as_ref() }) else { return Value::Void };
    let mut b = vec![u8::from(x.query.is_some()), u8::from(x.action.is_some())];
    for f in &x.fonts {
        b.extend_from_slice(&(f.len as u64).to_le_bytes());
    }
    Value::Bytes(b)
}

/// The identity settings, the Bordic key masked (its length kept).
/// The identity settings as the tape keeps them (the Bordic key by its length).
pub fn tv_config(c: &Config) -> Vec<Value> {
    vec![
        Value::Bool(c.skin_denick),
        Value::Bool(c.auto_lookup),
        Value::Bool(c.number_denick),
        Value::U64(c.bordic_key.len() as u64),
        Value::Bool(c.announce),
    ]
}

//! The tape recorder: one per process, shared by every channel and both runtimes.
//! JNI calls reach it through the recording proxy (`sys::proxy`), the components' C ABI calls from
//! in the runtime's `parts`, everything else through the runtimes' taps. It makes no JNI call of its own.
//!
//! Off unless started (`diagnostics.recordTape`, read at DLL load); the check on every call is one
//! relaxed atomic load. A recording stops at its cap (10 minutes or 256 MB): a `Mark TRUNCATED` record is
//! written and the game continues.

use crate::session::Exchange;
use crate::tape::{self, Record, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub const DEFAULT_MAX_BYTES: u64 = 256 * 1024 * 1024;
pub const DEFAULT_MAX_MS: u64 = 10 * 60 * 1000;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Whether what is typed goes into a text field: the tape does not say which keys.
static TYPING: AtomicBool = AtomicBool::new(false);
static RECORDS: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The data folder (`<data>\tapes\<tape>`'s grandparent, or the replay's): a `file` call's path under it is
/// kept as `<data>\...`, so a tape names no user folder and replays in any folder.
static DATA_ROOT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Sets the data folder file paths are kept relative to (a recording sets it from its own path).
pub fn set_data_root(dir: &Path) {
    let mut root = dir.to_string_lossy().into_owned().into_bytes();
    while root.last().is_some_and(|&c| c == b'\\' || c == b'/') {
        root.pop();
    }
    *DATA_ROOT.lock().unwrap_or_else(|e| e.into_inner()) = root;
}

/// `text` as the tape keeps it: every occurrence of the data folder (followed by a separator or the end)
/// written `<data>` (ASCII case and the separator ignored in the comparison). A tape has Windows' separators, on every system.
pub fn data_relative(text: &[u8]) -> Vec<u8> {
    let root = DATA_ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let units: Vec<u16> = text.iter().map(|&b| u16::from(b)).collect();
    let root: Vec<u16> = root.iter().map(|&b| u16::from(b)).collect();
    match substitute(&units, &root) {
        Some(out) => out.into_iter().map(|u| u as u8).collect(),
        None => text.to_vec(),
    }
}

/// [`data_relative`] for UTF-16LE text (the engine's paths): `<data>` in UTF-16LE.
pub fn data_relative_wide(text: &[u8]) -> Vec<u8> {
    let root = DATA_ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if text.len() % 2 != 0 {
        return text.to_vec();
    }
    let units: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let root: Vec<u16> = String::from_utf8_lossy(&root).encode_utf16().collect();
    match substitute(&units, &root) {
        Some(out) => out.into_iter().flat_map(u16::to_le_bytes).collect(),
        None => text.to_vec(),
    }
}

/// Every occurrence of `root` in `units` (followed by a separator or the end) replaced by `<data>`;
/// None when there is none.
fn substitute(units: &[u16], root: &[u16]) -> Option<Vec<u16>> {
    let sep = |c: u16| c == u16::from(b'\\') || c == u16::from(b'/');
    let lower = |c: u16| if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) { c + 32 } else { c };
    let same = |a: u16, b: u16| lower(a) == lower(b) || (sep(a) && sep(b));
    let n = root.len();
    if n == 0 || units.len() < n {
        return None;
    }
    let mut out = Vec::with_capacity(units.len());
    let mut found = false;
    let mut i = 0;
    while i < units.len() {
        let here = i + n <= units.len()
            && units[i..i + n].iter().zip(root.iter()).all(|(&a, &b)| same(a, b))
            && (i + n == units.len() || sep(units[i + n]));
        if here {
            out.extend(b"<data>".iter().map(|&b| u16::from(b)));
            found = true;
            i += n;
            // The path within the folder: its names are Vigil's own, without spaces.
            while cfg!(not(windows)) && i < units.len() && !matches!(units[i], 0..=0x20 | 0x22) {
                out.push(if sep(units[i]) { u16::from(b'\\') } else { units[i] });
                i += 1;
            }
        } else {
            out.push(units[i]);
            i += 1;
        }
    }
    found.then_some(out)
}

/// `text` with every pointer printed as 16 hex digits (`%p`, `{:016X}`) that `name` knows as a JNI reference replaced by its
/// tape identity `@N`. Reference addresses are the environment's (a real global reference in the game, a handle in a replay);
/// the identity is the tape's.
pub fn pointer_names(text: &[u8], name: impl Fn(u64) -> Option<u64>) -> Vec<u8> {
    let hex = |b: u8| b.is_ascii_digit() || (b'A'..=b'F').contains(&b) || (b'a'..=b'f').contains(&b);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let mut j = i;
        while j < text.len() && hex(text[j]) {
            j += 1;
        }
        let bounded = i == 0 || !text[i - 1].is_ascii_alphanumeric();
        if j - i == 16 && bounded && (j == text.len() || !text[j].is_ascii_alphanumeric()) {
            let v = std::str::from_utf8(&text[i..j]).ok().and_then(|h| u64::from_str_radix(h, 16).ok());
            if let Some(id) = v.and_then(&name) {
                out.extend_from_slice(format!("@{id}").as_bytes());
                i = j;
                continue;
            }
        }
        if j > i {
            out.extend_from_slice(&text[i..j]);
            i = j;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// A log line's references named ([`pointer_names`]) by `name`.
fn log_pointers(tag_: u8, mut values: Vec<Value>, name: impl Fn(u64) -> Option<u64>) -> Vec<Value> {
    if tag_ == tape::tag::LOG {
        for v in values.iter_mut() {
            if let Value::Bytes(t) = v {
                *t = pointer_names(t, &name);
            }
        }
    }
    values
}

/// A call's outputs with the data folder made [`data_relative`]: a `file` call's path, a `log` line's
/// text (lines name files in the data folder) and an ABI call's strings (narrow and UTF-16).
fn file_values(tag_: u8, mut values: Vec<Value>) -> Vec<Value> {
    if tag_ == tape::tag::FILE {
        if let Some(Value::Bytes(p)) = values.first_mut() {
            *p = data_relative(p);
        }
    } else if tag_ == tape::tag::LOG || tag_ == tape::tag::ABI {
        // ABI calls carry the engine's paths (UTF-16) and the host's (UTF-8).
        for v in values.iter_mut() {
            if let Value::Bytes(t) = v {
                *t = data_relative(t);
                if tag_ == tape::tag::ABI {
                    *t = data_relative_wide(t);
                }
            }
        }
    }
    values
}

/// A callback's answer as the tape keeps it: the data folder made [`data_relative`], also inside an answer
/// framed as length-prefixed (u32 LE) strings, whose lengths are rewritten.
pub fn answer_values(tag_: u8, mut values: Vec<Value>) -> Vec<Value> {
    if tag_ != tape::tag::CALLBACK {
        return values;
    }
    for v in values.iter_mut() {
        if let Value::Bytes(b) = v {
            *b = match frames(b) {
                Some(items) => items
                    .into_iter()
                    .flat_map(|t| {
                        let t = data_relative(t);
                        let mut f = (t.len() as u32).to_le_bytes().to_vec();
                        f.extend_from_slice(&t);
                        f
                    })
                    .collect(),
                None => data_relative(b),
            };
        }
    }
    values
}

/// `b` as a whole sequence of length-prefixed (u32 LE) strings.
fn frames(b: &[u8]) -> Option<Vec<&[u8]>> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let n = u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        items.push(b.get(i + 4..i + 4 + n)?);
        i += 4 + n;
    }
    (!items.is_empty()).then_some(items)
}

thread_local! {
    static THREAD: Cell<u8> = const { Cell::new(tape::thread::OTHER) };
    static REPLAY: RefCell<Option<Rc<dyn Exchange>>> = const { RefCell::new(None) };
}

/// Strict replay (`vigil-runtime-harness replay`): while set on this thread, every outward call made
/// through [`exchange`] is answered by `ex` (the tape) instead of the live environment.
pub fn set_replay(ex: Option<Rc<dyn Exchange>>) {
    REPLAY.with(|r| *r.borrow_mut() = ex);
}

/// Replaying on this thread: the tape's exchange (the replay environment's JNI answers through it).
pub fn replay_exchange() -> Option<Rc<dyn Exchange>> {
    REPLAY.with(|r| r.borrow().clone())
}

/// Whether this thread replays a tape.
pub fn replaying() -> bool {
    REPLAY.with(|r| r.borrow().is_some())
}

/// Replaying on this thread: the tape's answer to an outward call whose outputs `outs` builds (handles
/// by their replay identity). `None` when not replaying (and `outs` is not run).
pub fn replayed(tag: u8, op: u16, outs: impl FnOnce(&mut Handles) -> Vec<Value>) -> Option<Vec<Value>> {
    replayed_answering(tag, op, outs, &mut |_, _| None)
}

/// [`replayed`] of a call during which `answers` answers the tape's callbacks.
pub fn replayed_answering(
    tag: u8,
    op: u16,
    outs: impl FnOnce(&mut Handles) -> Vec<Value>,
    answers: crate::session::Answers<'_>,
) -> Option<Vec<Value>> {
    let ex = REPLAY.with(|r| r.borrow().clone())?;
    let mut h = Handles { replay: true, ..Handles::default() };
    let outs = log_pointers(tag, file_values(tag, outs(&mut h)), crate::replay::issued);
    // The exports cannot unwind (extern "C"): a difference found here stops the replay at the runtime's
    // next outward call instead (the session refuses every call after its first difference), and the
    // export answers its defaults meanwhile.
    Some(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ex.call_answering(tag, op, outs, answers)))
            .unwrap_or_default(),
    )
}

/// One outward call: `outs` are the runtime's outputs, `live` the environment's answer. Replaying, the
/// tape answers (and `live` is not run); otherwise `live` runs, recorded while a recording runs.
pub fn exchange(tag: u8, op: u16, outs: Vec<Value>, live: impl FnOnce() -> Vec<Value>) -> Vec<Value> {
    if let Some(ex) = REPLAY.with(|r| r.borrow().clone()) {
        return ex.call(tag, op, log_pointers(tag, file_values(tag, outs), crate::replay::issued));
    }
    if !active() {
        return live();
    }
    begin(tag, op, outs);
    let ins = live();
    end(tag, ins.clone());
    ins
}

/// Names the calling thread for the tape (the bootstrap thread and the client thread's entries).
pub fn set_thread(thread: u8) {
    THREAD.with(|t| t.set(thread));
}

pub fn current_thread() -> u8 {
    THREAD.with(|t| t.get())
}

/// Whether a recording runs.
#[inline]
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Records written since the recording started.
pub fn records() -> u64 {
    RECORDS.load(Ordering::Relaxed)
}

/// What the recorder knows of handles: their tape identities and methods' signatures.
#[derive(Debug, Default)]
pub struct Handles {
    objs: HashMap<usize, u64>,
    next_obj: u64,
    mids: HashMap<usize, u64>,
    fids: HashMap<usize, u64>,
    next_member: u64,
    sigs: HashMap<usize, (Vec<u8>, u8)>,
    /// Strict replay: a handle is its own identity (`replay::id_of`), as the replay environment made it.
    replay: bool,
}

impl Handles {
    /// An object reference passed in: its identity (one is assigned to a reference never seen).
    pub fn obj_arg(&mut self, ptr: usize) -> Value {
        if ptr == 0 {
            return Value::Obj(0);
        }
        if self.replay {
            return Value::Obj(crate::replay::id_of(crate::jni::Obj(ptr)));
        }
        if let Some(&id) = self.objs.get(&ptr) {
            return Value::Obj(id);
        }
        self.obj_ret(ptr)
    }
    /// An object reference returned: always a new identity (addresses are reused after a delete).
    pub fn obj_ret(&mut self, ptr: usize) -> Value {
        if self.replay {
            return Value::Obj(crate::replay::id_of(crate::jni::Obj(ptr)));
        }
        if ptr == 0 {
            return Value::Obj(0);
        }
        self.next_obj += 1;
        self.objs.insert(ptr, self.next_obj);
        Value::Obj(self.next_obj)
    }
    pub fn mid(&mut self, ptr: usize) -> Value {
        if ptr == 0 {
            return Value::Mid(0);
        }
        let next = &mut self.next_member;
        Value::Mid(*self.mids.entry(ptr).or_insert_with(|| {
            *next += 1;
            *next
        }))
    }
    pub fn fid(&mut self, ptr: usize) -> Value {
        if ptr == 0 {
            return Value::Fid(0);
        }
        let next = &mut self.next_member;
        Value::Fid(*self.fids.entry(ptr).or_insert_with(|| {
            *next += 1;
            *next
        }))
    }
    pub fn note_signature(&mut self, mid: usize, sig: &[u8]) {
        if mid != 0
            && let Some(parsed) = crate::jni::parse_signature(sig)
        {
            self.sigs.insert(mid, parsed);
        }
    }
    pub fn signature(&self, mid: usize) -> Option<&(Vec<u8>, u8)> {
        self.sigs.get(&mid)
    }
}

#[derive(Debug)]
struct State {
    out: BufWriter<File>,
    path: PathBuf,
    bytes: u64,
    started: Instant,
    max_bytes: u64,
    max_ms: u64,
    handles: Handles,
    buf: Vec<u8>,
    stop_reason: String,
    last_flush: Instant,
}

/// Starts a recording at `path` (the header is JSON text). Fails if one runs or the file cannot be made.
pub fn start(path: &Path, header_json: &str, max_bytes: u64, max_ms: u64) -> std::io::Result<()> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return Err(std::io::Error::other("a recording already runs"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        if let Some(data) = dir.parent() {
            set_data_root(data);
        }
    }
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    let head = tape::encode_header(header_json);
    out.write_all(&head)?;
    *guard = Some(State {
        out,
        path: path.to_path_buf(),
        bytes: head.len() as u64,
        started: Instant::now(),
        max_bytes,
        max_ms,
        handles: Handles::default(),
        buf: Vec::with_capacity(256),
        stop_reason: String::new(),
        last_flush: Instant::now(),
    });
    RECORDS.store(0, Ordering::Relaxed);
    ACTIVE.store(true, Ordering::Release);
    Ok(())
}

/// Stops the recording (flushes and closes the file). Returns its path and why it stopped.
pub fn stop(reason: &str) -> Option<(PathBuf, String)> {
    ACTIVE.store(false, Ordering::Release);
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = guard.take()?;
    if st.stop_reason.is_empty() {
        // The closing mark (tape::mark::STOPPED): the tape is complete.
        st.buf.clear();
        Record {
            begin: true,
            thread: current_thread(),
            tag: tape::tag::MARK,
            op: tape::mark::STOPPED,
            values: vec![Value::str(reason)],
        }
        .encode(&mut st.buf);
        let _ = st.out.write_all(&st.buf);
    }
    let _ = st.out.flush();
    if st.stop_reason.is_empty() {
        st.stop_reason = reason.to_string();
    }
    Some((st.path, st.stop_reason))
}

/// The path of the recording that runs, and its size so far.
pub fn status() -> Option<(PathBuf, u64)> {
    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|s| (s.path.clone(), s.bytes))
}

fn write(st: &mut State, rec: &Record) {
    st.buf.clear();
    rec.encode(&mut st.buf);
    if st.out.write_all(&st.buf).is_err() {
        st.stop_reason = "the tape could not be written".into();
        ACTIVE.store(false, Ordering::Release);
        return;
    }
    st.bytes += st.buf.len() as u64;
    RECORDS.fetch_add(1, Ordering::Relaxed);
    // At most a second of records is lost when the game ends (it ends without stopping the recording: G4).
    if st.last_flush.elapsed().as_millis() >= 1000 {
        let _ = st.out.flush();
        st.last_flush = Instant::now();
    }
    let over_size = st.bytes >= st.max_bytes;
    let over_time = st.started.elapsed().as_millis() as u64 >= st.max_ms;
    if over_size || over_time {
        st.stop_reason = if over_size { "reached its size cap".into() } else { "reached its time cap".into() };
        st.buf.clear();
        Record {
            begin: true,
            thread: rec.thread,
            tag: tape::tag::MARK,
            op: tape::mark::TRUNCATED,
            values: vec![Value::str(&st.stop_reason)],
        }
        .encode(&mut st.buf);
        let _ = st.out.write_all(&st.buf);
        let _ = st.out.flush();
        ACTIVE.store(false, Ordering::Release);
    }
}

/// While a text field takes the keyboard, the tape says that something was typed, and not what: a key, a name, a search.
pub fn hide_typing(on: bool) {
    TYPING.store(on, Ordering::Relaxed);
}

/// A window message or an input to the interface with every letter, digit and sign as an "x". The keys that write nothing stay.
fn typed_values(tag_: u8, op: u16, mut values: Vec<Value>) -> Vec<Value> {
    const X: u64 = 0x58;
    const SCAN_OF_X: i64 = 0x2D;
    let writes = |vk: u64| matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2);
    let number = |v: Option<&Value>| match v {
        Some(Value::U64(n)) => Some(*n),
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    };
    let (what, second) = (number(values.first()), number(values.get(1)));
    if tag_ == tape::tag::ENTRY && op == crate::taps::entry::WINDOW_MESSAGE {
        let Some(typed) = second else { return values };
        match what {
            // Keys down and up; the last value has the place of the key on the keyboard.
            Some(0x100 | 0x101 | 0x104 | 0x105) if writes(typed) => {
                values[1] = Value::U64(X);
                if let Some(Value::Long(l)) = values.get_mut(2) {
                    *l = *l & !0xFF_0000 | SCAN_OF_X << 16;
                }
            }
            // Characters.
            Some(0x102 | 0x103 | 0x106 | 0x109) if typed > 0x20 => values[1] = Value::U64(0x78),
            _ => {}
        }
    } else if tag_ == tape::tag::ABI && op == crate::taps::abi::UI_INPUT {
        // The interface, the kind of input, which.
        match (second, number(values.get(2))) {
            (Some(4), Some(c)) if c > 0x20 => values[2] = Value::Int(0x78),
            (Some(5), Some(vk)) if writes(vk) => values[2] = Value::Int(X as i32),
            _ => {}
        }
    }
    values
}

/// Records the start of a call. `values` builds its values with the recorder's handle table.
pub fn begin_with(tag: u8, op: u16, values: impl FnOnce(&mut Handles) -> Vec<Value>) {
    if !active() {
        return;
    }
    let thread = current_thread();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(st) = guard.as_mut() {
        if !active() {
            return;
        }
        let mut values = file_values(tag, values(&mut st.handles));
        if TYPING.load(Ordering::Relaxed) {
            values = typed_values(tag, op, values);
        }
        let objs = &st.handles.objs;
        let values = log_pointers(tag, values, |v| objs.get(&(v as usize)).copied());
        write(st, &Record { begin: true, thread, tag, op, values });
    }
}

/// Records the end of a call.
pub fn end_with(tag: u8, values: impl FnOnce(&mut Handles) -> Vec<Value>) {
    if !active() {
        return;
    }
    let thread = current_thread();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(st) = guard.as_mut() {
        if !active() {
            return;
        }
        let values = answer_values(tag, values(&mut st.handles));
        write(st, &Record { begin: false, thread, tag, op: 0, values });
    }
}

pub fn begin(tag: u8, op: u16, values: Vec<Value>) {
    begin_with(tag, op, |_| values);
}

pub fn end(tag: u8, values: Vec<Value>) {
    end_with(tag, |_| values);
}

/// A whole call with no nesting: begin and end at once.
pub fn call(tag: u8, op: u16, outs: Vec<Value>, ins: Vec<Value>) {
    begin(tag, op, outs);
    end(tag, ins);
}

/// Reads a method's signature the recorder learned (for decoding its arguments).
pub fn with_handles<R>(f: impl FnOnce(&mut Handles) -> R) -> Option<R> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_mut().map(|st| f(&mut st.handles))
}

#[cfg(test)]
mod tests {
    use super::{pointer_names, typed_values};
    use crate::tape::{Value, tag};
    use crate::taps::{abi, entry};

    #[test]
    fn a_tape_does_not_say_what_was_typed() {
        let message = |m: u64, w: u64, l: i64| {
            let v = typed_values(tag::ENTRY, entry::WINDOW_MESSAGE, vec![Value::U64(m), Value::U64(w), Value::Long(l)]);
            (v[1].as_u64(), v[2].as_i64())
        };
        assert_eq!(message(0x100, 0x41, 0x401E_0001), (0x58, 0x402D_0001), "a key down, without its place either");
        assert_eq!(message(0x101, 0xBD, 0x0C_0001).0, 0x58);
        assert_eq!(message(0x102, 0x41, 1).0, 0x78);
        for (m, w) in [(0x100, 0x0D), (0x100, 0x11), (0x102, 0x08), (0x200, 0x41), (0x201, 1)] {
            assert_eq!(message(m, w, 0x1E_0001), (w, 0x1E_0001), "Enter, Ctrl, the way back and the mouse stay");
        }
        let input = |kind: u64, a: i32| {
            let v = vec![Value::Obj(3), Value::U64(kind), Value::Int(a), Value::Int(1)];
            typed_values(tag::ABI, abi::UI_INPUT, v)[2].clone()
        };
        assert_eq!((input(4, 0x41), input(5, 0x41)), (Value::Int(0x78), Value::Int(0x58)));
        assert_eq!((input(5, 0x1B), input(1, 0x41)), (Value::Int(0x1B), Value::Int(0x41)));
    }

    #[test]
    fn known_references_in_log_text_become_tape_identities() {
        let name = |v: u64| (v == 0x27A_8241_A70A).then_some(32);
        assert_eq!(pointer_names(b"loader=0000027A8241A70A", name), b"loader=@32".to_vec());
        // Unknown pointers, other widths and tokens inside words stay as they are.
        assert_eq!(
            pointer_names(b"window=0000000000320308, size=854x480", name),
            b"window=0000000000320308, size=854x480".to_vec()
        );
        assert_eq!(pointer_names(b"x0000027A8241A70A 27A8241A70A", name), b"x0000027A8241A70A 27A8241A70A".to_vec());
    }
}

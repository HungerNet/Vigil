//! The tape recorder (P9_PLAN.md §4.2): one per process, shared by every channel and both runtimes.
//! JNI calls reach it through the recording proxy (`sys::proxy`), the components' C ABI calls from
//! inside `vigil-ffi`, everything else through the runtimes' taps. It makes no JNI call of its own.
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

/// `path` as the tape keeps it: under the data folder, `<data>` and the rest (ASCII case and the separator
/// ignored in the comparison).
pub fn data_relative(path: &[u8]) -> Vec<u8> {
    let root = DATA_ROOT.lock().unwrap_or_else(|e| e.into_inner());
    let sep = |c: u8| c == b'\\' || c == b'/';
    let same = |a: u8, b: u8| a.eq_ignore_ascii_case(&b) || (sep(a) && sep(b));
    if !root.is_empty()
        && path.len() > root.len()
        && sep(path[root.len()])
        && path.iter().zip(root.iter()).all(|(&a, &b)| same(a, b))
    {
        let mut out = b"<data>".to_vec();
        out.extend_from_slice(&path[root.len()..]);
        return out;
    }
    path.to_vec()
}

/// A `file` call's outputs with the path made [`data_relative`].
fn file_values(tag_: u8, mut values: Vec<Value>) -> Vec<Value> {
    if tag_ == tape::tag::FILE
        && let Some(Value::Bytes(p)) = values.first_mut()
    {
        *p = data_relative(p);
    }
    values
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
    let ex = REPLAY.with(|r| r.borrow().clone())?;
    let mut h = Handles { replay: true, ..Handles::default() };
    Some(ex.call(tag, op, outs(&mut h)))
}

/// One outward call: `outs` are the runtime's outputs, `live` the environment's answer. Replaying, the
/// tape answers (and `live` is not run); otherwise `live` runs, recorded while a recording runs.
pub fn exchange(tag: u8, op: u16, outs: Vec<Value>, live: impl FnOnce() -> Vec<Value>) -> Vec<Value> {
    if let Some(ex) = REPLAY.with(|r| r.borrow().clone()) {
        return ex.call(tag, op, file_values(tag, outs));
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
        let values = file_values(tag, values(&mut st.handles));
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
        let values = values(&mut st.handles);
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

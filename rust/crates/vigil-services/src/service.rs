//! `identity::Service`: the denicker service (`src/identity/identity.cpp`).
//!
//! * [`State`] — everything the C++ service holds, and **every step it performs under its mutex**,
//!   as a method: a player observed, a lookup requested, a chat line, a new game, announcements
//!   taken, a stop, a job taken by the worker, a request's URL, its start and end, its result. A step
//!   receives the settings it reads ([`Config`]) and reads the clock through a closure, only where
//!   C++ reads it. The shadow and the offline harness replay the C++ service's steps with the values
//!   it read (`crate::script`); the threaded [`Service`] performs them with live values.
//! * [`Service`] — the same steps on a worker thread, with an injectable fetcher (the transport) and
//!   clock, the same 150 ms pause between jobs, and the same stop semantics. Since the services switch
//!   (RUST_PLAN.md P7A, P7_PLAN.md §3.3) it **drives** `Vigil.dll`'s identity tools through
//!   `vigil-ffi` (the C++ transport injected as the fetcher); a [`Tap`] hands the host every section as
//!   a services-script event with its result and the view of what it touched, so the C++ UI can show
//!   the state (a checked view) and the offline harness can replay it. Since the P7A completion it is the
//!   only identity service (the C++ one was removed).
//!
//! Privacy (as in C++): requests only for nicked players, only to Mojang's session server and (with
//! the user's own key) Bordic, from the worker thread.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use vigil_formats::json::{self, Value};

use crate::identity::{
    Lookup, SkinKind, Textures, decode_textures, is_nick_pool_skin, normalize_uuid, parse_bed_break, parse_final_kill,
    uuid_version,
};
use crate::script::{self, Event};
use crate::text::{is_alnum, lower};
use crate::view;

/// The identity settings one locked section of the C++ service reads (an unregistered setting reads
/// as off / empty, exactly as the C++ null checks do).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub skin_denick: bool,
    pub auto_lookup: bool,
    pub number_denick: bool,
    pub bordic_key: Vec<u8>,
    pub announce: bool,
}

/// `identity::Profile`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Engine `PlayerRecord` key (uuid).
    pub key: Vec<u8>,
    /// Name shown in game (the nick, when nicked).
    pub name: Vec<u8>,
    pub uuid: Vec<u8>,
    pub uuid_version: i32,
    pub nicked: bool,
    pub textures: Textures,
    pub skin: SkinKind,
    pub skin_lookup: Lookup,
    /// Current name of the skin's owner.
    pub real_name: Vec<u8>,
    pub real_uuid: Vec<u8>,
    /// Explanation shown in the UI.
    pub skin_note: Vec<u8>,
    pub number_lookup: Lookup,
    pub finals_number: Vec<u8>,
    pub beds_number: Vec<u8>,
    pub finals_checked: bool,
    pub beds_checked: bool,
    pub candidates: Vec<Vec<u8>>,
    pub number_note: Vec<u8>,
    /// Epoch ms.
    pub updated_ms: f64,
}

/// `identity::ServiceStats`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceStats {
    pub requests: i32,
    pub failures: i32,
    pub pending: i32,
    pub last_error: Vec<u8>,
    pub last_request_ms: f64,
}

/// `Service::Job::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobType {
    SkinOwner = 0,
    Number = 1,
}

/// `Service::Job`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub ty: JobType,
    pub key: Vec<u8>,
    /// uuid (no dashes) or counter number.
    pub arg: Vec<u8>,
    /// "finals" / "beds".
    pub kind: Vec<u8>,
}

/// What one fetch returned (`identity::Fetch`, the host's transport): `ok` false on a transport failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchResult {
    pub ok: bool,
    pub status: i32,
    pub body: Vec<u8>,
    pub error: Vec<u8>,
}

/// The service's state: `identity::Service` without the thread, the condition variable and the
/// transport.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) profiles: BTreeMap<Vec<u8>, Profile>,
    /// Lower-case name → key.
    pub(crate) by_name: BTreeMap<Vec<u8>, Vec<u8>>,
    pub(crate) jobs: VecDeque<Job>,
    pub(crate) announcements: Vec<Vec<u8>>,
    pub(crate) stats: ServiceStats,
}

fn strip_dashes(s: &[u8]) -> Vec<u8> {
    s.iter().copied().filter(|&c| c != b'-').collect()
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// `std::to_string(int)`.
fn int_text(v: i32) -> Vec<u8> {
    v.to_string().into_bytes()
}

/// "…" (U+2026) as the C++ literal `\xE2\x80\xA6`.
const ELLIPSIS: &[u8] = b"\xE2\x80\xA6";

impl State {
    /// `queueSkinLocked`: true when a job was queued (the caller wakes the worker).
    fn queue_skin(&mut self, key: &[u8], cfg: &Config) -> bool {
        let Some(p) = self.profiles.get_mut(key) else { return false };
        if !cfg.skin_denick {
            p.skin_lookup = Lookup::Disabled;
            return false;
        }
        if p.skin != SkinKind::Foreign || p.textures.profile_id.is_empty() {
            return false;
        }
        if p.skin_lookup == Lookup::Pending || p.skin_lookup == Lookup::Done {
            return false;
        }
        p.skin_lookup = Lookup::Pending;
        p.skin_note = cat(&[b"Looking up the skin's owner", ELLIPSIS]);
        let job = Job {
            ty: JobType::SkinOwner,
            key: p.key.clone(),
            arg: strip_dashes(&p.textures.profile_id),
            kind: Vec::new(),
        };
        self.jobs.push_back(job);
        true
    }

    /// `Service::observe` (an empty key does nothing and takes no lock in C++). True when a lookup
    /// was queued.
    pub fn observe(
        &mut self,
        key: &[u8],
        name: &[u8],
        uuid: &[u8],
        textures_base64: &[u8],
        cfg: &Config,
        now: &mut dyn FnMut() -> f64,
    ) -> bool {
        if key.is_empty() {
            return false;
        }
        let p = self.profiles.entry(key.to_vec()).or_default();
        let fresh = p.key.is_empty();
        p.key = key.to_vec();
        if !name.is_empty() {
            p.name = name.to_vec();
            self.by_name.insert(lower(name), key.to_vec());
        }
        p.uuid = normalize_uuid(uuid);
        p.uuid_version = uuid_version(uuid);
        p.nicked = p.uuid_version == 1;
        if !textures_base64.is_empty() && (fresh || p.textures.skin_hash.is_empty()) {
            p.textures = decode_textures(textures_base64).1;
        }
        if !p.nicked {
            p.skin = SkinKind::Own;
            return false;
        }
        if p.skin == SkinKind::Unknown && (!p.textures.skin_hash.is_empty() || !p.textures.profile_id.is_empty()) {
            if is_nick_pool_skin(&p.textures.skin_hash) {
                p.skin = SkinKind::NickPool;
                p.skin_note = b"Wears one of Hypixel's nick skins, so the skin does not reveal the account.".to_vec();
            } else if !p.textures.profile_id.is_empty() && p.textures.profile_id != p.uuid {
                p.skin = SkinKind::Foreign;
                p.skin_note = b"Wears a skin owned by another account.".to_vec();
            } else {
                p.skin = SkinKind::Unknown;
                p.skin_note = b"The skin's owner could not be read.".to_vec();
            }
            p.updated_ms = now();
        }
        if p.skin == SkinKind::Foreign && p.skin_lookup == Lookup::Idle && cfg.auto_lookup {
            return self.queue_skin(key, cfg);
        }
        false
    }

    /// `Service::requestSkinLookup`. True when a lookup was queued.
    pub fn request_skin_lookup(&mut self, key: &[u8], cfg: &Config) -> bool {
        let Some(p) = self.profiles.get_mut(key) else { return false };
        if p.skin_lookup == Lookup::Failed {
            p.skin_lookup = Lookup::Idle;
        }
        self.queue_skin(key, cfg)
    }

    /// `Service::onChatLine`: the profile it touched (if it reached one) and whether a lookup was
    /// queued.
    pub fn on_chat_line(&mut self, clean_line: &[u8], cfg: &Config) -> (Option<Vec<u8>>, bool) {
        let (who, number, kind): (Vec<u8>, Vec<u8>, &[u8]) = if let Some((w, n)) = parse_final_kill(clean_line) {
            (w, n, b"finals")
        } else if let Some((w, n)) = parse_bed_break(clean_line) {
            (w, n, b"beds")
        } else {
            return (None, false);
        };
        if !cfg.number_denick || cfg.bordic_key.is_empty() {
            return (None, false);
        }
        let Some(key) = self.by_name.get(&lower(&who)).cloned() else { return (None, false) };
        // `profiles_[n->second]` creates the profile if it were missing (it never is).
        let p = self.profiles.entry(key.clone()).or_default();
        if !p.nicked {
            return (Some(key), false);
        }
        let finals = kind == b"finals";
        let slot = if finals { &mut p.finals_number } else { &mut p.beds_number };
        if !slot.is_empty() {
            return (Some(key), false); // one lookup per counter
        }
        *slot = number.clone();
        p.number_lookup = Lookup::Pending;
        let what: &[u8] = if finals { b"final kill" } else { b"bed" };
        p.number_note = cat(&[b"Looking up ", what, b" #", &number, ELLIPSIS]);
        self.jobs.push_back(Job { ty: JobType::Number, key: p.key.clone(), arg: number, kind: kind.to_vec() });
        (Some(key), true)
    }

    /// `Service::resetGame`: counters not yet resolved are forgotten (queued jobs stay).
    pub fn reset_game(&mut self) {
        for p in self.profiles.values_mut() {
            if p.number_lookup != Lookup::Done {
                p.finals_number.clear();
                p.beds_number.clear();
                p.finals_checked = false;
                p.beds_checked = false;
                p.candidates.clear();
                p.number_lookup = Lookup::Idle;
            }
        }
    }

    /// `Service::takeAnnouncements`: "nick|real" lines for chat.
    pub fn take_announcements(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.announcements)
    }

    /// The state change of `Service::stop`: the queue is dropped.
    pub fn stop(&mut self) {
        self.jobs.clear();
    }

    /// The worker takes the next job.
    pub fn take_job(&mut self) -> Option<Job> {
        self.jobs.pop_front()
    }

    /// The URL a job requests; `key` is the Bordic key the worker read for a number job.
    pub fn request_url(job: &Job, key: &[u8]) -> Vec<u8> {
        match job.ty {
            JobType::SkinOwner => cat(&[b"https://sessionserver.mojang.com/session/minecraft/profile/", &job.arg]),
            JobType::Number => cat(&[
                b"https://bordic.xyz/api/v2/resources/lookup/",
                &job.kind,
                b"?key=",
                &url_encode(key),
                b"&value=",
                &url_encode(&job.arg),
                b"&range=200&max=5",
            ]),
        }
    }

    /// The first section of `Service::fetch`: a request starts.
    pub fn request_begin(&mut self, now_ms: f64) {
        self.stats.requests = self.stats.requests.wrapping_add(1);
        self.stats.last_request_ms = now_ms;
    }

    /// The second section of `Service::fetch` (C++ takes the lock only when it fails).
    pub fn request_end(&mut self, ok: bool, status: i32, error: &[u8]) {
        if !ok || status != 200 {
            self.stats.failures = self.stats.failures.wrapping_add(1);
            self.stats.last_error =
                if !error.is_empty() { error.to_vec() } else { cat(&[b"HTTP ", &int_text(status)]) };
        }
    }

    /// The last section of `runSkinJob` / `runNumberJob`: the result reaches the profile. Returns
    /// the "identity" log line C++ writes, if any.
    pub fn complete(
        &mut self,
        job: &Job,
        r: &FetchResult,
        cfg: &Config,
        now: &mut dyn FnMut() -> f64,
    ) -> Option<Vec<u8>> {
        match job.ty {
            JobType::SkinOwner => self.complete_skin(job, r, cfg, now),
            JobType::Number => {
                self.complete_number(job, r, cfg, now);
                None
            }
        }
    }

    fn complete_skin(
        &mut self,
        job: &Job,
        r: &FetchResult,
        cfg: &Config,
        now: &mut dyn FnMut() -> f64,
    ) -> Option<Vec<u8>> {
        let mut name = Vec::new();
        let mut id = Vec::new();
        if r.ok && r.status == 200 {
            if let Ok(v) = json::parse(&r.body) {
                name = v.get("name").as_text();
                id = normalize_uuid(v.get("id").as_bytes());
            }
        }
        let p = self.profiles.get_mut(&job.key)?;
        p.updated_ms = now();
        if !name.is_empty() {
            p.skin_lookup = Lookup::Done;
            p.real_name = name.clone();
            p.real_uuid = id;
            if lower(&name) == lower(&p.name) {
                p.skin_note = b"The skin belongs to an account with the same name.".to_vec();
            } else {
                p.skin_note = cat(&[
                    b"Wears ",
                    &name,
                    b"'s skin. Nicking with your own skin keeps it, so this is most likely who they are; a borrowed skin would point elsewhere.",
                ]);
                if cfg.announce {
                    self.announcements.push(cat(&[&p.name, b"|", &name]));
                }
            }
            // log::writef("identity", "... (%s)", name.c_str()): %s stops at a NUL, the buffer
            // holds 2 047 bytes.
            let shown = p.name.split(|&c| c == 0).next().unwrap_or(&[]);
            let mut line = cat(&[b"skin owner resolved for a nicked player (", shown, b")"]);
            line.truncate(2047);
            Some(line)
        } else {
            p.skin_lookup = Lookup::Failed;
            p.skin_note = if r.status == 204 || r.status == 404 {
                b"The skin's owner no longer exists.".to_vec()
            } else {
                let why = if r.error.is_empty() { cat(&[b"HTTP ", &int_text(r.status)]) } else { r.error.clone() };
                cat(&[b"The lookup failed (", &why, b"). Try again from the Identity tab."])
            };
            None
        }
    }

    fn complete_number(&mut self, job: &Job, r: &FetchResult, cfg: &Config, now: &mut dyn FnMut() -> f64) {
        let mut names: Vec<Vec<u8>> = Vec::new();
        if r.ok && r.status == 200 {
            if let Ok(v) = json::parse(&r.body) {
                walk(&v, &mut names);
            }
        }
        let Some(p) = self.profiles.get_mut(&job.key) else { return };
        p.updated_ms = now();
        if !r.ok || r.status != 200 {
            p.number_lookup = Lookup::Failed;
            p.number_note = if r.status == 401 || r.status == 403 {
                b"Bordic rejected the API key.".to_vec()
            } else {
                b"The lookup failed.".to_vec()
            };
            return;
        }
        let first = !p.finals_checked && !p.beds_checked;
        if job.kind == b"finals" {
            p.finals_checked = true;
        } else {
            p.beds_checked = true;
        }
        if first {
            p.candidates = names;
        } else {
            let keep: Vec<Vec<u8>> =
                p.candidates.iter().filter(|c| names.iter().any(|n| lower(n) == lower(c))).cloned().collect();
            p.candidates = keep;
        }
        let both = p.finals_checked && p.beds_checked;
        if p.candidates.is_empty() {
            p.number_lookup = Lookup::Done;
            p.number_note = b"No account matches the announced counters.".to_vec();
        } else if p.candidates.len() == 1 && both {
            p.number_lookup = Lookup::Done;
            p.number_note = b"Final-kill and bed counters agree on one account.".to_vec();
            if cfg.announce {
                let line = cat(&[&p.name, b"|", &p.candidates[0]]);
                self.announcements.push(line);
            }
        } else {
            p.number_lookup = if both { Lookup::Done } else { Lookup::Pending };
            let n = p.candidates.len() as i32;
            p.number_note = cat(&[
                &int_text(n),
                b" candidate account",
                if n == 1 { b"" } else { b"s" },
                if both { b"." } else { b"; the next announced counter will narrow this down." },
            ]);
        }
    }

    /// `Service::find`.
    pub fn find(&self, key: &[u8]) -> Option<&Profile> {
        self.profiles.get(key)
    }

    /// `Service::findByName`.
    pub fn find_by_name(&self, name: &[u8]) -> Option<&Profile> {
        self.profiles.get(self.by_name.get(&lower(name))?)
    }

    /// `Service::nicked`: in key order.
    pub fn nicked(&self) -> Vec<Profile> {
        self.profiles.values().filter(|p| p.nicked).cloned().collect()
    }

    /// `Service::stats`.
    pub fn stats(&self) -> ServiceStats {
        let mut s = self.stats.clone();
        s.pending = self.jobs.len() as i32;
        s
    }

    /// Every profile (key order).
    pub fn profiles(&self) -> impl Iterator<Item = &Profile> {
        self.profiles.values()
    }
}

/// The Bordic response walk: every object with a string `name` and a number `distance` ≤ 0, in
/// document order, depth first (`find` is the first member of that name).
fn walk(x: &Value, names: &mut Vec<Vec<u8>>) {
    if x.is_object() {
        let n = x.find("name");
        let d = x.find("distance");
        if let (Some(n), Some(d)) = (n, d) {
            if n.is_string() && d.is_number() && d.as_number() <= 0.0 {
                names.push(n.as_text());
            }
        }
        for (_, m) in x.members() {
            walk(m, names);
        }
    } else if x.is_array() {
        for i in x.items() {
            walk(i, names);
        }
    }
}

/// The C++ lambda `enc`: unreserved characters kept, everything else `%XX` (upper case).
pub fn url_encode(s: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = Vec::with_capacity(s.len());
    for &c in s {
        if is_alnum(c) || matches!(c, b'-' | b'_' | b'.' | b'~') {
            out.push(c);
        } else {
            out.extend_from_slice(&[b'%', HEX[usize::from(c >> 4)], HEX[usize::from(c & 15)]]);
        }
    }
    out
}

// ── The threaded service ─────────────────────────────────────────────────────────────────────

/// Where the service's log lines go (C++: the "identity" channel of `core/log`).
type LogSink = Box<dyn Fn(&[u8]) + Send + Sync>;

/// Performs one HTTPS GET (`identity::Fetch`, the host's transport).
pub type Fetch = Arc<dyn Fn(&[u8]) -> FetchResult + Send + Sync>;

/// One section of the threaded service, as its tap receives it (P7_PLAN.md §3.3): the section as a
/// services-script event with what it read (settings, clock, fetch result), its result line with the
/// state digest, and the view of what it touched (`crate::view`). The events of a run, in order, are a
/// script whose results are these results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    pub event: String,
    pub result: String,
    pub view: String,
}

/// Called at the end of every section, **under the service's lock** (so sections arrive in the order
/// they ran, from any thread); must not call the service.
pub type Tap = Box<dyn Fn(&Section) + Send + Sync>;

struct Inner {
    state: State,
    stop: bool,
    running: bool,
    fetch: Option<Fetch>,
    /// The job the worker took and whose result has not reached the state yet. Not part of C++'s
    /// state; a host taking over from this service queues it again.
    in_flight: Option<Job>,
    tap: Option<Tap>,
    /// Why the worker stopped: a panic caught on its own thread (the host restarts the services).
    failure: Option<String>,
    /// Tests: the worker panics when it takes its next job.
    panic_next_job: bool,
}

struct Shared {
    inner: Mutex<Inner>,
    cv: Condvar,
    config: Box<dyn Fn() -> Config + Send + Sync>,
    clock: Box<dyn Fn() -> f64 + Send + Sync>,
    log: LogSink,
    pause: Duration,
    /// Whether a tap is installed: read without the lock by `on_chat_line`'s early return, as C++'s
    /// `tapping_`.
    tapping: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The clock as one section reads it: the reads are counted and the value kept (C++'s tap records the
/// value a section read; a section reads it at most once).
struct Reads<'a> {
    clock: &'a (dyn Fn() -> f64 + Send + Sync),
    count: u32,
    last: Option<f64>,
}

impl<'a> Reads<'a> {
    fn new(clock: &'a (dyn Fn() -> f64 + Send + Sync)) -> Reads<'a> {
        Reads { clock, count: 0, last: None }
    }
    fn read(&mut self) -> f64 {
        let v = (self.clock)();
        self.count += 1;
        self.last = Some(v);
        v
    }
}

/// Hands a section to the tap (the caller holds the lock and checked that a tap is installed).
fn emit(g: &Inner, event: &Event, result: String, view: String) {
    if let Some(t) = &g.tap {
        t(&Section { event: script::event_line(event), result, view });
    }
}

/// `identity::Service` with its worker thread. The settings are read through `config` (the
/// registry, in a host), the clock through `clock`, log lines go to `log`; the transport is the
/// injected fetcher (without one, a request fails with "no transport").
pub struct Service {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service").finish_non_exhaustive()
    }
}

impl Service {
    /// The C++ pause between jobs ("be gentle with public services").
    pub const PAUSE: Duration = Duration::from_millis(150);

    pub fn new(
        config: impl Fn() -> Config + Send + Sync + 'static,
        clock: impl Fn() -> f64 + Send + Sync + 'static,
        log: impl Fn(&[u8]) + Send + Sync + 'static,
        pause: Duration,
    ) -> Service {
        Service {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner {
                    state: State::default(),
                    stop: false,
                    running: false,
                    fetch: None,
                    in_flight: None,
                    tap: None,
                    failure: None,
                    panic_next_job: false,
                }),
                cv: Condvar::new(),
                config: Box::new(config),
                clock: Box::new(clock),
                log: Box::new(log),
                pause,
                tapping: AtomicBool::new(false),
            }),
            thread: Mutex::new(None),
        }
    }

    pub fn set_fetcher(&self, f: Fetch) {
        self.shared.lock().fetch = Some(f);
    }

    /// Installs (or with `None` removes) the tap.
    pub fn set_tap(&self, tap: Option<Tap>) {
        let mut g = self.shared.lock();
        self.shared.tapping.store(tap.is_some(), Ordering::SeqCst);
        g.tap = tap;
    }

    /// `Service::stop`: drops the queue and joins the worker; the service can be used again.
    pub fn stop(&self) {
        {
            let mut g = self.shared.lock();
            g.stop = true;
            g.state.stop();
            if g.tap.is_some() {
                let result = script::result_stop(&g.state);
                let v = view::lines(&g.state, &[], None, g.in_flight.as_ref());
                emit(&g, &Event::IdStop, result, v);
            }
        }
        self.shared.cv.notify_all();
        let handle = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = handle {
            let _ = h.join();
        }
        let mut g = self.shared.lock();
        g.running = false;
        g.stop = false;
    }

    fn ensure_worker(&self, g: &mut Inner) {
        if g.running {
            return;
        }
        g.running = true;
        g.stop = false;
        let shared = Arc::clone(&self.shared);
        let handle = std::thread::spawn(move || worker(&shared));
        *self.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
    }

    fn wake(&self, mut g: MutexGuard<'_, Inner>, queued: bool) {
        if queued {
            self.ensure_worker(&mut g);
            drop(g);
            self.shared.cv.notify_one();
        }
    }

    pub fn observe(&self, key: &[u8], name: &[u8], uuid: &[u8], textures_base64: &[u8]) {
        if key.is_empty() {
            return;
        }
        let mut g = self.shared.lock();
        let cfg = (self.shared.config)();
        let mut clock = Reads::new(&*self.shared.clock);
        let queued = g.state.observe(key, name, uuid, textures_base64, &cfg, &mut || clock.read());
        if g.tap.is_some() {
            let entry = (!name.is_empty()).then(|| lower(name));
            let result = script::result_observe(&g.state, key, name, clock.count);
            let v = view::lines(&g.state, &[key.to_vec()], entry.as_deref(), g.in_flight.as_ref());
            let e = Event::IdObserve {
                key: key.to_vec(),
                name: name.to_vec(),
                uuid: uuid.to_vec(),
                textures: textures_base64.to_vec(),
                cfg,
                now: clock.last,
            };
            emit(&g, &e, result, v);
        }
        self.wake(g, queued);
    }

    pub fn request_skin_lookup(&self, key: &[u8]) {
        let mut g = self.shared.lock();
        let cfg = (self.shared.config)();
        let queued = g.state.request_skin_lookup(key, &cfg);
        if g.tap.is_some() {
            let result = script::result_request(&g.state, key);
            let v = view::lines(&g.state, &[key.to_vec()], None, g.in_flight.as_ref());
            emit(&g, &Event::IdRequest { key: key.to_vec(), cfg }, result, v);
        }
        self.wake(g, queued);
    }

    pub fn on_chat_line(&self, clean_line: &[u8]) {
        // C++ parses before it takes the lock and, for other lines, returns at once unless a tap
        // records the line.
        let counter = parse_final_kill(clean_line).is_some() || parse_bed_break(clean_line).is_some();
        if !counter && !self.shared.tapping.load(Ordering::SeqCst) {
            return;
        }
        let mut g = self.shared.lock();
        let cfg = (self.shared.config)();
        let (touched, queued) = if counter { g.state.on_chat_line(clean_line, &cfg) } else { (None, false) };
        if g.tap.is_some() {
            let touched: Vec<Vec<u8>> = touched.into_iter().collect();
            let result = script::result_chat(&g.state, &touched);
            let v = view::lines(&g.state, &touched, None, g.in_flight.as_ref());
            emit(&g, &Event::IdChat { line: clean_line.to_vec(), cfg }, result, v);
        }
        self.wake(g, queued);
    }

    pub fn reset_game(&self) {
        let mut g = self.shared.lock();
        g.state.reset_game();
        if g.tap.is_some() {
            let result = script::result_reset(&g.state);
            let v = view::full(&g.state, g.in_flight.as_ref());
            emit(&g, &Event::IdReset, result, v);
        }
    }

    pub fn find(&self, key: &[u8]) -> Option<Profile> {
        self.shared.lock().state.find(key).cloned()
    }

    pub fn find_by_name(&self, name: &[u8]) -> Option<Profile> {
        self.shared.lock().state.find_by_name(name).cloned()
    }

    pub fn nicked(&self) -> Vec<Profile> {
        self.shared.lock().state.nicked()
    }

    pub fn stats(&self) -> ServiceStats {
        self.shared.lock().state.stats()
    }

    pub fn take_announcements(&self) -> Vec<Vec<u8>> {
        let mut g = self.shared.lock();
        let taken = g.state.take_announcements();
        if g.tap.is_some() {
            let result = script::result_take(&g.state, &taken);
            let v = view::lines(&g.state, &[], None, g.in_flight.as_ref());
            emit(&g, &Event::IdTake, result, v);
        }
        taken
    }

    /// No job queued and none in flight (tests and the offline harness).
    pub fn idle(&self) -> bool {
        let g = self.shared.lock();
        g.state.jobs.is_empty() && g.in_flight.is_none()
    }

    /// The whole state as a full view (`crate::view::full`): a host's first copy, and tests.
    pub fn view_full(&self) -> String {
        let g = self.shared.lock();
        view::full(&g.state, g.in_flight.as_ref())
    }

    /// Everything's digest (`id.final`).
    pub fn digest_full(&self) -> u64 {
        crate::digest::identity_full(&self.shared.lock().state)
    }

    /// Why the worker stopped, if a panic ended it (the host restarts the services).
    pub fn failure(&self) -> Option<String> {
        self.shared.lock().failure.clone()
    }

    /// Tests: the worker panics when it takes its next job (a host proves it notices and restarts).
    pub fn inject_worker_panic(&self) {
        self.shared.lock().panic_next_job = true;
    }
}

impl Drop for Service {
    /// C++ `~Service`: never waits for the worker (it may run during process teardown, or a request
    /// may be in flight); the queue is dropped and the thread detached. The worker finishes its
    /// request, finds the stop flag and exits; it hands nothing more to the tap.
    fn drop(&mut self) {
        {
            let mut g = self.shared.lock();
            g.stop = true;
            g.state.stop();
            g.tap = None;
            self.shared.tapping.store(false, Ordering::SeqCst);
        }
        self.shared.cv.notify_all();
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic (no message)".to_string()
    }
}

/// The worker thread: [`worker_loop`] inside `catch_unwind`, so that a panic ends this thread with
/// its reason recorded instead of unwinding out of it (RUST_PLAN.md §5).
fn worker(shared: &Shared) {
    if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| worker_loop(shared))) {
        let mut g = shared.lock();
        g.failure = Some(format!("the Rust identity worker panicked (caught): {}", panic_text(&*p)));
    }
}

/// `Service::worker` and `runSkinJob` / `runNumberJob`: the same locked sections in the same order.
fn worker_loop(shared: &Shared) {
    loop {
        let job = {
            let mut g = shared.lock();
            while !g.stop && g.state.jobs.is_empty() {
                g = shared.cv.wait(g).unwrap_or_else(|e| e.into_inner());
            }
            if g.stop {
                return;
            }
            let Some(j) = g.state.take_job() else { continue };
            g.in_flight = Some(j.clone());
            if g.panic_next_job {
                g.panic_next_job = false;
                drop(g);
                panic!("vigil-services worker self-test panic (expected)");
            }
            if g.tap.is_some() {
                let result = script::result_job(&g.state, Some(&j));
                let v = view::lines(&g.state, &[], None, g.in_flight.as_ref());
                emit(&g, &Event::IdJob, result, v);
            }
            j
        };
        let key = match job.ty {
            JobType::Number => {
                let _g = shared.lock();
                (shared.config)().bordic_key
            }
            JobType::SkinOwner => Vec::new(),
        };
        let url = State::request_url(&job, &key);
        let fetch = {
            let mut g = shared.lock();
            let f = g.fetch.clone();
            let now = (shared.clock)();
            g.state.request_begin(now);
            if g.tap.is_some() {
                let result = script::result_begin(&g.state, &url);
                let v = view::lines(&g.state, &[], None, g.in_flight.as_ref());
                emit(&g, &Event::IdBegin { key: key.clone(), now }, result, v);
            }
            f
        };
        let r = match fetch {
            Some(f) => f(&url),
            None => FetchResult { ok: false, status: 0, body: Vec::new(), error: b"no transport".to_vec() },
        };
        // C++ takes the lock after the request when it failed, or (to record the step) when tapped.
        if !r.ok || r.status != 200 || shared.tapping.load(Ordering::SeqCst) {
            let mut g = shared.lock();
            g.state.request_end(r.ok, r.status, &r.error);
            if g.tap.is_some() {
                let result = script::result_end(&g.state);
                let v = view::lines(&g.state, &[], None, g.in_flight.as_ref());
                emit(&g, &Event::IdEnd { ok: r.ok, status: r.status, error: r.error.clone() }, result, v);
            }
        }
        let line = {
            let mut g = shared.lock();
            let cfg = (shared.config)();
            let mut clock = Reads::new(&*shared.clock);
            let line = g.state.complete(&job, &r, &cfg, &mut || clock.read());
            g.in_flight = None;
            if g.tap.is_some() {
                let touched = [job.key.clone()];
                let result = script::result_done(&g.state, line.as_deref(), clock.count, &touched);
                let v = view::lines(&g.state, &touched, None, None);
                emit(&g, &Event::IdDone { r: r.clone(), cfg, now: clock.last }, result, v);
            }
            line
        };
        if let Some(line) = line {
            (shared.log)(&line);
        }
        std::thread::sleep(shared.pause);
    }
}

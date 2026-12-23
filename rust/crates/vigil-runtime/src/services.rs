//! The services driver (`src/shadow/services_driver.cpp`), the identity façade's state
//! (`identity::Service`, `ServicesAccess::applyView`) and the utilities' script clients
//! (`services_script.cpp`), ported call for call: the utilities run as services scripts, the identity tools
//! as the Rust identity service whose every section's view the façade applies and checks.

use crate::clock::{micros, steady_now};
use crate::log;
use crate::registry::Settings;
use crate::sys::services::{IdentityHooks, RustIdentity, RustServices};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, Weak};
use vigil_rs::STATUS_OK;
use vigil_services::digest;
use vigil_services::script::{Event, event_line};
use vigil_services::service::{Config, Job, Profile, ServiceStats, State};
use vigil_services::utilities::{PartyAnnouncement, QueueParty, QueueResult};
use vigil_services::view;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn runtime_log(message: &str) {
    log::write(b"runtime", message.as_bytes());
}

/// `identity::currentConfig()`.
pub fn identity_config(s: &Settings) -> Config {
    Config {
        skin_denick: s.get_bool("identity.skinDenick", false),
        auto_lookup: s.get_bool("identity.autoLookup", false),
        number_denick: s.get_bool("identity.numberDenick", false),
        bordic_key: s.find("identity.bordicKey").map(|x| x.text.clone()).unwrap_or_default(),
        announce: s.get_bool("identity.announce", false),
    }
}

// ── The script clients ───────────────────────────────────────────────────────────────────────────

/// `ServicesCaller`: one utility event, its one result line (empty: idle).
pub trait ServicesCaller {
    fn call(&self, event: &[u8]) -> Vec<u8>;
    fn unreadable(&self, _event: &[u8], _result: &[u8]) {}
}

/// `services_script.cpp`'s `Reader`: space-separated tokens.
struct Reader<'a> {
    t: Vec<&'a [u8]>,
    i: usize,
    ok: bool,
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

impl<'a> Reader<'a> {
    fn new(line: &'a [u8]) -> Self {
        Reader { t: line.split(|&c| c == b' ').collect(), i: 0, ok: true }
    }
    fn done(&self) -> bool {
        self.ok && self.i == self.t.len()
    }
    fn left(&self) -> usize {
        self.t.len() - self.i
    }
    fn word(&mut self) -> &'a [u8] {
        match self.t.get(self.i) {
            Some(w) => {
                self.i += 1;
                w
            }
            None => {
                self.ok = false;
                b""
            }
        }
    }
    fn boolean(&mut self) -> bool {
        let w = self.word();
        if w != b"0" && w != b"1" {
            self.ok = false;
        }
        w == b"1"
    }
    fn integer(&mut self) -> i64 {
        let w = self.word();
        if w.is_empty() || w.len() > 20 {
            self.ok = false;
            return 0;
        }
        let neg = w[0] == b'-';
        let digits = &w[usize::from(neg)..];
        if digits.is_empty() {
            self.ok = false;
        }
        let mut v: i64 = 0;
        for &c in digits {
            if !c.is_ascii_digit() {
                self.ok = false;
                return 0;
            }
            v = v.wrapping_mul(10).wrapping_add(i64::from(c - b'0'));
        }
        if neg { v.wrapping_neg() } else { v }
    }
    fn bytes(&mut self) -> Vec<u8> {
        let w = self.word();
        if w == b"-" {
            return Vec::new();
        }
        if w.len() % 2 != 0 {
            self.ok = false;
            return Vec::new();
        }
        let mut out = Vec::with_capacity(w.len() / 2);
        for p in w.chunks(2) {
            match (hex_value(p[0]), hex_value(p[1])) {
                (Some(a), Some(b)) => out.push(a << 4 | b),
                _ => {
                    self.ok = false;
                    return Vec::new();
                }
            }
        }
        out
    }
    fn hex64(&mut self, prefix: u8) -> u64 {
        let w = self.word();
        if w.len() != 17 || w[0] != prefix {
            self.ok = false;
            return 0;
        }
        let mut v = 0u64;
        for &c in &w[1..] {
            let Some(d) = hex_value(c) else {
                self.ok = false;
                return 0;
            };
            v = v << 4 | u64::from(d);
        }
        v
    }
    /// A count no larger than the tokens left.
    fn count(&mut self) -> Option<usize> {
        let n = self.integer();
        (self.ok && n >= 0 && (n as u64) <= self.left() as u64).then_some(n as usize)
    }
}

fn read_unit(line: &[u8], op: &[u8]) -> bool {
    let mut r = Reader::new(line);
    let same = r.word() == op;
    r.hex64(b'd');
    same && r.done()
}

fn read_bool(line: &[u8], op: &[u8]) -> Option<bool> {
    let mut r = Reader::new(line);
    let same = r.word() == op;
    let v = r.boolean();
    r.hex64(b'd');
    (same && r.done()).then_some(v)
}

/// `readState`: (first, second).
fn read_state(line: &[u8], op: &[u8], second_is_bool: bool) -> Option<(bool, i64)> {
    let mut r = Reader::new(line);
    let same = r.word() == op;
    let first = r.boolean();
    let second = if second_is_bool { i64::from(r.boolean()) } else { r.integer() };
    (same && r.done()).then_some((first, second))
}

fn read_poll(line: &[u8]) -> Option<Vec<PartyAnnouncement>> {
    let mut r = Reader::new(line);
    if r.word() != b"pc.poll" {
        return None;
    }
    let n = r.count()?;
    let mut out = Vec::new();
    for _ in 0..n {
        if !r.ok {
            break;
        }
        let joined = r.boolean();
        let size = r.integer() as i32;
        let k = r.count()?;
        let names = (0..k).map(|_| r.bytes()).collect();
        out.push(PartyAnnouncement { joined, size, names });
    }
    r.hex64(b'd');
    r.done().then_some(out)
}

fn read_queue(line: &[u8]) -> Option<QueueResult> {
    let mut r = Reader::new(line);
    if r.word() != b"qp.poll" {
        return None;
    }
    let requeue_suggested = r.boolean();
    let n = r.count()?;
    let mut parties = Vec::new();
    for _ in 0..n {
        if !r.ok {
            break;
        }
        let (size, min_id, max_id) = (r.integer() as i32, r.integer() as i32, r.integer() as i32);
        parties.push(QueueParty { size, min_id, max_id });
    }
    r.hex64(b'd');
    r.done().then_some(QueueResult { parties, requeue_suggested })
}

/// `ask`: the event's result read by `parse`, or `idle` (no caller, no result, or an unreadable one).
fn ask<T>(c: Option<&dyn ServicesCaller>, e: Event, idle: T, parse: impl FnOnce(&[u8]) -> Option<T>) -> T {
    let Some(c) = c else { return idle };
    let event = event_line(&e);
    let got = c.call(event.as_bytes());
    if got.is_empty() {
        return idle;
    }
    match parse(&got) {
        Some(v) => v,
        None => {
            c.unreadable(event.as_bytes(), &got);
            idle
        }
    }
}

fn ask_unit(c: Option<&dyn ServicesCaller>, e: Event, op: &'static [u8]) {
    ask(c, e, (), |got| read_unit(got, op).then_some(()));
}

/// The utilities' clients (`AutoWhoClient`, `PartyChatClient`, `QueueClient` and the two functions).
pub mod client {
    use super::*;

    pub fn aw_enable(c: Option<&dyn ServicesCaller>, on: bool) {
        ask_unit(c, Event::AwEnable(on), b"aw.enable");
    }
    pub fn aw_chat(c: Option<&dyn ServicesCaller>, line: &[u8], now: f64, delay: f64) -> bool {
        ask(c, Event::AwChat { line: line.to_vec(), now, delay }, false, |g| read_bool(g, b"aw.chat"))
    }
    pub fn aw_due(c: Option<&dyn ServicesCaller>, now: f64) -> bool {
        ask(c, Event::AwDue(now), false, |g| read_bool(g, b"aw.due"))
    }
    pub fn aw_sent(c: Option<&dyn ServicesCaller>) {
        ask_unit(c, Event::AwSent, b"aw.sent");
    }
    pub fn aw_failed(c: Option<&dyn ServicesCaller>, now: f64) {
        ask_unit(c, Event::AwFailed(now), b"aw.failed");
    }
    pub fn aw_reset(c: Option<&dyn ServicesCaller>) {
        ask_unit(c, Event::AwReset, b"aw.reset");
    }
    pub fn aw_enabled(c: Option<&dyn ServicesCaller>) -> bool {
        ask(c, Event::AwState, (false, 0), |g| read_state(g, b"aw.state", true)).0
    }
    pub fn aw_pending(c: Option<&dyn ServicesCaller>) -> bool {
        ask(c, Event::AwState, (false, 0), |g| read_state(g, b"aw.state", true)).1 != 0
    }
    pub fn pc_chat(c: Option<&dyn ServicesCaller>, line: &[u8], now: f64) {
        ask_unit(c, Event::PcChat { line: line.to_vec(), now }, b"pc.chat");
    }
    pub fn pc_poll(c: Option<&dyn ServicesCaller>, now: f64) -> Vec<PartyAnnouncement> {
        ask(c, Event::PcPoll(now), Vec::new(), read_poll)
    }
    pub fn pc_reset(c: Option<&dyn ServicesCaller>) {
        ask_unit(c, Event::PcReset, b"pc.reset");
    }
    pub fn qp_set_active(c: Option<&dyn ServicesCaller>, on: bool, now: f64) {
        ask_unit(c, Event::QpActive { on, now }, b"qp.active");
    }
    pub fn qp_active(c: Option<&dyn ServicesCaller>) -> bool {
        ask(c, Event::QpState, (false, 0), |g| read_state(g, b"qp.state", false)).0
    }
    pub fn qp_set_max(c: Option<&dyn ServicesCaller>, n: i32, now: f64) {
        ask_unit(c, Event::QpMax { n, now }, b"qp.max");
    }
    pub fn qp_max(c: Option<&dyn ServicesCaller>) -> i32 {
        ask(c, Event::QpState, (false, 0), |g| read_state(g, b"qp.state", false)).1 as i32
    }
    pub fn qp_spawn(c: Option<&dyn ServicesCaller>, id: i32, now: f64) {
        ask_unit(c, Event::QpSpawn { id, now }, b"qp.spawn");
    }
    pub fn qp_poll(c: Option<&dyn ServicesCaller>, now: f64) -> QueueResult {
        ask(c, Event::QpPoll(now), QueueResult::default(), read_queue)
    }
    pub fn qp_reset(c: Option<&dyn ServicesCaller>) {
        ask_unit(c, Event::QpReset, b"qp.reset");
    }
    /// `maxPartySizeFromMode`.
    pub fn max_party_size_from_mode(c: Option<&dyn ServicesCaller>, mode: &[u8]) -> i32 {
        ask(c, Event::FnMode(mode.to_vec()), 0, |g| {
            let mut r = Reader::new(g);
            let same = r.word() == b"fn.mode";
            let v = r.integer() as i32;
            (same && r.done()).then_some(v)
        })
    }
    /// `isQuickBuyMenu`.
    pub fn is_quick_buy_menu(c: Option<&dyn ServicesCaller>, first_slot: &[u8]) -> bool {
        ask(c, Event::FnQuickBuy(first_slot.to_vec()), false, |g| {
            let mut r = Reader::new(g);
            let same = r.word() == b"fn.quickbuy";
            let v = r.boolean();
            (same && r.done()).then_some(v)
        })
    }
}

/// `resultDigest`: the result's last token, `d` + 16 hex digits.
fn result_digest(result: &[u8]) -> Option<u64> {
    let last = result.rsplit(|&c| c == b' ').next().unwrap_or(result);
    let mut r = Reader::new(last);
    let v = r.hex64(b'd');
    r.done().then_some(v)
}

// ── The identity façade ──────────────────────────────────────────────────────────────────────────

/// `identity::Service`'s state: a copy of the Rust service's, kept by the views.
#[derive(Debug, Default)]
pub struct IdentityFacade {
    state: State,
    in_flight: Option<Job>,
}

impl IdentityFacade {
    /// `decodeView` + `ServicesAccess::applyView`: the digest of the copy over the view's scope, or `None`
    /// for an unreadable view (the copy is then unchanged).
    pub fn apply_view(&mut self, v: &[u8]) -> Option<u64> {
        if !v.split(|&c| c == b'\n').any(|l| l.starts_with(b"vg ") || l == b"vg") {
            return None;
        }
        let (mut state, mut in_flight) = (self.state.clone(), self.in_flight.clone());
        let (touched, name_entry, full) = view::apply(v, &mut state, &mut in_flight).ok()?;
        (self.state, self.in_flight) = (state, in_flight);
        Some(if full {
            digest::identity_full(&self.state)
        } else {
            digest::identity_event(&self.state, &touched, name_entry.as_deref())
        })
    }
    /// `ServicesAccess::clearView`.
    pub fn clear(&mut self) {
        *self = IdentityFacade::default();
    }
    pub fn find(&self, key: &[u8]) -> Option<Profile> {
        self.state.find(key).cloned()
    }
    pub fn find_by_name(&self, name: &[u8]) -> Option<Profile> {
        self.state.find_by_name(name).cloned()
    }
    pub fn nicked(&self) -> Vec<Profile> {
        self.state.nicked()
    }
    pub fn stats(&self) -> ServiceStats {
        self.state.stats()
    }
    /// `ServicesAccess::identityFull`: the digest of everything the façade holds.
    pub fn digest(&self) -> u64 {
        digest::identity_full(&self.state)
    }
}

// ── The driver ───────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverState {
    Unavailable = 0,
    Running = 1,
    Restarted = 2,
    Stopped = 3,
}

fn state_of(v: i32) -> DriverState {
    match v {
        1 => DriverState::Running,
        2 => DriverState::Restarted,
        3 => DriverState::Stopped,
        _ => DriverState::Unavailable,
    }
}

fn is_live(v: i32) -> bool {
    matches!(state_of(v), DriverState::Running | DriverState::Restarted)
}

/// `ServicesDriverStatus`.
#[derive(Clone, Debug)]
pub struct DriverStatus {
    pub state: DriverState,
    pub reason: String,
    pub restarts: u32,
    pub calls: u64,
    pub sections: u64,
    pub view_checks: u64,
    pub requests: u64,
    pub avg_micros: f64,
    pub peak_micros: f64,
    pub build_info: Vec<u8>,
    pub abi: u32,
}

/// `kMaxRestarts`: per game start.
const MAX_RESTARTS: u32 = 1;

#[derive(Debug, Default)]
struct Handles {
    generation: u64,
    restarts: u32,
    utilities: Mutex<RustServices>,
    identity: RustIdentity,
    hooks: IdentityHooks,
}

#[derive(Debug, Default)]
struct Info {
    reason: String,
    peak: f64,
    pump_average: f64,
    pump_count: u64,
    pump_micros: f64,
}

#[derive(Debug, Default)]
struct Shared {
    rust: RwLock<Handles>,
    state: AtomicI32,
    facade: Mutex<IdentityFacade>,
    view: Mutex<(bool, String)>,
    info: Mutex<Info>,
    calls: AtomicU64,
    sections: AtomicU64,
    view_checks: AtomicU64,
    requests: AtomicU64,
    retired: AtomicBool,
}

/// `ServicesDriver`: the Rust services for the utilities and the identity tools, restarted once.
#[derive(Debug, Default)]
pub struct ServicesDriver {
    shared: Arc<Shared>,
}

fn op_of(line: &[u8]) -> String {
    String::from_utf8_lossy(line.split(|&c| c == b' ').next().unwrap_or_default()).into_owned()
}

impl Shared {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Handles> {
        self.rust.read().unwrap_or_else(PoisonError::into_inner)
    }
    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Handles> {
        self.rust.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// `startLocked`.
    fn start_locked(self: &Arc<Self>, h: &mut Handles) -> Result<(), String> {
        let mut u = lock(&h.utilities);
        if !u.create() {
            return Err(u.failure().to_string());
        }
        let mut hooks = h.hooks.clone();
        let me: Weak<Shared> = Arc::downgrade(self);
        // The harness's listener first (`setListenerForTests`): it must count a section before the view
        // shows its effect.
        let listener = hooks.tap.take();
        hooks.tap = Some(Arc::new(move |e: &[u8], r: &[u8], v: &[u8]| {
            if let Some(s) = me.upgrade() {
                if let Some(l) = listener.as_ref().filter(|_| !s.retired.load(Ordering::SeqCst)) {
                    l(e, r, v);
                }
                s.on_section(e, r, v);
            }
        }));
        if !h.identity.create(hooks) {
            u.destroy();
            return Err(h.identity.failure());
        }
        let mut full = Vec::new();
        let mut want = 0u64;
        let ok = h.identity.view(&mut full) == STATUS_OK
            && h.identity.digest(&mut want) == STATUS_OK
            && lock(&self.facade).apply_view(&full) == Some(want);
        if !ok {
            let f = h.identity.failure();
            h.identity.destroy();
            u.destroy();
            return Err(if f.is_empty() {
                "the first view of the Rust identity service does not match it".into()
            } else {
                f
            });
        }
        Ok(())
    }

    /// `fail`.
    fn fail(self: &Arc<Self>, generation: u64, reason: String) {
        let mut h = self.write();
        if generation != h.generation || !is_live(self.state.load(Ordering::SeqCst)) {
            return; // handled already (another thread saw it first)
        }
        h.generation += 1;
        h.identity.abandon();
        lock(&h.utilities).destroy();
        let broken = std::mem::take(&mut *lock(&self.view)).0;
        let mut why = reason;
        if h.restarts < MAX_RESTARTS {
            h.restarts += 1;
            match self.start_locked(&mut h) {
                Ok(()) => {
                    self.state.store(DriverState::Restarted as i32, Ordering::SeqCst);
                    runtime_log(&format!("services: the Rust services failed ({why}); fresh ones took over"));
                    lock(&self.info).reason = why;
                    return;
                }
                Err(start_why) => why += &format!("; the restart failed: {start_why}"),
            }
        } else {
            why += " (after a restart)";
        }
        if broken {
            lock(&self.facade).clear();
        }
        self.state.store(DriverState::Stopped as i32, Ordering::SeqCst);
        runtime_log(&format!("services: the Rust services stopped: {why}"));
        lock(&self.info).reason = why;
    }

    /// `onSection`: a section of the Rust identity service (its worker's thread or the caller's).
    fn on_section(&self, event: &[u8], result: &[u8], v: &[u8]) {
        if self.retired.load(Ordering::SeqCst) {
            return;
        }
        self.sections.fetch_add(1, Ordering::SeqCst);
        if result.starts_with(b"id.begin ") {
            self.requests.fetch_add(1, Ordering::SeqCst);
        }
        if lock(&self.view).0 {
            return; // the next pump restarts; the façade keeps its last good state meanwhile
        }
        let broken = match result_digest(result) {
            None => Some(format!("an unreadable view ({})", op_of(event))),
            Some(want) => match lock(&self.facade).apply_view(v) {
                None => Some(format!("an unreadable view ({})", op_of(event))),
                Some(got) if got != want => Some(format!("the view of {} is not the Rust state", op_of(event))),
                Some(_) => None,
            },
        };
        let mut vb = lock(&self.view);
        match broken {
            None => {
                self.view_checks.fetch_add(1, Ordering::SeqCst);
            }
            Some(b) if !vb.0 => *vb = (true, b),
            Some(_) => {}
        }
    }

    /// `identityCall`.
    fn identity_call(self: &Arc<Self>, f: impl FnOnce(&RustIdentity) -> i32) {
        let (g, why) = {
            let h = self.read();
            if !is_live(self.state.load(Ordering::SeqCst)) || f(&h.identity) == STATUS_OK {
                return;
            }
            (h.generation, h.identity.failure())
        };
        self.fail(g, why);
    }
}

impl ServicesDriver {
    pub fn new() -> Self {
        Self::default()
    }

    /// `start`: the Rust services with these hooks (the harness's `tap` hears every section first; the
    /// runtime sets none).
    pub fn start(&self, hooks: IdentityHooks) -> bool {
        let sh = &self.shared;
        let mut h = sh.write();
        *lock(&sh.info) = Info::default();
        for c in [&sh.calls, &sh.sections, &sh.view_checks, &sh.requests] {
            c.store(0, Ordering::SeqCst);
        }
        *lock(&sh.view) = (false, String::new());
        h.restarts = 0;
        h.generation += 1;
        sh.retired.store(false, Ordering::SeqCst);
        sh.state.store(DriverState::Unavailable as i32, Ordering::SeqCst);
        h.hooks = hooks;
        match sh.start_locked(&mut h) {
            Ok(()) => {
                sh.state.store(DriverState::Running as i32, Ordering::SeqCst);
                let build = String::from_utf8_lossy(lock(&h.utilities).build_info()).into_owned();
                runtime_log(&format!("services: the Rust services drive ({build})"));
                true
            }
            Err(why) => {
                runtime_log(&format!(
                    "services: the Rust services could not start ({why}); the utilities and identity tools are off"
                ));
                lock(&sh.info).reason = why;
                false
            }
        }
    }

    pub fn shutdown(&self) {
        let sh = &self.shared;
        let mut h = sh.write();
        h.generation += 1;
        sh.retired.store(true, Ordering::SeqCst);
        h.identity.destroy(); // joins the worker
        lock(&h.utilities).destroy();
        if is_live(sh.state.load(Ordering::SeqCst)) {
            sh.state.store(DriverState::Stopped as i32, Ordering::SeqCst);
        }
        let mut i = lock(&sh.info);
        if i.reason.is_empty() {
            i.reason = "shut down".into();
        }
    }

    pub fn live(&self) -> bool {
        is_live(self.shared.state.load(Ordering::SeqCst))
    }

    /// The façade (the interface reads the identity state from it).
    pub fn facade(&self) -> MutexGuard<'_, IdentityFacade> {
        lock(&self.shared.facade)
    }

    /// `Service::observe` (an empty key is ignored) through the driver.
    pub fn observe(&self, key: &[u8], name: &[u8], uuid: &[u8], textures_base64: &[u8]) {
        if key.is_empty() {
            return;
        }
        self.shared.identity_call(|id| id.observe(key, name, uuid, textures_base64));
    }
    pub fn request_skin_lookup(&self, key: &[u8]) {
        self.shared.identity_call(|id| id.request(key));
    }
    pub fn on_chat_line(&self, clean_line: &[u8]) {
        self.shared.identity_call(|id| id.chat(clean_line));
    }
    pub fn reset_game(&self) {
        self.shared.identity_call(|id| id.reset());
    }
    pub fn take_announcements(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        self.shared.identity_call(|id| id.take(&mut out));
        out
    }
    pub fn stop(&self) {
        self.shared.identity_call(|id| id.stop());
    }

    /// The digest of the Rust identity service's whole state (`identityForTests().digest`).
    pub fn identity_digest(&self) -> Option<u64> {
        let mut d = 0;
        (self.shared.read().identity.digest(&mut d) == STATUS_OK).then_some(d)
    }

    /// `flush`: once per pump — a broken view or a failed worker restarts the services.
    pub fn flush(&self) {
        let sh = &self.shared;
        if !self.live() {
            return;
        }
        let t0 = steady_now();
        let (generation, why) = {
            let h = sh.read();
            if !self.live() {
                return;
            }
            let mut why = {
                let v = lock(&sh.view);
                if v.0 { v.1.clone() } else { String::new() }
            };
            if why.is_empty() && h.identity.status() != STATUS_OK {
                why = h.identity.failure();
            }
            (h.generation, why)
        };
        if !why.is_empty() {
            sh.fail(generation, why);
        }
        let pump = lock(&sh.info).pump_micros;
        self.account(pump + micros(t0, steady_now()));
        lock(&sh.info).pump_micros = 0.0;
    }

    fn account(&self, us: f64) {
        let mut i = lock(&self.shared.info);
        if us > i.peak {
            i.peak = us;
        }
        const ALPHA: f64 = 0.01;
        i.pump_average = if i.pump_count == 0 { us } else { i.pump_average + ALPHA * (us - i.pump_average) };
        i.pump_count += 1;
    }

    pub fn status(&self) -> DriverStatus {
        let sh = &self.shared;
        let (restarts, build_info, abi) = {
            let h = sh.read();
            let u = lock(&h.utilities);
            (h.restarts, u.build_info().to_vec(), u.abi())
        };
        let i = lock(&sh.info);
        DriverStatus {
            state: state_of(sh.state.load(Ordering::SeqCst)),
            reason: i.reason.clone(),
            restarts,
            calls: sh.calls.load(Ordering::SeqCst),
            sections: sh.sections.load(Ordering::SeqCst),
            view_checks: sh.view_checks.load(Ordering::SeqCst),
            requests: sh.requests.load(Ordering::SeqCst),
            avg_micros: i.pump_average,
            peak_micros: i.peak,
            build_info,
            abi,
        }
    }
}

impl ServicesCaller for ServicesDriver {
    fn call(&self, event: &[u8]) -> Vec<u8> {
        let sh = &self.shared;
        let t0 = steady_now();
        let (generation, got) = {
            let h = sh.read();
            let mut u = lock(&h.utilities);
            if !self.live() || !u.exists() {
                return Vec::new();
            }
            let mut script = event.to_vec();
            script.push(b'\n');
            (h.generation, u.run(&script).ok_or_else(|| u.failure().to_string()))
        };
        let got = got.and_then(|mut g| {
            if g.last() == Some(&b'\n') {
                g.pop();
            }
            if g.is_empty() || g.contains(&b'\n') {
                let what = if g.is_empty() { "nothing" } else { "several results" };
                return Err(format!("the Rust services answered {} with {what}", op_of(event)));
            }
            Ok(g)
        });
        match got {
            Ok(g) => {
                sh.calls.fetch_add(1, Ordering::SeqCst);
                lock(&sh.info).pump_micros += micros(t0, steady_now());
                g
            }
            Err(why) => {
                sh.fail(generation, why);
                Vec::new()
            }
        }
    }

    fn unreadable(&self, event: &[u8], result: &[u8]) {
        let generation = self.shared.read().generation;
        let shown = String::from_utf8_lossy(&result[..result.len().min(60)]).into_owned();
        self.shared.fail(generation, format!("a result of {} that cannot be read ({shown})", op_of(event)));
    }
}

impl Drop for ServicesDriver {
    /// `~ServicesDriver`: the identity service is leaked (the process is ending; its worker may be mid-request).
    fn drop(&mut self) {
        self.shared.write().identity.leak();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::time::Duration;
    use vigil_services::identity::Lookup;
    use vigil_services::service::FetchResult;

    #[test]
    fn utilities_and_identity_run_through_the_driver() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = ServicesDriver::new();
        assert!(d.start(IdentityHooks::default()));
        let c: Option<&dyn ServicesCaller> = Some(&d);
        client::aw_enable(c, true);
        assert!(client::aw_enabled(c));
        assert_eq!(client::max_party_size_from_mode(c, b"Doubles"), 2);
        client::qp_set_active(c, true, 1000.0);
        assert!(client::qp_active(c));
        d.observe(b"k1", b"Name", b"00000000-0000-2000-8000-000000000000", b"");
        d.reset_game();
        d.flush();
        let st = d.status();
        assert_eq!((st.state, st.restarts), (DriverState::Running, 0), "{}", st.reason);
        assert!(st.calls >= 5 && st.view_checks >= 2, "{st:?}");
        d.shutdown();
        assert!(!d.live());
        assert_eq!(result_digest(b"aw.sent d0123456789abcdef"), Some(0x0123_4567_89ab_cdef));
        assert!(read_poll(b"pc.poll 1 1 2 1 6869 d0000000000000000").is_some());
    }

    // ── The C++ suite's (`services`) scenario and failure policy ─────────────────────────────────

    const TEXTURES: &[u8] = b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
    const NICK: &[u8] = b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";
    const TRIGGER: &[u8] = b"Protect your bed and destroy the enemy beds.";

    /// A driver started with the scenario's transport (Notch owns the skin; the counters intersect to
    /// Bravo), each request taking `ms`; and how many requests it sent.
    fn driven(ms: u64) -> (ServicesDriver, Arc<AtomicU32>) {
        let (d, sent) = (ServicesDriver::new(), Arc::new(AtomicU32::new(0)));
        let count = Arc::clone(&sent);
        let hooks = IdentityHooks {
            config: Some(Arc::new(|| Config {
                skin_denick: true,
                auto_lookup: true,
                number_denick: true,
                announce: true,
                bordic_key: b"test-key".to_vec(),
            })),
            fetch: Some(Arc::new(move |url: &[u8]| {
                count.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(ms));
                let url = String::from_utf8_lossy(url);
                let body = if url.contains("sessionserver") {
                    r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#
                } else if url.contains("finals") {
                    r#"{"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]}"#
                } else {
                    r#"{"success":true,"data":[{"name":"Bravo","distance":0},{"name":"Charlie","distance":0}]}"#
                };
                FetchResult { ok: true, status: 200, body: body.into(), error: Vec::new() }
            })),
            pause_ms: 1,
            ..IdentityHooks::default()
        };
        assert!(d.start(hooks), "{}", d.status().reason);
        (d, sent)
    }

    /// Pumps until `done`; gives up after a minute, which only a hang takes, not a slow machine.
    fn wait(d: &ServicesDriver, done: impl Fn() -> bool) -> bool {
        let t0 = std::time::Instant::now();
        loop {
            d.flush();
            if done() {
                return true;
            }
            if t0.elapsed() > Duration::from_secs(60) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    // The façade's guard is a lock: read through these, never twice in one statement.
    fn knows(d: &ServicesDriver, key: &[u8]) -> bool {
        d.facade().find(key).is_some()
    }
    fn requests(d: &ServicesDriver) -> i32 {
        d.facade().stats().requests
    }
    fn looked_up(d: &ServicesDriver, key: &[u8]) -> Option<Vec<u8>> {
        d.facade().find(key).filter(|p| p.skin_lookup == Lookup::Done).map(|p| p.real_name)
    }

    #[test]
    fn the_identity_facade_shows_the_rust_state() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (d, _) = driven(0);
        d.observe(b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555", TEXTURES);
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        d.on_chat_line(b"Victim was Disguised's final #100. FINAL KILL!");
        d.on_chat_line(b"BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!");
        let done = || {
            let f = d.facade();
            f.stats().pending == 0
                && f.find(b"nick").is_some_and(|p| p.skin_lookup == Lookup::Done && p.number_lookup == Lookup::Done)
        };
        assert!(wait(&d, done), "both lookups");
        assert_eq!(d.take_announcements(), [b"Disguised|Notch".to_vec(), b"Disguised|Bravo".to_vec()]);
        d.flush();
        let p = d.facade().find_by_name(b"DISGUISED").expect("the name index");
        assert_eq!(
            (&p.key[..], &p.real_name[..], &p.candidates[..]),
            (&b"nick"[..], &b"Notch"[..], &[b"Bravo".to_vec()][..])
        );
        let nicked = d.facade().nicked().len();
        assert_eq!((nicked, requests(&d)), (1, 3));
        let st = d.status();
        assert!(st.state == DriverState::Running && st.requests == 3 && st.sections > 10, "{st:?}");
        let shown = d.facade().digest();
        assert_eq!((st.view_checks, d.identity_digest()), (st.sections, Some(shown)));
        d.shutdown();
    }

    #[test]
    fn without_the_rust_services_every_answer_is_idle() {
        for c in [None, Some(&ServicesDriver::new() as &dyn ServicesCaller)] {
            client::aw_enable(c, true);
            assert!(!client::aw_chat(c, TRIGGER, 0.0, 0.0) && !client::aw_due(c, 10.0) && !client::aw_pending(c));
            client::qp_set_active(c, true, 0.0);
            assert!(!client::qp_active(c) && client::qp_poll(c, 1000.0).parties.is_empty());
            client::pc_chat(c, b"A has joined (1/16)!", 0.0);
            client::pc_chat(c, b"B has joined (2/16)!", 0.0);
            assert!(client::pc_poll(c, 1000.0).is_empty() && !client::is_quick_buy_menu(c, b"Quick Buy"));
            assert_eq!(client::max_party_size_from_mode(c, b"Doubles"), 0);
        }
        let d = ServicesDriver::new();
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        assert!(!knows(&d, b"nick") && d.take_announcements().is_empty());
        assert_eq!(d.status().state, DriverState::Unavailable);
    }

    #[test]
    fn a_failure_restarts_the_services_once_then_stops_them() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (d, _) = driven(0);
        let c: Option<&dyn ServicesCaller> = Some(&d);
        client::aw_enable(c, true);
        assert!(client::aw_chat(c, TRIGGER, 1000.0, 400.0) && client::aw_pending(c));
        assert!(!lock(&d.shared.read().utilities).selftest_panic(), "the Rust services panic");
        assert!(!client::aw_due(c, 1400.0), "the call that found the failure answers idle");
        let st = d.status();
        assert!(st.state == DriverState::Restarted && st.restarts == 1 && st.reason.contains("panicked"), "{st:?}");
        client::aw_enable(c, true);
        assert!(client::aw_chat(c, TRIGGER, 5000.0, 0.0) && client::aw_due(c, 5000.0), "fresh services answer");
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        assert!(wait(&d, || looked_up(&d, b"nick").as_deref() == Some(b"Notch")), "and the fresh identity service");
        lock(&d.shared.read().utilities).selftest_panic();
        client::aw_enable(c, true);
        let st = d.status();
        assert!(
            st.state == DriverState::Stopped && st.restarts == 1 && st.reason.contains("after a restart"),
            "{st:?}"
        );
        assert!(!client::aw_chat(c, TRIGGER, 9000.0, 0.0) && !client::aw_due(c, 9000.0), "idle answers");
        assert!(looked_up(&d, b"nick").is_some(), "the façade keeps what it showed");
        let asked = requests(&d);
        d.observe(b"later", b"Later", NICK, TEXTURES);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!knows(&d, b"later") && requests(&d) == asked, "nothing is observed or requested any more");
        d.shutdown();
    }

    #[test]
    fn a_worker_panic_a_broken_view_and_an_unreadable_result_restart_the_services() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // The worker panics on its next job: the pump notices, the façade shows the fresh service.
        let (d, _) = driven(0);
        d.observe(b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555", TEXTURES);
        assert_eq!(d.shared.read().identity.selftest_panic(1), STATUS_OK);
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        assert!(wait(&d, || d.status().state == DriverState::Restarted), "{:?}", d.status());
        assert!(d.status().reason.contains("worker panicked"), "{:?}", d.status());
        assert!(!knows(&d, b"real") && !knows(&d, b"nick"));
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        assert!(wait(&d, || looked_up(&d, b"nick").as_deref() == Some(b"Notch")), "looked up by the fresh service");
        d.shutdown();
        // A view that is not the Rust state.
        let (d, _) = driven(0);
        d.observe(b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555", b"");
        let mut view = Vec::new();
        assert_eq!(d.shared.read().identity.view(&mut view), STATUS_OK);
        d.shared.on_section(b"id.reset", b"id.reset d0000000000000000", &view);
        d.flush();
        let st = d.status();
        assert!(st.state == DriverState::Restarted && st.reason.contains("the view of id.reset"), "{st:?}");
        let shown = d.facade().digest();
        assert_eq!(d.identity_digest(), Some(shown), "the façade holds the fresh service's state");
        d.shutdown();
        // A result the client cannot read.
        struct Garbling<'a>(&'a ServicesDriver);
        impl ServicesCaller for Garbling<'_> {
            fn call(&self, event: &[u8]) -> Vec<u8> {
                self.0.call(event);
                b"aw.chat maybe d0".to_vec()
            }
            fn unreadable(&self, event: &[u8], result: &[u8]) {
                self.0.unreadable(event, result);
            }
        }
        let (d, _) = driven(0);
        assert!(!client::aw_chat(Some(&Garbling(&d)), TRIGGER, 1000.0, 0.0), "answered idle");
        let st = d.status();
        assert!(st.state == DriverState::Restarted && st.reason.contains("cannot be read"), "{st:?}");
        d.shutdown();
    }

    /// The abandoned worker finishes its request against the old state; nothing of it reaches the façade.
    #[test]
    fn a_restart_during_a_request_changes_nothing() {
        let _serial = crate::log::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (d, sent) = driven(300);
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        assert!(wait(&d, || requests(&d) == 1 && sent.load(Ordering::SeqCst) == 1), "a request in flight");
        lock(&d.shared.read().utilities).selftest_panic();
        client::aw_enable(Some(&d), true); // the call notices: restart
        assert_eq!(d.status().state, DriverState::Restarted);
        std::thread::sleep(Duration::from_millis(450));
        assert!(!knows(&d, b"nick") && requests(&d) == 0);
        assert_eq!(sent.load(Ordering::SeqCst), 1, "it was sent once");
        d.shutdown();
        d.observe(b"nick", b"Disguised", NICK, TEXTURES);
        client::aw_enable(Some(&d), true);
        let answered = client::aw_chat(Some(&d), TRIGGER, 0.0, 0.0);
        assert!(!answered && !knows(&d, b"nick"), "after shutdown nothing answers");
        assert_eq!(d.status().state, DriverState::Stopped);
    }
}

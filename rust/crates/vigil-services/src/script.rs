//! The services script (P6_PLAN.md §3.3): one text language for the shadow in `Vigil.dll`
//! (`vigil_rs_services_run`), the offline harness (`VigilServices`) and the native runner
//! (`vigil-services run`). Its C++ twin is `src/shadow/services_script.cpp`.
//!
//! A script is lines of **events**; running it gives one **result** line per event. Tokens are
//! separated by one space: integers in decimal, booleans `0`/`1`, doubles as `x` and the 16 hex
//! digits of their bits, byte strings in lower-case hex (`-` when empty), digests as `d` and 16 hex
//! digits. Blank lines and lines starting with `#` are skipped; `session <n>` starts a new session
//! (fresh services) and is echoed.
//!
//! | Event | Result |
//! |---|---|
//! | `aw.enable <b>`, `aw.sent`, `aw.failed <now>`, `aw.reset` | `<op> <digest>` |
//! | `aw.chat <line> <now> <delay>`, `aw.due <now>` | `<op> <bool> <digest>` |
//! | `pc.chat <line> <now>`, `pc.reset` | `<op> <digest>` |
//! | `pc.poll <now>` | `pc.poll <n> {<joined> <size> <k> <name>…}… <digest>` |
//! | `qp.active <b> <now>`, `qp.max <n> <now>`, `qp.spawn <id> <now>`, `qp.reset` | `<op> <digest>` |
//! | `qp.poll <now>` | `qp.poll <requeue> <n> {<size> <min> <max>}… <digest>` |
//! | `aw.state` | `aw.state <enabled> <pending>` |
//! | `qp.state` | `qp.state <active> <max party size>` |
//! | `fn.mode <text>`, `fn.quickbuy <text>` | `<op> <int>` / `<op> <bool>` |
//! | `act.add <kind> <highlight> <now> <text>`, `act.clear` | `<op> <digest>` |
//! | `act.recent <max>`, `act.recentkind <kind> <max>` | `<op> <n> {<kind> <highlight> <time> <text>}…` |
//! | `act.count <kind>` | `act.count <int>` |
//! | `id.observe <key> <name> <uuid> <textures> <cfg> <now>` | `id.observe r<clock reads> <digest>` |
//! | `id.request <key> <cfg>`, `id.chat <line> <cfg>`, `id.reset`, `id.stop`, `id.end <ok> <status> <error>` | `<op> <digest>` |
//! | `id.take` | `id.take <n> <announcement>… <digest>` |
//! | `id.job` | `id.job <has> [<type> <key> <arg> <kind>] <digest>` |
//! | `id.begin <key> <now>` | `id.begin <url> <digest>` |
//! | `id.done <ok> <status> <body> <error> <cfg> <now>` | `id.done <log line> r<clock reads> <digest>` |
//! | `id.final` | `id.final <digest of everything>` |
//!
//! `aw.state` and `qp.state` only read (P7A completion: with the C++ objects gone, the DLL's clients
//! read the getters `UtilitiesRuntime` uses from the Rust state; P7A_COMPLETION_PLAN.md §3.2).
//!
//! `<cfg>` is five tokens: skin denicker, look up automatically, number denicker, announce (`0`/`1`)
//! and the Bordic key (bytes). `<now>` in an identity event is the clock value the C++ section read,
//! or `-` when it read none; the result counts the reads this side made, so a read where C++ made
//! none (or the reverse) is a difference.

use crate::digest;
use crate::service::{Config, FetchResult, Job, JobType, State};
use crate::text::{hex, lower, unhex};
use crate::utilities::{
    Activity, AutoWho, Kind, PartyChatDetector, QueuePartyDetector, is_quick_buy_menu, max_party_size_from_mode,
};

/// Every service, as the shadow holds them.
#[derive(Debug, Default)]
pub struct Services {
    pub auto_who: AutoWho,
    pub party: PartyChatDetector,
    pub queue: QueuePartyDetector,
    pub activity: Activity,
    pub identity: State,
    /// The job the worker took last (`id.job`), whose request and result follow.
    in_flight: Option<Job>,
}

/// One parsed event.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Session(i64),
    AwEnable(bool),
    AwChat { line: Vec<u8>, now: f64, delay: f64 },
    AwDue(f64),
    AwSent,
    AwFailed(f64),
    AwReset,
    AwState,
    PcChat { line: Vec<u8>, now: f64 },
    PcPoll(f64),
    PcReset,
    QpActive { on: bool, now: f64 },
    QpMax { n: i32, now: f64 },
    QpSpawn { id: i32, now: f64 },
    QpPoll(f64),
    QpReset,
    QpState,
    FnMode(Vec<u8>),
    FnQuickBuy(Vec<u8>),
    ActAdd { kind: Kind, highlight: bool, now: f64, text: Vec<u8> },
    ActRecent(i32),
    ActRecentKind { kind: Kind, max: i32 },
    ActCount(Kind),
    ActClear,
    IdObserve { key: Vec<u8>, name: Vec<u8>, uuid: Vec<u8>, textures: Vec<u8>, cfg: Config, now: Option<f64> },
    IdRequest { key: Vec<u8>, cfg: Config },
    IdChat { line: Vec<u8>, cfg: Config },
    IdReset,
    IdTake,
    IdStop,
    IdJob,
    IdBegin { key: Vec<u8>, now: f64 },
    IdEnd { ok: bool, status: i32, error: Vec<u8> },
    IdDone { r: FetchResult, cfg: Config, now: Option<f64> },
    IdFinal,
}

// ── Tokens ───────────────────────────────────────────────────────────────────────────────────

pub fn tok_bool(b: bool) -> &'static str {
    if b { "1" } else { "0" }
}

pub fn tok_num(v: f64) -> String {
    format!("x{:016x}", v.to_bits())
}

pub fn tok_bytes(s: &[u8]) -> String {
    if s.is_empty() { "-".to_string() } else { hex(s) }
}

pub fn tok_digest(v: u64) -> String {
    format!("d{v:016x}")
}

pub fn tok_cfg(c: &Config) -> String {
    format!(
        "{} {} {} {} {}",
        tok_bool(c.skin_denick),
        tok_bool(c.auto_lookup),
        tok_bool(c.number_denick),
        tok_bool(c.announce),
        tok_bytes(&c.bordic_key)
    )
}

struct Tokens<'a> {
    it: std::slice::Split<'a, u8, fn(&u8) -> bool>,
}

fn is_sep(c: &u8) -> bool {
    *c == b' '
}

impl<'a> Tokens<'a> {
    fn new(line: &'a [u8]) -> Tokens<'a> {
        Tokens { it: line.split(is_sep as fn(&u8) -> bool) }
    }
    fn next(&mut self) -> Result<&'a [u8], String> {
        self.it.next().ok_or_else(|| "missing field".to_string())
    }
    fn end(&mut self) -> Result<(), String> {
        match self.it.next() {
            None => Ok(()),
            Some(_) => Err("extra fields".into()),
        }
    }
    fn bool(&mut self) -> Result<bool, String> {
        match self.next()? {
            b"0" => Ok(false),
            b"1" => Ok(true),
            _ => Err("not a boolean".into()),
        }
    }
    fn int(&mut self) -> Result<i64, String> {
        let t = self.next()?;
        let s = std::str::from_utf8(t).map_err(|_| "not an integer")?;
        s.parse::<i64>().map_err(|_| "not an integer".to_string())
    }
    fn i32(&mut self) -> Result<i32, String> {
        i32::try_from(self.int()?).map_err(|_| "integer out of range".to_string())
    }
    fn num(&mut self) -> Result<f64, String> {
        let t = self.next()?;
        let h = t.strip_prefix(b"x").filter(|h| h.len() == 16).ok_or("not a number")?;
        let s = std::str::from_utf8(h).map_err(|_| "not a number")?;
        u64::from_str_radix(s, 16).map(f64::from_bits).map_err(|_| "not a number".to_string())
    }
    fn opt_num(&mut self) -> Result<Option<f64>, String> {
        let t = self.next()?;
        if t == b"-" {
            return Ok(None);
        }
        let h = t.strip_prefix(b"x").filter(|h| h.len() == 16).ok_or("not a number")?;
        let s = std::str::from_utf8(h).map_err(|_| "not a number")?;
        u64::from_str_radix(s, 16).map(|b| Some(f64::from_bits(b))).map_err(|_| "not a number".to_string())
    }
    fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let t = self.next()?;
        if t == b"-" {
            return Ok(Vec::new());
        }
        unhex(t).ok_or_else(|| "not a hex string".to_string())
    }
    fn kind(&mut self) -> Result<Kind, String> {
        Kind::from_index(self.int()?).ok_or_else(|| "unknown activity kind".to_string())
    }
    fn cfg(&mut self) -> Result<Config, String> {
        Ok(Config {
            skin_denick: self.bool()?,
            auto_lookup: self.bool()?,
            number_denick: self.bool()?,
            announce: self.bool()?,
            bordic_key: self.bytes()?,
        })
    }
}

/// One event line (without its newline).
pub fn parse_event(line: &[u8]) -> Result<Event, String> {
    let mut t = Tokens::new(line);
    let op = t.next()?;
    let e = match op {
        b"session" => Event::Session(t.int()?),
        b"aw.enable" => Event::AwEnable(t.bool()?),
        b"aw.chat" => Event::AwChat { line: t.bytes()?, now: t.num()?, delay: t.num()? },
        b"aw.due" => Event::AwDue(t.num()?),
        b"aw.sent" => Event::AwSent,
        b"aw.failed" => Event::AwFailed(t.num()?),
        b"aw.reset" => Event::AwReset,
        b"aw.state" => Event::AwState,
        b"pc.chat" => Event::PcChat { line: t.bytes()?, now: t.num()? },
        b"pc.poll" => Event::PcPoll(t.num()?),
        b"pc.reset" => Event::PcReset,
        b"qp.active" => Event::QpActive { on: t.bool()?, now: t.num()? },
        b"qp.max" => Event::QpMax { n: t.i32()?, now: t.num()? },
        b"qp.spawn" => Event::QpSpawn { id: t.i32()?, now: t.num()? },
        b"qp.poll" => Event::QpPoll(t.num()?),
        b"qp.reset" => Event::QpReset,
        b"qp.state" => Event::QpState,
        b"fn.mode" => Event::FnMode(t.bytes()?),
        b"fn.quickbuy" => Event::FnQuickBuy(t.bytes()?),
        b"act.add" => Event::ActAdd { kind: t.kind()?, highlight: t.bool()?, now: t.num()?, text: t.bytes()? },
        b"act.recent" => Event::ActRecent(t.i32()?),
        b"act.recentkind" => Event::ActRecentKind { kind: t.kind()?, max: t.i32()? },
        b"act.count" => Event::ActCount(t.kind()?),
        b"act.clear" => Event::ActClear,
        b"id.observe" => Event::IdObserve {
            key: t.bytes()?,
            name: t.bytes()?,
            uuid: t.bytes()?,
            textures: t.bytes()?,
            cfg: t.cfg()?,
            now: t.opt_num()?,
        },
        b"id.request" => Event::IdRequest { key: t.bytes()?, cfg: t.cfg()? },
        b"id.chat" => Event::IdChat { line: t.bytes()?, cfg: t.cfg()? },
        b"id.reset" => Event::IdReset,
        b"id.take" => Event::IdTake,
        b"id.stop" => Event::IdStop,
        b"id.job" => Event::IdJob,
        b"id.begin" => Event::IdBegin { key: t.bytes()?, now: t.num()? },
        b"id.end" => Event::IdEnd { ok: t.bool()?, status: t.i32()?, error: t.bytes()? },
        b"id.done" => {
            let ok = t.bool()?;
            let status = t.i32()?;
            let body = t.bytes()?;
            let error = t.bytes()?;
            Event::IdDone { r: FetchResult { ok, status, body, error }, cfg: t.cfg()?, now: t.opt_num()? }
        }
        b"id.final" => Event::IdFinal,
        _ => return Err(format!("unknown event \"{}\"", String::from_utf8_lossy(op))),
    };
    t.end()?;
    Ok(e)
}

/// Every event of a script, or the first line that is refused (nothing is applied).
pub fn parse_script(script: &[u8]) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    for (n, raw) in script.split(|&c| c == b'\n').enumerate() {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        out.push(parse_event(line).map_err(|e| format!("line {}: {e}", n + 1))?);
    }
    Ok(out)
}

fn opt_num(v: Option<f64>) -> String {
    v.map_or_else(|| "-".to_string(), tok_num)
}

/// The script line of an event (the inverse of [`parse_event`]). The threaded identity service writes
/// its sections with it (P7_PLAN.md §3.3), so a tapped stream is a script.
pub fn event_line(e: &Event) -> String {
    match e {
        Event::Session(n) => format!("session {n}"),
        Event::AwEnable(on) => format!("aw.enable {}", tok_bool(*on)),
        Event::AwChat { line, now, delay } => {
            format!("aw.chat {} {} {}", tok_bytes(line), tok_num(*now), tok_num(*delay))
        }
        Event::AwDue(now) => format!("aw.due {}", tok_num(*now)),
        Event::AwSent => "aw.sent".into(),
        Event::AwFailed(now) => format!("aw.failed {}", tok_num(*now)),
        Event::AwReset => "aw.reset".into(),
        Event::AwState => "aw.state".into(),
        Event::PcChat { line, now } => format!("pc.chat {} {}", tok_bytes(line), tok_num(*now)),
        Event::PcPoll(now) => format!("pc.poll {}", tok_num(*now)),
        Event::PcReset => "pc.reset".into(),
        Event::QpActive { on, now } => format!("qp.active {} {}", tok_bool(*on), tok_num(*now)),
        Event::QpMax { n, now } => format!("qp.max {n} {}", tok_num(*now)),
        Event::QpSpawn { id, now } => format!("qp.spawn {id} {}", tok_num(*now)),
        Event::QpPoll(now) => format!("qp.poll {}", tok_num(*now)),
        Event::QpReset => "qp.reset".into(),
        Event::QpState => "qp.state".into(),
        Event::FnMode(t) => format!("fn.mode {}", tok_bytes(t)),
        Event::FnQuickBuy(t) => format!("fn.quickbuy {}", tok_bytes(t)),
        Event::ActAdd { kind, highlight, now, text } => {
            format!("act.add {} {} {} {}", *kind as i32, tok_bool(*highlight), tok_num(*now), tok_bytes(text))
        }
        Event::ActRecent(max) => format!("act.recent {max}"),
        Event::ActRecentKind { kind, max } => format!("act.recentkind {} {max}", *kind as i32),
        Event::ActCount(kind) => format!("act.count {}", *kind as i32),
        Event::ActClear => "act.clear".into(),
        Event::IdObserve { key, name, uuid, textures, cfg, now } => format!(
            "id.observe {} {} {} {} {} {}",
            tok_bytes(key),
            tok_bytes(name),
            tok_bytes(uuid),
            tok_bytes(textures),
            tok_cfg(cfg),
            opt_num(*now)
        ),
        Event::IdRequest { key, cfg } => format!("id.request {} {}", tok_bytes(key), tok_cfg(cfg)),
        Event::IdChat { line, cfg } => format!("id.chat {} {}", tok_bytes(line), tok_cfg(cfg)),
        Event::IdReset => "id.reset".into(),
        Event::IdTake => "id.take".into(),
        Event::IdStop => "id.stop".into(),
        Event::IdJob => "id.job".into(),
        Event::IdBegin { key, now } => format!("id.begin {} {}", tok_bytes(key), tok_num(*now)),
        Event::IdEnd { ok, status, error } => format!("id.end {} {status} {}", tok_bool(*ok), tok_bytes(error)),
        Event::IdDone { r, cfg, now } => format!(
            "id.done {} {} {} {} {} {}",
            tok_bool(r.ok),
            r.status,
            tok_bytes(&r.body),
            tok_bytes(&r.error),
            tok_cfg(cfg),
            opt_num(*now)
        ),
        Event::IdFinal => "id.final".into(),
    }
}

// ── Identity results (shared by the runner and the threaded service's tap) ───────────────────

fn globals_digest(s: &State) -> String {
    tok_digest(digest::identity_event(s, &[], None))
}

/// `id.observe r<reads> <digest>`.
pub fn result_observe(s: &State, key: &[u8], name: &[u8], reads: u32) -> String {
    let entry = (!name.is_empty()).then(|| lower(name));
    let d = digest::identity_event(s, std::slice::from_ref(&key.to_vec()), entry.as_deref());
    format!("id.observe r{reads} {}", tok_digest(d))
}

/// `id.request <digest>`.
pub fn result_request(s: &State, key: &[u8]) -> String {
    format!("id.request {}", tok_digest(digest::identity_event(s, std::slice::from_ref(&key.to_vec()), None)))
}

/// `id.chat <digest>` over the profile the line reached, if any.
pub fn result_chat(s: &State, touched: &[Vec<u8>]) -> String {
    format!("id.chat {}", tok_digest(digest::identity_event(s, touched, None)))
}

/// `id.reset <digest of everything>`.
pub fn result_reset(s: &State) -> String {
    format!("id.reset {}", tok_digest(digest::identity_full(s)))
}

/// `id.take <n> <announcement>… <digest>`.
pub fn result_take(s: &State, taken: &[Vec<u8>]) -> String {
    let mut out = format!("id.take {}", taken.len());
    for x in taken {
        out.push(' ');
        out.push_str(&tok_bytes(x));
    }
    out + " " + &globals_digest(s)
}

/// `id.stop <digest>`.
pub fn result_stop(s: &State) -> String {
    format!("id.stop {}", globals_digest(s))
}

/// `id.job <has> [<type> <key> <arg> <kind>] <digest>`.
pub fn result_job(s: &State, job: Option<&Job>) -> String {
    let mut out = String::from("id.job ");
    match job {
        Some(j) => out += &format!("1 {}", job_tokens(j)),
        None => out += "0",
    }
    out + " " + &globals_digest(s)
}

/// `id.begin <url> <digest>`.
pub fn result_begin(s: &State, url: &[u8]) -> String {
    format!("id.begin {} {}", tok_bytes(url), globals_digest(s))
}

/// `id.end <digest>`.
pub fn result_end(s: &State) -> String {
    format!("id.end {}", globals_digest(s))
}

/// `id.done <log line> r<reads> <digest>` over the job's profile.
pub fn result_done(s: &State, line: Option<&[u8]>, reads: u32, touched: &[Vec<u8>]) -> String {
    let d = digest::identity_event(s, touched, None);
    format!("id.done {} r{reads} {}", tok_bytes(line.unwrap_or_default()), tok_digest(d))
}

/// A clock that returns the recorded value and counts the reads.
struct Replay {
    value: Option<f64>,
    reads: u32,
}

impl Replay {
    fn read(&mut self) -> f64 {
        self.reads += 1;
        self.value.unwrap_or(0.0)
    }
}

fn kind_entries(entries: &[crate::utilities::ActivityEntry], op: &str) -> String {
    let mut s = format!("{op} {}", entries.len());
    for e in entries {
        s += &format!(" {} {} {} {}", e.kind as i32, tok_bool(e.highlight), tok_num(e.time_ms), tok_bytes(&e.text));
    }
    s
}

impl Services {
    /// Applies one event and returns its result line (without a newline).
    pub fn apply(&mut self, e: &Event) -> String {
        match e {
            Event::Session(n) => {
                *self = Services::default();
                format!("session {n}")
            }
            Event::AwEnable(on) => {
                self.auto_who.set_enabled(*on);
                format!("aw.enable {}", tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwChat { line, now, delay } => {
                let r = self.auto_who.on_chat(line, *now, *delay);
                format!("aw.chat {} {}", tok_bool(r), tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwDue(now) => {
                let r = self.auto_who.due(*now);
                format!("aw.due {} {}", tok_bool(r), tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwSent => {
                self.auto_who.mark_sent();
                format!("aw.sent {}", tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwFailed(now) => {
                self.auto_who.mark_failed(*now);
                format!("aw.failed {}", tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwReset => {
                self.auto_who.reset();
                format!("aw.reset {}", tok_digest(digest::auto_who(&self.auto_who)))
            }
            Event::AwState => {
                format!("aw.state {} {}", tok_bool(self.auto_who.enabled()), tok_bool(self.auto_who.pending()))
            }
            Event::PcChat { line, now } => {
                self.party.on_chat(line, *now);
                format!("pc.chat {}", tok_digest(digest::party_chat(&self.party)))
            }
            Event::PcPoll(now) => {
                let out = self.party.poll(*now);
                let mut s = format!("pc.poll {}", out.len());
                for a in &out {
                    s += &format!(" {} {} {}", tok_bool(a.joined), a.size, a.names.len());
                    for n in &a.names {
                        s += " ";
                        s += &tok_bytes(n);
                    }
                }
                s + " " + &tok_digest(digest::party_chat(&self.party))
            }
            Event::PcReset => {
                self.party.reset();
                format!("pc.reset {}", tok_digest(digest::party_chat(&self.party)))
            }
            Event::QpActive { on, now } => {
                self.queue.set_active(*on, *now);
                format!("qp.active {}", tok_digest(digest::queue(&self.queue)))
            }
            Event::QpMax { n, now } => {
                self.queue.set_max_party_size(*n, *now);
                format!("qp.max {}", tok_digest(digest::queue(&self.queue)))
            }
            Event::QpSpawn { id, now } => {
                self.queue.on_spawn(*id, *now);
                format!("qp.spawn {}", tok_digest(digest::queue(&self.queue)))
            }
            Event::QpPoll(now) => {
                let r = self.queue.poll(*now);
                let mut s = format!("qp.poll {} {}", tok_bool(r.requeue_suggested), r.parties.len());
                for p in &r.parties {
                    s += &format!(" {} {} {}", p.size, p.min_id, p.max_id);
                }
                s + " " + &tok_digest(digest::queue(&self.queue))
            }
            Event::QpReset => {
                self.queue.reset();
                format!("qp.reset {}", tok_digest(digest::queue(&self.queue)))
            }
            Event::QpState => format!("qp.state {} {}", tok_bool(self.queue.active()), self.queue.max_party_size()),
            Event::FnMode(t) => format!("fn.mode {}", max_party_size_from_mode(t)),
            Event::FnQuickBuy(t) => format!("fn.quickbuy {}", tok_bool(is_quick_buy_menu(t))),
            Event::ActAdd { kind, highlight, now, text } => {
                self.activity.add(*kind, text.clone(), *highlight, *now);
                format!("act.add {}", tok_digest(digest::activity(&self.activity)))
            }
            Event::ActRecent(max) => kind_entries(&self.activity.recent(*max), "act.recent"),
            Event::ActRecentKind { kind, max } => kind_entries(&self.activity.recent_of(*kind, *max), "act.recentkind"),
            Event::ActCount(kind) => format!("act.count {}", self.activity.count(*kind)),
            Event::ActClear => {
                self.activity.clear();
                format!("act.clear {}", tok_digest(digest::activity(&self.activity)))
            }
            Event::IdObserve { key, name, uuid, textures, cfg, now } => {
                let mut clock = Replay { value: *now, reads: 0 };
                self.identity.observe(key, name, uuid, textures, cfg, &mut || clock.read());
                result_observe(&self.identity, key, name, clock.reads)
            }
            Event::IdRequest { key, cfg } => {
                self.identity.request_skin_lookup(key, cfg);
                result_request(&self.identity, key)
            }
            Event::IdChat { line, cfg } => {
                let (touched, _) = self.identity.on_chat_line(line, cfg);
                let touched: Vec<Vec<u8>> = touched.into_iter().collect();
                result_chat(&self.identity, &touched)
            }
            Event::IdReset => {
                self.identity.reset_game();
                result_reset(&self.identity)
            }
            Event::IdTake => {
                let a = self.identity.take_announcements();
                result_take(&self.identity, &a)
            }
            Event::IdStop => {
                self.identity.stop();
                result_stop(&self.identity)
            }
            Event::IdJob => {
                self.in_flight = self.identity.take_job();
                result_job(&self.identity, self.in_flight.as_ref())
            }
            Event::IdBegin { key, now } => {
                let url = match &self.in_flight {
                    Some(j) => State::request_url(j, if j.ty == JobType::Number { key } else { &[] }),
                    None => Vec::new(),
                };
                self.identity.request_begin(*now);
                result_begin(&self.identity, &url)
            }
            Event::IdEnd { ok, status, error } => {
                self.identity.request_end(*ok, *status, error);
                result_end(&self.identity)
            }
            Event::IdDone { r, cfg, now } => {
                let mut clock = Replay { value: *now, reads: 0 };
                let job = self.in_flight.take();
                let (line, touched) = match &job {
                    Some(j) => (self.identity.complete(j, r, cfg, &mut || clock.read()), vec![j.key.clone()]),
                    None => (None, Vec::new()),
                };
                result_done(&self.identity, line.as_deref(), clock.reads, &touched)
            }
            Event::IdFinal => format!("id.final {}", tok_digest(digest::identity_full(&self.identity))),
        }
    }

    /// Runs a script: every line is parsed first (a refused script changes nothing), then applied.
    pub fn run(&mut self, script: &[u8]) -> Result<Vec<u8>, String> {
        let events = parse_script(script)?;
        let mut out = Vec::new();
        for e in &events {
            out.extend_from_slice(self.apply(e).as_bytes());
            out.push(b'\n');
        }
        Ok(out)
    }
}

/// `Job` as the script writes it.
pub fn job_tokens(j: &Job) -> String {
    format!("{} {} {} {}", j.ty as i32, tok_bytes(&j.key), tok_bytes(&j.arg), tok_bytes(&j.kind))
}

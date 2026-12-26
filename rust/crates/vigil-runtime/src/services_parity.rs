//! `vigil-runtime-harness services`: the sessions of `vigil-testgen services` through this runtime's own utility clients and services
//! driver, against the frozen reference (`tests/fixtures/services-reference`), which holds what the C++ runtime did.
//!
//! * a utility session: each event is called on the client of the same name; the event it writes, the driver's result and the answer
//!   the client reads from it must be the reference's;
//! * an identity session: the calls of the stream through [`ServicesDriver`], with the settings and the transport's answers from the
//!   stream. A quiescent session (even numbers: the worker finishes before the next call, one counting clock) must give the same
//!   events and results, line for line; a free-running one must replay to its own results. In both every view is applied and checked,
//!   the façade ends as the service's state and the transport is asked for the URLs of the sections.

use crate::parts::services::IdentityHooks;
use crate::services::{DriverState, ServicesCaller, ServicesDriver, client};
use std::collections::{HashMap, VecDeque};
use std::io::BufRead;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use vigil_services::script::{self, Event, tok_bool, tok_bytes, tok_digest};
use vigil_services::service::{Config, FetchResult};

type Line = (Vec<u8>, Vec<u8>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn show(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.len().min(300)]).into_owned()
}

/// "<kind> <session> <lines> <events> <results>": FNV-1a 64 over each line and a newline.
fn digest_line(kind: char, session: usize, lines: &[Line]) -> String {
    let fold = |h: u64, b: &[u8]| {
        b.iter().chain(b"\n").fold(h, |h, &c| (h ^ u64::from(c)).wrapping_mul(0x0000_0100_0000_01B3))
    };
    let (e, r) =
        lines.iter().fold((0xCBF2_9CE4_8422_2325, 0xCBF2_9CE4_8422_2325), |(e, r), l| (fold(e, &l.0), fold(r, &l.1)));
    format!("{kind} {session} {} {e:016x} {r:016x}", lines.len())
}

/// The first line that differs from the reference's.
fn first_difference(cpp: &[Line], ours: &[Line]) -> Option<String> {
    let none = (b"(none)".to_vec(), Vec::new());
    (0..cpp.len().max(ours.len())).find_map(|i| {
        let (c, o) = (cpp.get(i).unwrap_or(&none), ours.get(i).unwrap_or(&none));
        let (what, c, o) = if c.0 != o.0 { ("event", &c.0, &o.0) } else { ("result", &c.1, &o.1) };
        (c != o).then(|| format!("{what} {}: the C++ side: {}\n     this runtime: {}", i + 1, show(c), show(o)))
    })
}

/// `test::Recording`: the driver with every call and its result kept.
struct Recording<'a> {
    driver: &'a ServicesDriver,
    lines: Mutex<Vec<Line>>,
}

impl ServicesCaller for Recording<'_> {
    fn call(&self, event: &[u8]) -> Vec<u8> {
        let result = self.driver.call(event);
        lock(&self.lines).push((event.to_vec(), result.clone()));
        result
    }
    fn unreadable(&self, event: &[u8], result: &[u8]) {
        self.driver.unreadable(event, result);
    }
}

/// The client's call for a utility event, and its answer in the result line's tokens ("" for none).
fn call_client(c: Option<&dyn ServicesCaller>, e: &Event) -> Option<String> {
    let flag = |b: bool| tok_bool(b).to_string();
    let mut answer = String::new();
    match e {
        Event::AwEnable(on) => client::aw_enable(c, *on),
        Event::AwChat { line, now, delay } => answer = flag(client::aw_chat(c, line, *now, *delay)),
        Event::AwDue(now) => answer = flag(client::aw_due(c, *now)),
        Event::AwSent => client::aw_sent(c),
        Event::AwFailed(now) => client::aw_failed(c, *now),
        Event::AwReset => client::aw_reset(c),
        Event::PcChat { line, now } => client::pc_chat(c, line, *now),
        Event::PcPoll(now) => {
            let found = client::pc_poll(c, *now);
            answer = found.len().to_string();
            for a in found {
                answer += &format!(" {} {} {}", tok_bool(a.joined), a.size, a.names.len());
                a.names.iter().for_each(|n| answer += &format!(" {}", tok_bytes(n)));
            }
        }
        Event::PcReset => client::pc_reset(c),
        Event::QpActive { on, now } => client::qp_set_active(c, *on, *now),
        Event::QpMax { n, now } => client::qp_set_max(c, *n, *now),
        Event::QpSpawn { id, now } => client::qp_spawn(c, *id, *now),
        Event::QpPoll(now) => {
            let q = client::qp_poll(c, *now);
            answer = format!("{} {}", tok_bool(q.requeue_suggested), q.parties.len());
            q.parties.iter().for_each(|p| answer += &format!(" {} {} {}", p.size, p.min_id, p.max_id));
        }
        Event::QpReset => client::qp_reset(c),
        Event::FnMode(mode) => answer = client::max_party_size_from_mode(c, mode).to_string(),
        Event::FnQuickBuy(name) => answer = flag(client::is_quick_buy_menu(c, name)),
        _ => return None,
    }
    Some(answer)
}

/// The answer's tokens in a result line: between its op and its digest (the pure functions have none).
fn answer_of(result: &[u8]) -> String {
    let text = show(result);
    let mut t: Vec<&str> = text.split(' ').skip(1).collect();
    if !text.starts_with("fn.") {
        t.pop();
    }
    t.join(" ")
}

fn utilities_session(cpp: &[Line]) -> Result<Vec<Line>, String> {
    let d = ServicesDriver::new();
    if !d.start(IdentityHooks::default()) {
        return Err(d.status().reason);
    }
    let rec = Recording { driver: &d, lines: Mutex::default() };
    for (event, _) in cpp {
        let e = script::parse_event(event).map_err(|e| format!("{}: {e}", show(event)))?;
        let answer = call_client(Some(&rec), &e).ok_or_else(|| format!("no client for {}", show(event)))?;
        let lines = lock(&rec.lines);
        let result = lines.last().map(|l| &l.1[..]).unwrap_or_default();
        // The names are compared whole by the lines; a long result is cut the same way on both sides here.
        if result.len() < 300 && answer_of(result) != answer {
            return Err(format!("the client read \"{answer}\" from {}", show(result)));
        }
    }
    d.flush();
    let st = d.status();
    d.shutdown();
    if st.state != DriverState::Running || st.calls != cpp.len() as u64 {
        return Err(format!("the services did not keep running ({:?}, {} calls): {}", st.state, st.calls, st.reason));
    }
    Ok(rec.lines.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// What the scripted transport and the tap saw.
#[derive(Default)]
struct Seen {
    lines: Vec<Line>,
    urls: Vec<Vec<u8>>,
    taken: usize,
    done: usize,
}

/// The URL of an `id.begin` result.
fn begin_url(result: &[u8]) -> Option<&[u8]> {
    result.strip_prefix(b"id.begin ")?.split(|&c| c == b' ').next()
}

/// The transport's answers of a stream: per URL (its token), in order.
fn answers(cpp: &[Line]) -> HashMap<Vec<u8>, VecDeque<FetchResult>> {
    let mut out: HashMap<Vec<u8>, VecDeque<FetchResult>> = HashMap::new();
    let mut url = None;
    for (event, result) in cpp {
        if let Some(u) = begin_url(result) {
            url = Some(u.to_vec());
        } else if let (Ok(Event::IdDone { r, .. }), Some(u)) =
            (script::parse_event(event), url.take_if(|_| event.starts_with(b"id.done ")))
        {
            out.entry(u).or_default().push_back(r);
        }
    }
    out
}

/// The totals of a run.
#[derive(Default)]
struct Totals {
    calls: usize,
    quiescent_lines: usize,
    sections: u64,
    requests: usize,
}

fn identity_session(session: usize, cpp: &[Line], t: &mut Totals) -> Result<Vec<Line>, String> {
    let quiescent = session % 2 == 0;
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let config: Arc<Mutex<Config>> = Arc::default();
    let answers = Mutex::new(answers(cpp));
    let ticks = AtomicU64::new(0);
    let hooks = IdentityHooks {
        config: Some(Arc::new({
            let config = Arc::clone(&config);
            move || lock(&config).clone()
        })),
        fetch: Some(Arc::new({
            let seen = Arc::clone(&seen);
            move |url: &[u8]| {
                let url = tok_bytes(url).into_bytes();
                // (A free-running session may ask for a URL the reference's did not: any answer will do.)
                let failed =
                    || FetchResult { error: b"request failed (error 12002)".to_vec(), ..FetchResult::default() };
                let r = lock(&answers).get_mut(&url).and_then(VecDeque::pop_front).unwrap_or_else(failed);
                lock(&seen).urls.push(url);
                r
            }
        })),
        clock: quiescent.then(|| -> crate::parts::services::ClockHook {
            Arc::new(move || 1.7e12 + ticks.fetch_add(1, Ordering::SeqCst) as f64)
        }),
        tap: Some(Arc::new({
            let seen = Arc::clone(&seen);
            move |e: &[u8], r: &[u8], _: &[u8]| {
                let mut s = lock(&seen);
                s.taken += usize::from(r.starts_with(b"id.job 1 "));
                s.done += usize::from(r.starts_with(b"id.done "));
                s.lines.push((e.to_vec(), r.to_vec()));
            }
        })),
        pause_ms: 1,
        ..IdentityHooks::default()
    };
    let d = ServicesDriver::new();
    if !d.start(hooks) {
        return Err(d.status().reason);
    }
    let settle = || {
        (0..20_000).any(|_| {
            let idle = d.facade().stats().pending == 0 && {
                let s = lock(&seen);
                s.taken == s.done
            };
            if !idle {
                std::thread::sleep(Duration::from_micros(200));
            }
            idle
        })
    };
    let mut worked = false;
    for (event, _) in cpp {
        let e = script::parse_event(event).map_err(|e| format!("{}: {e}", show(event)))?;
        if matches!(
            e,
            Event::IdJob | Event::IdBegin { .. } | Event::IdEnd { .. } | Event::IdDone { .. } | Event::IdFinal
        ) {
            worked = true; // the worker's own sections, and the harness's last line
            continue;
        }
        if !quiescent && std::mem::take(&mut worked) {
            std::thread::sleep(Duration::from_micros(300)); // about where the worker ran in the reference
        }
        if let Event::IdObserve { cfg, .. } | Event::IdRequest { cfg, .. } | Event::IdChat { cfg, .. } = &e {
            *lock(&config) = cfg.clone();
        }
        if matches!(e, Event::IdStop) && !settle() {
            return Err("the worker never went idle at the end".into());
        }
        match &e {
            Event::IdObserve { key, name, uuid, textures, .. } => d.observe(key, name, uuid, textures),
            Event::IdRequest { key, .. } => d.request_skin_lookup(key),
            Event::IdChat { line, .. } => d.on_chat_line(line),
            Event::IdReset => d.reset_game(),
            Event::IdTake => drop(d.take_announcements()),
            Event::IdStop => d.stop(),
            _ => return Err(format!("no call for {}", show(event))),
        }
        d.flush();
        if quiescent && !settle() {
            return Err("the worker never went idle".into());
        }
    }
    let all = d.identity_digest().ok_or("no digest of the Rust state")?;
    let exact = d.facade().digest() == all;
    let st = d.status();
    d.shutdown();
    if st.state != DriverState::Running {
        return Err(format!("the services did not keep running: {}", st.reason));
    }
    if st.view_checks != st.sections || !exact {
        return Err(format!(
            "{} of {} views checked; the façade ends as the Rust state: {exact}",
            st.view_checks, st.sections
        ));
    }
    let mut s = lock(&seen);
    let urls: Vec<&[u8]> = s.lines.iter().filter_map(|l| begin_url(&l.1)).collect();
    if urls != s.urls || st.requests != s.urls.len() as u64 {
        return Err("the transport's requests are not the sections' URLs".into());
    }
    t.sections += st.sections;
    t.requests += s.urls.len();
    let mut lines = std::mem::take(&mut s.lines);
    lines.push((b"id.final".to_vec(), format!("id.final {}", tok_digest(all)).into_bytes()));
    Ok(lines)
}

/// The stream through the script runner gives the results the threaded service gave.
fn replays(lines: &[Line]) -> Result<(), String> {
    let join = |f: fn(&Line) -> &[u8]| lines.iter().flat_map(|l| [f(l), b"\n"].concat()).collect::<Vec<u8>>();
    let got = script::Services::default().run(&join(|l| &l.0))?;
    if got == join(|l| &l.1) { Ok(()) } else { Err("the stream does not replay to its results".into()) }
}

/// One session of the plans: ('u' or 'i', its number, the reference's lines).
type Session = (char, usize, Vec<Line>);

fn next_session(plans: &mut dyn BufRead) -> Result<Option<Session>, String> {
    let mut read = || -> Result<Option<Vec<u8>>, String> {
        let mut l = Vec::new();
        let n = plans.read_until(b'\n', &mut l).map_err(|e| e.to_string())?;
        if n > 0 && l.pop() != Some(b'\n') {
            return Err("the plans end inside a line".into());
        }
        Ok((n > 0).then_some(l))
    };
    let Some(head) = read()? else { return Ok(None) };
    let head = String::from_utf8_lossy(&head).into_owned();
    let f: Vec<&str> = head.split(' ').collect();
    let (&[kind, i, n], bad) = (&f[..], || format!("not a session: {head}")) else {
        return Err(format!("not a session: {head}"));
    };
    let (i, n) = (i.parse().map_err(|_| bad())?, n.parse::<usize>().map_err(|_| bad())?);
    let mut lines = Vec::with_capacity(n);
    for _ in 0..n {
        let l = read()?.ok_or("the plans end inside a session")?;
        let tab = l.iter().position(|&c| c == b'\t').ok_or_else(|| format!("no result: {}", show(&l)))?;
        lines.push((l[..tab].to_vec(), l[tab + 1..].to_vec()));
    }
    let kind = kind.chars().next().filter(|k| matches!(k, 'u' | 'i')).ok_or_else(bad)?;
    Ok(Some((kind, i, lines)))
}

/// Every session of the plans; the frozen lines of `reference` ("" for none). (The report, whether all agree.)
pub fn run(mut plans: Box<dyn BufRead>, reference: &str) -> (String, bool) {
    let frozen: HashMap<String, &str> = reference
        .lines()
        .filter(|l| l.starts_with("u ") || l.starts_with("i "))
        .map(|l| (l.splitn(3, ' ').take(2).collect::<Vec<_>>().join(" "), l))
        .collect();
    let (mut out, mut t) = (String::new(), Totals::default());
    let (mut sessions, mut matched, mut free, mut failed) = ([0usize; 2], 0usize, 0usize, 0usize);
    loop {
        let (kind, i, cpp) = match next_session(&mut *plans) {
            Ok(Some(s)) => s,
            Ok(None) => break,
            Err(e) => {
                out += &format!("FAIL services: the plans: {e}\n");
                failed += 1;
                break;
            }
        };
        let ours = if kind == 'u' { utilities_session(&cpp) } else { identity_session(i, &cpp, &mut t) };
        let compared = kind == 'u' || i % 2 == 0;
        let verdict = ours.and_then(|ours| {
            if !compared {
                free += 1;
                return replays(&ours);
            }
            if let Some(d) = first_difference(&cpp, &ours) {
                return Err(d);
            }
            if kind == 'u' {
                t.calls += ours.len();
            } else {
                t.quiescent_lines += ours.len();
                replays(&ours)?;
            }
            let line = digest_line(kind, i, &ours);
            match frozen.get(&format!("{kind} {i}")) {
                Some(f) if *f == line => matched += 1,
                Some(f) => {
                    return Err(format!("differs from the frozen reference\n     frozen: {f}\n     now:    {line}"));
                }
                None if reference.is_empty() => {}
                None => return Err("not in the frozen reference".into()),
            }
            Ok(())
        });
        sessions[usize::from(kind == 'i')] += 1;
        if let Err(why) = verdict {
            out += &format!("FAIL services {kind} {i}: {why}\n");
            failed += 1;
            if failed >= 5 {
                break;
            }
        }
    }
    out += &format!(
        "services {} utility sessions, {} calls through this runtime's clients and driver; {} identity sessions \
         ({} lines in the quiescent ones, {free} free-running), {} sections, every view checked, {} requests\n",
        sessions[0], t.calls, sessions[1], t.quiescent_lines, t.sections, t.requests
    );
    if !reference.is_empty() {
        out += &format!("services against the frozen reference: {matched} sessions identical\n");
    }
    if sessions[0] == 0 {
        out += "FAIL services: no sessions\n";
    }
    (out, failed == 0 && sessions[0] > 0)
}

//! The threaded identity service's tap (RUST_PLAN.md P7A, P7_PLAN.md §3.3, V3, V4): what the host of
//! the services switch relies on.
//!
//! * The tapped events of a run are a services script whose results — replayed by the runner the
//!   P6 shadow used — are exactly the tapped results (the tap is complete: every section, with
//!   everything it read).
//! * A copy built only from the sections' views has, after every section, the digest the result line
//!   carries (the view is exact), and at the end the service's full digest.
//! * A panic on the worker thread is caught and reported, and the service stays usable.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vigil_services::digest;
use vigil_services::script::Services;
use vigil_services::service::{Config, FetchResult, Job, Section, Service, State};
use vigil_services::view;

const NOTCH_TEXTURES: &[u8] =
    b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6\
eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";

fn config(key: &[u8]) -> Config {
    Config { skin_denick: true, auto_lookup: true, number_denick: true, bordic_key: key.to_vec(), announce: true }
}

type Sections = Arc<Mutex<Vec<Section>>>;
type Urls = Arc<Mutex<Vec<Vec<u8>>>>;

/// A service with a counting clock, a scripted transport (the `n`-th answer per URL varies) and a tap
/// that records every section.
fn tapped(cfg: Arc<Mutex<Config>>) -> (Service, Sections, Urls) {
    let clock = Arc::new(AtomicU64::new(0));
    let c2 = Arc::clone(&cfg);
    let s = Service::new(
        move || c2.lock().unwrap().clone(),
        move || 1.7e12 + clock.fetch_add(1, Ordering::SeqCst) as f64,
        |_| {},
        Duration::from_millis(1),
    );
    let sections: Arc<Mutex<Vec<Section>>> = Arc::default();
    let s2 = Arc::clone(&sections);
    s.set_tap(Some(Box::new(move |x: &Section| s2.lock().unwrap().push(x.clone()))));
    let urls: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let u2 = Arc::clone(&urls);
    s.set_fetcher(Arc::new(move |url: &[u8]| {
        let mut seen = u2.lock().unwrap();
        let n = seen.iter().filter(|u| u.as_slice() == url).count();
        seen.push(url.to_vec());
        let text = String::from_utf8_lossy(url);
        let body: &[u8] = if text.contains("sessionserver") {
            if n % 2 == 0 { br#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"# } else { b"not json" }
        } else if text.contains("finals") {
            br#"{"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]}"#
        } else {
            br#"{"success":true,"data":[{"name":"bravo","distance":0},{"name":"Charlie","distance":0}]}"#
        };
        match n % 3 {
            2 => {
                FetchResult { ok: false, status: 0, body: Vec::new(), error: b"request failed (error 12002)".to_vec() }
            }
            1 if text.contains("bordic") => FetchResult { ok: true, status: 401, body: Vec::new(), error: Vec::new() },
            _ => FetchResult { ok: true, status: 200, body: body.to_vec(), error: Vec::new() },
        }
    }));
    (s, sections, urls)
}

/// Waits for `done`; only a hang takes a minute, a slow machine does not.
fn wait_until(what: &str, done: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < Duration::from_secs(60), "never: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn settle(s: &Service) {
    wait_until("the worker idle", || s.idle());
}

fn digest_of(result: &str) -> u64 {
    let last = result.rsplit(' ').next().unwrap();
    u64::from_str_radix(last.strip_prefix('d').unwrap(), 16).unwrap()
}

/// A session of everything the game and the UI do to the service.
fn session(s: &Service, cfg: &Arc<Mutex<Config>>, quiescent: bool) {
    let nicks: [(&[u8], &[u8], &[u8]); 4] = [
        (b"nick-a", b"Disguised", b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
        (b"nick-b", b"Other_1", b"0c4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
        (b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555"),
        (b"pool", b"PoolNick", b"0d4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b"),
    ];
    for round in 0..6 {
        for (k, n, u) in nicks {
            s.observe(k, n, u, if round % 2 == 0 { NOTCH_TEXTURES } else { b"" });
            if quiescent {
                settle(s);
            }
        }
        s.on_chat_line(b"Victim was Disguised's final #100. FINAL KILL!");
        s.on_chat_line(b"BED DESTRUCTION > Red Bed was bed #200 destroyed by disguised!");
        s.on_chat_line(b"Victim was Other_1\xE2\x80\x99s final #7. FINAL KILL!");
        s.on_chat_line(b"[MVP+] Someone: gg");
        s.request_skin_lookup(b"nick-b");
        s.request_skin_lookup(b"missing");
        if quiescent {
            settle(s);
        }
        let _ = s.take_announcements();
        if round == 2 {
            s.reset_game();
        }
        if round == 3 {
            cfg.lock().unwrap().announce = false;
        }
        if round == 4 {
            cfg.lock().unwrap().bordic_key = b"k e/y".to_vec();
        }
    }
    settle(s);
    let _ = s.take_announcements();
    s.stop();
}

fn check_run(quiescent: bool) {
    let cfg = Arc::new(Mutex::new(config(b"test-key")));
    let (s, sections, urls) = tapped(Arc::clone(&cfg));
    session(&s, &cfg, quiescent);
    let sections = sections.lock().unwrap().clone();
    assert!(sections.len() > 60, "sections recorded: {}", sections.len());

    // The tap is complete: the events replay to the same results.
    let mut script = String::new();
    for x in &sections {
        script += &x.event;
        script.push('\n');
    }
    let replayed = Services::default().run(script.as_bytes()).expect("the tapped events are a valid script");
    let replayed = String::from_utf8(replayed).unwrap();
    for (i, (got, x)) in replayed.lines().zip(&sections).enumerate() {
        assert_eq!(got, x.result, "section {i}: {}", x.event);
    }
    assert_eq!(replayed.lines().count(), sections.len());

    // Every request the transport saw is an `id.begin` result, in order.
    let begins: Vec<&Section> = sections.iter().filter(|x| x.result.starts_with("id.begin ")).collect();
    let urls = urls.lock().unwrap().clone();
    assert_eq!(begins.len(), urls.len(), "one id.begin per request");
    for (b, u) in begins.iter().zip(&urls) {
        let hex = b.result.split(' ').nth(1).unwrap();
        assert_eq!(
            vigil_services::text::unhex(hex.as_bytes()).unwrap(),
            *u,
            "the URL requested is the one the section names"
        );
    }

    // The view is exact after every section.
    let mut copy = State::default();
    let mut in_flight: Option<Job> = None;
    for (i, x) in sections.iter().enumerate() {
        let (touched, entry, full) = view::apply(x.view.as_bytes(), &mut copy, &mut in_flight).expect("a valid view");
        let d =
            if full { digest::identity_full(&copy) } else { digest::identity_event(&copy, &touched, entry.as_deref()) };
        assert_eq!(d, digest_of(&x.result), "section {i} ({}): the view's digest", x.event.split(' ').next().unwrap());
    }
    assert_eq!(digest::identity_full(&copy), s.digest_full(), "the copy is the whole state");

    // A full view rebuilds it too.
    let mut fresh = State::default();
    view::apply(s.view_full().as_bytes(), &mut fresh, &mut in_flight).unwrap();
    assert_eq!(digest::identity_full(&fresh), s.digest_full());
}

#[test]
fn tap_replays_and_view_is_exact_quiescent() {
    check_run(true);
}

#[test]
fn tap_replays_and_view_is_exact_free_running() {
    for _ in 0..5 {
        check_run(false);
    }
}

#[test]
fn worker_panic_is_caught_and_reported() {
    let cfg = Arc::new(Mutex::new(config(b"k")));
    let (s, sections, _) = tapped(Arc::clone(&cfg));
    s.inject_worker_panic();
    s.observe(b"nick-a", b"Disguised", b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", NOTCH_TEXTURES);
    wait_until("the worker's failure", || s.failure().is_some());
    let f = s.failure().expect("the panic is reported");
    assert!(f.contains("self-test panic"), "{f}");
    // The job it had taken is still known (a host taking over queues it again), and the service's
    // other sections keep working.
    let mut copy = State::default();
    let mut in_flight: Option<Job> = None;
    view::apply(s.view_full().as_bytes(), &mut copy, &mut in_flight).unwrap();
    let j = in_flight.expect("the job in flight is in the view");
    assert_eq!(j.key, b"nick-a");
    s.observe(b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555", b"");
    assert!(s.find(b"real").is_some());
    assert!(!sections.lock().unwrap().is_empty());
}

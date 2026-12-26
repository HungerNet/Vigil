//! Vigil's parts behind their guards (`src/parts`): what goes into one is what the part itself gets, a refusal says why and changes nothing,
//! and a panic stays in the part, which is then never called again.

mod common;

use common::{Dir, golden, serial};
use std::path::Path;
use vigil_app::state::apply_edits;
use vigil_detection::config::ParamView;
use vigil_detection::digest;
use vigil_detection::engine::Engine;
use vigil_detection::parity::{Out, dump_engine, records_text, summary_line};
use vigil_formats::trace::{GameContext, PlayerFrame, WorldFrame};
use vigil_runtime::parts::engine::{
    Handle, MarkEdit, QUERY_ALERTS, QUERY_PLAYERS, QUERY_STATE, Record, RustEngine, decode_edit, rust_declaration,
    rust_warns,
};
use vigil_runtime::parts::interface::{RustUi, theme_highlight};
use vigil_runtime::parts::services::Utilities;
use vigil_runtime::parts::{Failed, View};
use vigil_runtime::ui_host::UiHost;

/// Not that file.
fn none() -> &'static Path {
    Path::new("")
}

fn engine() -> RustEngine {
    let mut e = RustEngine::default();
    assert!(e.create(), "{}", e.failure());
    e
}

// ── The engine ───────────────────────────────────────────────────────────────────────────────

/// A frame through the part drives the engine as the frame itself does: every digest is the same after every frame of the golden trace, and
/// after one that is full of NaN, −0 and extreme values.
#[test]
fn a_frame_through_the_part_is_the_frame() {
    let mut frames = golden();
    let mut odd = frames[100].clone();
    for (i, p) in odd.players.iter_mut().enumerate() {
        p.pos[0] = [f64::NAN, -0.0, f64::INFINITY, 1e308][i % 4];
        p.yaw = [f32::NAN, -0.0, f32::NEG_INFINITY, f32::MIN_POSITIVE][i % 4];
        p.health = f32::from_bits(0x7fc0_1234); // a NaN with a payload
        p.move_speed_attribute = -0.0;
        p.ping_ms = i32::MIN;
        p.name.extend_from_slice(&[0xff, 0x00, 0xc3]); // not UTF-8, with a NUL
    }
    odd.chat.push(vec![0xe2, 0x82, 0x00, 0xff]);
    odd.tick = i64::MAX - 3;
    frames.insert(101, odd);
    let (mut part, mut direct) = (engine(), Engine::new());
    assert!(part.reset_session(frames[0].time_ms));
    direct.reset_session(frames[0].time_ms);
    for f in &frames {
        assert!(part.frame(f));
        direct.on_frame(f);
        assert_eq!(part.digest(1, 0), Some(digest::pulse(&direct)), "pulse at tick {}", f.tick);
        let slots = digest::sweep_slots(&direct);
        assert_eq!(part.digest(2, 0), Some(slots));
        for s in 0..slots {
            assert_eq!(part.digest(3, s), Some(digest::sweep(&direct, s)), "sweep slot {s} at tick {}", f.tick);
        }
    }
}

/// xorshift64*, as `properties.rs` has it.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// Random frames never panic, and too many players are refused.
#[test]
fn no_frame_panics() {
    let (mut e, mut r) = (engine(), Rng(0x5EED_0FF1));
    for _ in 0..4000 {
        let player = |r: &mut Rng| PlayerFrame {
            entity_id: (r.next() % 12) as i32 - 2,
            name: format!("P{}", r.next() % 8).into_bytes(),
            pos: [f64::from_bits(r.next()), (r.next() % 300) as f64, f64::from_bits(r.next())],
            yaw: f32::from_bits(r.next() as u32),
            on_ground: r.next() % 2 == 0,
            hurt_time: (r.next() % 12) as i32,
            ..PlayerFrame::default()
        };
        let f = WorldFrame {
            tick: r.next() as i64,
            time_ms: f64::from_bits(r.next()),
            context: GameContext::InGame,
            players: (0..r.next() % 6).map(|_| player(&mut r)).collect(),
            ..WorldFrame::default()
        };
        assert!(e.frame(&f), "{}", e.failure());
    }
    let crowd = WorldFrame { players: vec![PlayerFrame::default(); 4097], ..WorldFrame::default() };
    assert!(!e.frame(&crowd) && e.failure().contains("4097 players"), "{}", e.failure());
    assert!(!e.panicked() && e.reset_session(0.0) && !e.dump().is_empty(), "it still works");
}

/// Documents that are none are refused with a reason, and the settings stay.
#[test]
fn refusals_say_why_and_change_nothing() {
    let mut h = Handle::new();
    let config = h.digest(digest::KIND_CONFIG, 0);
    // The last one leaves parameters out: Vigil always writes all of them.
    let empty = br#"{"kind":"vigil-engine-config","format":1,"values":{}}"#;
    for doc in [
        &b"{ not json"[..],
        b"{",
        b"",
        b"[]",
        br#"{"kind":"vigil-engine-config","format":99,"values":{}}"#,
        &[0xff; 64],
        empty,
    ] {
        assert!(!h.set_config(doc).expect_err("a bad document").is_empty());
        assert!(!h.check_schema(doc).expect_err("a bad schema").is_empty());
        assert!(!h.edit_marks(doc).expect_err("a bad edit").is_empty());
        assert!(!h.set_bodies(&[doc, b"x"].concat()).expect_err("bad bodies").is_empty());
    }
    assert_eq!(h.digest(digest::KIND_CONFIG, 0), config);

    let mut e = engine();
    assert!(e.digest(99, 0).is_none());
    assert_eq!(e.failure(), "the Rust engine refused a digest: unknown digest kind 99");
    for kind in [0, 4, 99, u32::MAX] {
        assert!(e.query(kind, 0).is_none() && e.failure().contains("unknown query kind"), "{}", e.failure());
        assert!(e.parity(kind, b"x").is_none() && e.failure().contains("unknown parity kind"), "{}", e.failure());
    }
    assert!(!e.panicked() && e.frame(&WorldFrame::default()), "a frame still runs");
}

#[test]
fn a_panic_stays_in_the_engine() {
    let _turn = serial(); // The last panic's words are the same for all parts.
    let mut e = engine();
    assert!(!e.selftest_panic() && e.panicked());
    assert!(e.failure().contains("self-test panic (expected)"), "{}", e.failure());
    let frame = &golden()[0];
    assert!(!e.reset_session(0.0) && !e.flush_history() && !e.frame(frame) && !e.set_paths(none(), none(), none()));
    assert!(e.digest(1, 0).is_none() && e.take_log().is_none() && e.dump().is_empty());
    assert!([1, 2, 3].iter().all(|&k| e.query(k, 0).is_none() && e.parity(k, b"x").is_none()));
    assert!(!e.edit_marks(&MarkEdit { op: 1, key: b"k".to_vec(), ..MarkEdit::default() }));
    assert!(e.failure().contains("self-test panic (expected)"), "the reason stays: {}", e.failure());
    assert!(engine().frame(frame), "another one is not touched by it");
    assert!(e.create() && !e.panicked() && e.frame(frame), "nor is the next");
}

/// Every record that a query gives, read back, is what the engine has: bit for bit.
fn check_queries(part: &mut RustEngine, e: &Engine) {
    let m = e.match_tracker();
    let mut want = Record::default();
    want.u64(e.alert_seq());
    want.u64(m.match_count());
    want.f64(m.match_started_ms());
    want.f64(e.last_time_ms());
    want.flag(m.in_match());
    want.flag(e.marks().read_only());
    want.text(e.marks().load_note());
    assert_eq!(part.query(QUERY_STATE, 0), Some(want.0), "the state");
    for after in [0, 1, e.alert_seq().saturating_sub(1), e.alert_seq(), u64::MAX] {
        let mut want = Record::default();
        let alerts: Vec<_> = e.alerts().iter().filter(|a| a.seq > after).collect();
        want.u32(alerts.len() as u32);
        for a in alerts {
            want.u64(a.seq);
            want.text(&a.player_key);
            want.text(&a.name);
            want.i32(a.check);
            want.text(e.checks().get(a.check as usize).map_or("Check", |c| c.base.name).as_bytes());
            want.f32(a.confidence);
            want.u32(a.reasons.len() as u32);
            a.reasons.iter().for_each(|r| want.text(r));
            want.flag(e.marks().confirmed(&a.player_key));
            want.flag(e.marks().watched(&a.player_key));
        }
        assert_eq!(part.query(QUERY_ALERTS, after), Some(want.0), "alerts after {after}");
    }
    let mut want = Record::default();
    want.u32(e.session().players().len() as u32);
    for p in e.session().players() {
        want.text(&p.key);
        want.text(&p.name);
        want.i32(p.entity_id);
        [p.present, p.local, p.participant, e.in_this_game(p)].into_iter().for_each(|v| want.flag(v));
        want.f32(p.suspicion);
        want.f32(p.peak_suspicion);
        want.i32(p.scenes_seen);
        want.i32(p.prior_detections);
        let marks = e.marks();
        [marks.watched(&p.key), marks.confirmed(&p.key), marks.exempt(&p.key)].into_iter().for_each(|v| want.flag(v));
        want.text(&marks.find(&p.key).and_then(|m| m.reasons.first()).cloned().unwrap_or_default());
    }
    assert_eq!(part.query(QUERY_PLAYERS, 0), Some(want.0), "the players");
}

fn edit(op: u32, key: &[u8], name: &[u8]) -> MarkEdit {
    MarkEdit { op, key: key.to_vec(), name: name.to_vec(), confidence: -1.0, ..MarkEdit::default() }
}

/// The edit as the interface does it to an engine of its own.
fn interfaces(e: &MarkEdit) -> vigil_app::state::MarkEdit {
    use vigil_app::state::MarkEdit as Its;
    use vigil_detection::marks::MarkKind;
    let (key, name) = (e.key.clone(), e.name.clone());
    match e.op {
        1 => Its::Watch { key, name, on: e.on },
        2 => Its::Confirm { key, name, reasons: e.reasons.clone(), confidence: e.confidence },
        3 => Its::Unconfirm { key },
        4 => Its::Exempt { key, name, on: e.on },
        5 => Its::Note { key, note: e.note.clone() },
        6 => Its::Reasons { key, reasons: e.reasons.clone() },
        7 => Its::Remove { key },
        _ => {
            let kind = [MarkKind::Watch, MarkKind::Confirm, MarkKind::Exempt][e.kind as usize];
            Its::AddByName { name, kind, known_key: e.known_key.clone() }
        }
    }
}

fn reasons(r: &[&[u8]]) -> Vec<Vec<u8>> {
    r.iter().map(|r| r.to_vec()).collect()
}

/// The queries over the golden trace, also after the user marked players, and the digest of what they read.
#[test]
fn queries_read_the_engine() {
    let frames = golden();
    let (mut part, mut direct) = (engine(), Engine::new());
    check_queries(&mut part, &direct);
    assert!(part.reset_session(frames[0].time_ms));
    direct.reset_session(frames[0].time_ms);
    for (i, f) in frames.iter().enumerate() {
        assert!(part.frame(f));
        direct.on_frame(f);
        if i % 37 == 0 || i + 1 == frames.len() {
            check_queries(&mut part, &direct);
            assert_eq!(part.digest(digest::KIND_EXTRAS, 0), Some(digest::extras(&direct)), "extras at {}", f.tick);
        }
        if i == frames.len() / 2 {
            let keys: Vec<_> = direct.session().players().iter().filter(|p| !p.local).map(|p| p.key.clone()).collect();
            let confirm = MarkEdit {
                reasons: reasons(&[b"KillAura", b"Reach"]),
                confidence: 72.5,
                ..edit(2, &keys[0], b"Someone")
            };
            for e in [
                confirm,
                MarkEdit { on: true, ..edit(1, &keys[1], b"S") },
                MarkEdit { on: true, ..edit(4, &keys[2], b"S") },
            ] {
                assert!(part.edit_marks(&e), "{}", part.failure());
                apply_edits(&mut direct, vec![interfaces(&e)]);
            }
            check_queries(&mut part, &direct);
        }
    }
    assert!(direct.alert_seq() > 0 && direct.session().players().iter().any(|p| direct.marks().confirmed(&p.key)));
    let before = digest::extras(&direct);
    direct.reset_session(frames[0].time_ms + 1.0);
    assert_ne!(digest::extras(&direct), before, "a new session changes what the digest is of");
}

/// Every kind of edit does what the interface's own does; a record that is none is refused and changes nothing.
#[test]
fn edits_of_the_marks_are_the_interfaces() {
    let frames = golden();
    let (mut part, mut direct) = (engine(), Engine::new());
    for f in frames.iter().take(200) {
        assert!(part.frame(f));
        direct.on_frame(f);
    }
    let keys: Vec<_> = direct.session().players().iter().map(|p| p.key.clone()).collect();
    assert!(keys.len() >= 3);
    let mut edits = Vec::new();
    for (i, k) in keys.iter().enumerate() {
        edits.push(MarkEdit { on: true, ..edit(1, k, b"Watched") });
        edits.push(MarkEdit {
            reasons: reasons(&[b"Reach", b"KillAura"]),
            confidence: 55.5,
            ..edit(2, k, b"Confirmed")
        });
        edits.push(MarkEdit { note: b"seen in a party".to_vec(), ..edit(5, k, b"") });
        edits.push(MarkEdit { reasons: reasons(&[b"Speed"]), ..edit(6, k, b"") });
        edits.push(MarkEdit { on: i % 2 == 0, ..edit(4, k, b"Exempted") });
        edits.push(edit(3, k, b""));
        if i % 3 == 0 {
            edits.push(edit(7, k, b""));
        }
    }
    for (kind, name) in [(0, &b"Kestrel"[..]), (1, b"Vale"), (2, b"Quill_9"), (0, b"not a name!")] {
        edits.push(MarkEdit { kind, ..edit(8, b"", name) });
    }
    edits.push(MarkEdit { known_key: keys[0].clone(), ..edit(8, b"", b"Known") });
    for e in &edits {
        assert!(part.edit_marks(e), "{}", part.failure());
        apply_edits(&mut direct, vec![interfaces(e)]);
        assert_eq!(part.digest(digest::KIND_MARKS, 0), Some(digest::marks(direct.marks())), "after {e:?}");
    }
    check_queries(&mut part, &direct);

    // op 1, key "k", name "n", on, no reasons, confidence, no note, kind 0, no known key.
    let mut good = Record::default();
    good.u32(1);
    good.text(b"k");
    good.text(b"n");
    good.flag(true);
    good.u32(0);
    good.f32(-1.0);
    [0, 0, 0].into_iter().for_each(|v| good.u32(v));
    let good = good.0;
    assert!(decode_edit(&good).is_ok());
    let changed = |at: usize, to: u8| {
        let mut bad = good.clone();
        bad[at] = to;
        bad
    };
    let trailing = [&good[..], &[0]].concat();
    for bad in [&b""[..], &good[..good.len() - 1], &trailing, &changed(0, 9), &changed(good.len() - 8, 3), &[0xff; 64]]
    {
        assert!(!part.edit_marks_record(bad) && !part.panicked(), "{bad:?}");
    }
    assert_eq!(part.digest(digest::KIND_MARKS, 0), Some(digest::marks(direct.marks())));
}

/// With paths the engine writes the user's files, and its lines wait for the log; without, neither.
#[test]
fn the_engine_owns_its_files() {
    let mut e = engine();
    assert_eq!(e.take_log(), Some((vec![], 0)));
    assert!(e.flush_history(), "without files there is nothing to write");
    let dir = Dir::new("parts-files");
    let at = |p: &str| dir.0.join(p);
    std::fs::create_dir_all(at("history")).unwrap();
    assert!(e.set_paths(&at("history/players.json"), &at("history/marks.json"), &at("sessions")));
    let frames = golden();
    assert!(e.reset_session(frames[0].time_ms) && frames.iter().all(|f| e.frame(f)));
    let (lines, dropped) = e.take_log().expect("the lines");
    assert!(dropped == 0 && lines.iter().any(|l| l.message.windows(9).any(|w| w == b"DETECTION")), "{lines:?}");
    assert_eq!(e.take_log(), Some((vec![], 0)), "each line once");
    assert_eq!(std::fs::read_dir(at("sessions")).unwrap().count(), 1, "one journal");
    assert!(e.edit_marks(&MarkEdit { on: true, ..edit(4, b"name:Friend", b"Friend") }) && e.flush_history());
    let marks = dir.text("history/marks.json");
    assert!(marks.contains("\"name:Friend\"") && marks.contains("\"exempt\": true"), "{marks}");
    assert!(dir.text("history/players.json").contains("\"players\""));
}

/// What each edit means, from the file: the test above maps the operations itself.
#[test]
fn what_each_edit_means_in_the_file() {
    let dir = Dir::new("parts-marks");
    let path = dir.0.join("marks.json");
    let store = || {
        let mut e = engine();
        assert!(e.set_paths(none(), &path, none()));
        e
    };
    const ALPHA: &[u8] = b"00000000-0000-4000-8000-000000000001";
    const BRAVO: &[u8] = b"00000000-0000-4000-8000-000000000002";
    const FOXTROT: &[u8] = b"00000000-0000-4000-8000-000000000003";
    let on = |op, key: &[u8], name: &[u8]| MarkEdit { on: true, ..edit(op, key, name) };
    let mut e = store();
    for change in [
        on(1, ALPHA, b"Alpha"),
        MarkEdit { reasons: reasons(&[b"Reach", b"KillAura"]), confidence: 81.25, ..edit(2, BRAVO, b"Bravo") },
        MarkEdit { note: vec![b'n'; 600], ..edit(5, BRAVO, b"") },
        MarkEdit { reasons: reasons(&[b"Speed"]), ..edit(6, BRAVO, b"") },
        on(4, b"name:Charlie", b"Charlie"),
        MarkEdit { kind: 0, ..edit(8, b"", b"Delta") },
        MarkEdit { kind: 2, ..edit(8, b"", b"Echo") },
        on(2, FOXTROT, b"Foxtrot"),
        on(3, FOXTROT, b""),
        on(7, ALPHA, b""),
        on(1, b"name:Golf", b"Golf"),
    ] {
        assert!(e.edit_marks(&change), "{}", e.failure());
    }
    assert_eq!(store().digest(digest::KIND_MARKS, 0), e.digest(digest::KIND_MARKS, 0), "another one reads the same");
    let root = vigil_formats::json::parse(&std::fs::read(&path).expect("saved")).expect("JSON");
    let players = root.get("players");
    let key = |k: &[u8]| std::str::from_utf8(k).unwrap().to_owned();
    // Watched, confirmed, exempt.
    let marks = |m: &vigil_formats::json::Value| ["watch", "confirmed", "exempt"].map(|k| m.get(k).as_bool());
    let named = |name: &str| {
        let m = players.members().iter().find(|(_, m)| m.get("name").as_bytes() == name.as_bytes());
        marks(&m.unwrap_or_else(|| panic!("no mark for {name}")).1)
    };
    assert!(players.find(&key(ALPHA)).is_none(), "removed");
    let bravo = players.get(&key(BRAVO));
    assert_eq!(marks(bravo), [true, true, false], "confirmed, so watched too");
    assert_eq!(bravo.get("reasons").items().iter().map(|r| r.as_text()).collect::<Vec<_>>(), [b"Speed".to_vec()]);
    let note = bravo.get("note").as_text();
    assert!(!note.is_empty() && note.iter().all(|&c| c == b'n'), "the note");
    assert_eq!(marks(players.get("name:Charlie")), [false, false, true]);
    assert_eq!(marks(players.get("name:Golf")), [true, false, false]);
    assert!(!players.get(&key(FOXTROT)).get("confirmed").as_bool(), "no longer confirmed");
    assert_eq!((named("Delta"), named("Echo")), ([true, false, false], [false, false, true]), "added by name");
}

/// The readouts that the instruments compare are `vigil-parity`'s own.
#[test]
fn parity_readouts_are_vigil_paritys() {
    let frames = golden();
    let (mut part, mut direct) = (engine(), Engine::new());
    assert!(part.reset_session(frames[0].time_ms));
    direct.reset_session(frames[0].time_ms);
    for (i, f) in frames.iter().enumerate() {
        assert!(part.frame(f));
        direct.on_frame(f);
        if i % 150 != 0 && i + 1 != frames.len() {
            continue;
        }
        assert_eq!(part.parity(1, b"golden"), Some(summary_line(&direct, b"golden")), "summary at frame {i}");
        let t = records_text(&direct);
        let mut want = Record::default();
        want.i32(t.captured);
        want.i32(t.round_trip_failures);
        want.text(&t.profiles);
        want.i32(t.with_history);
        want.text(&t.prior);
        assert_eq!(part.parity(2, b""), Some(want.0), "records at frame {i}");
        let mut all = Out::default();
        dump_engine(&direct, &mut all);
        let line = part.parity(3, b"").expect("the engine's line");
        assert!(!line.is_empty() && all.s.starts_with(&line) && line.ends_with(b"\n"), "at frame {i}");
        assert_eq!(part.dump(), all.s, "everything, at frame {i}");
    }
    assert!(records_text(&direct).captured > 0);
}

#[test]
fn the_declaration_is_the_engines() {
    let e = Engine::new();
    assert_eq!(rust_declaration(), Ok(e.schema().to_json()));
    let warns = e.warn_predicates();
    let mut grid = vec![f64::NAN, -0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY, -1e9, 1e9];
    grid.extend((-400..=400).map(|i| f64::from(i) * 0.25));
    let (mut shown, mut hidden) = (0, 0);
    for index in 0..warns.len() + 3 {
        for &value in &grid {
            let want = warns.get(index).copied().flatten().is_some_and(|f| f(ParamView { value }));
            assert_eq!(rust_warns(index, value), want, "parameter {index} at {value}");
            if want { shown += 1 } else { hidden += 1 }
        }
    }
    assert!(shown > 0 && hidden > 0);
}

// ── The interface ────────────────────────────────────────────────────────────────────────────
// No OpenGL here: nothing below draws.

/// A host that knows nothing.
struct Nobody;
impl UiHost for Nobody {
    fn answer(&mut self, _: u32, _: &[u8]) -> Vec<u8> {
        Vec::new()
    }
    fn perform(&mut self, _: u32, _: &[u8], _: f64) -> i32 {
        0
    }
}

fn interface() -> RustUi {
    let mut ui = RustUi::default();
    assert!(ui.create(&mut Nobody), "{}", ui.failure());
    ui
}

#[test]
fn without_an_interface_nothing_is_asked() {
    let mut ui = RustUi::default();
    let h = &mut Nobody;
    assert!(!ui.exists() && ui.state(h).is_none() && !ui.command(h, 1, &[]) && !ui.input(h, 1, 0, 0, 0, 0, 0.0));
    assert!(
        !ui.render(h, &View::default(), 0, 800, 600, 0.0, true) && ui.trace(h, &View::default(), 3, b"").is_empty()
    );
    assert!(!ui.selftest_panic(1) && ui.failure().is_empty());
}

/// While the interface reads the engine, what it asks its host for may ask the engine too: it is answered. What would change the engine is
/// refused. Nobody waits: that would be for ever, as both are on one thread.
#[test]
fn the_host_may_ask_the_engine_while_the_interface_reads_it() {
    struct Asks(RustEngine, Vec<(usize, bool, String)>);
    impl UiHost for Asks {
        fn answer(&mut self, _: u32, _: &[u8]) -> Vec<u8> {
            let players = self.0.query(QUERY_PLAYERS, 0).map_or(0, |p| p.len());
            let changed = self.0.world_changed();
            self.1.push((players, changed, self.0.failure().to_owned()));
            Vec::new()
        }
        fn perform(&mut self, _: u32, _: &[u8], _: f64) -> i32 {
            0
        }
    }
    let (done, wait) = std::sync::mpsc::channel();
    let asked = std::thread::spawn(move || {
        let _turn = serial();
        let (mut ui, mut h) = (interface(), Asks(engine(), Vec::new()));
        for f in golden().iter().take(200) {
            assert!(h.0.frame(f));
        }
        let view = h.0.view();
        let players = h.0.query(QUERY_PLAYERS, 0).unwrap().len();
        let text = ui.trace(&mut h, &view, 4, b"");
        assert!(text.starts_with(b"player ") && !h.1.is_empty(), "the interface asked its host");
        for (seen, changed, why) in &h.1 {
            assert!(*seen == players && !changed && why.contains("in use at this moment"), "{seen} {changed} {why}");
        }
        assert!(h.0.world_changed() && !h.0.panicked(), "and afterwards it can be changed again: {}", h.0.failure());
        done.send(()).unwrap();
    });
    let in_time = wait.recv_timeout(std::time::Duration::from_secs(60));
    assert!(in_time != Err(std::sync::mpsc::RecvTimeoutError::Timeout), "it waits for itself");
    asked.join().unwrap();
}

#[test]
fn odd_arguments_do_not_end_the_interface() {
    let _turn = serial();
    let (mut ui, h) = (interface(), &mut Nobody);
    for kind in [0, 19, 99] {
        assert!(!ui.command(h, kind, &[]) && !ui.panicked());
        assert_eq!(ui.failure(), format!("a command to the interface was refused (unknown command {kind})"));
    }
    let long = vec![b'x'; (1 << 20) + 1];
    assert!(!ui.command(h, 7, &[&long]) && ui.failure().contains("at most"), "{}", ui.failure());
    assert!(!ui.command(h, 15, &[b"not a number"]) && !ui.command(h, 18, &[b"x"]) && !ui.input(h, 99, 0, 0, 0, 0, 0.0));
    assert!(!ui.selftest_panic(9), "no such place");
    assert!(ui.command(h, 8, &[&[0xFF, 0xFE]]), "text that is not UTF-8 is read as far as it goes");
    for (kind, a, b, c, d, f) in [
        (1, i32::MIN, i32::MAX, 0, 0, 0.0),
        (3, 0, 0, 0, 0, f64::NAN),
        (4, -1, 0, 0, 0, 0.0),
        (5, i32::MAX, 1, 1, 1, 0.0),
    ] {
        assert!(ui.input(h, kind, a, b, c, d, f), "{}", ui.failure());
    }
    let nobody = vigil_app::marked::encode(&[]);
    for (kind, arg) in [(16, &b"1"[..]), (16, b"0"), (17, b""), (18, &nobody)] {
        assert!(ui.command(h, kind, &[arg]), "command {kind}: {}", ui.failure());
    }
    assert!(ui.command(h, 1, &[]) && ui.state(h).is_some_and(|s| s.open), "it still opens");
    let text = String::from_utf8(ui.trace(h, &View::default(), 3, b"")).unwrap();
    assert!(text.starts_with("open 1 "), "{text}");
}

#[test]
fn a_panic_stays_in_the_interface() {
    let _turn = serial();
    let h = &mut Nobody;
    for place in [2, 3] {
        let mut ui = interface();
        assert!(ui.selftest_panic(place));
        let mut call =
            |ui: &mut RustUi, input: bool| if input { ui.input(h, 1, 0, 0, 0, 0, 0.0) } else { ui.command(h, 4, &[]) };
        assert!(call(&mut ui, place != 2), "place {place}: the other kind of call has nothing to do with it");
        assert!(!call(&mut ui, place == 2) && ui.panicked());
        assert!(ui.failure().contains(" panicked (") && ui.failure().contains("self-test panic"), "{}", ui.failure());
        assert!(!call(&mut ui, true) && !call(&mut ui, false) && ui.state(&mut Nobody).is_none() && ui.panicked());
        assert!(ui.failure().contains("the interface is poisoned"), "{}", ui.failure());
    }
}

/// Every row of tests/fixtures/ui/highlight.txt: the theme set as the interface sets it.
#[test]
fn highlight_colors_are_the_themes() {
    use vigil_ui::theme::{CustomTheme, accent_choices, set_theme, themes, tick_theme};
    let _turn = serial();
    let text = std::fs::read_to_string(common::repo("tests/fixtures/ui/highlight.txt")).expect("the fixture");
    let (mut rows, mut current, mut now) = (0, "", 1000.0);
    let mut set = |index: i32, accent: i32, custom: &CustomTheme, contrast: bool| {
        set_theme(index, accent, custom, contrast);
        now += 1.0;
        tick_theme(now, 0.0); // no motion: at once
    };
    let bits = |s: &str| f32::from_bits(u32::from_str_radix(s, 16).unwrap());
    for line in text.lines().filter(|l| l.starts_with("highlight ")) {
        let f: Vec<&str> = line.split(' ').collect();
        if f[1] != current {
            current = f[1];
            let p: Vec<&str> = current.split(':').collect();
            let base = p[1].parse().unwrap();
            if p[0] == "builtin" {
                set(base, 0, &CustomTheme::default(), false);
            } else {
                let c = CustomTheme { base, hue: bits(p[2]), tint: bits(p[3]), ..CustomTheme::default() };
                set(themes().len() as i32, 0, &c, false);
            }
        }
        let (severity, verdict) = theme_highlight(bits(f[2])).expect("a colour");
        assert_eq!((format!("{severity:06x}"), format!("{verdict:06x}")), (f[3].into(), f[4].into()), "{line}");
        rows += 1;
    }
    assert!(rows > 2000, "{rows} rows");
    // Neither the accent nor the contrast changes them.
    let colors = || (0..=40).map(|i| theme_highlight(i as f32 * 2.5)).collect::<Vec<_>>();
    for index in 0..themes().len() as i32 {
        set(index, 0, &CustomTheme::default(), false);
        let base = colors();
        for accent in 0..accent_choices().len() as i32 {
            for contrast in [false, true] {
                set(index, accent, &CustomTheme::default(), contrast);
                assert_eq!(colors(), base, "theme {index}, accent {accent}, contrast {contrast}");
            }
        }
    }
    assert!(theme_highlight(f32::NAN).is_none() && theme_highlight(f32::INFINITY).is_none());
    assert!(theme_highlight(-1e30).is_some(), "any number will do");
}

// ── The services ─────────────────────────────────────────────────────────────────────────────

fn utilities() -> Utilities {
    let mut u = Utilities::default();
    assert!(u.create(), "{}", u.failure());
    u
}

#[test]
fn a_script_through_the_part_is_the_script() {
    let script = b"aw.enable 1\naw.chat 50726f7465637420796f757220626564 x408f400000000000 x4079000000000000\n\
aw.due x4097700000000000\nqp.active 1 x0000000000000000\nqp.max 2 x0000000000000000\n\
qp.spawn 4601 x4024000000000000\nqp.spawn 4602 x4024000000000000\nqp.poll x4086e00000000000\n\
fn.mode 446f75626c6573\nid.reset\nid.final\n";
    let mut u = utilities();
    let through = u.run(script).expect("results");
    assert_eq!(Ok(&through), vigil_services::script::Services::default().run(script).as_ref());
    assert_eq!(through.split(|&c| c == b'\n').filter(|l| !l.is_empty()).count(), 11, "one result for each line");
    let again = u.run(b"aw.due x4097700000000000\n").expect("results");
    assert!(again.starts_with(b"aw.due 1 d"), "it remembers: {}", String::from_utf8_lossy(&again));
}

#[test]
fn a_bad_script_changes_nothing() {
    let _turn = serial();
    let mut u = utilities();
    assert!(u.run(b"aw.enable 1\n").is_some());
    let before = u.run(b"aw.due x0000000000000000\n");
    for bad in [
        &b"aw.enable 2\n"[..],
        b"nope\n",
        b"aw.chat zz x0 x0\n",
        b"aw.reset extra\n",
        b"qp.spawn 99999999999 x0000000000000000\n",
        b"act.count 7\n",
        b"aw.reset\naw.enable\n", // nor is its first line run
        b"id.observe - - - - 1 1 1 1 - x123\n",
    ] {
        assert!(u.run(bad).is_none() && !u.panicked(), "{}", String::from_utf8_lossy(bad));
        assert!(!u.failure().ends_with(": "), "it says why: {}", u.failure());
    }
    assert_eq!(u.run(b"aw.due x0000000000000000\n"), before);
    assert!(!u.selftest_panic() && u.panicked() && u.failure().contains("self-test panic"), "{}", u.failure());
    assert!(u.run(b"aw.reset\n").is_none(), "never again after a panic");
}

mod identity {
    use super::{Failed, serial};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use vigil_runtime::parts::services::{Identity, IdentityHooks};
    use vigil_services::digest;
    use vigil_services::service::{Config, FetchResult, State};
    use vigil_services::view;

    const NOTCH: &[u8] =
        b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6\
eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
    const NICKED: &[u8] = b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";

    /// Only a hang takes this long; a slow machine does not.
    const HANG: Duration = Duration::from_secs(60);

    /// What the hooks saw. While `held`, a request does not come back.
    #[derive(Default)]
    struct Seen {
        sections: Mutex<Vec<[String; 3]>>,
        urls: Mutex<Vec<Vec<u8>>>,
        logs: Mutex<Vec<Vec<u8>>>,
        clock: Mutex<f64>,
        held: Mutex<bool>,
        released: Condvar,
    }

    fn create(seen: &Arc<Seen>) -> Identity {
        let [fetch, log, tap, clock] = [(); 4].map(|()| seen.clone());
        let mut identity = Identity::default();
        let made = identity.create(IdentityHooks {
            config: Some(Arc::new(|| Config {
                skin_denick: true,
                auto_lookup: true,
                number_denick: true,
                bordic_key: b"test-key".to_vec(),
                announce: true,
            })),
            fetch: Some(Arc::new(move |url| {
                drop(fetch.released.wait_timeout_while(fetch.held.lock().unwrap(), HANG, |held| *held).unwrap());
                fetch.urls.lock().unwrap().push(url.to_vec());
                let body: &[u8] = if url.windows(13).any(|w| w == b"sessionserver") {
                    br#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#
                } else {
                    br#"{"success":true,"data":[{"name":"Alpha","distance":0}]}"#
                };
                FetchResult { ok: true, status: 200, body: body.to_vec(), ..FetchResult::default() }
            })),
            log: Some(Arc::new(move |line| log.logs.lock().unwrap().push(line.to_vec()))),
            tap: Some(Arc::new(move |e, r, v| {
                tap.sections.lock().unwrap().push([e, r, v].map(|x| String::from_utf8(x.to_vec()).unwrap()));
            })),
            clock: Some(Arc::new(move || {
                let mut c = clock.clock.lock().unwrap();
                *c += 1.0;
                *c
            })),
            pause_ms: 1,
        });
        assert!(made, "{}", identity.failure());
        identity
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !done() {
            assert!(t0.elapsed() < HANG, "never saw {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_for(seen: &Seen, what: &str, n: usize) {
        wait_until(what, || seen.sections.lock().unwrap().iter().filter(|x| x[0].starts_with(what)).count() >= n);
    }

    #[test]
    fn it_asks_its_hooks_and_its_view_is_exact() {
        let seen = Arc::new(Seen::default());
        let identity = create(&seen);
        assert_eq!(identity.observe(b"nick", b"Disguised", NICKED, NOTCH), Ok(()));
        assert_eq!(identity.chat(b"Victim was Disguised's final #100. FINAL KILL!"), Ok(()));
        assert_eq!(identity.chat(b"[MVP+] Someone: gg"), Ok(()));
        wait_for(&seen, "id.done", 2);
        let announced = identity.take().unwrap();
        assert!(announced.len() == 1 && announced[0].ends_with(b"Disguised|Notch"), "the skin's owner");
        assert_eq!((identity.reset(), identity.request(b"missing"), identity.stop()), (Ok(()), Ok(()), Ok(())));
        let urls = seen.urls.lock().unwrap().clone();
        assert_eq!(urls.len(), 2);
        assert!(urls[0].starts_with(b"https://sessionserver.mojang.com/session/minecraft/profile/069a79f4"));
        assert!(urls[1].starts_with(b"https://bordic.xyz/api/v2/resources/lookup/finals?key=test-key&value=100"));
        let sections = seen.sections.lock().unwrap().clone();
        assert_eq!(sections.iter().filter(|x| x[0].starts_with("id.begin")).count(), 2);
        assert_eq!(seen.logs.lock().unwrap().len(), 1, "one line, of the skin's owner");
        // Each section's view makes a copy whose digest is the one that its result names.
        let (mut copy, mut job) = (State::default(), None);
        for [e, r, v] in &sections {
            let (touched, entry, full) = view::apply(v.as_bytes(), &mut copy, &mut job).unwrap();
            let d = if full {
                digest::identity_full(&copy)
            } else {
                digest::identity_event(&copy, &touched, entry.as_deref())
            };
            let named = r.rsplit(' ').next().unwrap().strip_prefix('d').unwrap();
            assert_eq!(d, u64::from_str_radix(named, 16).unwrap(), "{e}");
        }
        assert_eq!(identity.digest(), Ok(digest::identity_full(&copy)));
        assert!(
            sections.iter().any(|x| x[0].starts_with("id.observe") && x[1].starts_with("id.observe r1")),
            "its clock"
        );
    }

    #[test]
    fn a_panic_stays_in_the_identity_tools() {
        let _turn = serial();
        let none = Identity::default();
        assert_eq!((none.observe(b"", b"", b"", b""), none.view()), (Err(Failed::Refused), Err(Failed::Refused)));
        let seen = Arc::new(Seen::default());
        let identity = create(&seen);
        assert_eq!(identity.chat(&vec![b'x'; (1 << 20) + 1]), Err(Failed::Refused));
        assert!(identity.failure().contains("at most"), "{}", identity.failure());
        assert_eq!(identity.status(), Ok(()), "a refusal changes nothing");
        assert_eq!(identity.selftest_panic(0), Err(Failed::Panicked));
        assert!(identity.failure().contains("self-test panic"), "{}", identity.failure());
        assert_eq!((identity.status(), identity.reset()), (Err(Failed::Poisoned), Err(Failed::Poisoned)));
        // One on the worker's thread: the status tells.
        let identity = create(&seen);
        assert_eq!(identity.selftest_panic(1), Ok(()));
        assert_eq!(identity.observe(b"nick", b"N", NICKED, NOTCH), Ok(()));
        let mut status = Ok(());
        let t0 = Instant::now();
        while status.is_ok() && t0.elapsed() < HANG {
            std::thread::sleep(Duration::from_millis(1));
            status = identity.status();
        }
        assert_eq!((status, identity.status()), (Err(Failed::Panicked), Err(Failed::Poisoned)));
        assert_eq!(identity.view(), Err(Failed::Poisoned));
    }

    #[test]
    fn letting_go_never_waits_for_a_request() {
        let seen = Arc::new(Seen::default());
        *seen.held.lock().unwrap() = true;
        let mut identity = create(&seen);
        assert_eq!(identity.observe(b"nick", b"N", NICKED, NOTCH), Ok(()));
        wait_for(&seen, "id.begin", 1);
        identity.abandon();
        // The request is held until the line below: one that waited for it would have found it given up.
        assert!(seen.urls.lock().unwrap().is_empty(), "it came back while the request was on its way");
        let n = seen.sections.lock().unwrap().len();
        *seen.held.lock().unwrap() = false;
        seen.released.notify_all();
        // The worker ends its request, whose last trace is the line for the log, and tells nothing more.
        wait_until("the line of the request", || !seen.logs.lock().unwrap().is_empty());
        assert_eq!((seen.urls.lock().unwrap().len(), seen.sections.lock().unwrap().len()), (1, n));
    }
}

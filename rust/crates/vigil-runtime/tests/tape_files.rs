//! What a recording keeps of the files and the key: every file the runtime writes is on the tape once, with the size and digest
//! of the bytes it now holds (replace) or gained (append); and the user's Bordic key never is. Its own test binary with one
//! test: the recorder is process-wide.

mod common;

use common::{Dir, golden, serial};
use std::sync::{Arc, Mutex};
use vigil_formats::trace::{More, TraceHeader, frame_line, header_line};
use vigil_jni::record;
use vigil_jni::tape::{Tape, Value, tag, thread};
use vigil_jni::taps::file as ops;
use vigil_runtime::declarations::register_runtime_settings;
use vigil_runtime::parts::services::IdentityHooks;
use vigil_runtime::registry::{Settings, digest};
use vigil_runtime::services::ServicesDriver;
use vigil_runtime::support::TraceWriter;
use vigil_services::service::{Config, FetchResult};

const KEY: &str = "5ecret-b0rdic-key";

/// The identity service looking up a nicked player's numbers with the user's key; the URLs it asked for.
fn a_number_lookup_with_the_key() -> Vec<String> {
    let urls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&urls);
    let hooks = IdentityHooks {
        config: Some(Arc::new(|| Config { number_denick: true, bordic_key: KEY.into(), ..Config::default() })),
        fetch: Some(Arc::new(move |url: &[u8]| {
            seen.lock().unwrap().push(String::from_utf8_lossy(url).into_owned());
            let body = br#"{"success":true,"data":[{"name":"Bravo","distance":0}]}"#.to_vec();
            FetchResult { ok: true, status: 200, body, error: Vec::new() }
        })),
        pause_ms: 1,
        ..IdentityHooks::default()
    };
    let d = ServicesDriver::new();
    assert!(d.start(hooks), "{}", d.status().reason);
    d.observe(b"nick", b"Disguised", b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", b"");
    d.on_chat_line(b"Victim was Disguised's final #100. FINAL KILL!");
    for _ in 0..2500 {
        d.flush();
        if d.facade().stats().requests > 0 && d.facade().stats().pending == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    d.shutdown();
    urls.lock().unwrap().clone()
}

#[test]
fn a_recording_keeps_every_file_written_and_never_the_key() {
    let _serial = serial();
    let dir = Dir::new("tape-files");
    let tape_path = dir.0.join("tapes").join("files.vtape");
    record::set_thread(thread::CLIENT);
    record::start(&tape_path, "{\"test\": \"files\"}", record::DEFAULT_MAX_BYTES, record::DEFAULT_MAX_MS).unwrap();

    let config = dir.0.join("config.json");
    let mut s = Settings::new(b"test");
    register_runtime_settings(&mut s);
    s.set_path(&config);
    let key = s.add_text(vigil_runtime::secrets::KEY, "Key", b"", "");
    s.set_text(key, KEY.as_bytes());
    assert!(s.save());
    assert!(std::fs::read_to_string(&config).unwrap().contains(KEY), "the user's own file has it");

    let frames = golden();
    let trace = dir.0.join("t.vtrace");
    let header = TraceHeader { build: b"runtime tests".to_vec(), ..TraceHeader::default() };
    let mut w = TraceWriter::default();
    assert!(w.start(trace.to_str().unwrap(), &header));
    frames[..5].iter().for_each(|f| w.write(f, &[], &More::default()));
    w.stop("stopped");

    let urls = a_number_lookup_with_the_key();
    record::stop("done");

    let tape_bytes = std::fs::read(&tape_path).unwrap();
    let tape = Tape::parse(tape_bytes.clone()).expect("the tape reads");
    tape.check().expect("every call closed");
    let written: Vec<_> = (0..tape.len()).map(|i| tape.record(i)).filter(|r| r.begin && r.tag == tag::FILE).collect();
    let line = |mut l: Vec<u8>| {
        l.push(b'\n');
        l
    };
    // The data folder is the tapes folder's parent: paths under it name no user folder.
    let event = |op: u16, name: &str, data: &[u8]| {
        let path = format!("<data>\\{name}").into_bytes();
        (op, vec![Value::Bytes(path), Value::U64(data.len() as u64), Value::U64(digest(data))])
    };
    let mut want = vec![
        event(ops::REPLACE, "config.json", &vigil_runtime::secrets::config(&std::fs::read(&config).unwrap())),
        event(ops::REPLACE, "t.vtrace", &line(header_line(&header))),
    ];
    want.extend(frames[..5].iter().map(|f| event(ops::APPEND, "t.vtrace", &line(frame_line(f)))));
    let got: Vec<_> = written.into_iter().map(|r| (r.op, r.values)).collect();
    assert_eq!(got, want, "config.json replaced; the trace's header replaced, then one append per frame");
    let mut all = line(header_line(&header));
    frames[..5].iter().for_each(|f| all.extend(line(frame_line(f))));
    assert_eq!(std::fs::read(&trace).unwrap(), all, "the recorded bytes are the file's");
    assert_eq!((digest(b"a"), digest(b"")), (0xaf63_dc4c_8601_ec8c, 0xcbf2_9ce4_8422_2325), "FNV-1a 64");

    // The key went into the request, and nowhere on the tape.
    assert!(urls.iter().any(|u| u.contains(&format!("key={KEY}&"))), "{urls:?}");
    assert!(tape.dump().contains("key=<masked>&"), "the request is on the tape");
    assert!(!tape_bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()), "the key is on the tape");
}

//! The component ABI on the tape (P9_PLAN.md §4.2): while a recording runs, every export records its
//! arguments and its result and out-values on the `abi` channel; with no recording nothing is written and
//! the results are the same. Its own test binary: the recorder is process-wide.

#![allow(unsafe_code)] // calls the C ABI, as tests/abi.rs does

use vigil_jni::record;
use vigil_jni::tape::{Tape, thread};
use vigil_rs::abi::*;

/// A short session of calls; returns everything the caller saw.
fn session() -> Vec<String> {
    let mut seen = Vec::new();
    seen.push(format!("abi {}", vigil_rs_abi_version()));
    let mut h: *mut VigilRsEngine = std::ptr::null_mut();
    // SAFETY: valid out pointers; the handle is freed once; buffers are copied and released once.
    unsafe {
        seen.push(format!("new {}", vigil_rs_engine_new(&mut h)));
        seen.push(format!("reset {}", vigil_rs_engine_reset_session(h, 1234.5)));
        let mut d = 0u64;
        seen.push(format!("digest {} {d}", vigil_rs_engine_digest(h, 5, 0, &mut d)));
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
        let s = vigil_rs_engine_query(h, 1, 0, &mut buf);
        seen.push(format!("query {s} {}", buf.len));
        vigil_rs_buffer_free(buf);
        let mut buf = VigilRsBuffer { ptr: std::ptr::null_mut(), len: 0 };
        seen.push(format!("query refused {}", vigil_rs_engine_query(h, 99, 0, &mut buf)));
        let mut msg = [0u8; 64];
        let n = vigil_rs_engine_message(h, msg.as_mut_ptr(), msg.len());
        seen.push(format!("message {}", String::from_utf8_lossy(&msg[..n.min(64)])));
        let mut shows = 0u8;
        seen.push(format!("warns {} {shows}", vigil_rs_schema_warns(0, 0.5, &mut shows)));
        let (mut sev, mut ver) = (0u32, 0u32);
        seen.push(format!("highlight {} {sev:06x} {ver:06x}", vigil_rs_theme_highlight(0.75, &mut sev, &mut ver)));
        vigil_rs_engine_free(h);
    }
    seen
}

#[test]
fn exports_record_and_replay_identically() {
    let dir = std::env::temp_dir().join(format!("vigil-ffi-tape-{}", std::process::id()));
    let path = dir.join("abi.vtape");

    // No recording: nothing is recorded, and the results are the reference.
    let plain = session();
    assert!(!record::active());

    record::set_thread(thread::CLIENT);
    record::start(&path, "{\"test\": \"abi\"}", record::DEFAULT_MAX_BYTES, record::DEFAULT_MAX_MS).expect("start");
    let recorded = session();
    record::stop("done");
    assert_eq!(plain, recorded, "recording changes no result");

    let tape = Tape::parse(std::fs::read(&path).expect("tape")).expect("parse");
    let calls = tape.check().expect("every call closed");
    assert_eq!(calls[thread::CLIENT as usize], 10, "{}", tape.dump());
    let dump = tape.dump();
    for line in [
        "T1 > abi vigil_rs_abi_version\nT1 < abi #8\n",
        "T1 > abi vigil_rs_engine_new\nT1 < abi 0 @1",
        "T1 > abi vigil_rs_engine_reset_session @1 1234.5\nT1 < abi 0",
        "T1 > abi vigil_rs_engine_digest @1 #5 #0\nT1 < abi 0 #",
        "T1 > abi vigil_rs_engine_query @1 #99 #0\nT1 < abi 1 void",
        "T1 > abi vigil_rs_engine_message @1 #64\nT1 < abi #21 \"unknown query kind 99\"",
        "T1 > abi vigil_rs_schema_warns #0 0.5",
        "T1 > abi vigil_rs_theme_highlight 0.75f\nT1 < abi 0 #6080690 #13208575",
        "T1 > abi vigil_rs_engine_free @1\nT1 < abi\n",
    ] {
        assert!(dump.contains(line), "missing {line:?} in\n{dump}");
    }
    // The memory helper is not recorded.
    assert!(!dump.contains("buffer_free"), "{dump}");
    let _ = std::fs::remove_dir_all(&dir);
}

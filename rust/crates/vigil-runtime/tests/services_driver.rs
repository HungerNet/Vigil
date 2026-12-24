//! The services driver as the runtime uses it: the utilities' getters read the services' state, a chat line that is too much
//! for a naive pattern, and the cost per pump. The failure policy and the façade are tested beside the driver
//! (src/services.rs). The expectations come from the C++ suite `services`; tests/test-parity.json ("removed") names what stands
//! for each of its tests.

mod common;

use common::serial;
use std::sync::Arc;
use vigil_runtime::parts::services::IdentityHooks;
use vigil_runtime::services::{DriverState, ServicesCaller, ServicesDriver, client};
use vigil_services::identity::Lookup;
use vigil_services::service::{Config, FetchResult};

const NICK: &[u8] = b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";
const TRIGGER: &[u8] = b"Protect your bed and destroy the enemy beds.";

/// A driver with every identity tool on and a transport that finds nobody.
fn started() -> ServicesDriver {
    let d = ServicesDriver::new();
    let config = || Config {
        skin_denick: true,
        auto_lookup: true,
        number_denick: true,
        announce: true,
        bordic_key: b"test-key".to_vec(),
    };
    let nobody = |_: &[u8]| FetchResult {
        ok: true,
        status: 200,
        body: br#"{"success":true,"data":[]}"#.to_vec(),
        error: Vec::new(),
    };
    let hooks = IdentityHooks {
        config: Some(Arc::new(config)),
        fetch: Some(Arc::new(nobody)),
        pause_ms: 1,
        ..IdentityHooks::default()
    };
    assert!(d.start(hooks), "{}", d.status().reason);
    d
}

/// The getters the utilities read come from the Rust state, in the order `UtilitiesRuntime::update` reads
/// them.
#[test]
fn the_clients_read_the_rust_state() {
    let _serial = serial();
    let d = started();
    let c: Option<&dyn ServicesCaller> = Some(&d);
    assert!(!client::aw_enabled(c) && !client::aw_pending(c), "Auto Who starts off");
    client::aw_enable(c, true);
    assert!(client::aw_chat(c, TRIGGER, 1000.0, 400.0));
    assert!(client::aw_enabled(c) && client::aw_pending(c), "enabled and scheduled, as Rust holds it");
    assert!(!client::aw_due(c, 1399.0) && client::aw_due(c, 1400.0));
    client::aw_sent(c);
    assert!(!client::aw_pending(c), "sent: nothing pending");

    assert!(!client::qp_active(c) && client::qp_max(c) == 0, "the queue detector starts inactive");
    let max_party = client::max_party_size_from_mode(c, b"Doubles");
    client::qp_set_active(c, true, 0.0);
    assert!(client::qp_active(c), "active once set");
    assert_ne!(max_party, client::qp_max(c));
    client::qp_set_max(c, max_party, 0.0);
    assert_eq!(client::qp_max(c), 2, "the mode's party size");
    client::qp_spawn(c, 4601, 10.0);
    client::qp_spawn(c, 4602, 10.0);
    let parties = client::qp_poll(c, 700.0).parties;
    assert_eq!(parties.len(), 1, "a queue party is found");
    assert_eq!((parties[0].size, parties[0].min_id), (2, 4601));
    let st = d.status();
    assert!(st.state == DriverState::Running && st.restarts == 0, "{st:?}");
    assert!(st.abi == 8 && String::from_utf8_lossy(&st.build_info).contains("C ABI 8"), "{st:?}");
    d.shutdown();
}

/// The line MSVC's std::regex gave up on is no counter line, and the service that read it keeps running.
#[test]
fn a_hostile_chat_line_is_no_counter_line() {
    let _serial = serial();
    let mut hostile = b"BED DESTRUCTION >".to_vec();
    hostile.extend_from_slice(&b" bed #1,2 destroyed".repeat(1000));
    let d = started();
    d.observe(b"x", b"X", NICK, b"");
    d.on_chat_line(&hostile);
    d.flush();
    let p = d.facade().find(b"x").expect("the player observed");
    assert!(p.beds_number.is_empty() && p.number_lookup == Lookup::Idle, "{p:?}");
    let st = d.status();
    assert!(st.state == DriverState::Running && st.sections > 0 && st.view_checks == st.sections, "{st:?}");
    d.shutdown();
}

/// A thousand pumps, each with every call the runtime makes in one: under a millisecond on average.
#[test]
fn the_driver_stays_within_its_budget() {
    let _serial = serial();
    let d = started();
    let c: Option<&dyn ServicesCaller> = Some(&d);
    let lines: [&[u8]; 6] = [
        TRIGGER,
        b"A has joined (1/16)!",
        b"Victim was Disguised's final #100. FINAL KILL!",
        b"BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!",
        b"[MVP++] Someone: gg",
        b"\xC2\xA7aQuick Buy",
    ];
    for p in 0..1000 {
        let t = 1000.0 + 50.0 * f64::from(p);
        let line = lines[p as usize % lines.len()];
        if p % 10 == 0 {
            client::aw_chat(c, line, t, 400.0);
        }
        client::aw_enable(c, true);
        client::aw_due(c, t);
        client::pc_poll(c, t);
        client::qp_set_active(c, true, t);
        let max_party = client::max_party_size_from_mode(c, b"Doubles");
        if client::qp_active(c) {
            if max_party != client::qp_max(c) {
                client::qp_set_max(c, max_party, t);
            }
            client::qp_poll(c, t);
        }
        d.on_chat_line(line);
        d.take_announcements();
        d.flush();
    }
    let st = d.status();
    assert!(st.state == DriverState::Running && st.calls > 7000, "{st:?}");
    println!("{:.1} us on average, {:.1} us at most per pump", st.avg_micros, st.peak_micros);
    assert!(st.avg_micros > 0.0 && st.avg_micros < 1000.0, "{:.1} us per pump on average", st.avg_micros);
    d.shutdown();
}

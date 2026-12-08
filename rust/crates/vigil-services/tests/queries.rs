//! The two state queries of the services script (P7A completion, P7A_COMPLETION_PLAN.md §3.2):
//! `aw.state` and `qp.state` answer the getters `UtilitiesRuntime` reads (`AutoWho::enabled` and
//! `pending`, `QueuePartyDetector::active` and `max_party_size`) and change nothing.

use vigil_services::script::{Event, Services, event_line, parse_event};

fn run(s: &mut Services, script: &str) -> Vec<String> {
    let out = s.run(script.as_bytes()).expect("the script runs");
    String::from_utf8(out).unwrap().lines().map(str::to_string).collect()
}

#[test]
fn queries_parse_and_print() {
    for (line, event) in [("aw.state", Event::AwState), ("qp.state", Event::QpState)] {
        assert_eq!(parse_event(line.as_bytes()), Ok(event.clone()));
        assert_eq!(event_line(&event), line);
        assert!(parse_event(format!("{line} 1").as_bytes()).is_err(), "a query takes no fields");
    }
}

#[test]
fn queries_answer_the_getters() {
    let mut s = Services::default();
    let out = run(&mut s, "aw.state\nqp.state\n");
    assert_eq!(out, ["aw.state 0 0", "qp.state 0 0"], "a fresh service: off, nothing pending, inactive, no size");

    let trigger = vigil_services::script::tok_bytes(b"Protect your bed and destroy the enemy beds.");
    let t = vigil_services::script::tok_num(1000.0);
    let d = vigil_services::script::tok_num(400.0);
    let out = run(&mut s, &format!("aw.enable 1\naw.chat {trigger} {t} {d}\naw.state\n"));
    assert_eq!(out[2], "aw.state 1 1", "enabled and scheduled");
    run(&mut s, "aw.sent\n");
    assert_eq!(run(&mut s, "aw.state\n"), ["aw.state 1 0"], "sent: nothing pending");
    run(&mut s, "aw.enable 0\n");
    assert_eq!(run(&mut s, "aw.state\n"), ["aw.state 0 0"], "turned off");

    let now = vigil_services::script::tok_num(0.0);
    run(&mut s, &format!("qp.active 1 {now}\nqp.max 4 {now}\n"));
    assert_eq!(run(&mut s, "qp.state\n"), ["qp.state 1 4"], "active, four per party");
    run(&mut s, "qp.reset\n");
    assert_eq!(run(&mut s, "qp.state\n"), ["qp.state 1 0"], "a reset keeps it active and forgets the mode");
    run(&mut s, &format!("qp.max 2 {now}\nqp.active 0 {now}\n"));
    assert_eq!(run(&mut s, "qp.state\n"), ["qp.state 0 0"], "deactivating resets the size");
}

#[test]
fn queries_change_nothing() {
    let mut a = Services::default();
    let mut b = Services::default();
    let t = vigil_services::script::tok_num(10.0);
    let base = format!("aw.enable 1\nqp.active 1 {t}\nqp.max 2 {t}\nqp.spawn 4601 {t}\nqp.spawn 4602 {t}\n");
    let with: Vec<String> = run(&mut a, &format!("{base}aw.state\nqp.state\naw.state\nqp.state\n"));
    let without = run(&mut b, &base);
    let others: Vec<String> =
        with.iter().filter(|l| !l.starts_with("aw.state") && !l.starts_with("qp.state")).cloned().collect();
    assert_eq!(others, without, "the same results around the queries");
    assert_eq!(with[with.len() - 4..], ["aw.state 1 0", "qp.state 1 2", "aw.state 1 0", "qp.state 1 2"]);
    let poll = format!("qp.poll {}\n", vigil_services::script::tok_num(700.0));
    assert_eq!(run(&mut a, &poll), run(&mut b, &poll), "and the same state after them");
}

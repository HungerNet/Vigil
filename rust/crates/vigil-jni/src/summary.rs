//! What one tape holds, without anything private: the members the runtime looked up and found, the calls it
//! made by name, and which parts of the runtime a session reached. A tape of a real game holds player names,
//! chat and server addresses; this text holds none, so the results of a live session can be written down
//! (docs/LIVE_VALIDATION.md). `runtime_parity.py live` compares these texts between two game builds.
//!
//! One line per fact, its fields separated by tabs, in a fixed order.

use crate::ops::{jni as op, op_name};
use crate::tape::{Record, Tape, Value, header_field, tag};
use crate::taps::{callback, clock, entry};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Marks from a log line: the channel, a text it holds, what it shows.
const LOGS: &[(&str, &str, &str)] = &[
    ("detections", "DETECTION ", "a detection"),
    ("runtime", "[OK] RenderGlobal hook installed", "the highlight"),
    ("runtime", "menu key received", "the menu's key"),
    ("runtime", "menu opened successfully", "the menu opened"),
    ("runtime", "menu host screen is no longer current", "the menu replaced by another screen"),
    ("runtime", "received /vigil command from chat", "a /vigil command"),
    ("runtime", "trace recording started", "trace recording on"),
    ("runtime", "trace recording stopped", "trace recording off"),
    ("runtime", "context: In game", "a game"),
    ("runtime", "context: Lobby", "a lobby"),
    ("runtime", "context: Pre-game", "a waiting lobby"),
];

/// Marks from a string given to the game.
const STRINGS: &[(&str, &str)] = &[
    ("\"run_command\",\"value\":\"/wdr ", "an alert, click to report on"),
    ("\"run_command\",\"value\":\"/report ", "an alert, click to report on"),
    ("\"run_command\",\"value\":\"/vigil ", "an alert, click to report off"), // until 1.0-dev.36
    ("\"suggest_command\",\"value\":\"/vigil ", "an alert, click to report off"),
    ("Match briefing", "the briefing in chat"),
    ("Party of ", "a party found"),
    ("(likely; see /vigil ", "a nick announced"),
];

/// Marks from a call of a game method.
const CALLS: &[(&str, &str)] =
    &[("addToSentMessages", "an ordinary chat message or command sent on"), ("windowClick", "Fast Buy")];

/// Marks from a window message: the message, its wParam where it matters.
const MESSAGES: &[(u64, Option<u64>, &str)] = &[
    (0x0002, None, "the window destroyed"),
    (0x0010, None, "the window asked to close"),
    (0x0100, Some(0x71), "F2"),
    (0x0100, Some(0x7A), "F11"),
];

/// Marks from an action of the menu (`vigil-app` `Action`).
const ACTIONS: &[(u64, &str)] = &[(10, "Report in the menu"), (11, "Open folder"), (12, "New session")];

fn member(r: &Record) -> Option<u64> {
    r.values.iter().find_map(|v| match v {
        Value::Mid(id) => Some(id << 1),
        Value::Fid(id) => Some(id << 1 | 1),
        _ => None,
    })
}

fn text(v: Option<&Value>) -> String {
    v.map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned()).unwrap_or_default()
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// The summary's text.
pub fn summary(tape: &Tape) -> String {
    let mut marks: BTreeMap<&str, usize> = BTreeMap::new();
    for label in labels() {
        marks.insert(label, 0);
    }
    let mut looked: BTreeMap<(&str, String, String), bool> = BTreeMap::new();
    let mut names: BTreeMap<u64, String> = BTreeMap::new();
    let mut calls: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries: BTreeMap<String, usize> = BTreeMap::new();
    let mut open: [Vec<Record>; 3] = Default::default();
    let (mut first, mut last, mut exceptions) = (None, 0, 0usize);
    let mut mark = |label: &'static str| *marks.entry(label).or_default() += 1;
    for i in 0..tape.len() {
        let r = tape.record(i);
        let Some(open) = open.get_mut(r.thread as usize) else { continue };
        if r.tag == tag::MARK {
            continue;
        }
        if r.begin {
            let bytes = |k: usize| r.values.get(k).map_or(&[][..], |v| v.as_bytes());
            let number = |k: usize| r.values.get(k).map_or(0, Value::as_u64);
            match r.tag {
                tag::ENTRY => {
                    *entries.entry(op_name(r.tag, r.op)).or_default() += 1;
                    if r.op == entry::WINDOW_MESSAGE {
                        for &(msg, w, label) in MESSAGES {
                            if number(0) == msg && w.is_none_or(|w| number(1) == w) {
                                mark(label);
                            }
                        }
                    }
                }
                tag::LOG => {
                    for &(channel, needle, label) in LOGS {
                        if bytes(0) == channel.as_bytes() && contains(bytes(1), needle) {
                            mark(label);
                        }
                    }
                }
                tag::CALLBACK if r.op == callback::UI_ACTION => {
                    for &(kind, label) in ACTIONS {
                        if number(0) == kind {
                            mark(label);
                        }
                    }
                }
                tag::JNI if r.op == op::NEW_STRING_UTF => {
                    if bytes(0) == b"/who" {
                        mark("Auto Who");
                    }
                    for &(needle, label) in STRINGS {
                        if contains(bytes(0), needle) {
                            mark(label);
                        }
                    }
                }
                tag::JNI if (op::CALL_OBJECT_METHOD..=op::CALL_STATIC_VOID_METHOD).contains(&r.op) => {
                    let name = member(&r).and_then(|id| names.get(&id)).map_or("?", String::as_str);
                    for &(method, label) in CALLS {
                        if name == method {
                            mark(label);
                        }
                    }
                    *calls.entry(name.to_string()).or_default() += 1;
                }
                _ => {}
            }
            open.push(r);
            continue;
        }
        let Some(b) = open.pop() else { continue };
        match (b.tag, b.op) {
            (tag::JNI, op::GET_METHOD_ID | op::GET_STATIC_METHOD_ID | op::GET_FIELD_ID | op::GET_STATIC_FIELD_ID) => {
                let kind = op::name(b.op).trim_start_matches("Get").trim_end_matches("ID");
                let (name, sig) = (text(b.values.get(1)), text(b.values.get(2)));
                let id = member(&r).filter(|id| id >> 1 != 0);
                if let Some(id) = id {
                    names.insert(id, name.clone());
                }
                *looked.entry((kind, name, sig)).or_default() |= id.is_some();
            }
            (tag::JNI, op::FIND_CLASS) => {
                let found = matches!(r.values.first(), Some(Value::Obj(id)) if *id != 0);
                *looked.entry(("Class", text(b.values.first()), String::new())).or_default() |= found;
            }
            (tag::JNI, op::EXCEPTION_CHECK) => exceptions += usize::from(r.values.first().is_some_and(Value::as_bool)),
            // Read all the time; GetTickCount64 only on Hypixel or without a server.
            (tag::CLOCK, clock::STEADY) => {
                last = r.values.first().map_or(last, Value::as_i64);
                first.get_or_insert(last);
            }
            _ => {}
        }
    }
    let mut s = String::new();
    let field = |k| header_field(&tape.header, k).unwrap_or_default();
    let _ = writeln!(s, "tape\t{}\t{}\t{}", field("runtime"), field("vigil"), field("build"));
    let ends = if tape.truncated { "cut off" } else { "complete" };
    let _ = writeln!(s, "span\t{}\t{ends}", last.saturating_sub(first.unwrap_or(last)) / 1_000_000_000);
    let _ = writeln!(s, "records\t{}", tape.len());
    let _ = writeln!(s, "exceptions\t{exceptions}");
    for (name, n) in entries {
        let _ = writeln!(s, "entry\t{name}\t{n}");
    }
    for (label, n) in marks {
        let _ = writeln!(s, "reached\t{label}\t{n}");
    }
    for (name, n) in calls {
        let _ = writeln!(s, "called\t{name}\t{n}");
    }
    for ((kind, name, sig), found) in looked {
        let _ = writeln!(s, "member\t{kind}\t{name}\t{sig}\t{}", if found { "found" } else { "missing" });
    }
    s
}

/// Every mark a tape can have.
fn labels() -> impl Iterator<Item = &'static str> {
    (LOGS.iter().map(|x| x.2))
        .chain(STRINGS.iter().map(|x| x.1))
        .chain(CALLS.iter().map(|x| x.1))
        .chain(MESSAGES.iter().map(|x| x.2))
        .chain(ACTIONS.iter().map(|x| x.1))
        .chain(["Auto Who"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape::{encode_header, thread};

    #[test]
    fn the_summary_names_members_and_marks_but_no_player_or_chat() {
        let mut data = encode_header("{\"runtime\":\"cpp\",\"vigil\":\"1\",\"build\":\"b\"}");
        let mut put = |tag: u8, op: u16, args: Vec<Value>, ret: Vec<Value>| {
            Record { begin: true, thread: thread::CLIENT, tag, op, values: args }.encode(&mut data);
            Record { begin: false, thread: thread::CLIENT, tag, op: 0, values: ret }.encode(&mut data);
        };
        put(
            tag::JNI,
            op::GET_METHOD_ID,
            vec![Value::Obj(1), Value::str("windowClick"), Value::str("(IIII)V")],
            vec![Value::Mid(7)],
        );
        put(tag::JNI, op::GET_FIELD_ID, vec![Value::Obj(1), Value::str("lost"), Value::str("I")], vec![Value::Fid(0)]);
        put(tag::JNI, op::CALL_VOID_METHOD, vec![Value::Obj(2), Value::Mid(7), Value::Int(3)], vec![Value::Void]);
        put(tag::JNI, op::NEW_STRING_UTF, vec![Value::str("Match briefing \u{b7} Somebody")], vec![Value::Obj(3)]);
        put(tag::ENTRY, entry::WINDOW_MESSAGE, vec![Value::U64(0x10), Value::U64(0), Value::Long(0)], vec![]);
        put(tag::LOG, 1, vec![Value::str("detections"), Value::str("DETECTION Somebody noslow")], vec![]);
        put(tag::CLOCK, clock::STEADY, vec![], vec![Value::Long(5_000_000_000)]);
        put(tag::CLOCK, clock::TICK_COUNT, vec![], vec![Value::U64(6_000)]);
        put(tag::CLOCK, clock::STEADY, vec![], vec![Value::Long(65_999_000_000)]);
        let s = summary(&Tape::parse(data).unwrap());
        for line in [
            "tape\tcpp\t1\tb",
            "span\t60\tcut off",
            "entry\twindowMessage\t1",
            "reached\tFast Buy\t1",
            "reached\tF2\t0",
            "reached\tthe briefing in chat\t1",
            "reached\tthe window asked to close\t1",
            "reached\ta detection\t1",
            "called\twindowClick\t1",
            "member\tMethod\twindowClick\t(IIII)V\tfound",
            "member\tField\tlost\tI\tmissing",
        ] {
            assert!(s.lines().any(|l| l == line), "{line}\n{s}");
        }
        assert!(!s.contains("Somebody"), "{s}");
    }
}

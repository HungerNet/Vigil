//! An alert as a chat line (JSON with hover and click, or legacy formatting).

use super::after_match::Offender;
use super::chat_language::{tier_glyph, tier_of};
use crate::host::RuntimeAlert;
use vigil_formats::json::{self, Value};

/// `ChatMarks`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatMarks {
    /// The tier glyph ("" below Elevated).
    pub glyph: &'static str,
    pub confirmed: bool,
    pub watched: bool,
}

fn severity_color(confidence: f32) -> &'static str {
    if confidence >= 90.0 {
        "red"
    } else if confidence >= 75.0 {
        "gold"
    } else {
        "yellow"
    }
}

/// `chatPrefix`: `§8[§9Vigil§8] §r`.
pub fn chat_prefix() -> Vec<u8> {
    "\u{A7}8[\u{A7}9Vigil\u{A7}8] \u{A7}r".as_bytes().to_vec()
}

/// `alertMarks`.
pub fn alert_marks(alert: &RuntimeAlert) -> ChatMarks {
    ChatMarks { glyph: tier_glyph(tier_of(alert.confidence)), confirmed: alert.confirmed, watched: alert.watched }
}

/// `"%.0f%%"`.
fn pct(confidence: f32) -> String {
    format!("{:.0}%", f64::from(confidence))
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn add(arr: &mut Value, text: &[u8], color: &str, bold: bool) {
    let mut v = Value::object();
    v.set("text", Value::str(text));
    v.set("color", Value::str(color));
    if bold {
        v.set("bold", Value::from(true));
    }
    arr.push(v);
}

/// Ends the chat field's text after a click on an alert that opens Vigil: no one types it by chance.
const CLICKED: &[u8] = b"  ";

/// The player of a clicked alert ("Click to report" off), from the chat field's text.
///
/// Minecraft 1.8.9 sends what `run_command` holds to the server, `/vigil` too, and Vigil never sees it. So the click
/// only writes the command into the chat field (`suggest_command`); Vigil reads the field every tick and opens.
pub fn clicked_player(chat_input: &[u8]) -> Option<&[u8]> {
    let name = chat_input.strip_prefix(b"/vigil ")?.strip_suffix(CLICKED)?;
    (!name.is_empty() && !name.contains(&b' ')).then_some(name)
}

/// A report that a click makes.
#[derive(Clone, Copy, Debug)]
pub struct ReportClick<'a> {
    /// What is sent.
    pub line: &'a [u8],
    /// What the click writes into the chat field for it (`AfterMatch::offer`).
    pub text: &'a [u8],
}

/// A line of the chat with what is shown over it and what a click writes into the chat field.
fn clickable(parts: Value, hover: Value, text: &[u8]) -> Vec<u8> {
    let mut over = Value::object();
    over.set("text", Value::str(""));
    over.set("extra", hover);
    let mut root = Value::object();
    root.set("text", Value::str(""));
    root.set("extra", parts);
    let mut he = Value::object();
    he.set("action", Value::str("show_text"));
    he.set("value", over);
    root.set("hoverEvent", he);
    let mut ce = Value::object();
    ce.set("action", Value::str("suggest_command"));
    ce.set("value", Value::str(text));
    root.set("clickEvent", ce);
    json::write(&root, -1)
}

fn prefix() -> Value {
    let mut ex = Value::array();
    add(&mut ex, b"[", "dark_gray", false);
    add(&mut ex, b"Vigil", "blue", false);
    add(&mut ex, b"] ", "dark_gray", false);
    ex
}

/// One player of the reminder after a match. A click reports them.
pub fn build_reminder_json(who: &Offender, report: ReportClick<'_>) -> Vec<u8> {
    let mut hx = Value::array();
    add(&mut hx, "\u{2716} Confirmed by you\n".as_bytes(), "light_purple", false);
    add(&mut hx, &cat(&[b"Click to report with ", report.line]), "dark_gray", false);
    let mut ex = prefix();
    add(&mut ex, "\u{2716} ".as_bytes(), "light_purple", false);
    add(&mut ex, &who.name, "white", false);
    add(&mut ex, " \u{B7} ".as_bytes(), "dark_gray", false);
    add(&mut ex, &cat(&[who.reason.as_bytes(), b" "]), "gray", false);
    add(&mut ex, b"[Report]", "red", false);
    clickable(ex, hx, report.text)
}

/// `buildAlertJson`. Without `report` a click opens the player in Vigil.
pub fn build_alert_json(alert: &RuntimeAlert, report: Option<ReportClick<'_>>, marks: &ChatMarks) -> Vec<u8> {
    let check_name = &alert.check_name;
    let pct = pct(alert.confidence);
    let sev = severity_color(alert.confidence);
    let mut hx = Value::array();
    add(&mut hx, check_name, "blue", true);
    add(&mut hx, format!("  {pct} confidence\n").as_bytes(), sev, false);
    if marks.confirmed {
        add(&mut hx, "\u{2716} Confirmed by you\n".as_bytes(), "light_purple", false);
    } else if marks.watched {
        add(&mut hx, "\u{25CE} On your watchlist\n".as_bytes(), "aqua", false);
    }
    for (i, r) in alert.reasons.iter().enumerate() {
        let lead: &[u8] = if i == 0 { b"\n" } else { b"" };
        add(&mut hx, &cat(&[lead, "\u{2022} ".as_bytes(), r, b"\n"]), if i == 0 { "white" } else { "gray" }, false);
    }
    let tail = if let Some(r) = report {
        cat(&[b"\nClick to report with ", r.line])
    } else {
        b"\nClick to see the full evidence in Vigil".to_vec()
    };
    add(&mut hx, &tail, "dark_gray", false);

    let mut ex = prefix();
    if marks.confirmed {
        add(&mut ex, "\u{2716} ".as_bytes(), "light_purple", false);
    } else if marks.watched {
        add(&mut ex, "\u{25CE} ".as_bytes(), "aqua", false);
    }
    if !marks.glyph.is_empty() {
        add(&mut ex, format!("{} ", marks.glyph).as_bytes(), sev, false);
    }
    add(&mut ex, &alert.name, "white", false);
    add(&mut ex, " \u{B7} ".as_bytes(), "dark_gray", false);
    add(&mut ex, &cat(&[check_name, b" "]), "gray", false);
    add(&mut ex, pct.as_bytes(), sev, false);
    match report {
        Some(r) => clickable(ex, hx, r.text),
        None => clickable(ex, hx, &cat(&[b"/vigil ", &alert.name, CLICKED])),
    }
}

/// `buildAlertLegacy`.
pub fn build_alert_legacy(alert: &RuntimeAlert, marks: &ChatMarks) -> Vec<u8> {
    let mut shapes = String::new();
    if marks.confirmed {
        shapes += "\u{A7}d\u{2716} ";
    } else if marks.watched {
        shapes += "\u{A7}b\u{25CE} ";
    }
    if !marks.glyph.is_empty() {
        shapes += &format!("\u{A7}e{} ", marks.glyph);
    }
    cat(&[
        &chat_prefix(),
        shapes.as_bytes(),
        "\u{A7}f".as_bytes(),
        &alert.name,
        " \u{A7}8\u{B7} \u{A7}7".as_bytes(),
        &alert.check_name,
        " \u{A7}e".as_bytes(),
        pct(alert.confidence).as_bytes(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(report: bool) -> (Vec<u8>, Vec<u8>) {
        let alert = RuntimeAlert {
            seq: 1,
            player_key: b"some_player".to_vec(),
            name: b"Some_Player".to_vec(),
            check: 0,
            check_name: b"Reach".to_vec(),
            confidence: 91.0,
            reasons: vec![b"4.2 blocks".to_vec()],
            confirmed: false,
            watched: false,
        };
        let text = build_alert_json(
            &alert,
            report.then_some(ReportClick { line: b"/wdr Some_Player", text: b"/wdr Some_Player   " }),
            &alert_marks(&alert),
        );
        let root = json::parse(&text).expect("an alert is JSON");
        let click = root.find("clickEvent").expect("a click");
        let part = |k| click.find(k).expect("text").as_bytes().to_vec();
        (part("action"), part("value"))
    }

    /// A click reports or opens Vigil. Either way it only writes, and Vigil does the rest: it is to know of the report, and the server
    /// must never see the other.
    #[test]
    fn a_click_only_writes() {
        let (action, value) = click(true);
        assert_eq!((action, value.as_slice()), (b"suggest_command".to_vec(), &b"/wdr Some_Player   "[..]));
        assert_eq!(clicked_player(&value), None);
        let (action, value) = click(false);
        assert_eq!(action, b"suggest_command");
        assert_eq!(clicked_player(&value), Some(&b"Some_Player"[..]));
    }

    #[test]
    fn typing_is_no_click() {
        for typed in ["", "/vigil", "/vigil ", "/vigil  ", "/vigil   ", "/vigil Some", "/vigil Some ", "/wdr Some  "] {
            assert_eq!(clicked_player(typed.as_bytes()), None, "{typed:?}");
        }
        assert_eq!(clicked_player(b"/vigil search some one  "), None);
    }
}

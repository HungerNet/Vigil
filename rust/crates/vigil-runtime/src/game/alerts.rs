//! `src/game/alerts.{h,cpp}`: an alert as a chat line (JSON with hover and click, or legacy formatting).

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

/// `buildAlertJson`.
pub fn build_alert_json(alert: &RuntimeAlert, click_to_report: bool, marks: &ChatMarks) -> Vec<u8> {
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
    let tail = if click_to_report {
        cat(&[b"\nClick to report with /wdr ", &alert.name])
    } else {
        b"\nOpen /vigil for the full evidence".to_vec()
    };
    add(&mut hx, &tail, "dark_gray", false);
    let mut hover = Value::object();
    hover.set("text", Value::str(""));
    hover.set("extra", hx);

    let mut ex = Value::array();
    add(&mut ex, b"[", "dark_gray", false);
    add(&mut ex, b"Vigil", "blue", false);
    add(&mut ex, b"] ", "dark_gray", false);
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
    let mut root = Value::object();
    root.set("text", Value::str(""));
    root.set("extra", ex);
    let mut he = Value::object();
    he.set("action", Value::str("show_text"));
    he.set("value", hover);
    root.set("hoverEvent", he);
    let mut ce = Value::object();
    ce.set("action", Value::str("run_command"));
    let command: &[u8] = if click_to_report { b"/wdr " } else { b"/vigil " };
    ce.set("value", Value::str(cat(&[command, &alert.name])));
    root.set("clickEvent", ce);
    json::write(&root, -1)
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

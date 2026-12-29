//! The C++ interface's `ui_logic` suite, test for test:
//! typed slider values, keyboard focus order, the words used for uncertain findings, interface sounds and the higher-contrast
//! option. "Uncertain finding language" tests the pages' `suspicion` module over the engine, the others the toolkit
//! (`vigil-ui`) beneath it.

#[macro_use]
mod common;

use common::Expect;
use vigil_app::suspicion::{category_concern, concern_label};
use vigil_detection::check::CheckCategory;
use vigil_detection::engine::Engine;
use vigil_detection::session::Session;
use vigil_ui::gfx::Color;
use vigil_ui::sound::{Pack, Sound, synthesize_sound};
use vigil_ui::theme::{themes, with_higher_contrast};
use vigil_ui::widgets::{next_focus_index, parse_number_input};

#[test]
fn typed_slider_values() {
    let mut x = Expect::new("typed slider values");
    let mut v = 0.0f64;
    let parse = |text: &str, lo: f64, hi: f64, step: f64, v: &mut f64| match parse_number_input(text, lo, hi, step) {
        Some(r) => {
            *v = r;
            true
        }
        None => false,
    };
    expect!(x, parse("0.42", 0.0, 1.0, 0.0, &mut v) && v == 0.42, "plain");
    expect!(x, parse("0,42", 0.0, 1.0, 0.0, &mut v) && v == 0.42, "comma decimal");
    expect!(x, parse("  0.405 b/tick", 0.36, 0.7, 0.005, &mut v) && (v - 0.405).abs() < 1e-9, "unit suffix and step");
    expect!(x, parse("0.4031", 0.36, 0.7, 0.005, &mut v) && (v - 0.405).abs() < 1e-9, "snapped to the step ({v:.4})");
    expect!(x, parse("75%", 10.0, 100.0, 1.0, &mut v) && v == 75.0, "percent");
    expect!(x, parse("1.2x", 0.8, 1.4, 0.05, &mut v) && (v - 1.2).abs() < 1e-9, "multiplier");
    expect!(x, parse("9000", 10.0, 100.0, 1.0, &mut v) && v == 100.0, "clamped to the maximum");
    expect!(x, parse("-5", 10.0, 100.0, 1.0, &mut v) && v == 10.0, "clamped to the minimum");
    expect!(x, !parse("", 0.0, 1.0, 0.0, &mut v), "empty");
    expect!(x, !parse("abc", 0.0, 1.0, 0.0, &mut v), "no number");
    expect!(x, !parse("1.2.3", 0.0, 9.0, 0.0, &mut v), "digits after the number are not a unit");
    x.finish();
}

#[test]
fn keyboard_focus_order() {
    let mut x = Expect::new("keyboard focus order");
    expect!(x, next_focus_index(-1, 5, 1) == 0, "Tab with nothing focused starts at the first control");
    expect!(x, next_focus_index(-1, 5, -1) == 4, "Shift+Tab with nothing focused starts at the last");
    expect!(x, next_focus_index(2, 5, 1) == 3 && next_focus_index(2, 5, -1) == 1, "steps");
    expect!(x, next_focus_index(4, 5, 1) == 0 && next_focus_index(0, 5, -1) == 4, "wraps both ways");
    expect!(x, next_focus_index(0, 0, 1) == -1, "nothing focusable");
    expect!(x, next_focus_index(9, 5, 1) == 0, "a stale index restarts at the edge");
    x.finish();
}

#[test]
fn uncertain_finding_language() {
    let mut x = Expect::new("uncertain finding language");
    let e = Engine::new();
    let mut session = Session::default();
    session.reset(1000.0, e.checks().len(), 0.0);
    expect!(x, category_concern(CheckCategory::Movement) == "Unusual movement", "category phrase");
    let i = session.record(b"k", b"k", b"Someone", 1000.0);
    expect!(x, concern_label(&e, session.player(i)).is_empty(), "nothing observed, nothing said");
    let Some(speed) = e.check_by_id("speed") else {
        expect!(x, false, "speed check exists");
        x.finish();
        return;
    };
    let si = speed.base.index as usize;
    {
        let r = session.player_mut(i);
        r.checks[si].evidence = 2;
        r.checks[si].model.restore(25.0);
        r.suspicion = 25.0;
    }
    let label = concern_label(&e, session.player(i));
    expect!(x, label == "Unusual movement", "Low: the kind of behavior ({label})");
    {
        let r = session.player_mut(i);
        r.checks[si].model.restore(55.0);
        r.suspicion = 55.0;
    }
    let label = concern_label(&e, session.player(i));
    expect!(x, label == "Speed", "Elevated: the check ({label})");
    x.finish();
}
fn sample(wav: &[u8], at: usize) -> i32 {
    i32::from(i16::from_le_bytes([wav[at], wav[at + 1]]))
}

#[test]
fn interface_sounds() {
    let mut x = Expect::new("interface sounds");
    for s in Sound::ALL {
        let wav = synthesize_sound(s, Pack::Soft, 1.0);
        expect!(x, wav.len() > 44 && &wav[0..4] == b"RIFF" && &wav[8..12] == b"WAVE", "a WAV file");
        let samples = (wav.len() - 44) / 2;
        expect!(x, samples < 44100 * 4 / 10, "under 400 ms ({samples} samples)");
        let mut peak = 0;
        for i in 0..samples {
            peak = peak.max(sample(&wav, 44 + i * 2).abs());
        }
        expect!(
            x,
            peak > 8000 && peak <= (32767.0f32 * 0.81f32) as i32,
            "audible beside a game, and never clipped (peak {peak})"
        );
        let first = sample(&wav, 44);
        let last = sample(&wav, wav.len() - 2);
        expect!(x, first.abs() < 200 && last.abs() < 200, "starts and ends in silence (no click)");
    }
    let quiet = synthesize_sound(Sound::Notify, Pack::Soft, 0.1);
    let mut peak = 0;
    let mut i = 44;
    while i + 1 < quiet.len() {
        peak = peak.max(sample(&quiet, i).abs());
        i += 2;
    }
    // `peak < 32767 * 0.05f`: the int converted to float.
    expect!(x, (peak as f32) < 32767.0f32 * 0.1f32, "volume scales the output ({peak})");
    x.finish();
}

fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

#[test]
fn higher_contrast() {
    let mut x = Expect::new("higher contrast");
    for base in themes() {
        let hc = with_higher_contrast(base);
        let before = (luminance(base.text_faint) - luminance(base.surface)).abs();
        let after = (luminance(hc.text_faint) - luminance(hc.surface)).abs();
        expect!(x, after > before, "{}: faint text gains contrast ({before:.3} → {after:.3})", base.name);
        expect!(
            x,
            hc.accent.r == base.accent.r && hc.verdict.g == base.verdict.g,
            "{}: identity colors unchanged",
            base.name
        );
    }
    x.finish();
}

/// Touches have one pack and alerts another, or the same.
#[test]
fn alerts_may_sound_otherwise_than_touches() {
    use vigil_app::settings::{Setting, Settings};
    use vigil_app::state::pack_for;
    let with = |touches: f64, alerts: f64| {
        let one = |key: &str, value| Setting { key: key.into(), value, ..Setting::default() };
        let s = Settings::from_list(vec![one("ui.soundPack", touches), one("ui.alertSoundPack", alerts)]);
        (pack_for(&s, Sound::Click), pack_for(&s, Sound::Notify))
    };
    assert_eq!(with(2.0, 0.0), (Pack::Wood, Pack::Wood));
    assert_eq!(with(2.0, 1.0), (Pack::Wood, Pack::Soft));
    assert_eq!(with(0.0, 7.0), (Pack::Soft, Pack::Tap));
}

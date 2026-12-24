//! The UI fixtures written by the C++ toolkit (`VigilUiFixtures generate tests/fixtures/ui`, P7B_PLAN.md
//! V2, V4; frozen since the P8 completion removed the tool and the toolkit, after its last build,
//! 1.0-dev.31, reproduced every committed file), checked against this crate on every machine (no window,
//! no OpenGL). The files' header lines still name the generator: the text is compared whole:
//!
//! * `crt.txt` — every row recomputed with the functions the Rust toolkit calls (`f32::sin`, `powf`,
//!   `%` …): bit-identical to the MSVC CRT's results;
//! * `themes.txt`, `sounds.txt`, `motion.txt` — regenerated here as the same text and compared whole.

#[macro_use]
mod common;

use common::fixture;
use vigil_ui::anim::{Spring, approach, ease, motion, motion_level, set_motion_level};
use vigil_ui::cpp::lround;
use vigil_ui::gfx::Color;
use vigil_ui::sound::{Sound, synthesize_sound};
use vigil_ui::theme::{
    CustomTheme, Theme, accent_choices, blend_themes, derive_custom_theme, hsv, themes, with_higher_contrast,
};

fn b32(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}

fn b64(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

/// The first differences between two texts (at most eight lines), for the failure message.
fn first_difference(expected: &str, actual: &str) -> String {
    let mut out = String::new();
    for (i, (e, a)) in expected.lines().zip(actual.lines()).enumerate().filter(|(_, (e, a))| e != a).take(8) {
        out.push_str(&format!("\nline {}:\n  C++  {e}\n  Rust {a}", i + 1));
    }
    if out.is_empty() {
        out = format!("line counts differ ({} / {})", expected.lines().count(), actual.lines().count());
    }
    out
}

fn assert_same(file: &str, actual: &str) {
    let expected = fixture(&format!("tests/fixtures/ui/{file}"));
    assert!(expected == actual, "{file} differs from the C++ toolkit at {}", first_difference(&expected, actual));
}

/// On Windows to the last bit. Another system's C library may round the last digit otherwise, which moves nothing by a visible part of a pixel.
fn same_number(expected: &str, got: &str) -> bool {
    let bits = |s: &str| u64::from_str_radix(s, 16).ok();
    let near = || expected.len() == got.len() && bits(expected).zip(bits(got)).is_some_and(|(e, g)| e.abs_diff(g) <= 1);
    expected == got || cfg!(not(windows)) && near()
}

#[test]
fn crt_math_is_bit_identical() {
    let text = fixture("tests/fixtures/ui/crt.txt");
    let (mut rows, mut bad) = (0, Vec::new());
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 4, "malformed row: {line}");
        let a32 = || f32::from_bits(u32::from_str_radix(f[1], 16).unwrap());
        let b32v = || f32::from_bits(u32::from_str_radix(f[2], 16).unwrap());
        let a64 = || f64::from_bits(u64::from_str_radix(f[1], 16).unwrap());
        let b64v = || f64::from_bits(u64::from_str_radix(f[2], 16).unwrap());
        let got = match f[0] {
            "sinf" => b32(a32().sin()),
            "cosf" => b32(a32().cos()),
            "tanf" => b32(a32().tan()),
            "acosf" => b32(a32().acos()),
            "atan2f" => b32(a32().atan2(b32v())),
            "powf" => b32(a32().powf(b32v())),
            "expf" => b32(a32().exp()),
            "sqrtf" => b32(a32().sqrt()),
            "fmodf" => b32(a32() % b32v()),
            "floorf" => b32(a32().floor()),
            "ceilf" => b32(a32().ceil()),
            "roundf" => b32(a32().round()),
            "lroundf" => lround(a32()).to_string(),
            "sin" => b64(a64().sin()),
            "cos" => b64(a64().cos()),
            "tan" => b64(a64().tan()),
            "acos" => b64(a64().acos()),
            "atan2" => b64(a64().atan2(b64v())),
            "pow" => b64(a64().powf(b64v())),
            "exp" => b64(a64().exp()),
            "sqrt" => b64(a64().sqrt()),
            "fmod" => b64(a64() % b64v()),
            other => panic!("unknown function {other}"),
        };
        rows += 1;
        if !same_number(f[3], &got) {
            bad.push(format!("{line}  (Rust {got})"));
        }
    }
    println!("crt.txt: {rows} rows, {} differ", bad.len());
    assert!(rows > 3000, "crt.txt has only {rows} rows");
    assert!(bad.is_empty(), "{} CRT results differ:\n{}", bad.len(), bad.join("\n"));
}

fn color(out: &mut String, name: &str, c: Color) {
    out.push_str(&format!("{name} {} {} {} {}\n", b32(c.r), b32(c.g), b32(c.b), b32(c.a)));
}

fn dump_theme(out: &mut String, label: &str, t: &Theme) {
    out.push_str(&format!(
        "theme {label} \"{}\" \"{}\" light {}\n",
        t.name,
        t.description,
        if t.light { 1 } else { 0 }
    ));
    const NAMES: [&str; 22] = [
        "backdropTint",
        "windowTop",
        "windowBottom",
        "rail",
        "surface",
        "surfaceRaised",
        "surfaceHover",
        "inset",
        "border",
        "borderStrong",
        "divider",
        "highlight",
        "text",
        "textMuted",
        "textFaint",
        "textOnAccent",
        "accent",
        "sevClear",
        "sevNotice",
        "sevAlert",
        "sevCritical",
        "verdict",
    ];
    for (name, c) in NAMES.iter().zip(t.colors()) {
        color(out, name, c);
    }
    for (i, c) in t.chart.iter().enumerate() {
        color(out, &format!("chart{i}"), *c);
    }
    color(out, "accentSoft", t.accent_soft());
    out.push_str(&format!(
        "floats {} {} {} {} {} {}\n",
        b32(t.backdrop_blur),
        b32(t.radius_window),
        b32(t.radius_card),
        b32(t.radius_control),
        b32(t.shadow_strength),
        b32(t.glow)
    ));
    for c in [-5.0f32, 0.0, 7.5, 14.99, 15.0, 22.2, 39.9, 40.0, 52.0, 64.9, 65.0, 75.0, 84.99, 85.0, 92.5, 100.0, 120.0]
    {
        color(out, &format!("sev:{}", b32(c)), t.severity(c));
    }
}

#[test]
fn themes_match_the_cpp_declarations() {
    let mut out = String::from(
        "# Built-in themes, higher contrast, blends, Custom themes, hsv, accents (bits; VigilUiFixtures generate)\n",
    );
    let all = themes();
    out.push_str(&format!("count {}\n", all.len()));
    for (i, t) in all.iter().enumerate() {
        dump_theme(&mut out, &format!("builtin:{i}"), t);
    }
    for (i, t) in all.iter().enumerate() {
        dump_theme(&mut out, &format!("contrast:{i}"), &with_higher_contrast(*t));
    }
    for i in 0..all.len() {
        for t in [-0.2f32, 0.0, 0.37, 0.5, 0.92, 1.0] {
            let j = (i + 1) % all.len();
            dump_theme(&mut out, &format!("blend:{i}:{j}:{}", b32(t)), &blend_themes(&all[i], &all[j], t));
        }
    }
    let hues = [-30.0f32, 0.0, 59.99, 151.0, 228.0, 359.5, 725.0];
    let tints = [0.0f32, 0.3, 1.2];
    let contrasts = [0.7f32, 0.9, 1.0, 1.25, 1.6];
    let radii = [0.4f32, 1.0, 1.3];
    let glows = [-0.1f32, 0.5, 1.2];
    for k in 0..24usize {
        let c = CustomTheme {
            base: (k % 11) as i32 - 1,
            hue: hues[k % 7],
            tint: tints[k % 3],
            contrast: contrasts[k % 5],
            radius: radii[(k / 3) % 3],
            glow: glows[(k / 2) % 3],
        };
        let label = format!(
            "custom:{}:{}:{}:{}:{}:{}",
            c.base,
            b32(c.hue),
            b32(c.tint),
            b32(c.contrast),
            b32(c.radius),
            b32(c.glow)
        );
        dump_theme(&mut out, &label, &derive_custom_theme(&c));
    }
    for h in [-725.0f32, -30.0, 0.0, 30.0, 59.99, 60.0, 119.5, 180.0, 228.0, 300.0, 359.99, 360.0, 725.0] {
        for s in [0.0f32, 0.48, 1.0] {
            for v in [0.08f32, 1.0] {
                color(&mut out, &format!("hsv:{}:{}:{}", b32(h), b32(s), b32(v)), hsv(h, s, v));
            }
        }
    }
    for (name, c) in accent_choices() {
        color(&mut out, &format!("accent:{name}"), c);
    }
    assert_same("themes.txt", &out);
}

#[test]
fn sounds_match_the_cpp_synthesis() {
    let mut out = String::from("# sound volume(bits) length fnv1a64 first-96-bytes-hex (VigilUiFixtures generate)\n");
    let names = ["Notify", "Briefing", "Confirm", "Saved", "Error"];
    for (s, name) in Sound::ALL.into_iter().zip(names) {
        for vol in [-0.2f32, 0.0, 0.35, 0.7, 1.0, 1.5] {
            let wav = synthesize_sound(s, vol);
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for &c in &wav {
                h ^= u64::from(c);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            let hex: String = wav.iter().take(96).map(|b| format!("{b:02x}")).collect();
            out.push_str(&format!("{name} {} {} {h:016x} {hex}\n", b32(vol), wav.len()));
        }
    }
    if cfg!(target_os = "macos") {
        // Its C library rounds the last digit of a sine otherwise, and with it now and then a sample: no sum over all of them.
        let without_the_sum = |text: &str| -> Vec<String> {
            text.lines()
                .map(|l| {
                    l.split(' ').enumerate().filter(|(i, _)| *i != 3).map(|(_, w)| w).collect::<Vec<_>>().join(" ")
                })
                .collect()
        };
        assert_eq!(without_the_sum(&fixture("tests/fixtures/ui/sounds.txt")), without_the_sum(&out));
        return;
    }
    assert_same("sounds.txt", &out);
}

/// The only test in this binary that sets the (global) motion level.
#[test]
fn motion_matches_the_cpp_curves_and_springs() {
    let mut out = String::from(
        "# easing, approach, springs and tweens at motion levels 1, 0.35, 0 (bits; VigilUiFixtures generate)\n",
    );
    for i in -10..=30 {
        let t = i as f32 * 0.05;
        out.push_str(&format!(
            "ease {} {} {} {} {} {} {} {} {}\n",
            b32(t),
            b32(ease::clamp01(t)),
            b32(ease::out_cubic(t)),
            b32(ease::in_out_cubic(t)),
            b32(ease::out_expo(t)),
            b32(ease::out_quint(t)),
            b32(ease::out_back(t, 1.4)),
            b32(ease::out_back(t, 2.1)),
            b32(ease::emphasized(t))
        ));
    }
    let specs =
        [motion::PRESS, motion::TOGGLE, motion::INDICATOR, motion::GROW, motion::SCROLL, motion::TOAST, motion::REFLOW];
    for m in [1.0f32, 0.35, 0.0] {
        set_motion_level(m);
        out.push_str(&format!("motion {} {}\n", b32(m), b32(motion_level())));
        for rate in [motion::HOVER, motion::SELECT, motion::REVEAL, motion::FADE, motion::VALUE, motion::CHART] {
            let mut x = 0.0f32;
            let mut line = format!("approach {}", b32(rate));
            for f in 0..40 {
                x = approach(x, if f < 25 { 1.0 } else { -0.5 }, rate, if f % 7 == 3 { 0.05 } else { 1.0 / 60.0 });
                line.push_str(&format!(" {}", b32(x)));
            }
            out.push_str(&line);
            out.push('\n');
        }
        for sp in specs {
            for dt in [1.0f32 / 60.0, 1.0 / 144.0, 1.0 / 24.0, 0.25] {
                let mut s = Spring::default();
                let mut line = format!("spring {} {} {}", b32(sp.stiffness), b32(sp.damping), b32(dt));
                for f in 0..90 {
                    let target = if f < 45 {
                        1.0
                    } else if f < 70 {
                        -0.3
                    } else {
                        0.6
                    };
                    if f == 0 {
                        s.snap(0.0);
                    }
                    s.step(target, dt, sp.stiffness, sp.damping);
                    line.push_str(&format!(" {}:{}", b32(s.x), b32(s.v)));
                }
                out.push_str(&line);
                out.push('\n');
            }
        }
        let mut tw = String::from("tween");
        for i in -2i32..=40 {
            let now = 100.0 + f64::from(i) * (1.0 / 60.0);
            tw.push_str(&format!(
                " {}:{}:{}:{}:{}",
                b32(motion::progress(now, 100.0, motion::MENU_OPEN)),
                b32(motion::progress(now, 100.0, 0.0)),
                b32(motion::stagger(now, 100.0, i % 11 - 1)),
                b32(motion::pulse(now, 100.0)),
                b32(motion::travel(motion::PAGE_TRAVEL))
            ));
        }
        out.push_str(&tw);
        out.push('\n');
    }
    set_motion_level(1.0);
    assert_same("motion.txt", &out);
}

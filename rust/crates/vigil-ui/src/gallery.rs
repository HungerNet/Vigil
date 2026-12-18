//! The gallery's scene language (P7B_PLAN.md §3.2): one text description of frames, input and toolkit
//! calls that both harnesses interpret — `VigilPreview --gallery` with the C++ toolkit
//! (`tools/preview/gallery.cpp`, the twin of this file until P7C-1 removed it; its captures are frozen in tests/fixtures/ui-reference/gallery.json) and `vigil-preview --gallery` with this crate —
//! so a scene drives both toolkits identically and their pixels can be compared byte for byte.
//!
//! A scene is lines of whitespace-separated tokens; `#` starts a comment; strings are quoted (`\"`,
//! `\\`, `\n`, `\xHH`). Header lines: `size W H` (the canvas in dp; required), `frames N` (default 30),
//! `start S` (seconds, default 1), `step S` (seconds per frame, default 1/60), `motion M` (default 1),
//! `focusring` (the focus ring always shown), `capture F` (capture after frame F; default the last).
//! `at F <event>` applies an event before frame F: `mouse X Y`, `press`, `release`, `rpress`,
//! `wheel D`, `key VK [ctrl] [shift]`, `char CODE`, `tab`, `backtab`, `theme N`, `motion M`.
//! Every other line is a call, run on every frame in order; its arguments follow [`SIGNATURES`]:
//! `f` float (read as a double, then a float; numbers are `[-]digits[.digits]` within ±100000), `d` double, `i` integer, `b` 0/1, `C` color (a theme
//! role such as `accent`, `chart3`, `sev:72`, or `rgb:rrggbb[aa]`, optionally `@alpha`), `S` string,
//! `I` an id (any token, hashed), `N` an icon name, `n` an icon name or `-`, `T` a text style name,
//! `A` `left|center|right`, `K` a button kind, `L` a string of `|`-separated options, `P` the rest of
//! the line as x y pairs. Controls keep their value across frames under their id, as a page would.

use crate::font::{Align, TextStyle, type_};
use crate::gfx::{Color, Point, Rect, pt};
use crate::icons::{Icon, draw_icon, draw_logo};
use crate::theme::Theme;
use crate::widgets::{self as w, ButtonKind, Id, Key, Ui, hash_id};
use std::collections::HashMap;

/// Every call and its argument types (the C++ interpreter has the same table).
pub const SIGNATURES: &[(&str, &str)] = &[
    ("rect", "ffffC"),
    ("round", "fffffC"),
    ("vgrad", "fffffCC"),
    ("hgrad", "fffffCC"),
    ("stroke", "ffffffC"),
    ("shadow", "ffffffCff"),
    ("circle", "fffC"),
    ("ring", "ffffC"),
    ("arc", "ffffffCb"),
    ("line", "fffffCb"),
    ("polyline", "fCbP"),
    ("polygon", "CP"),
    ("area", "fCCP"),
    ("diamond", "fffC"),
    ("clip", "ffff"),
    ("unclip", ""),
    ("alpha", "f"),
    ("unalpha", ""),
    ("offset", "ff"),
    ("unoffset", ""),
    ("backdrop", "ffC"),
    ("image", "ffffffffC"),
    ("disc", "fffffffC"),
    ("text", "TffAfCS"),
    ("wrapped", "TffffiCS"),
    ("measure", "TffCS"),
    ("icon", "NfffCf"),
    ("icons", "ffffiCf"),
    ("logo", "fffCC"),
    ("card", "ffffbf"),
    ("divider", "fff"),
    ("header", "ffSS"),
    ("chip", "ffffCbS"),
    ("keycap", "ffffS"),
    ("statusdot", "ffCb"),
    ("confidence", "Ifffffb"),
    ("meter", "fffffC"),
    ("empty", "ffffNSS"),
    ("button", "IffffKnS"),
    ("iconbutton", "IffffNbS"),
    ("toggle", "Iffffb"),
    ("slider", "Iffffdddddb"),
    ("segmented", "IffffiL"),
    ("tabs", "IffiL"),
    ("dropdown", "IffffiL"),
    ("textfield", "IffffNbiSS"),
    ("keybind", "Iffffi"),
    ("info", "IffS"),
    ("numberbox", "IIffffddddSb"),
    ("tooltip", "IffffS"),
    ("scroll", "Iffff"),
    ("endscroll", "Ifffff"),
];

/// A color as a scene writes it, resolved against the theme on screen each frame.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorSpec {
    Role(String, Option<f32>),
    Severity(f32, Option<f32>),
    Hex(Color, Option<f32>),
}

const ROLES: &[&str] = &[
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
    "accentSoft",
    "sevClear",
    "sevNotice",
    "sevAlert",
    "sevCritical",
    "verdict",
    "chart0",
    "chart1",
    "chart2",
    "chart3",
    "chart4",
    "chart5",
];

fn role(t: &Theme, name: &str) -> Color {
    match name {
        "backdropTint" => t.backdrop_tint,
        "windowTop" => t.window_top,
        "windowBottom" => t.window_bottom,
        "rail" => t.rail,
        "surface" => t.surface,
        "surfaceRaised" => t.surface_raised,
        "surfaceHover" => t.surface_hover,
        "inset" => t.inset,
        "border" => t.border,
        "borderStrong" => t.border_strong,
        "divider" => t.divider,
        "highlight" => t.highlight,
        "text" => t.text,
        "textMuted" => t.text_muted,
        "textFaint" => t.text_faint,
        "textOnAccent" => t.text_on_accent,
        "accent" => t.accent,
        "accentSoft" => t.accent_soft(),
        "sevClear" => t.sev_clear,
        "sevNotice" => t.sev_notice,
        "sevAlert" => t.sev_alert,
        "sevCritical" => t.sev_critical,
        "verdict" => t.verdict,
        "chart0" => t.chart[0],
        "chart1" => t.chart[1],
        "chart2" => t.chart[2],
        "chart3" => t.chart[3],
        "chart4" => t.chart[4],
        _ => t.chart[5],
    }
}

impl ColorSpec {
    fn resolve(&self, t: &Theme) -> Color {
        let (c, a) = match self {
            ColorSpec::Role(n, a) => (role(t, n), *a),
            ColorSpec::Severity(v, a) => (t.severity(*v), *a),
            ColorSpec::Hex(c, a) => (*c, *a),
        };
        match a {
            Some(a) => c.alpha(a),
            None => c,
        }
    }
}

#[derive(Clone, Debug)]
enum Val {
    F(f32),
    D(f64),
    I(i32),
    B(bool),
    C(ColorSpec),
    S(String),
    Id(Id),
    Icon(Option<Icon>),
    Style(TextStyle),
    Align(Align),
    Kind(ButtonKind),
    List(Vec<String>),
    Points(Vec<Point>),
}

#[derive(Clone, Debug)]
enum Event {
    Mouse(f32, f32),
    Press,
    Release,
    RPress,
    Wheel(f32),
    Key(i32, bool, bool),
    Char(u32),
    Tab,
    BackTab,
    Theme(i32),
    Motion(f32),
}

#[derive(Clone, Debug)]
struct Call {
    name: &'static str,
    args: Vec<Val>,
}

/// A parsed scene.
#[derive(Clone, Debug)]
pub struct Scene {
    pub w: i32,
    pub h: i32,
    pub frames: i32,
    pub start: f64,
    pub step: f64,
    pub motion: f32,
    pub focus_ring: bool,
    pub captures: Vec<i32>,
    events: Vec<(i32, Event)>,
    calls: Vec<Call>,
}

/// The tokens of one line (quoted strings unescaped); Err on an unterminated string or a bad escape.
fn tokenize(line: &str) -> Result<Vec<(String, bool)>, String> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
            continue;
        }
        if c == b'#' {
            break;
        }
        if c == b'"' {
            let mut s: Vec<u8> = Vec::new();
            i += 1;
            loop {
                if i >= b.len() {
                    return Err("unterminated string".into());
                }
                let d = b[i];
                if d == b'"' {
                    i += 1;
                    break;
                }
                if d == b'\\' {
                    let e = *b.get(i + 1).ok_or("bad escape")?;
                    match e {
                        b'"' | b'\\' => {
                            s.push(e);
                            i += 2;
                        }
                        b'n' => {
                            s.push(b'\n');
                            i += 2;
                        }
                        b'x' => {
                            let hex = line.get(i + 2..i + 4).ok_or("bad escape")?;
                            s.push(u8::from_str_radix(hex, 16).map_err(|_| "bad escape")?);
                            i += 4;
                        }
                        _ => return Err("bad escape".into()),
                    }
                    continue;
                }
                s.push(d);
                i += 1;
            }
            out.push((String::from_utf8(s).map_err(|_| "a string is not UTF-8")?, true));
            continue;
        }
        let start = i;
        while i < b.len() && b[i] != b' ' && b[i] != b'\t' && b[i] != b'\r' {
            i += 1;
        }
        out.push((line[start..i].to_string(), false));
    }
    Ok(out)
}

/// A decimal number: `[-]digits[.digits]` (both interpreters accept exactly this).
fn number(t: &str) -> Result<f64, String> {
    let body = t.strip_prefix('-').unwrap_or(t);
    let mut parts = body.splitn(2, '.');
    let ip = parts.next().unwrap_or("");
    let fp = parts.next();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(ip) || fp.is_some_and(|f| !digits(f)) || t.len() > 32 {
        return Err(format!("not a number: {t}"));
    }
    let v = t.parse::<f64>().map_err(|_| format!("not a number: {t}"))?;
    // Bounded, so every derived count and cast stays in range (the C++ interpreter has the same bound).
    if v.abs() > 100_000.0 {
        return Err(format!("not a number: {t}"));
    }
    Ok(v)
}

fn integer(t: &str) -> Result<i32, String> {
    let body = t.strip_prefix('-').unwrap_or(t);
    if body.is_empty() || body.len() > 9 || !body.bytes().all(|c| c.is_ascii_digit()) {
        return Err(format!("not an integer: {t}"));
    }
    t.parse::<i32>().map_err(|_| format!("not an integer: {t}"))
}

fn color(t: &str) -> Result<ColorSpec, String> {
    let (base, alpha) = match t.split_once('@') {
        Some((b, a)) => (b, Some(number(a)? as f32)),
        None => (t, None),
    };
    if let Some(h) = base.strip_prefix("rgb:") {
        if !(h.len() == 6 || h.len() == 8) || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("bad color: {t}"));
        }
        let v = u32::from_str_radix(h, 16).map_err(|_| format!("bad color: {t}"))?;
        let c = if h.len() == 6 { Color::hex(v, 1.0) } else { Color::hex(v >> 8, (v & 0xFF) as f32 / 255.0) };
        return Ok(ColorSpec::Hex(c, alpha));
    }
    if let Some(v) = base.strip_prefix("sev:") {
        return Ok(ColorSpec::Severity(number(v)? as f32, alpha));
    }
    if ROLES.contains(&base) {
        return Ok(ColorSpec::Role(base.to_string(), alpha));
    }
    Err(format!("unknown color: {t}"))
}

fn arg(kind: u8, tok: &(String, bool)) -> Result<Val, String> {
    let t = tok.0.as_str();
    let quoted = tok.1;
    let need_word = || if quoted { Err(format!("unexpected string \"{t}\"")) } else { Ok(()) };
    Ok(match kind {
        b'f' => {
            need_word()?;
            Val::F(number(t)? as f32)
        }
        b'd' => {
            need_word()?;
            Val::D(number(t)?)
        }
        b'i' => {
            need_word()?;
            Val::I(integer(t)?)
        }
        b'b' => {
            need_word()?;
            match t {
                "0" => Val::B(false),
                "1" => Val::B(true),
                _ => return Err(format!("not 0/1: {t}")),
            }
        }
        b'C' => {
            need_word()?;
            Val::C(color(t)?)
        }
        b'S' => {
            if !quoted {
                return Err(format!("expected a string, got {t}"));
            }
            Val::S(t.to_string())
        }
        b'I' => Val::Id(hash_id(t)),
        b'N' => Val::Icon(Some(Icon::by_name(t).ok_or(format!("unknown icon: {t}"))?)),
        b'n' => Val::Icon(if t == "-" { None } else { Some(Icon::by_name(t).ok_or(format!("unknown icon: {t}"))?) }),
        b'T' => Val::Style(type_::by_name(t).ok_or(format!("unknown style: {t}"))?),
        b'A' => Val::Align(match t {
            "left" => Align::Left,
            "center" => Align::Center,
            "right" => Align::Right,
            _ => return Err(format!("unknown alignment: {t}")),
        }),
        b'K' => Val::Kind(match t {
            "Primary" => ButtonKind::Primary,
            "Secondary" => ButtonKind::Secondary,
            "Ghost" => ButtonKind::Ghost,
            "Danger" => ButtonKind::Danger,
            _ => return Err(format!("unknown button kind: {t}")),
        }),
        b'L' => {
            if !quoted {
                return Err(format!("expected a string, got {t}"));
            }
            Val::List(t.split('|').map(str::to_string).collect())
        }
        _ => return Err("bad signature".into()),
    })
}

const MAX_SIZE: i32 = 4096;
const MAX_FRAMES: i32 = 2000;
/// Ear clipping is cubic in the worst case: a polygon is at most 256 points (both interpreters).
const MAX_POINTS: usize = 256;

impl Scene {
    /// Parses a scene; Err names the line and what is wrong (never a panic).
    pub fn parse(text: &str) -> Result<Scene, String> {
        let mut s = Scene {
            w: 0,
            h: 0,
            frames: 30,
            start: 1.0,
            step: 1.0 / 60.0,
            motion: 1.0,
            focus_ring: false,
            captures: Vec::new(),
            events: Vec::new(),
            calls: Vec::new(),
        };
        for (n, line) in text.split('\n').enumerate() {
            let fail = |e: String| format!("line {}: {e}", n + 1);
            let toks = tokenize(line).map_err(fail)?;
            if toks.is_empty() {
                continue;
            }
            if toks[0].1 {
                return Err(fail("a line starts with a string".into()));
            }
            let word = |k: usize| toks.get(k).map(|t| t.0.as_str()).ok_or_else(|| fail("missing argument".into()));
            let count =
                |c: usize| if toks.len() == c { Ok(()) } else { Err(fail(format!("expected {} arguments", c - 1))) };
            match toks[0].0.as_str() {
                "size" => {
                    count(3)?;
                    s.w = integer(word(1)?).map_err(fail)?;
                    s.h = integer(word(2)?).map_err(fail)?;
                    if s.w < 1 || s.h < 1 || s.w > MAX_SIZE || s.h > MAX_SIZE {
                        return Err(fail("size out of range".into()));
                    }
                }
                "frames" => {
                    count(2)?;
                    s.frames = integer(word(1)?).map_err(fail)?;
                    if s.frames < 1 || s.frames > MAX_FRAMES {
                        return Err(fail("frames out of range".into()));
                    }
                }
                "start" => {
                    count(2)?;
                    s.start = number(word(1)?).map_err(fail)?;
                }
                "step" => {
                    count(2)?;
                    s.step = number(word(1)?).map_err(fail)?;
                }
                "motion" => {
                    count(2)?;
                    s.motion = number(word(1)?).map_err(fail)? as f32;
                }
                "focusring" => {
                    count(1)?;
                    s.focus_ring = true;
                }
                "capture" => {
                    count(2)?;
                    s.captures.push(integer(word(1)?).map_err(fail)?);
                }
                "at" => {
                    let f = integer(word(1)?).map_err(fail)?;
                    let e = match word(2)? {
                        "mouse" => {
                            count(5)?;
                            Event::Mouse(number(word(3)?).map_err(fail)? as f32, number(word(4)?).map_err(fail)? as f32)
                        }
                        "press" => Event::Press,
                        "release" => Event::Release,
                        "rpress" => Event::RPress,
                        "wheel" => {
                            count(4)?;
                            Event::Wheel(number(word(3)?).map_err(fail)? as f32)
                        }
                        "key" => {
                            let vk = integer(word(3)?).map_err(fail)?;
                            let rest: Vec<&str> = toks[4..].iter().map(|t| t.0.as_str()).collect();
                            if rest.iter().any(|r| *r != "ctrl" && *r != "shift") {
                                return Err(fail("key modifiers are ctrl and shift".into()));
                            }
                            Event::Key(vk, rest.contains(&"ctrl"), rest.contains(&"shift"))
                        }
                        "char" => {
                            count(4)?;
                            Event::Char(integer(word(3)?).map_err(fail)? as u32)
                        }
                        "tab" => Event::Tab,
                        "backtab" => Event::BackTab,
                        "theme" => {
                            count(4)?;
                            Event::Theme(integer(word(3)?).map_err(fail)?)
                        }
                        "motion" => {
                            count(4)?;
                            Event::Motion(number(word(3)?).map_err(fail)? as f32)
                        }
                        other => return Err(fail(format!("unknown event {other}"))),
                    };
                    s.events.push((f, e));
                }
                name => {
                    let &(name, sig) = SIGNATURES
                        .iter()
                        .find(|(n, _)| *n == name)
                        .ok_or_else(|| fail(format!("unknown call {name}")))?;
                    let mut args = Vec::new();
                    let mut k = 1;
                    for &kind in sig.as_bytes() {
                        if kind == b'P' {
                            let rest = &toks[k..];
                            if rest.is_empty() || rest.len() % 2 != 0 || rest.len() / 2 > MAX_POINTS {
                                return Err(fail("expected x y pairs".into()));
                            }
                            let mut pts = Vec::new();
                            for p in rest.chunks(2) {
                                let x = match arg(b'f', &p[0]).map_err(fail)? {
                                    Val::F(v) => v,
                                    _ => unreachable!(),
                                };
                                let y = match arg(b'f', &p[1]).map_err(fail)? {
                                    Val::F(v) => v,
                                    _ => unreachable!(),
                                };
                                pts.push(pt(x, y));
                            }
                            args.push(Val::Points(pts));
                            k = toks.len();
                            break;
                        }
                        let tok = toks.get(k).ok_or_else(|| fail(format!("{name}: missing argument")))?;
                        args.push(arg(kind, tok).map_err(fail)?);
                        k += 1;
                    }
                    if k != toks.len() {
                        return Err(fail(format!("{name}: too many arguments")));
                    }
                    s.calls.push(Call { name, args });
                }
            }
        }
        if s.w == 0 {
            return Err("no size line".into());
        }
        if s.captures.is_empty() {
            s.captures.push(s.frames - 1);
        }
        if s.captures.iter().any(|&c| c < 0 || c >= s.frames) {
            return Err("a capture is outside the frames".into());
        }
        Ok(s)
    }
}

/// The 8×8 RGBA test image `image` and `disc` draw (both harnesses make the same one).
pub fn test_texture_pixels() -> Vec<u8> {
    let mut p = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8u8 {
        for x in 0..8u8 {
            p.extend_from_slice(&[x * 32, y * 32, if (x ^ y) & 1 != 0 { 255 } else { 0 }, 255]);
        }
    }
    p
}

/// The controls' values, kept across frames under their ids.
#[derive(Debug, Default)]
struct State {
    bools: HashMap<Id, bool>,
    doubles: HashMap<Id, f64>,
    ints: HashMap<Id, i32>,
    strings: HashMap<Id, String>,
}

/// Runs a scene's frames on `ui` and hands each captured frame to `capture` (after `ui.end_frame`
/// and the renderer's `end`). `frame_begin(ui)` prepares the target (clear) before each frame.
pub fn run(
    scene: &Scene,
    ui: &mut Ui,
    scale: f64,
    texture: u32,
    mut frame_begin: impl FnMut(&mut Ui),
    mut capture: impl FnMut(i32, &mut Ui),
) {
    let pw = (f64::from(scene.w) * scale).round() as i32;
    let ph = (f64::from(scene.h) * scale).round() as i32;
    crate::anim::set_motion_level(scene.motion);
    ui.focus_ring_always = scene.focus_ring;
    let mut st = State::default();
    for f in 0..scene.frames {
        for (at, e) in &scene.events {
            if *at != f {
                continue;
            }
            match e {
                Event::Mouse(x, y) => {
                    ui.input.mx = *x;
                    ui.input.my = *y;
                }
                Event::Press => {
                    ui.input.down[0] = true;
                    ui.input.pressed[0] = true;
                }
                Event::Release => {
                    ui.input.down[0] = false;
                    ui.input.released[0] = true;
                }
                Event::RPress => ui.input.pressed[1] = true,
                Event::Wheel(d) => ui.input.wheel += *d,
                Event::Key(vk, ctrl, shift) => {
                    ui.input.keys.push(Key { vk: *vk, down: true, ctrl: *ctrl, shift: *shift })
                }
                Event::Char(c) => ui.input.chars.push(*c),
                Event::Tab => {
                    ui.move_focus(1);
                }
                Event::BackTab => {
                    ui.move_focus(-1);
                }
                Event::Theme(n) => crate::theme::set_theme(*n, 0, &crate::theme::CustomTheme::default(), false),
                Event::Motion(m) => crate::anim::set_motion_level(*m),
            }
        }
        let now = scene.start + f64::from(f) * scene.step;
        frame_begin(ui);
        crate::theme::tick_theme(now, crate::anim::motion_level());
        ui.fonts.set_scale(scale as f32);
        ui.r.begin(pw, ph, scale as f32, false);
        ui.begin_frame(now);
        for c in &scene.calls {
            call(ui, &mut st, c, texture);
        }
        ui.end_frame();
        ui.r.end();
        ui.fonts.collect();
        if scene.captures.contains(&f) {
            capture(f, ui);
        }
    }
}

fn call(ui: &mut Ui, st: &mut State, c: &Call, texture: u32) {
    let a = &c.args;
    let t = ui.th();
    let f = |i: usize| match a[i] {
        Val::F(v) => v,
        _ => 0.0,
    };
    let d = |i: usize| match a[i] {
        Val::D(v) => v,
        _ => 0.0,
    };
    let int = |i: usize| match a[i] {
        Val::I(v) => v,
        _ => 0,
    };
    let b = |i: usize| matches!(a[i], Val::B(true));
    let col = |i: usize| match &a[i] {
        Val::C(c) => c.resolve(&t),
        _ => Color::black(),
    };
    let s = |i: usize| match &a[i] {
        Val::S(v) => v.clone(),
        _ => String::new(),
    };
    let id = |i: usize| match a[i] {
        Val::Id(v) => v,
        _ => 0,
    };
    let icon = |i: usize| match a[i] {
        Val::Icon(v) => v,
        _ => None,
    };
    let style = |i: usize| match a[i] {
        Val::Style(v) => v,
        _ => type_::BODY,
    };
    let list = |i: usize| match &a[i] {
        Val::List(v) => v.clone(),
        _ => Vec::new(),
    };
    let points = |i: usize| match &a[i] {
        Val::Points(v) => v.clone(),
        _ => Vec::new(),
    };
    let rect = |i: usize| Rect::new(f(i), f(i + 1), f(i + 2), f(i + 3));
    match c.name {
        "rect" => ui.r.rect(rect(0), col(4)),
        "round" => ui.r.round_rect(rect(0), f(4), col(5)),
        "vgrad" => ui.r.round_rect_gradient(rect(0), f(4), col(5), col(6)),
        "hgrad" => ui.r.round_rect_hgradient(rect(0), f(4), col(5), col(6)),
        "stroke" => ui.r.round_rect_stroke(rect(0), f(4), f(5), col(6)),
        "shadow" => ui.r.shadow(rect(0), f(4), f(5), col(6), f(7), f(8)),
        "circle" => ui.r.circle(f(0), f(1), f(2), col(3)),
        "ring" => ui.r.ring(f(0), f(1), f(2), f(3), col(4)),
        "arc" => ui.r.arc(f(0), f(1), f(2), f(3), f(4), f(5), col(6), b(7)),
        "line" => ui.r.line(f(0), f(1), f(2), f(3), f(4), col(5), b(6)),
        "polyline" => ui.r.polyline(&points(3), f(0), col(1), b(2)),
        "polygon" => ui.r.polygon(&points(1), col(0)),
        "area" => ui.r.area_under(&points(3), f(0), col(1), col(2)),
        "diamond" => ui.r.diamond(f(0), f(1), f(2), col(3)),
        "clip" => ui.r.push_clip(rect(0)),
        "unclip" => ui.r.pop_clip(),
        "alpha" => ui.r.push_alpha(f(0)),
        "unalpha" => ui.r.pop_alpha(),
        "offset" => ui.r.push_offset(f(0), f(1)),
        "unoffset" => ui.r.pop_offset(),
        "backdrop" => ui.r.backdrop(f(0), f(1), col(2)),
        "image" => ui.r.image(texture, rect(0), f(4), f(5), f(6), f(7), col(8)),
        "disc" => ui.r.image_disc(texture, f(0), f(1), f(2), f(3), f(4), f(5), f(6), col(7)),
        "text" => {
            let al = match a[3] {
                Val::Align(v) => v,
                _ => Align::Left,
            };
            ui.text(&style(0), f(1), f(2), &s(6), col(5), al, f(4));
        }
        "wrapped" => {
            ui.fonts.draw_wrapped(&mut ui.r, &style(0), f(1), f(2), f(3), &s(7), col(6), f(4), int(5));
        }
        "measure" => {
            let sty = style(0);
            let text = s(4);
            ui.text(&sty, f(1), f(2), &text, col(3), Align::Left, 0.0);
            let wdt = ui.fonts.width(&sty, &text);
            let lh = ui.fonts.line_height(&sty);
            ui.r.rect(Rect::new(f(1), f(2) + lh, wdt, 1.0), col(3));
        }
        "icon" => {
            if let Some(ic) = icon(0) {
                draw_icon(&mut ui.r, ic, f(1), f(2), f(3), col(4), f(5));
            }
        }
        "icons" => {
            let cols = int(4).max(1) as usize;
            for (i, &ic) in Icon::ALL.iter().enumerate() {
                let x = f(0) + (i % cols) as f32 * (f(2) + f(3));
                let y = f(1) + (i / cols) as f32 * (f(2) + f(3));
                draw_icon(&mut ui.r, ic, x, y, f(2), col(5), f(6));
            }
        }
        "logo" => draw_logo(&mut ui.r, f(0), f(1), f(2), col(3), col(4)),
        "card" => w::card(ui, rect(0), b(4), f(5)),
        "divider" => w::divider(ui, f(0), f(1), f(2)),
        "header" => w::section_header(ui, f(0), f(1), &s(2), &s(3)),
        "chip" => w::chip(ui, rect(0), &s(6), col(4), b(5)),
        "keycap" => w::keycap(ui, rect(0), &s(4)),
        "statusdot" => w::status_dot(ui, f(0), f(1), col(2), b(3)),
        "confidence" => w::confidence_ring(ui, id(0), f(1), f(2), f(3), f(4), f(5), b(6)),
        "meter" => w::meter(ui, rect(0), f(4), col(5)),
        "empty" => {
            if let Some(ic) = icon(4) {
                w::empty_state(ui, rect(0), ic, &s(5), &s(6));
            }
        }
        "button" => {
            let kind = match a[5] {
                Val::Kind(k) => k,
                _ => ButtonKind::Secondary,
            };
            w::button(ui, id(0), rect(1), &s(7), kind, icon(6));
        }
        "iconbutton" => {
            if let Some(ic) = icon(5) {
                w::icon_button(ui, id(0), rect(1), ic, &s(7), b(6));
            }
        }
        "toggle" => {
            let k = id(0);
            let on = *st.bools.entry(k).or_insert(b(5));
            if w::toggle(ui, k, rect(1), on) {
                st.bools.insert(k, !on);
            }
        }
        "slider" => {
            let k = id(0);
            let mut v = *st.doubles.entry(k).or_insert(d(5));
            w::slider(ui, k, rect(1), &mut v, d(6), d(7), d(8), d(9), b(10));
            st.doubles.insert(k, v);
        }
        "segmented" => {
            let k = id(0);
            let mut v = *st.ints.entry(k).or_insert(int(5));
            w::segmented(ui, k, rect(1), &list(6), &mut v);
            st.ints.insert(k, v);
        }
        "tabs" => {
            let k = id(0);
            let mut v = *st.ints.entry(k).or_insert(int(3));
            w::tabs(ui, k, f(1), f(2), &list(4), &mut v);
            st.ints.insert(k, v);
        }
        "dropdown" => {
            let k = id(0);
            let mut v = *st.ints.entry(k).or_insert(int(5));
            w::dropdown(ui, k, rect(1), &list(6), &mut v);
            st.ints.insert(k, v);
        }
        "textfield" => {
            let k = id(0);
            let mut v = st.strings.entry(k).or_insert_with(|| s(9)).clone();
            if let Some(ic) = icon(5) {
                w::text_field(ui, k, rect(1), &mut v, &s(8), ic, b(6), int(7).max(0) as usize);
            }
            st.strings.insert(k, v);
        }
        "keybind" => {
            let k = id(0);
            let mut v = *st.ints.entry(k).or_insert(int(5));
            w::keybind(ui, k, rect(1), &mut v);
            st.ints.insert(k, v);
        }
        "info" => w::info_icon(ui, id(0), f(1), f(2), s(3)),
        "numberbox" => {
            let k = id(0);
            let mut v = *st.doubles.entry(k).or_insert(d(6));
            w::number_box(ui, k, id(1), rect(2), &mut v, d(7), d(8), d(9), &s(10), b(11));
            st.doubles.insert(k, v);
        }
        "tooltip" => ui.tooltip(id(0), &rect(1), s(5)),
        "scroll" => {
            let off = w::begin_scroll(ui, id(0), rect(1));
            ui.r.push_offset(0.0, off);
        }
        "endscroll" => {
            ui.r.pop_offset();
            w::end_scroll(ui, id(0), rect(1), f(5));
        }
        _ => {}
    }
}

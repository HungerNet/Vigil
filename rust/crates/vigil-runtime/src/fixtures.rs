//! The runtime's frozen fixtures recorded from C++ in Stage 1 (P9_PLAN.md §4.5), read by
//! `vigil-runtime-harness text` and `config-scripts`: `tests/fixtures/runtime/text.txt` (V10: the pure text
//! helpers, inputs and outputs) and `config-scripts.txt` (V12: the registry's `config.json` after each script).
//! Both were written by `tests/runtime/runtime_text.cpp`, whose corpus and scripts this module mirrors.
//! `log.txt` (V12, `vigil-runtime-harness log`) holds the C++ log writer's lines, with the writes to repeat.

use crate::host_parity::unhex;
use crate::registry::{SettingRange, Settings};
use std::path::Path;

pub fn hex_text(s: &[u8]) -> String {
    if s.is_empty() {
        return "=".into();
    }
    s.iter().map(|b| format!("{b:02x}")).collect()
}

/// The digits of a line's time stamp (its first `stamp` bytes) as 0.
fn masked(line: &[u8], stamp: usize) -> Vec<u8> {
    line.iter().enumerate().map(|(i, &c)| if i < stamp && c.is_ascii_digit() { b'0' } else { c }).collect()
}

/// `log.txt` recomputed: its writes repeated through this runtime's log (`crate::log`) in `work`, then every
/// line of every file and in memory. The log is the process's: called once per process.
pub fn log_lines(fixture: &str, work: &Path) -> Result<String, String> {
    use std::fmt::Write;
    let io = |e: std::io::Error| e.to_string();
    let _ = std::fs::remove_dir_all(work);
    crate::log::init(work);
    let mut out = String::new();
    let mut channels: Vec<&str> = Vec::new();
    for line in fixture.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        match (w[0], w.len()) {
            ("#", _) => {}
            ("fill", 3) => {
                let n = w[2].parse::<usize>().map_err(|e| e.to_string())?;
                std::fs::write(work.join(format!("{}.log", w[1])), vec![b'x'; n]).map_err(io)?;
            }
            ("write", 3) => crate::log::write(w[1].as_bytes(), &unhex(w[2])?),
            ("file" | "old" | "recent", _) => {
                if w[0] == "file" && channels.last() != Some(&w[1]) {
                    channels.push(w[1]);
                }
                continue; // the outputs, recomputed below
            }
            _ => return Err(format!("bad line {line:?}")),
        }
        let _ = writeln!(out, "{line}");
    }
    for channel in channels {
        let text = std::fs::read(work.join(format!("{channel}.log"))).map_err(io)?;
        for line in text.split_inclusive(|&c| c == b'\n') {
            let _ = writeln!(out, "file {channel} {}", hex_text(&masked(line, 19)));
        }
    }
    let old = std::fs::metadata(work.join("big.log.old")).map_err(io)?.len();
    let _ = writeln!(out, "old big {old}");
    for line in crate::log::recent(1000) {
        let _ = writeln!(out, "recent {}", hex_text(&masked(&line, 8)));
    }
    crate::log::init(Path::new(""));
    let _ = std::fs::remove_dir_all(work);
    Ok(out)
}

/// One line of `runtime_text`'s output, recomputed by this runtime from its inputs; None for a comment.
pub fn text_line(line: &str) -> Result<Option<String>, String> {
    use crate::game::chat_language::{tier_glyph, tier_of};
    use crate::game::context::ContextDetector;
    use crate::game::minecraft_util as mu;
    if line.starts_with('#') || line.is_empty() {
        return Ok(None);
    }
    let w: Vec<&str> = line.split(' ').collect();
    let bad = || format!("bad line {:?}", line.chars().take(60).collect::<String>());
    let out = match (w[0], w.len()) {
        ("s", 8) => {
            let s = unhex(w[1])?;
            let rgb = mu::team_color_name_to_rgb(std::str::from_utf8(&s).unwrap_or(""));
            format!(
                "s {} {} {} {} {} {} {}",
                w[1],
                hex_text(mu::trim(&s)),
                mu::is_valid_ign(&s) as i32,
                hex_text(&mu::lower_ascii(&s)),
                hex_text(&mu::strip_minecraft_formatting(&s)),
                rgb,
                mu::host_ends_with_hypixel_net(&s) as i32
            )
        }
        ("rgb", 3) => {
            let rgb: i32 = w[1].parse().map_err(|_| bad())?;
            format!("rgb {rgb} {}", hex_text(mu::team_rgb_to_color_name(rgb).as_bytes()))
        }
        ("tier", 4) => {
            let c = f32::from_bits(u32::from_str_radix(w[1], 16).map_err(|_| bad())?);
            let t = tier_of(c);
            format!("tier {} {} {}", w[1], t as i32, hex_text(tier_glyph(t).as_bytes()))
        }
        ("ctx", 5) => {
            let (title, lines) = (unhex(w[1])?, unhex(w[2])?);
            let mut detail = Vec::new();
            let ctx = ContextDetector::classify(&title, &lines, &mut detail);
            format!("ctx {} {} {} {}", w[1], w[2], ctx as u8, hex_text(&detail))
        }
        _ => return Err(bad()),
    };
    Ok(Some(out))
}

/// `declare`: one registry of every kind of setting (runtime_text.cpp).
fn declare(s: &mut Settings) {
    s.add_bool("a.bool", "A", true, "t");
    s.add_int("a.int", "I", 5, SettingRange { min: 1.0, max: 10.0, step: 1.0, decimals: 0, unit: "px" }, "t");
    s.add_float("a.float", "F", 0.5, SettingRange { min: 0.0, max: 1.0, step: 0.05, decimals: 2, unit: "" }, "t");
    s.add_float("a.cont", "C", 2.25, SettingRange { min: -5.0, max: 5.0, step: 0.0, decimals: 3, unit: "" }, "t");
    s.add_choice("a.choice", "Ch", 1, vec!["x".into(), "y".into(), "z".into()], "t");
    s.add_key("a.key", "K", 0x10, "t");
    s.add_text("a.text", "T", b"def", "t");
}

/// The files scripts 1 to 6 load (`kFiles`).
const FILES: [&[u8]; 7] = [
    b"",
    br#"{"format":1,"settings":{"a.bool":false,"a.int":3.7,"a.float":2,"a.cont":"str","a.choice":-1,"a.key":true,"a.text":5,"zz.unknown":{"n":[1,2.5,"s",null,true]},"aa.other":1e300,"a.text2":"x"},"extra":1}"#,
    br#"{"settings":{"a.text":"changed \u00e9 \ud83d\ude00 \"q\"","a.cont":1e-7,"a.float":-0.0,"a.int":-3,"a.key":65.5}}"#,
    b"{ broken",
    b"[1,2]",
    br#"{"settings":[1,2],"format":9}"#,
    br#"{"settings":{"a.choice":1.5,"a.float":0.124,"a.cont":4.99999,"a.bool":0,"new.key":"\u0001"}}"#,
];

/// `configScripts`: the registry's scripts, the same output as `runtime_text` (the version as `<version>`).
pub fn config_scripts(work: &Path) -> Result<String, String> {
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let cfg = work.join("config.json");
    let legacy = work.join("legacy.json");
    let mut out =
        String::from("# runtime_text config scripts, format 1: the registry's config.json after each script\n");
    for n in 0..10usize {
        let mut s = Settings::new(b"<version>");
        declare(&mut s);
        s.set_path(&cfg);
        let _ = std::fs::remove_file(&cfg);
        let idx = |s: &Settings, key: &str| s.index(key).ok_or_else(|| format!("{key} is not declared"));
        let (mut load, mut import) = (String::from("-"), String::from("-"));
        if (1..=6).contains(&n) {
            std::fs::write(&cfg, FILES.get(n).copied().unwrap_or_default())
                .map_err(|e| format!("{}: {e}", cfg.display()))?;
            load = (s.load() as i32).to_string();
        } else if n == 7 {
            let i = idx(&s, "a.bool")?;
            s.set(i, 0.0);
            let i = idx(&s, "a.int")?;
            s.set(i, 7.6);
            let i = idx(&s, "a.float")?;
            s.set(i, 0.333);
            let i = idx(&s, "a.cont")?;
            s.set(i, -7.0);
            let i = idx(&s, "a.choice")?;
            s.set(i, 5.0);
            let i = idx(&s, "a.key")?;
            s.set(i, 65.4);
            let i = idx(&s, "a.text")?;
            s.set_text(i, b"h\"i\\ \xC3\xBC \x01 \t");
        } else if n == 8 {
            let (int, text) = (idx(&s, "a.int")?, idx(&s, "a.text")?);
            s.set(int, 9.0);
            s.set_text(text, b"gone");
            s.reset(int);
            s.reset(text);
        } else if n == 9 {
            std::fs::write(&legacy, br#"{"old_bool":false,"old_int":9,"old_text":"x","old_choice":true,"old_key":66}"#)
                .map_err(|e| format!("{}: {e}", legacy.display()))?;
            let mapping = [
                ("old_bool", "a.bool"),
                ("old_int", "a.int"),
                ("old_text", "a.text"),
                ("old_choice", "a.choice"),
                ("missing", "a.key"),
                ("old_key", "nothing"),
            ];
            import = s.import_legacy(&legacy, &mapping).to_string();
        }
        if !s.save() {
            return Err(format!("script {n}: the registry could not save {}", cfg.display()));
        }
        let text = std::fs::read(&cfg).map_err(|e| format!("{}: {e}", cfg.display()))?;
        out += &format!("script {n} {load} {import} {}\n", hex_text(&text));
    }
    let _ = std::fs::remove_dir_all(work);
    Ok(out)
}

//! `vigil-runtime-harness`: the runtime's offline tools.
//!
//!   dump <tape> [--out FILE]   the tape as text: its header, then one line per record
//!   check <tape>               the tape's structure (every call closed on every thread) and its JNI
//!                              hygiene (vigil_jni::hygiene)
//!   summary <tape>             what the tape holds, without names or chat (vigil_jni::summary)
//!   replay <tape> [--work DIR] strict replay through this runtime: every outward call
//!                              compared and answered from the tape; the first difference with its context.
//!                              The runtime's data folder is DIR\data (default: a folder in the temp folder)
//!
//!   host <plans|-> [--expect host-sessions.txt] [--work DIR]
//!                              every session of `vigil-testgen host` through this runtime's engine host:
//!                              its line must be the frozen reference's
//!   text <text.txt>            the runtime's pure text helpers on the inputs of the frozen file:
//!                              every line must be the file's
//!   config-scripts <config-scripts.txt> [--work DIR]
//!   log <log.txt> [--work DIR]
//!                              the registry's scripts and the log's writer: every config.json and every line
//!                              must be the frozen ones
//!   runtime <plans|-> [--expect runtime-outputs.txt] [--work DIR]
//!                              the runtime's decisions on the engine's answers after every frame,
//!                              against the frozen outputs
//!
//!   services <plans|-> [--expect sessions-*.txt]
//!                              every session of `vigil-testgen services` through this runtime's utility clients
//!                              and services driver: events, results and answers, against the frozen
//!                              reference (tests/fixtures/services-reference)
//!
//!   http <timeout ms> <url> ...  this runtime's HTTPS transport on each URL, one line per URL
//!                              (tools/ci/transport_parity.py).
//!                              The only command that uses the network
//!
//! Exit codes: 0 success, 1 a failed check, 2 a usage or file error.

use std::process::ExitCode;
use vigil_runtime::vigil_jni::tape::Tape;

fn usage() -> ExitCode {
    eprintln!(
        "usage: vigil-runtime-harness dump <tape> [--out FILE] | check <tape> | summary <tape> |\n\
         \x20      replay <tape> [--work DIR] |\n\
         \x20      (host | runtime) <plans|-> [--expect FILE] [--work DIR] | services <plans|-> [--expect FILE] |\n\
         \x20      text <text.txt> |\n\
         \x20      config-scripts <config-scripts.txt> [--work DIR] | log <log.txt> [--work DIR] | http <timeout ms> <url> ..."
    );
    ExitCode::from(2)
}

fn load(path: &str) -> Result<Tape, String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Tape::parse(data).map_err(|e| format!("{path}: {e}"))
}

/// `http`: "http <returned> status=<n> body=<bytes>:<fnv> head=<bytes>:<fnv> error=<text>" per URL. The
/// head is the first 1 MB + 1 bytes: a longer body is cut after whichever read passed 1 MB.
fn http(timeout: &str, urls: &[String]) -> ExitCode {
    use vigil_runtime::{host_parity::fnv, sys::http, ui_host::VERSION};
    let Ok(timeout_ms) = timeout.parse::<i32>() else { return usage() };
    if urls.is_empty() {
        return usage();
    }
    for url in urls {
        let (ok, r) = match http::get(url.as_bytes(), VERSION.as_bytes(), timeout_ms) {
            Ok(r) => (1, r),
            Err(r) => (0, r),
        };
        let head = &r.body[..r.body.len().min((1 << 20) + 1)];
        println!(
            "http {ok} status={} body={}:{:016x} head={}:{:016x} error={}",
            r.status,
            r.body.len(),
            fnv(&r.body),
            head.len(),
            fnv(head),
            r.error
        );
    }
    ExitCode::SUCCESS
}

/// `text`: every line of the frozen file recomputed by this runtime.
fn text(path: &str) -> ExitCode {
    let content = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::from(2);
        }
    };
    let mut n = 0;
    for (i, line) in content.lines().enumerate() {
        match vigil_runtime::fixtures::text_line(line) {
            Ok(None) => {}
            Ok(Some(ours)) if ours == line => n += 1,
            Ok(Some(ours)) => {
                println!("FAIL text line {}: the C++ runtime: {line}\n     this runtime:  {ours}", i + 1);
                return ExitCode::from(1);
            }
            Err(e) => {
                eprintln!("{path}:{}: {e}", i + 1);
                return ExitCode::from(2);
            }
        }
    }
    println!("ok: text: {n} outputs of the pure text helpers equal the C++ runtime's");
    ExitCode::SUCCESS
}

/// `config-scripts` (the registry's scripts) and `log` (the log writer's lines), against the frozen files.
fn fixture_file(cmd: &str, path: &str, rest: &[String]) -> ExitCode {
    let work = match rest {
        [] => std::env::temp_dir().join(format!("vigil-{cmd}-{}", std::process::id())),
        [flag, dir] if flag == "--work" => std::path::PathBuf::from(dir),
        _ => return usage(),
    };
    let expected = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::from(2);
        }
    };
    let ours = if cmd == "log" {
        vigil_runtime::fixtures::log_lines(&expected, &work)
    } else {
        vigil_runtime::fixtures::config_scripts(&work)
    };
    let ours = match ours {
        Ok(t) => t,
        Err(e) => {
            println!("FAIL {cmd}: {e}");
            return ExitCode::from(1);
        }
    };
    let (want, got): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), ours.lines().collect());
    for i in 0..want.len().max(got.len()) {
        let (w, g) = (want.get(i).copied().unwrap_or("(none)"), got.get(i).copied().unwrap_or("(none)"));
        if w != g {
            println!("FAIL {cmd} line {}: the C++ runtime: {w}\n     this runtime:    {g}", i + 1);
            return ExitCode::from(1);
        }
    }
    let n = got.len().saturating_sub(1);
    if cmd == "log" {
        println!("ok: log: {n} lines (writes, files, memory) equal to the C++ writer's");
    } else {
        println!("ok: config-scripts: {n} scripts, every config.json equal to the C++ registry's");
    }
    ExitCode::SUCCESS
}

/// The plans: a file, or stdin.
fn open_plans(path: &str) -> Result<Box<dyn std::io::BufRead>, String> {
    let input: Box<dyn std::io::Read> = if path == "-" {
        Box::new(std::io::stdin())
    } else {
        Box::new(std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?)
    };
    Ok(Box::new(std::io::BufReader::with_capacity(1 << 20, input)))
}

/// `services`: the plans' sessions through this runtime's utility clients and services driver.
fn services(path: &str, rest: &[String]) -> ExitCode {
    let reference = match rest {
        [] => Ok(String::new()),
        [flag, f] if flag == "--expect" => std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}")),
        _ => return usage(),
    };
    match reference.and_then(|r| Ok((open_plans(path)?, r))) {
        Ok((plans, reference)) => {
            let (text, ok) = vigil_runtime::services_parity::run(plans, &reference);
            print!("{text}");
            ExitCode::from(u8::from(!ok))
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

/// `host` and `runtime`: the plans' sessions through the engine host, against a reference (`--expect`), or to write one (`--record`).
fn sessions(runtime: bool, path: &str, rest: &[String]) -> ExitCode {
    use vigil_runtime::host_parity::{self as hp, Observer, PlanReader};
    let (mut expect, mut record, mut work) =
        (None, None, std::env::temp_dir().join(format!("vigil-host-parity-{}", std::process::id())));
    let mut i = 0;
    while i < rest.len() {
        match (rest[i].as_str(), rest.get(i + 1)) {
            ("--expect", Some(v)) => expect = Some(v.clone()),
            ("--record", Some(v)) => record = Some(v.clone()),
            ("--work", Some(v)) => work = std::path::PathBuf::from(v),
            _ => return usage(),
        }
        i += 2;
    }
    let prefix = if runtime { "runtime " } else { "host " };
    let reference = match &expect {
        Some(f) => match std::fs::read_to_string(f) {
            Ok(t) => Some(hp::load_reference(&t, prefix)),
            Err(e) => {
                eprintln!("{f}: {e}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let input = match open_plans(path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut plans = PlanReader::new(input);
    let mut probe = vigil_runtime::host::EngineHost::new();
    probe.initialize();
    let schema = probe.schema().clone();
    let dir = work.join("host");
    let mut lines = String::new();
    let (mut n, mut failed, mut matched, mut missing, mut frames, mut outputs) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0u64);
    loop {
        let s = match plans.next_session() {
            Ok(Some(s)) => s,
            Ok(None) => break,
            Err(e) => {
                eprintln!("the plans: {e}");
                return ExitCode::from(2);
            }
        };
        n += 1;
        let mut check = hp::RuntimeCheck::default();
        let obs: &mut dyn Observer = if runtime { &mut check } else { &mut () };
        let r = hp::run_host(&s, &dir, &schema, obs);
        frames += r.frames;
        let line = if runtime { hp::runtime_line(&s.name, &check) } else { hp::session_line(&s.name, &r) };
        outputs += check.outputs;
        lines += &line;
        lines.push('\n');
        let mut why = hp::host_verdict(&r);
        if why.is_empty() && runtime && check.frames != s.frames.len() {
            why = format!("the runtime ran {} of {} frames", check.frames, s.frames.len());
        }
        if why.is_empty()
            && let Some(reference) = &reference
        {
            match reference.get(&s.name) {
                None => missing += 1,
                Some(l) if *l == line => matched += 1,
                Some(l) => why = format!("differs from the reference\n     recorded: {l}\n     now:    {line}"),
            }
        }
        if !why.is_empty() {
            println!("{}{}: {why}", prefix, s.name);
            failed += 1;
            if failed >= 5 {
                break;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    if let Some(f) = &record
        && let Err(e) = std::fs::write(f, &lines)
    {
        eprintln!("{f}: {e}");
        return ExitCode::from(2);
    }
    let what = if runtime {
        format!("{outputs} runtime outputs folded")
    } else {
        "engine digests, dumps and files folded".into()
    };
    println!("{}{n} sessions, {frames} frames through this runtime's engine host; {what}", prefix);
    if reference.is_some() {
        println!(
            "{}against the reference: {matched} sessions identical{}",
            prefix,
            if missing > 0 { format!(", {missing} not in the reference") } else { String::new() }
        );
        if missing > 0 && failed == 0 {
            println!("FAIL {}the reference lacks sessions", prefix);
            return ExitCode::from(1);
        }
    }
    if failed > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(path)) = (args.first(), args.get(1)) else { return usage() };
    if cmd == "text" {
        return text(path);
    }
    if cmd == "http" {
        return http(path, &args[2..]);
    }
    if cmd == "config-scripts" || cmd == "log" {
        return fixture_file(cmd, path, &args[2..]);
    }
    if cmd == "services" {
        return services(path, &args[2..]);
    }
    if cmd == "host" || cmd == "runtime" {
        return sessions(cmd == "runtime", path, &args[2..]);
    }
    let tape = match load(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match cmd.as_str() {
        "dump" => {
            let text = tape.dump();
            match args.get(2).map(String::as_str) {
                Some("--out") => {
                    let Some(out) = args.get(3) else { return usage() };
                    if let Err(e) = std::fs::write(out, text) {
                        eprintln!("{out}: {e}");
                        return ExitCode::from(2);
                    }
                }
                Some(_) => return usage(),
                None => print!("{text}"),
            }
            ExitCode::SUCCESS
        }
        "summary" => {
            print!("{}", vigil_runtime::vigil_jni::summary::summary(&tape));
            ExitCode::SUCCESS
        }
        "check" => match tape.check() {
            Ok(calls) => {
                println!(
                    "ok: {} records; calls per thread: bootstrap {}, client {}, other {}{}",
                    tape.len(),
                    calls[0],
                    calls[1],
                    calls[2],
                    if tape.truncated { "; the tape ends at its cap or with the process" } else { "" }
                );
                // The JNI invariants on this tape by itself.
                let h = vigil_runtime::vigil_jni::hygiene::check(&tape);
                if h.violations.is_empty() {
                    println!(
                        "ok: JNI hygiene: {} calls, {} exceptions seen, each cleared; no reference used after its delete",
                        h.calls, h.exceptions
                    );
                    ExitCode::SUCCESS
                } else {
                    println!("JNI hygiene: {} calls, {} exceptions seen", h.calls, h.exceptions);
                    for v in &h.violations {
                        println!("FAIL JNI hygiene: {v}");
                    }
                    ExitCode::from(1)
                }
            }
            Err(e) => {
                println!("FAIL {e}");
                ExitCode::from(1)
            }
        },
        "replay" => {
            vigil_runtime::replay::set_fonts([
                include_bytes!("../../../../../assets/fonts/Inter-Regular.ttf"),
                include_bytes!("../../../../../assets/fonts/Inter-Medium.ttf"),
                include_bytes!("../../../../../assets/fonts/Inter-SemiBold.ttf"),
                include_bytes!("../../../../../assets/fonts/InterDisplay-SemiBold.ttf"),
            ]);
            let work = match (args.get(2).map(String::as_str), args.get(3)) {
                (Some("--work"), Some(dir)) => std::path::PathBuf::from(dir),
                (None, _) => std::env::temp_dir().join(format!("vigil-replay-{}", std::process::id())),
                _ => return usage(),
            };
            let header = tape.header.clone();
            match vigil_runtime::replay::run(tape, &work) {
                Ok(o) => {
                    let runtime = vigil_runtime::vigil_jni::tape::header_field(&header, "runtime").unwrap_or_default();
                    println!(
                        "{runtime} tape: {} entries, {} outward calls compared, {} records of the environment's own work{}",
                        o.entries,
                        o.calls,
                        o.skipped,
                        if o.truncated { "; the tape ends at its cap or with the process" } else { "" }
                    );
                    match &o.difference {
                        None => {
                            println!("ok: the Rust runtime replays the tape");
                            ExitCode::SUCCESS
                        }
                        Some(d) => {
                            println!("FAIL {}", d.report());
                            ExitCode::from(1)
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{}: {e}", work.display());
                    ExitCode::from(2)
                }
            }
        }
        _ => usage(),
    }
}

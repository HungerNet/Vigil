//! `vigil-runtime-harness`: the runtime's offline tools (P9_PLAN.md §4.2, §4.5).
//!
//!   dump <tape> [--out FILE]   the tape as text: its header, then one line per record
//!   check <tape>               the tape's structure (every call closed on every thread)
//!   replay <tape> [--work DIR] strict replay through this runtime (P9_PLAN.md §4.2): every outward call
//!                              compared and answered from the tape; the first difference with its context.
//!                              The runtime's data folder is DIR\data (default: a folder in the temp folder)
//!
//! Exit codes: 0 success, 1 a failed check, 2 a usage or file error.

use std::process::ExitCode;
use vigil_runtime::vigil_jni::tape::Tape;

fn usage() -> ExitCode {
    eprintln!("usage: vigil-runtime-harness dump <tape> [--out FILE] | check <tape> | replay <tape> [--work DIR]");
    ExitCode::from(2)
}

fn load(path: &str) -> Result<Tape, String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Tape::parse(data).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(path)) = (args.first(), args.get(1)) else { return usage() };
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
                ExitCode::SUCCESS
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

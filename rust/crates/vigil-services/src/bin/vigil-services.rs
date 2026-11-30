//! `vigil-services` — runs services scripts natively (the offline twin of the shadow in Vigil.dll).
//!
//!   vigil-services run <script> <results>     every event, one result line each
//!   vigil-services settings <out.json>        the settings declaration document
//!
//! `tools/ci/services_parity.py` compares the results with what the C++ services produced
//! (`VigilServices --generate`); docs/VALIDATION.md §13.

use std::process::ExitCode;

use vigil_services::script::Services;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("run") if args.len() == 4 => {
            let script = match std::fs::read(&args[2]) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("cannot read {}: {e}", args[2]);
                    return ExitCode::from(2);
                }
            };
            let mut s = Services::default();
            match s.run(&script) {
                Ok(out) => {
                    if let Err(e) = std::fs::write(&args[3], out) {
                        eprintln!("cannot write {}: {e}", args[3]);
                        return ExitCode::from(2);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("refused: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Some("settings") if args.len() == 3 => match std::fs::write(&args[2], vigil_services::settings::document()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cannot write {}: {e}", args[2]);
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("usage: vigil-services run <script> <results> | settings <out.json>");
            ExitCode::from(2)
        }
    }
}

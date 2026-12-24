//! `VigilLauncherProbe.exe`: the game, as the launcher instruments see it (RUST_PLAN P8, P8_PLAN.md §1.4 A3).
//!
//! A process with a visible game window (class LWJGL unless told otherwise) that plays `Vigil.dll`'s part of the
//! handshake with **`Vigil.dll`'s own code** (`vigil-handshake`). It waits until the launcher has loaded the runtime it
//! watches for, then acts:
//!
//! ```text
//! ready              claims the runtime (this build's version and build) and signals Ready
//! fail               signals Failed without a reason (the JVM was not found, …)
//! fail-reason:<text> publishes <text> in the launcher's failure channel, then signals Failed
//! exit               the game closes (half a second later, once the load has returned)
//! none               nothing (the launcher's online timeout)
//!
//! VigilLauncherProbe --signal <file> [--title T] [--class C] [--hidden] [--claim <version>|<build>] [--claim-failed]
//!                    [--claim-by-mod] [--preload <dll>]... [--env NAME=VALUE]... [--watch <module>] [--on-load <action>]
//!                    [--lifetime <ms>]
//! ```
//!
//! `--claim` plays a runtime that is already in the game (another launch, another version), and `--claim-failed`
//! says that it could not start, `--claim-by-mod` that the Vigil mod loaded it; `--preload` loads DLLs before the window exists (a runtime from before 1.0-dev.9, a
//! runtime file in use); `--env` sets this process's environment before anything (the test runtime reads it in
//! `DllMain`). Once the window is up and the preloads are done, the probe writes its process id to the `--signal` file.

mod sys;

use std::time::{Duration, Instant};
use vigil_handshake::{Claim, publish_failure_reason, signal_launcher};

/// The build's, from CMake.
const VERSION: &str = match option_env!("VIGIL_VERSION") {
    Some(v) => v,
    None => "0.0-unbuilt",
};
const BUILD_ID: &str = match option_env!("VIGIL_BUILD_ID") {
    Some(b) => b,
    None => "unbuilt",
};

struct Options {
    signal: String,
    title: String,
    class: String,
    hidden: bool,
    claim: Option<String>,
    claim_failed: bool,
    claim_by_mod: bool,
    preload: Vec<String>,
    watch: Option<String>,
    on_load: String,
    lifetime: Duration,
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        signal: String::new(),
        title: "Lunar Client 1.8.9".into(),
        class: "LWJGL".into(),
        hidden: false,
        claim: None,
        claim_failed: false,
        claim_by_mod: false,
        preload: vec![],
        watch: None,
        on_load: "none".into(),
        lifetime: Duration::from_secs(120),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut next = || args.next().unwrap_or_default();
        match a.as_str() {
            "--signal" => o.signal = next(),
            "--title" => o.title = next(),
            "--class" => o.class = next(),
            "--hidden" => o.hidden = true,
            "--claim" => o.claim = Some(next()),
            "--claim-failed" => o.claim_failed = true,
            "--claim-by-mod" => o.claim_by_mod = true,
            "--preload" => o.preload.push(next()),
            "--watch" => o.watch = Some(next()),
            "--on-load" => o.on_load = next(),
            "--lifetime" => o.lifetime = Duration::from_millis(next().parse().map_err(|_| "--lifetime takes ms")?),
            "--env" => {
                if let Some((name, value)) = next().split_once('=') {
                    sys::set_env(name, value);
                }
            }
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    if o.signal.is_empty() { Err("usage: VigilLauncherProbe --signal <file> ...".into()) } else { Ok(o) }
}

fn act(on_load: &str) {
    match on_load {
        "ready" => {
            let _ = Claim::take(VERSION, BUILD_ID, false);
            signal_launcher("Ready");
        }
        "fail" => {
            signal_launcher("Failed");
        }
        "exit" => {
            // After the launcher's LoadLibraryW thread has returned: exiting while it runs would end that thread too,
            // and the launcher would see a failed load instead of a closed game.
            std::thread::sleep(Duration::from_millis(500));
            std::process::exit(0);
        }
        other => {
            if let Some(reason) = other.strip_prefix("fail-reason:") {
                publish_failure_reason(std::process::id(), reason);
                signal_launcher("Failed");
            }
        }
    }
}

fn play(o: &Options) -> Result<(), String> {
    // A runtime already in this game: what its claim published.
    if let Some(claim) = &o.claim {
        let (version, build) = claim.split_once('|').unwrap_or((claim, ""));
        let claim = Claim::take(version, build, o.claim_by_mod).map_err(|_| "the claim was refused")?;
        if o.claim_failed {
            claim.failed();
        }
    }
    for dll in &o.preload {
        sys::load_library(dll).map_err(|e| format!("could not preload {dll} (error {e})"))?;
    }
    // Far off screen, never activated, not on the taskbar: a game window only to EnumWindows.
    sys::make_window(&o.class, &o.title, !o.hidden).map_err(|e| format!("no window (error {e})"))?;
    std::fs::write(&o.signal, format!("{}\n", std::process::id())).map_err(|e| e.to_string())?;

    let start = Instant::now();
    let mut acted = o.watch.is_none();
    while start.elapsed() < o.lifetime {
        if !acted && o.watch.as_deref().is_some_and(sys::is_loaded) {
            acted = true;
            act(&o.on_load);
        }
        sys::pump_messages(5);
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let done = options().map_err(|e| (e, 2)).and_then(|o| play(&o).map_err(|e| (e, 1)));
    done.err()
        .map_or(0, |(e, code)| {
            eprintln!("{e}");
            code
        })
        .into()
}

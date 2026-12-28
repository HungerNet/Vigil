//! vigil-testgen — writes the test sessions of Vigil's parity instruments (the crate documentation):
//!
//!   vigil-testgen host [--trace <f>] [--count N] [--seed S]      engine-host sessions, on stdout
//!   vigil-testgen services [--count N] [--seed S] [--part K --parts P]
//!                                                                services sessions, on stdout (or every
//!                                                                P-th from K: they are independent)
//!   vigil-testgen corpus <dir> [--game V]                        the corpus under every configuration
//!   vigil-testgen generated <dir> [--count N] [--seed S] [--game V]
//!                                                                generated engine scenarios
//!   vigil-testgen marks <dir> [--count N] [--seed S]             marks scripts
//!
//! `--game`: the version of Minecraft whose engine it is for (1.8.9). Exit 0 written · 1 failed · 2 usage.

use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use vigil_detection::engine::Engine;
use vigil_detection::rules::Game;
use vigil_testgen::{host, plans, services};

struct Options {
    dir: Option<PathBuf>,
    trace: Option<PathBuf>,
    count: Option<i32>,
    seed: Option<u64>,
    part: usize,
    parts: usize,
    game: Game,
}

fn options(args: &[String]) -> Option<Options> {
    let mut o = Options { dir: None, trace: None, count: None, seed: None, part: 0, parts: 1, game: Game::V1_8_9 };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--trace" => o.trace = Some(it.next()?.into()),
            "--count" => o.count = Some(it.next()?.parse().ok().filter(|&n| n >= 0)?),
            "--seed" => o.seed = Some(it.next()?.parse().ok()?),
            "--game" => o.game = Game::of_version(it.next()?.as_bytes())?,
            "--part" => o.part = it.next()?.parse().ok()?,
            "--parts" => o.parts = it.next()?.parse().ok().filter(|&n| n > 0)?,
            _ if a.starts_with("--") || o.dir.is_some() => return None,
            _ => o.dir = Some(a.into()),
        }
    }
    Some(o)
}

const SEED: u64 = 20_261_127;
const MARKS_SEED: u64 = 20_261_128;
const SERVICES_SEED: u64 = 20_261_130;

fn host_plans(o: &Options) -> Result<(), String> {
    let bytes = match &o.trace {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?),
        None => None,
    };
    let stem = o.trace.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned());
    let fixed = host::fixed_sessions(stem.as_deref().zip(bytes.as_deref()))?;
    let engine = Engine::new();
    let schema = engine.schema();
    let mut out = BufWriter::with_capacity(1 << 20, io::stdout().lock());
    let mut write = || -> io::Result<()> {
        for s in &fixed {
            host::write_session(&mut out, s, schema)?;
        }
        for i in 0..o.count.unwrap_or(1000) {
            host::write_session(&mut out, &host::generated_session(o.seed.unwrap_or(SEED), i, schema), schema)?;
        }
        out.write_all(b"end\n")?;
        out.flush()
    };
    write().map_err(|e| format!("cannot write the sessions: {e}"))
}

fn services_plans(o: &Options) -> Result<(), String> {
    let mut out = BufWriter::with_capacity(1 << 20, io::stdout().lock());
    let seed = o.seed.unwrap_or(SERVICES_SEED);
    let failed = |e: io::Error| format!("cannot write the sessions: {e}");
    for i in (0..o.count.unwrap_or(1000) as u64).skip(o.part).step_by(o.parts) {
        services::write_session(&mut out, 'u', i, &services::utilities_session(seed, i)).map_err(failed)?;
        let lines = services::identity_session(seed, i).map_err(|e| format!("session {i}: {e}"))?;
        services::write_session(&mut out, 'i', i, &lines).map_err(failed)?;
    }
    out.flush().map_err(failed)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((mode, o)) = args.split_first().and_then(|(m, rest)| Some((m.as_str(), options(rest)?))) else {
        return usage();
    };
    let done = match (mode, &o.dir) {
        ("host", None) => host_plans(&o),
        ("services", None) => services_plans(&o),
        ("corpus", Some(dir)) => plans::corpus(dir, o.game).map(|(configurations, scenarios)| {
            println!("{configurations} configurations x {scenarios} scenarios -> {}", dir.display());
        }),
        ("generated", Some(dir)) => {
            let (count, seed) = (o.count.unwrap_or(1000), o.seed.unwrap_or(SEED));
            plans::generated(dir, count, seed, o.game).map(|frames| {
                println!("{count} generated scenarios ({frames} frames, seed {seed}) -> {}", dir.display());
            })
        }
        ("marks", Some(dir)) => {
            let (count, seed) = (o.count.unwrap_or(300), o.seed.unwrap_or(MARKS_SEED));
            plans::marks(dir, count, seed).map(|actions| {
                println!("{count} marks scripts ({actions} actions, seed {seed}) -> {}", dir.display());
            })
        }
        _ => return usage(),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: vigil-testgen host [--trace <f>] [--count N] [--seed S] |\n\
         \x20      services [--count N] [--seed S] [--part K --parts P] | corpus <dir> [--game V] |\n\
         \x20      generated <dir> [--count N] [--seed S] [--game V] | marks <dir> [--count N] [--seed S]"
    );
    ExitCode::from(2)
}

//! What every simulated world came to, to the last indicator: whom which check suspected, how often, how sure it was and in which words. A
//! scenario itself only asks for what matters (an alert, or none); this notices the rest, such as a strength that changed by a little.
//!
//! The references are `tests/fixtures/scenarios/<suite>.txt`, one line for each player and indicator; a world that is not in them must have come
//! to nothing. After a change that is meant: `VIGIL_RECORD=1 cargo test --release -p vigil-detection`, and look at the difference. (To get rid
//! of the lines of scenarios that no longer exist, delete the file first.) They are compared on Windows, where they were recorded: sine and
//! cosine are the system's, and the last digit of a position can decide whether a bot hits.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::{Mutex, PoisonError};

use vigil_detection::engine::Engine;

type Outcomes = BTreeMap<String, Vec<String>>;

thread_local! {
    /// How many worlds each test has ended so far. (With one thread for all tests they take turns on it.)
    static ENDED: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
}

/// The references of this suite; read once.
static KNOWN: Mutex<Option<Outcomes>> = Mutex::new(None);

fn file() -> std::path::PathBuf {
    super::repo().join("tests/fixtures/scenarios").join(concat!(env!("CARGO_CRATE_NAME"), ".txt"))
}

fn read() -> Outcomes {
    let mut all = Outcomes::new();
    for line in std::fs::read_to_string(file()).unwrap_or_default().lines() {
        if let Some((world, outcome)) = line.split_once(": ") {
            all.entry(world.into()).or_default().push(outcome.into());
        }
    }
    all
}

fn write(all: &Outcomes) {
    let mut out = String::new();
    for (world, lines) in all {
        for line in lines {
            let _ = writeln!(out, "{world}: {line}");
        }
    }
    let _ = std::fs::create_dir_all(file().with_file_name(""));
    std::fs::write(file(), out).expect("the references can be written");
}

/// One line for each player and indicator: how often, how strong altogether, the check's peak, and a sum over the words.
fn outcome(engine: &Engine) -> Vec<String> {
    let mut lines = Vec::new();
    for p in engine.session().players() {
        for check in engine.checks() {
            let (c, record) = (&check.base, &p.checks[check.base.index as usize]);
            for (i, indicator) in c.indicators.iter().enumerate() {
                let count = record.indicator_counts.get(i).copied().unwrap_or(0);
                if count == 0 {
                    continue;
                }
                let (mut strength, mut words) = (0.0, 0xcbf2_9ce4_8422_2325u64);
                for e in p.evidence.iter().filter(|e| e.check == c.index && e.indicator == i as i32) {
                    strength += f64::from(e.severity);
                    for b in e.summary.iter().chain(b"\n").chain(e.detail.iter()) {
                        words = (words ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
                    }
                }
                lines.push(format!(
                    "{} {}/{} x{count} strength {strength:.3} peak {:.1} alerts {} words {:08x}",
                    String::from_utf8_lossy(&p.name),
                    c.id,
                    indicator.id,
                    record.peak,
                    record.detections,
                    words as u32
                ));
            }
        }
    }
    lines
}

/// A world has ended: it must have come to what it always came to.
pub fn check(engine: &Engine) {
    let thread = std::thread::current();
    // (Worlds on threads of a test's own have no order; those tests measure them themselves.)
    let Some(test) = thread.name().filter(|_| cfg!(windows) && !std::thread::panicking()) else { return };
    let number = ENDED.with_borrow_mut(|ended| {
        let n = ended.entry(test.into()).or_default();
        *n += 1;
        *n
    });
    let (world, now) = (format!("{test} {number}"), outcome(engine));
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_with(read);
    if std::env::var_os("VIGIL_RECORD").is_some() {
        if now.is_empty() {
            known.remove(&world)
        } else {
            known.insert(world, now)
        };
        return write(known);
    }
    let was = known.get(&world).cloned().unwrap_or_default();
    assert!(was == now, "world {world} came to something else.\n  before: {was:#?}\n  now: {now:#?}");
}

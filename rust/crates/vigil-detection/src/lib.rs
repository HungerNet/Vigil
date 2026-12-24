//! Vigil's detection engine: a sequence of `WorldFrame`s and one `EngineConfig` in; session records, alerts and statistics out;
//! deterministic (docs/ARCHITECTURE.md §6).
//!
//! It was ported expression for expression from C++, and its results still have to be that engine's: the **entire** state after
//! thousands of generated sessions is compared, byte for byte, with what the C++ engine left (tests/fixtures/engine-reference), and
//! its tests are mirrored by name. That is why some arithmetic, orders and texts here follow MSVC. What was corrected since can be
//! switched off for the comparison ([`engine::Engine::set_careful`]). The C++ code is in git's history (commit 30bde92 and earlier).

#![forbid(unsafe_code)]
// Comparisons are written out: `x < a || x > b` and `(a..=b).contains(&x)` differ for NaN, and so would the engine's behavior
// on hostile input.
#![allow(clippy::manual_range_contains)]
// The shapes of the code it was ported from, which the frozen results were made with.
#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_range_loop)]

pub mod body;
pub mod check;
pub mod checks;
pub mod clock;
pub mod combat;
pub mod config;
pub mod cpp;
pub mod digest;
pub mod engine;
pub mod evidence;
pub mod hashorder;
pub mod lists;
pub mod marks;
pub mod matchtracker;
pub mod msvcsort;
pub mod parity;
pub mod printf;
pub mod replay;
pub mod roster;
pub mod rules;
pub mod session;
pub mod sinks;
pub mod snapshot;
pub mod track;
pub mod types;

//! Vigil's detection engine in Rust (RUST_PLAN.md P3, P3A_PLAN.md, P3B_PLAN.md).
//!
//! A behavior-preserving, expression-for-expression port of `src/detection`. Its contract is the
//! C++ engine's (docs/ARCHITECTURE.md §6): a sequence of `WorldFrame`s and one `EngineConfig` in,
//! session records, alerts and statistics out; deterministic. The port is proven by comparing the
//! **entire** engine state with the C++ engine's, byte for byte, in the `VigilParity` format (P3A),
//! by every C++ engine test mirrored by name, and by the persistence sinks writing the C++ bytes
//! (P3B): marks, saved profiles, the cross-session history, the session journal and the
//! "detections" log channel.
//!
//! Since the P7D completion (RUST_PLAN.md) this is the only detection engine: the C++ engine model
//! (`src/detection/{engine,check,checks,evidence,marks,match,roster,session,snapshot,replay}.*`) was
//! removed. The C++ files the module documents name are the originals each module was ported from;
//! they remain in git history (commit 30bde92 and earlier), and their outputs are frozen in
//! tests/fixtures/engine-reference.

#![forbid(unsafe_code)]
// Comparisons are written exactly as in C++: `x < a || x > b` and `(a..=b).contains(&x)` differ
// for NaN, and so would the engine's behavior on hostile input.
#![allow(clippy::manual_range_contains)]
// Expression-for-expression port (P3_PLAN.md §6.1): keep the C++ shapes until after P5.
#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_range_loop)]

pub mod body;
pub mod check;
pub mod checks;
pub mod clock;
pub mod combat;
pub mod config;
pub mod cpp;
pub mod crowd;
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

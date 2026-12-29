//! Vigil's file formats.
//!
//! | Module | Format |
//! |---|---|
//! | [`json`] | JSON values, parser, writer, number text |
//! | [`trace`] | `vigil-trace` 1 (JSON lines of `WorldFrame`s) |
//! | [`outcome`] | `vigil-outcome` 1 and the outcome comparison |
//! | [`marks`] | `history/marks.json` 2 (1 readable) |
//! | [`profile`] | `vigil-profile` 1 (saved profiles) |
//! | [`config`] | `vigil-engine-schema` 1, `vigil-engine-config` 1 |
//! | [`catalog`] | check and indicator ids in index order |
//! | [`clip`] | the seconds around a piece of evidence (a part of a saved profile) |
//! | [`version`] | the names of versions, and the one in a release's `SHA256SUMS` |
//! | [`picture`] | the evidence card as a PNG file |
//! | [`share`], [`zip`] | a recording to give away: without names and chat, in a zip file |
//!
//! Every reader *normalizes* (defaults, clamps, bounds, unknown ids dropped). "Canonical form" = parse + write. The canonical forms
//! of the committed files were written by the C++ code this was ported from (git history, commit 227451b), and tests/fixtures.rs
//! holds every format to them: a file of an older Vigil means today what it meant then.
//!
//! A number out of an integer's range becomes the nearest integer that fits.

#![forbid(unsafe_code)]

pub mod body;
pub mod canon;
pub mod catalog;
pub mod clip;
pub mod config;
pub mod film;
pub mod json;
pub mod marks;
pub mod outcome;
pub mod picture;
pub mod profile;
pub mod servers;
pub mod sha256;
pub mod share;
pub mod storage;
pub mod trace;
pub mod version;
pub mod zip;

use json::Text;

/// Bytes as readable text (lossy only for bytes that are not UTF-8).
pub fn show(t: &[u8]) -> String {
    String::from_utf8_lossy(t).into_owned()
}

/// Truncation toward zero; what does not fit becomes the nearest that does.
pub(crate) fn to_i32(d: f64) -> i32 {
    d as i32
}

/// `static_cast<float>(double)`.
pub(crate) fn to_f32(d: f64) -> f32 {
    d as f32
}

/// Clamp on doubles, NaN passing through.
pub(crate) fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

/// `s.substr(0, n)` on bytes.
pub(crate) fn clip(t: &[u8], n: usize) -> Text {
    t[..t.len().min(n)].to_vec()
}

//! The eleven checks of 1.8.9, those of newer versions, and their registry.

pub mod autoanchor;
pub mod autoblock;
pub mod autoclicker;
pub mod automace;
pub mod autopearlcatch;
pub mod autototem;
pub mod bhop;
pub mod breachswap;
pub mod criticals;
pub mod crystalaura;
pub mod fakelag;
mod flight;
pub mod fly;
mod habit;
pub mod hitboxes;
pub mod killaura;
mod latency;
pub mod lungeswap;
mod memory;
pub mod noslow;
pub mod nuker;
pub mod reach;
pub mod safewalk;
pub mod scaffold;
pub mod shieldbreaker;
mod silence;
pub mod speed;
pub mod throwpot;
pub mod triggerbot;
pub mod velocity;

use crate::check::Check;

/// Those that need something which 1.8.9 does not have, behind the others: so a check keeps its number in every version.
pub fn create_modern_checks() -> Vec<Check> {
    vec![
        autototem::make(),
        fly::make(),
        automace::make(),
        nuker::make(),
        criticals::make(),
        fakelag::make(),
        crystalaura::make(),
        safewalk::make(),
        shieldbreaker::make(),
        lungeswap::make(),
        autopearlcatch::make(),
        triggerbot::make(),
        hitboxes::make(),
        breachswap::make(),
        autoanchor::make(),
    ]
}

/// Those that came after the C++ engine, in 1.8.9; behind the others. (Throwpot is only here: in 1.21.11 its software is no more even than a
/// fast hand, see docs/TRIED_AGAINST.md.)
pub fn create_newer_checks() -> Vec<Check> {
    vec![fakelag::make(), nuker::make(), safewalk::make(), throwpot::make()]
}

/// `createAllChecks` (checks/registry.cpp): every check, in display order; `newer`: with what they learned since the C++ engine; `modern`:
/// with what they learned for newer versions than 1.8.9.
pub fn create_all_checks(newer: bool, modern: bool) -> Vec<Check> {
    vec![
        killaura::make(modern),
        reach::make(),
        autoclicker::make(),
        velocity::make(newer),
        autoblock::make(newer),
        speed::make(),
        bhop::make(),
        noslow::make(),
        scaffold::make_keep_y(),
        scaffold::make_flat(),
        scaffold::make_legit(newer),
    ]
}

/// What every check module uses.
pub(crate) mod prelude {
    pub use std::any::Any;
    pub use std::collections::VecDeque;

    pub use crate::check::{Check, CheckBase, CheckCategory, CheckImpl, Ctx, Registrar, state};
    pub use crate::combat::CombatEvent;
    pub use crate::config::{ConfigRead, ParamId, range};
    pub use crate::cpp;
    pub use crate::evidence::{EvidenceValue as V, Text};
    pub use crate::fmt;
    pub use crate::track::PlayerTrack;
    pub use crate::types::{BoxAabb, PlayerFrame, Tick, Vec3, mc, pos, wrap_degrees, yaw_towards};

    /// A target-less `std::string{}`.
    pub fn none() -> Text {
        Text::new()
    }
    /// A plain (non-`fmt`) string.
    pub fn text(s: &str) -> Text {
        s.as_bytes().to_vec()
    }
}

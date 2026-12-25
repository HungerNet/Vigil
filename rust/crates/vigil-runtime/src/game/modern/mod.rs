//! Minecraft 1.21.11 and later through JNI (docs/plans/MC_1_21_11.md, MC_26.md), in the names that 1.21.11 has from Mojang (`crate::names`).
//! What a later version has only renamed is in the table there; `[since …]` and `[before …]` in the lists of `ids.rs` tell the rest.
//!
//! The checks see any version of the game through the same [`vigil_formats::trace::WorldFrame`]; here it is filled from a modern one.

pub mod client;
pub mod extras;
#[cfg(test)]
pub(in crate::game) mod fake;
pub mod highlight;
pub(in crate::game) mod ids;
pub mod input;
pub mod picture;
pub mod reader;
pub mod shop;
pub mod things;

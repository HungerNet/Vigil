//! Minecraft 1.21.11 through JNI (docs/plans/MC_1_21_11.md), in the names that Mojang gave (`crate::names`).
//!
//! The checks see any version of the game through the same [`vigil_formats::trace::WorldFrame`]; here it is filled from a modern one.

pub mod client;
#[cfg(test)]
mod fake;
pub mod highlight;
mod ids;
pub mod reader;
pub mod shop;
pub mod things;

//! The players of each tick: from a 1.8.9 (`sampler.rs`) or from a 1.21.11 (`modern/reader.rs`). Which one it is, is known once the game's
//! classes were found (`names::is_modern`).

use super::class_finder::find_class;
use super::modern::reader::Reader;
use super::sampler::{BindingReport, Observe, Sampler, SignalStatus};
use crate::names::is_modern;
use vigil_detection::body::Body;
use vigil_formats::trace::WorldFrame;
use vigil_jni::jni::{Jni, Obj};

#[derive(Debug)]
pub struct Players {
    old: Sampler,
    modern: Reader,
}

impl Default for Players {
    fn default() -> Players {
        Players { old: Sampler::new(), modern: Reader::new(find_class) }
    }
}

impl Players {
    /// Whether the game's fields and methods were found.
    pub fn resolved(&self) -> bool {
        if is_modern() { self.modern.resolved() } else { self.old.resolved() }
    }
    pub fn signals(&self) -> &SignalStatus {
        if is_modern() { self.modern.signals() } else { self.old.signals() }
    }
    pub fn bindings(&self) -> &BindingReport {
        if is_modern() { self.modern.bindings() } else { self.old.bindings() }
    }
    /// The OpenGL texture of the player's skin, if read.
    pub fn face_texture(&self, player_key: &[u8]) -> Option<u32> {
        if is_modern() { self.modern.face_texture(player_key) } else { self.old.face_texture(player_key) }
    }
    /// The entity ids first seen since the last call.
    pub fn take_spawns(&mut self) -> Vec<i32> {
        if is_modern() { self.modern.take_spawns() } else { self.old.take_spawns() }
    }
    /// The bodies of the players of the last frame; in 1.8.9 they are all alike, and only those who break a block are given.
    pub fn take_bodies(&mut self) -> Vec<(i32, Body)> {
        if is_modern() { self.modern.take_bodies() } else { self.old.take_bodies() }
    }
    /// How many attacks a second the server lets this player make at full strength, as of the last frame; nothing in 1.8.9.
    pub fn attack_speed(&self) -> Option<f64> {
        if is_modern() { self.modern.attack_speed() } else { None }
    }
    /// The frame of this tick into `out`, or false: no world, no player, or the same tick as before.
    pub fn sample(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        out: &mut WorldFrame,
        world_changed: &mut bool,
        observe: &Observe<'_>,
    ) -> bool {
        if is_modern() {
            self.modern.sample(env, mc, out, world_changed, observe)
        } else {
            self.old.sample(env, mc, out, world_changed, observe)
        }
    }
}

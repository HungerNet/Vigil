//! The game layer (`src/game/`): Minecraft through JNI, ported expression for expression over
//! `vigil_jni::jni::Jni` so its calls match the C++ runtime's on the tape.

pub mod alerts;
pub mod bootstrap;
pub mod bytecode;
pub mod chat;
pub mod chat_language;
pub mod class_finder;
pub mod context;
pub mod extras;
pub mod failure;
pub mod hookless;
pub mod jvm;
pub mod mc;
pub mod minecraft_util;
pub mod modern;
pub mod players;
pub mod runtime;
pub mod sampler;
pub mod servers;
pub mod throws;
pub mod utilities_runtime;
pub mod world_render;

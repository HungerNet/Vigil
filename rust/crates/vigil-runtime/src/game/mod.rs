//! The game layer: Minecraft through JNI, over `vigil_jni::jni::Jni`, so its calls can be recorded and replayed.

pub mod after_match;
pub mod alerts;
pub mod bootstrap;
pub mod bytecode;
pub mod chat;
pub mod chat_language;
pub mod class_finder;
pub mod context;
pub mod extras;
pub mod failure;
pub mod film_recorder;
pub mod greeting;
pub mod hookless;
pub mod jvm;
pub mod mc;
pub mod minecraft_util;
pub mod mod_list;
pub mod modern;
pub mod players;
pub mod presence;
pub mod runtime;
pub mod sampler;
pub mod servers;
pub mod throws;
pub mod utilities_runtime;
pub mod world_render;

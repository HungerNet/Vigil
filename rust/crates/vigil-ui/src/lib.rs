//! Vigil's UI toolkit (docs/plans/DRAWING.md): shapes (`gfx`) and typography (`font`) write a list of triangles (`draw`), which a
//! back end draws: old OpenGL (`gl1`), modern OpenGL (`gl3`), the game itself, or memory for the tests (`soft`; `stage` compares two).
//! Themes, icons, motion, sounds and the widget toolkit (`widgets`); and the gallery's scene language (`gallery`) that
//! `vigil-preview` interprets.
//!
//! It draws `Vigil.dll`'s interface under `vigil-app` (built there without the embedded fonts: the host passes the DLL's font
//! resources). All `unsafe` code is in `sys` (the Win32, WGL, OpenGL, GDI, winmm, clipboard and CRT bindings).

pub mod anim;
pub mod cpp;
pub mod draw;
pub mod flat;
pub mod font;
pub mod gallery;
pub mod gfx;
pub mod gl;
pub mod gl1;
#[cfg(windows)]
pub mod gl3;
pub mod icons;
pub mod png;
pub mod soft;
pub mod sound;
#[cfg(windows)]
pub mod stage;
#[cfg_attr(not(windows), path = "elsewhere.rs")]
pub mod sys;
pub mod theme;
pub mod truetype;
pub mod widgets;

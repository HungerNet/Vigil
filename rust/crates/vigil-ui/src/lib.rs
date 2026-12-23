//! Vigil's UI toolkit (RUST_PLAN.md P7B, docs/plans/DRAWING.md): shapes (`gfx`) and typography through GDI glyph
//! outlines (`font`) write a list of triangles (`draw`), which a back end draws: old OpenGL (`gl1`), or in
//! memory for the tests (`soft`; `stage` compares the two). Themes, icons, motion, sounds and the widget
//! toolkit (`widgets`), first ported from the C++ toolkit in `src/ui`; and the gallery's scene language
//! (`gallery`) that `vigil-preview` interprets.
//!
//! Since P7C it draws `Vigil.dll`'s interface under `vigil-app` (built there without the embedded
//! fonts: the host passes the DLL's font resources). All `unsafe` code is in `sys` (the Win32, WGL,
//! OpenGL, GDI, winmm, clipboard and CRT bindings).

pub mod anim;
pub mod cpp;
pub mod draw;
pub mod flat;
pub mod font;
pub mod gallery;
pub mod gfx;
#[cfg(windows)]
pub mod gl;
#[cfg(windows)]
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

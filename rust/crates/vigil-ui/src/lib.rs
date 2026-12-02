//! Vigil's UI toolkit in Rust (RUST_PLAN.md P7B, P7B_PLAN.md): the renderer on fixed-function
//! OpenGL (`gfx`), typography through GDI glyph outlines (`font`), themes, icons, motion, sounds and
//! the widget toolkit (`widgets`) — ported expression for expression from `src/ui`, so that they issue
//! the C++ toolkit's GL calls with the same values and draw the same pixels — and the gallery's scene
//! language (`gallery`) that `vigil-preview` and `VigilPreview --gallery` both interpret.
//!
//! Not linked into `Vigil.dll` (P7B changes nothing in the DLL); the pages, the HUD and the shell
//! follow in P7C. All `unsafe` code is in `sys` (the Win32, WGL, OpenGL, GDI and winmm bindings).

pub mod anim;
pub mod cpp;
pub mod font;
pub mod gallery;
pub mod gfx;
pub mod icons;
pub mod png;
pub mod sound;
pub mod sys;
pub mod theme;
pub mod widgets;

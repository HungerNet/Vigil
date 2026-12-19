//! Vigil's UI toolkit in Rust (RUST_PLAN.md P7B, P7B_PLAN.md): the renderer on fixed-function
//! OpenGL (`gfx`), typography through GDI glyph outlines (`font`), themes, icons, motion, sounds and
//! the widget toolkit (`widgets`) — ported expression for expression from `src/ui` (the C++ toolkit, removed
//! in two steps: the interface at P7C-1, the rest with the C++ launcher at the P8 completion), so that they
//! issue the C++ toolkit's GL calls with the same values and draw the same pixels — and the gallery's scene
//! language (`gallery`) that `vigil-preview` and `VigilPreview --gallery` both interpret.
//!
//! Since P7C it draws `Vigil.dll`'s interface under `vigil-app` (built there without the embedded
//! fonts: the host passes the DLL's font resources). All `unsafe` code is in `sys` (the Win32, WGL,
//! OpenGL, GDI, winmm, clipboard and CRT bindings).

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

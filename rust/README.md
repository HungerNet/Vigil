# Vigil's Rust workspace

Everything Vigil does is in these crates. How they work together is in [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md), why they are as
they are in [docs/DESIGN.md](../docs/DESIGN.md), how they are tested in [docs/VALIDATION.md](../docs/VALIDATION.md).

| Crate | What |
|---|---|
| `vigil-dll` | `Vigil.dll` (Linux: `libvigil.so`, macOS: `libvigil.dylib`): its entry, and the join of the platform with the runtime |
| `vigil-platform` | The thread the DLL starts, the search for the game's window, its messages, the `SwapBuffers` hook |
| `vigil-handshake` | What Vigil Inject and `Vigil.dll` tell each other, and how much a window looks like the game |
| `vigil-runtime` | The game runtime: reads Minecraft, drives the engine, the services and the interface, holds the settings and the log. Programs: `vigil-runtime-harness` (replays a tape, compares with the references), `vigil-app-preview` (the interface with a simulated game) |
| `vigil-jni` | The JNI bindings, and the runtime tape: recording and replay |
| `vigil-detection` | The detection engine: checks, evidence, confidence, history, marks. No global state; the time comes from outside. Programs: `replay-check`, `vigil-parity` |
| `vigil-services` | Auto Who, the party detectors, Fast Buy's menu test, nick detection and the denickers. Program: `vigil-services` |
| `vigil-app` | The interface: pages, HUD, first start, search, records |
| `vigil-ui` | Its toolkit: drawing, fonts, themes, motion, sounds, widgets. Program: `vigil-preview` |
| `vigil-formats` | Every file format. Program: `vigil-fmt` |
| `vigil-launcher` | Vigil Inject for Windows, Linux and macOS. `vigil-launcher-harness` does its work in temporary folders |
| `vigil-attach` | How Vigil Inject comes into a game on Linux and macOS |
| `vigil-testgen` | For tests: generated sessions, the same for the same seed |
| `vigil-testgame` | For tests: a process with a game's window |

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
target\release\replay-check.exe ..\tests\traces\golden-arena.vtrace ..\tests\traces\golden-arena.expect.json --strict --engine
target\release\vigil-app-preview.exe                       # the interface in a window
```

The comparisons with the references (`tools/ci`) run from CTest: see [Build](../README.md#build).

## Rules

* The toolchain is pinned (`rust-toolchain.toml`). No third-party crates.
* `unsafe` is forbidden in `vigil-formats`, `vigil-detection`, `vigil-services` and `vigil-app`. In every other crate it is denied outside
  the modules named for it (`sys`, in `vigil-dll` its `lib.rs`), and every block says in a `SAFETY:` comment why it is right.
* Readers of files return errors and never panic. Release builds unwind, so that the guards around the parts and the runtime's entries
  can catch a panic: it never reaches the game.
* On Windows every build links the static C runtime (`.cargo/config.toml`).
* Integer arithmetic wraps in every profile.
* The engine's order of operations, its number formatting and its map order are those of the C++ program it was ported from. The
  recorded results depend on them: a change is deliberate, and its differences are looked at.

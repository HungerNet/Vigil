# Vigil — Rust workspace

The Rust side of the migration in [RUST_PLAN.md](../RUST_PLAN.md). The engine is linked into the
shipped `Vigil.dll` (`vigil_rs.lib`) and is **Vigil's detection engine**: it writes the user's files
and the UI reads a view of its state. It drove beside the C++ engine for one release (P5); the C++
engine was then removed, and what it produced on the offline instruments is kept as a frozen
reference (`../tests/fixtures/engine-reference`) that this engine is compared with on every build.

| Crate | Since | Contents |
|---|---|---|
| `crates/vigil-formats` | P2 | Every Vigil file format, byte-compatible with the C++ code: JSON layer (`json`), traces (`trace`), outcomes and their comparison (`outcome`), saved profiles (`profile`), marks (`marks`), engine schema and configuration (`config`), check catalog (`catalog`). Binary: `vigil-fmt` (canonical forms, twin of `VigilFormats`) |
| `crates/vigil-detection` | P3A, P3B | All of `src/detection` except the registry binding: the engine, a behavior-preserving port whose **entire state** is byte-identical to the C++ engine's on the corpus under 416 configurations and on generated scenarios ([P3A_PLAN.md](../P3A_PLAN.md)); and the rest ([P3B_PLAN.md](../P3B_PLAN.md)) — the user's marks (`marks`, with the file), profile capture and the profile store (`snapshot`), the cross-session history and the session journal (`session`), the "detections" log channel (`sinks`), all writing the C++ bytes. Modules mirror the C++ files (`engine`, `check`, `checks/*`, `track`, `combat`, `matchtracker`, `roster`, `session`, `marks`, `snapshot`, `evidence`, `config`, `types`, `replay`) plus the C++ semantics they need (`cpp`, `printf`, `hashorder`, `msvcsort`), the injected wall clock and local time (`clock`), the parity dump (`parity`), (P4) the shadow-mode digests (`digest`, twin of `src/shadow/digest.cpp`) and (P5) the view writer (`view`: incremental updates of the engine's state for the C++ UI, read by `src/shadow/view.cpp`) with the counted lists it relies on (`lists`: `Fifo`, `Series`). Binaries: `replay-check` (reads a trace and an outcome; `--engine` replays the trace through the Rust engine) and `vigil-parity` (twin of `VigilParity`: corpus and generated plans with their sinks and shadow digests, marks scripts) |
| `crates/vigil-services` | P6 | `src/utilities` and `src/identity` in Rust ([P6_PLAN.md](../P6_PLAN.md)): text helpers in the `"C"` locale (`text`), Auto Who, the party detectors, Fast Buy's menu test and the activity log (`utilities`), nick detection, textures, the nick pool (the same `nick_skins.inc`) and the counter parsers — the two `std::regex` patterns as matchers in MSVC's backtracking order, linear (`identity`) —, the denicker's state machine and a threaded service with an injectable fetcher and clock (`service`), the settings declaration (`settings`), the services digests (`digest`, twin of `src/shadow/services_digest.cpp`) and the services script (`script`: events and results, shared with the shadow in `Vigil.dll`). Since P7A the threaded service has a **tap** (every section as a script event with its result and the view of what it touched) and `view` (the view lines a host applies to hold an exact copy). Binary: `vigil-services` (`run`: a script natively; `settings`). Since the services switch (P7A, [P7_PLAN.md](../P7_PLAN.md)) it **drives** `Vigil.dll`'s utilities and identity tools, and since the P7A completion ([P7A_COMPLETION_PLAN.md](../P7A_COMPLETION_PLAN.md)) it is their only implementation (the C++ services were removed; their results are frozen in `tests/fixtures/services-reference`); the script gained two queries, `aw.state` and `qp.state` |
| `crates/vigil-ui` | P7B | The UI toolkit of `src/ui` in Rust ([P7B_PLAN.md](../P7B_PLAN.md)), ported expression for expression so that it issues the C++ toolkit's OpenGL calls with the same values and **draws the same pixels**: the renderer on fixed-function OpenGL 1.x (`gfx`: shapes by feathered strips, shadows, arcs, polygons, textures, the backdrop blur, clip/alpha/offset stacks), typography through GDI glyph outlines with the embedded Inter faces (`font`), the nine themes, accents, the Custom theme and crossfades (`theme`), the 78 icons and the mark (`icons`), easing, springs and the motion language (`anim`), the synthesized sounds (`sound`), and the widgets with keyboard focus and numeric entry (`widgets`); the C++ semantics they need (`cpp`: `std::max`/`min`/`clamp`, truncation, `lround`, UCRT `printf` via `vigil-detection`); the gallery's scene language (`gallery`, twin of `tools/preview/gallery.cpp`) and the preview's PNG writer (`png`). `sys.rs` holds the Win32, WGL, OpenGL, GDI and winmm bindings — the crate's only `unsafe`. Since P7C it also holds the clipboard, `localtime_s`, the frame guard of a failed frame (`Renderer::abort_frame`) and host-provided fonts (feature `embedded-fonts`, on by default, off in `Vigil.dll`, which passes its font resources). Binary: `vigil-preview` (`--gallery <scene>`, twin of `VigilPreview --gallery`). Linked into `Vigil.dll` since P7C, under `vigil-app` |
| `crates/vigil-app` | P7C | The interface of `src/ui` in Rust ([P7C_PLAN.md](../P7C_PLAN.md)), ported expression for expression onto `vigil-ui`, **drawing `Vigil.dll`'s interface** (the C++ one is the hidden fallback for one release): the shell (`app`: rail, top bar, keys, menu lifecycle, alerts), the pages (`pages/`: overview, players with the profile tabs, evidence, records, checks, utilities, settings, status), the HUD, onboarding, search, the records service (saved profiles over `vigil-detection`'s `SnapshotStore`), the suspicion language, the setting rows (`rows`), the settings cache and `liveConfig` (`settings`), navigation state and the marks edits applied after the frame (`state`). It reads the Rust engine directly; what stays C++ it reads through the **host bridge** (`host`, `wire`: queries and actions answered with length-prefixed records; a per-frame cache). `unsafe` is forbidden |
| `crates/vigil-ffi` | P4, P5, P6, P7A, P7C | The C ABI (version 5; P6 added the services handle, `vigil_rs_services_*`; P7A the identity handle, `vigil_rs_identity_*`, the threaded identity service with the host's callbacks — settings, transport, log, tap, clock — in `VigilRsIdentityHost`; P7C the interface, `vigil_rs_ui_*`, with the host's query and action callbacks and fonts in `VigilRsUiHost`), built as `vigil_rs.lib` (`staticlib`) and linked into `Vigil.dll` ([P4_PLAN.md](../P4_PLAN.md) §3.2, [P5_PLAN.md](../P5_PLAN.md) §3.3; C declaration `src/shadow/vigil_rs.h`). `abi.rs` is the **only module of `vigil_rs.lib` with `unsafe` code** (reading the boundary structs and UTF-16 paths, the exports); every entry point catches panics and poisons its handle; inputs are validated and bounded; outputs are digests and Rust-owned buffers (dump, view update, log queue). `handle.rs` is the engine behind a handle: as the driving engine (`set_paths`: the user's files; its log lines queued for the host) — what the host uses — or as the P4 shadow (no path, no sink; kept in ABI 2, unused since the C++ engine was removed) |

Tests of `vigil-detection`: `detection.rs`, `validation.rs`, `records.rs` mirror the C++ suites
test for test (same names, same expectation counts, same frames — `tools/ci/test_parity.py`), on a
port of the simulator (`tests/common`: `sim.rs`, `scenarios.rs`, the C++ tests' random number
generators in `rng.rs`); `properties.rs` property-tests the invariants of docs/VALIDATION.md §5;
`sinks.rs` checks the sinks against committed C++ files; `foundations.rs`, `declaration.rs`,
`engine.rs`, `replay_check.rs` are the P3A checks. `vigil-ffi/tests/abi.rs`: the boundary layout,
a frame through the ABI drives the engine exactly as the frame itself (NaN, −0, non-UTF-8
included), hostile inputs are refused and never panic, a panic is caught and poisons; ABI 2: the
driving role writes the files and frames its view updates, hostile paths and marks are refused, the
log queue is bounded; ABI 3: a services script through the ABI equals the native runner, hostile scripts are refused atomically, a services panic is caught and poisons; ABI 4: the identity handle calls the host's callbacks, its views are exact, hostile input is refused, a panic in a call poisons it, a worker panic is reported, a free never waits for a request in flight.

Tests of `vigil-services`: `features.rs` mirrors the C++ `features` suite test for test (in the test parity matrix), `fixtures.rs` checks every text function, the settings declaration and the nick pool against `../tests/fixtures/services` (written by the C++ services before they were removed; frozen), `robustness.rs` feeds every parser and the script runner hostile input, `tap.rs` (P7A) proves the threaded service's tap complete (its events replay to its results) and its views exact (a copy rebuilt from them has every section's digest), and that a worker panic is caught and reported; `queries.rs` (P7A completion) the two state queries.

Tests of `vigil-ui` (P7B; no window, no OpenGL): `fixtures.rs` checks the CRT math the toolkit calls, every theme, sound and motion curve against `../tests/fixtures/ui` (written by `VigilUiFixtures`, the C++ toolkit), `gallery.rs` parses every committed scene, refuses every hostile one and decodes the PNG writer's output. The pixels themselves are compared by `tools/ci/toolkit_parity.py` (needs OpenGL framebuffer objects; docs/VALIDATION.md §14).

Tests of `vigil-app` (P7C; no window, no OpenGL): `ui_logic.rs` mirrors the C++ `ui_logic` suite in full (moved here from `vigil-ui`: the toolkit tests and the pages' *uncertain finding language*; in the test parity matrix), `hostile_host.rs` feeds hostile host records to every decoder and checks the frame cache. `vigil-ffi/tests/ui_abi.rs`: ABI 5 with null and hostile arguments, and a panic poisons the interface. The interface itself is compared with the C++ one by `tools/ci/page_parity.py`, `ui_workflows.py` and `ui_switch.py` (docs/VALIDATION.md §15).

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
target\release\replay-check.exe ..\tests\traces\golden-arena.vtrace ..\tests\traces\golden-arena.expect.json --strict --engine
target\release\vigil-fmt.exe canon profile some.vigil-profile.json out.json --schema ..\tests\fixtures\engine-schema.json
# parity with the C++ engine's recorded outputs and its tests (needs a C++ build; docs/VALIDATION.md §9–§12)
python ..\tools\ci\engine_parity.py --cpp ..\build\Release\VigilParity.exe --rust target\release\vigil-parity.exe --reference ..\tests\fixtures\engine-reference --work parity-work
python ..\tools\ci\test_parity.py --cpp-dir ..\build\Release --rust-dir .
python ..\tools\ci\services_parity.py --cpp ..\build\Release\VigilServices.exe --rust target\release\vigil-services.exe --reference ..\tests\fixtures\services-reference --work services-work
python ..\tools\ci\toolkit_parity.py --cpp ..\build\Release\VigilPreview.exe --rust target\release\vigil-preview.exe --scenes ..\tests\fixtures\ui\gallery --work toolkit-work
target\release\vigil-preview.exe --gallery ..\tests\fixtures\ui\gallery\controls.scene --theme 3 --scale 1.5 --png controls.png
# the staticlib on its own (CMake does this with -DVIGIL_RUST_ENGINE=ON)
cargo build --release -p vigil-ffi --lib
```

Rules (RUST_PLAN §5, §11): the toolchain is pinned (`rust-toolchain.toml`); `unsafe` is forbidden
in `vigil-formats`, `vigil-detection`, `vigil-services` and `vigil-app`, in `vigil-ffi` denied everywhere but `abi.rs`, and in
`vigil-ui` denied everywhere but `sys.rs` (the platform bindings); in both modules every block carries a `SAFETY:` comment (`clippy::undocumented_unsafe_blocks`); no third-party
crates without a reason recorded in the plan; parsers return errors and never panic; release
builds unwind (`panic = "unwind"`, checked by the DLL before it starts the engine) so the FFI
boundary can catch panics; every build links the static CRT (`.cargo/config.toml`, `+crt-static`,
as the C++ `/MT` — CMake refuses to build the DLL without that file), so the CRT fixtures prove the
runtime the DLL uses; integer arithmetic wraps in
every profile, as the C++ engine's does. The engine is ported expression for expression (same
operation order, same `float`/`double` promotions, STL `max`/`min`/`clamp` semantics, MSVC
container and sort order). The C++ engine is removed (P5 complete): refactoring is now possible, as
deliberate, reviewed changes measured against the frozen reference (TECH_DEBT lists the candidates). The
engine's lists that a view follows (timeline, debug lines, recent speeds and reaches, confidence
histories) are `Fifo`/`Series`, which allow no mutation the view cannot follow. Wall-clock time
and local time are injectable (`clock`); in the DLL the engine reads the system clock, as the C++
engine did, and its log timestamps come from the host. The C++ ↔ Rust contracts and their fixtures are described in
[docs/VALIDATION.md §8–§11](../docs/VALIDATION.md).

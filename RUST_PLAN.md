# Vigil — Rust Feasibility Study & Migration Roadmap

> Stage 2 of the 1.0-dev.9 pass. **No Rust code was written and no system was ported.** This
> document decides whether, how and in what order Vigil should become a 100 % Rust project, and
> what has been prepared so that the migration can be carried out safely — by Claude, in future
> passes — without losing detection quality, reliability or user experience.
>
> **Status:** P1 (engine configuration) and P2 (Rust toolchain and formats) are complete —
> [P1_PLAN.md](P1_PLAN.md), [P2_PLAN.md](P2_PLAN.md), [docs/RUST_P1_P2_REPORT.md](docs/RUST_P1_P2_REPORT.md).
> **P3 is complete.** It was split into P3A and P3B ([P3_PLAN.md](P3_PLAN.md) §5: one phase would
> be more than twice P1 + P2 and would mix two kinds of proof). P3A (engine port, differential
> proof) — [P3A_PLAN.md](P3A_PLAN.md), [docs/RUST_P3A_REPORT.md](docs/RUST_P3A_REPORT.md). P3B
> (test parity, property tests, the rest of `detection/`) — [P3B_PLAN.md](P3B_PLAN.md),
> [docs/RUST_P3B_REPORT.md](docs/RUST_P3B_REPORT.md). **P4 is complete** ([P4_PLAN.md](P4_PLAN.md),
> [docs/RUST_P4_REPORT.md](docs/RUST_P4_REPORT.md)): the engine ran in shadow mode in `Vigil.dll`
> for one release (1.0-dev.16/17) and the live checklist sessions showed no differences
> (LIVE_VALIDATION L20, on the user's report). **P5 is complete** ([P5_PLAN.md](P5_PLAN.md),
> [docs/RUST_P5_REPORT.md](docs/RUST_P5_REPORT.md); completion:
> [P5_COMPLETION_PLAN.md](P5_COMPLETION_PLAN.md),
> [docs/RUST_P5_COMPLETION_REPORT.md](docs/RUST_P5_COMPLETION_REPORT.md)): the Rust engine drove
> Vigil for one release (1.0-dev.18–20) with no regression reports (L21, on the user's report), and
> the **C++ engine has been removed** — the standby, the fallback and the dual-engine parity
> infrastructure with it; its last outputs are kept as a frozen reference that every build is
> compared with. **The Rust engine is Vigil's only detection engine.** **P6 is complete**
> ([P6_PLAN.md](P6_PLAN.md), [docs/RUST_P6_REPORT.md](docs/RUST_P6_REPORT.md)): the utilities and
> identity tools are a Rust crate (`vigil-services`), equal to the C++ services on every event and
> every request of 1 000 generated sessions and on every text function, with the feature tests
> mirrored; they ran beside the C++ services in `Vigil.dll` in shadow mode, and the shadow release
> (1.0-dev.22) showed no differences and no regressions (LIVE_VALIDATION L23, with L22; the user's
> report). **P7 is complete** ([P7_PLAN.md](P7_PLAN.md)). Its scope audit split it into **P7A** (the
> services switch), **P7B** (UI toolkit and the Rust preview harness) and **P7C** (pages, HUD, shell
> and the UI switch) — P7_PLAN §2.3. **P7A is complete**: the switch
> ([docs/RUST_P7A_REPORT.md](docs/RUST_P7A_REPORT.md)) shipped in 1.0-dev.23 — the Rust services drove
> Vigil with the C++ services as the standby — and at the completion
> ([P7A_COMPLETION_PLAN.md](P7A_COMPLETION_PLAN.md),
> [docs/RUST_P7A_COMPLETION_REPORT.md](docs/RUST_P7A_COMPLETION_REPORT.md)) **the C++ services were
> removed**, the standby, the fallback and the P6 shadow with them; what they produced on the generated
> sessions is a frozen reference every build is compared with. The live item of the switch (L24) was
> not reported: the completion proceeded on the user's decision, and the release that carries it runs
> L25. **The Rust services are Vigil's only utilities and identity tools.** **P7B is complete**
> ([P7B_PLAN.md](P7B_PLAN.md), [docs/RUST_P7B_REPORT.md](docs/RUST_P7B_REPORT.md)): the UI toolkit is a
> Rust crate (`vigil-ui`) that draws the C++ toolkit's pixels exactly — every gallery scene × all 9
> themes × 2 scales, zero differing bytes — with `ui_logic` mirrored, and the Rust preview harness
> (`vigil-preview`) renders the gallery; nothing in `Vigil.dll` changed. **The P7C switch is done**
> ([P7C_PLAN.md](P7C_PLAN.md), [docs/RUST_P7C_REPORT.md](docs/RUST_P7C_REPORT.md)): every page, the HUD,
> onboarding, the shell, search and records are a Rust crate (`vigil-app`) that **drives `Vigil.dll`**
> through ABI 5, reading the Rust engine directly, with the C++ interface as the hidden fallback
> (`diagnostics.cppUi`) and take-over partner for one release; both interfaces draw the same pixels
> and do the same things on every view × 9 themes × 2 scales, workflow, key sequence and search query
> of the instruments (tolerance 0), at no greater frame cost. L26 completed successfully on it (the
> user's report). **The P7C completion is split in three** ([P7C_COMPLETION_PLAN.md](P7C_COMPLETION_PLAN.md)
> §2): its audit found that the C++ interface could go, but the engine model and the views cannot yet
> (the runtime still reads the view for chat alerts, the briefing and the highlight — a change of data
> source that needs its own switch) and the C++ toolkit cannot before P8 (the launcher draws with it).
> **P7C-1 is done** ([docs/RUST_P7C_COMPLETION_REPORT.md](docs/RUST_P7C_COMPLETION_REPORT.md)): the C++
> interface, its fallback and take-over were removed (28 files); every instrument now compares the Rust
> interface with the C++ interface's frozen references; a Rust interface failure restarts it once, then
> stops it while detection continues; ABI 6. Its live item **L27 passed with no regressions** (the
> user's report). The two remaining steps of P7C's completion became the final subphase **P7D**
> ([P7D_PLAN.md](P7D_PLAN.md)). **The P7D switch is done** ([docs/RUST_P7D_REPORT.md](docs/RUST_P7D_REPORT.md)):
> the runtime (chat alerts, the chat briefing, the world highlight and its hook, `/vigil <player>`, the
> engine declaration and the configuration), the preview and the tools read the **Rust engine** through
> ABI 7 queries; the C++ view stays one release as the runtime's checked reference (compared after every
> engine call) and the hidden fallback (`diagnostics.viewQueries`). Its live item **L28 passed** on
> 1.0-dev.29 (no regressions, no runtime query differences, the fallback tested; the user's report).
> **The P7D completion is done** ([P7D_COMPLETION_PLAN.md](P7D_COMPLETION_PLAN.md),
> [docs/RUST_P7D_COMPLETION_REPORT.md](docs/RUST_P7D_COMPLETION_REPORT.md)): the C++ view, its digests,
> checks, checked reference and fallback, and the C++ engine model under it (state, declaration, marks
> store, profiles, outcomes) were removed — 45 files, 7 336 lines; ABI 8; the model suites retired
> against their records, the C++ code that stays tested by a new `host` suite — with every instrument
> green against its frozen reference on a fresh copy and 16 of 16 planted faults caught. **P7D and P7
> are complete.** Its release's live item is **L29** (passed on 1.0-dev.30, no regressions; the user's
> report). **The P8 switch is done** ([P8_PLAN.md](P8_PLAN.md), [docs/RUST_P8_REPORT.md](docs/RUST_P8_REPORT.md)):
> `Vigil.exe` is the Rust launcher (`rust/crates/vigil-launcher`) — self-check, extraction, the game
> window search, injection, the version handshake and its window on `vigil-ui` — doing and drawing what
> the C++ launcher did: 44 flow scenarios against a probe game using `Vigil.dll`'s handshake code, the
> self-check on 10 intact and damaged executables, 49 window states × 5 scales (0 differing bytes), the
> window score and every user-visible string identical to the C++ launcher and frozen as its
> references; frame cost ≤ C++; planted faults caught. Its live item **L13 passed** on 1.0-dev.31
> (injection into Lunar Client, every launcher function normal, no regressions, no antivirus warning or
> block; the user's report). **The P8 completion is done** ([P8_COMPLETION_PLAN.md](P8_COMPLETION_PLAN.md),
> [docs/RUST_P8_COMPLETION_REPORT.md](docs/RUST_P8_COMPLETION_REPORT.md)): the C++ launcher and its
> fallback, the C++ UI toolkit (`src/ui`), the C++ launcher harness, `VigilUiFixtures` and the launcher's
> half of `runtime_guard` were removed — 18 files deleted, 4 490 lines of C++ removed — after the last build that had
> them (1.0-dev.31) reproduced every UI fixture and, against the C++ launcher, every launcher reference
> and froze its frame cost; the Rust launcher passes every retained instrument against the frozen
> references alone, `Vigil.dll`'s imports and size are unchanged, the panic boundaries are unit-tested,
> and every planted fault was caught (17 behavioural faults on every run; a frame slowdown beyond the cost budget every time, one at its edge in 3 of 4 runs). **P8 is complete.** **P9 (the game runtime) is complete**
([P9_PLAN.md](P9_PLAN.md)). Its audit puts everything in `Vigil.dll` except P10's platform in scope: the
JNI adapter and runtime, the bootstrap's JNI, the registry, log and transport, and the C++ drivers and
bridges. It makes JNI checkable offline with three instruments: a **runtime tape** (recorded real
traffic, replayed strictly against Rust), a **probe game** (the product DLL in a real JVM under
`-Xcheck:jni`) and a **live JNI shadow** (the Rust adapter reads Lunar beside the C++ one, read-only,
tolerance 0). It ran in three stages with three releases: build and shadow (1.0-dev.33, done, L30 passed: [report](docs/RUST_P9_REPORT.md)), the
switch (1.0-dev.34, done, L31 passed) and the completion (1.0-dev.35, done, L32 passed), each live item on one
Lunar Client build (the user's decision, P9_PLAN §8). In the completion
([P9_COMPLETION_PLAN.md](P9_COMPLETION_PLAN.md), [report](docs/RUST_P9_COMPLETION_REPORT.md)) the C++ runtime, everything that
only served it and the two switches were removed (112 files, 24 464 lines of C++). What stayed was the C++ platform
over one Rust library; **P10** ([report](docs/RUST_P10_REPORT.md)) made that Rust too.

Contents: §1 Summary · §2 Current architecture · §3 Why Rust (and why not) · §4 Layer-by-layer
feasibility · §5 JNI, injection, hooks and platform integration · §6 Migration strategy and
interop · §7 Roadmap · §8 Validation requirements · §9 Risks · §10 Preparation completed in
1.0-dev.9 · §11 Working agreements for future passes.

---

## 1. Summary

| Question | Answer |
|---|---|
| Is a full Rust Vigil feasible? | **Yes.** Every layer has a mature Rust equivalent (`jni`, `windows`, `gl`/`glow`, `serde`). Nothing in Vigil depends on a C++-only capability. |
| Is it worth it? | Yes for the detection core (largest correctness surface, most churn, best test leverage); yes eventually for the rest, mainly for one language, memory safety in an injected DLL, and Cargo's tooling. The value is lowest — and the risk highest — at the JNI and hook boundary. |
| Safest order | **Detection engine first, platform hooks last.** Not JNI first: the JNI adapter and hooks can only be validated inside Lunar Client, while the engine can be proven behaviorally equivalent offline using traces, replay outcomes, generated scenarios and parity validation. |
| Interop model | Strangler pattern behind a narrow C ABI: a Rust `staticlib` linked into the existing DLL, one subsystem at a time, each proven behaviorally equivalent before it replaces the C++ one. |
| Key enabler | The engine is a pure function of a `WorldFrame` sequence + settings (§10). Traces make C++ and Rust outputs directly comparable. |
| Highest risks | Floating-point parity of the engine; Rust panics crossing into the JVM/game; behavior of hooks and JNI under Lunar that can only be observed live; antivirus heuristics on a new binary shape. |
| Estimated scale | ~24 k lines of C++ (excluding tests/tools): detection 5.5 k, UI 10.5 k, game 5.5 k, platform 1.3 k, services 1.4 k, core 0.8 k. |

## 2. Current architecture (as of 1.0-dev.9)

Full description: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

| Layer | Lines | Files | Nature | External surface |
|---|---|---|---|---|
| `core/` (json, log, paths, settings) | 767 | 8 | Utilities + global settings registry | Filesystem, `SHGetKnownFolderPath` |
| `detection/` | 5 506 | 35 | Pure, deterministic, single-threaded | None (std only) |
| `utilities/` | 470 | 2 | Pure logic + small state machines | None (runtime glue lives in `game/`) |
| `identity/` + `net/` | 919 | 5 | Pure helpers + a worker thread + WinHTTP | HTTPS (Mojang, Bordic) |
| `ui/` | 10 461 | 35 | Immediate-mode UI over OpenGL 1.x, GDI glyph rasterization, winmm | OpenGL, GDI, clipboard, shell |
| `game/` | 5 531 | 22 | JNI adapter: ~1 300 JNI call sites, ~30 obfuscated-name fallbacks, bytecode shims | The JVM inside Lunar |
| `platform/` | 1 308 | 6 | DllMain, SwapBuffers IAT hook, WndProc subclass, launcher, runtime guard | Win32 process/module APIs |
| tests / tools | 3 358 | 13 | 5 suites (511 expectations), preview, replay, CI scripts | — |

**Maintainability today.** The layering is clean and now linker-enforced (`vigil_core` →
`vigil_detection` / `vigil_services` → `vigil_ui` → DLL/exe). Since P1 the engine reads its
parameters only from an `EngineConfig` snapshot (no globals); the remaining coupling that
complicates a port is that the UI reads `PlayerRecord`s directly from the engine.

## 3. Why Rust — and why not

**Benefits**

| Benefit | Where it matters most |
|---|---|
| Memory safety in an injected DLL: a use-after-free or overflow crashes the *user's game* | `game/` (global refs, string buffers), `ui/` (immediate-mode state), `platform/` |
| Fearless concurrency | Identity worker, any future background analysis |
| Cargo: tests, benches, fuzzing (`cargo fuzz`), property tests (`proptest`), clippy | Detection (property tests for confidence invariants), parsers (traces, snapshots, JSON from other people) |
| `serde` instead of a hand-written JSON layer | Settings, marks, snapshots, traces |
| Enums with data, exhaustive `match` | Phases, evidence roles, check categories, UI state machines |
| One language for the whole project | Long-term maintenance by Claude |

**Costs and honest limits**

* The C++ code is not unsafe by accident: it is small, tested and works in game. A port buys
  safety and tooling, not features.
* The JNI and hook layers are *inherently* `unsafe` in Rust too; the benefit there is smaller and
  the validation cost is the highest (live only).
* Two toolchains during the transition (MSVC + rustc), mixed builds, FFI glue.
* A new binary shape may change antivirus heuristics for an injected DLL (§9).
* The UI is the largest layer and has no correctness risk; porting it is mostly effort.

**Conclusion.** Migrate, but in the order that maximizes value per unit of risk: the engine first
(highest value, fully verifiable offline), the platform boundary last (lowest value, verifiable only
live).

## 4. Layer-by-layer feasibility

| Layer | Rust approach | Complexity | Risk | Verifiable offline? | Order |
|---|---|---|---|---|---|
| Detection engine | Plain Rust crate `vigil-detection`; same structs; `f64` math | M (5.5 k lines, 11 checks) | **Medium**: float parity, subtle state | Yes, via traces, replay outcomes, generated scenarios and parity validation | **1st** |
| Records & formats (marks, snapshots, traces, outcomes) | `serde` structs mirroring the formats | S | Low: formats are versioned and tested | Yes (round trips, fixtures) | 1st (with engine) |
| Utilities logic | Plain Rust | S | Low | Yes (feature tests) | 2nd |
| Identity + network | `ureq`/`reqwest` with rustls, or WinHTTP via `windows` | S–M | Low–medium: TLS stack choice, proxy behavior | Mostly (fetcher is injectable) | 2nd |
| Core (settings registry, log, paths) | `serde` + a typed registry; `directories`/`windows` for paths | S | Low, but cross-cutting | Yes | Grows with each phase |
| Launcher (`Vigil.exe`) | `windows` crate; same embed-and-extract design | M | Medium: injection path, AV heuristics | Partly (`--self-check`), injection only live | 4th |
| UI | Port the immediate-mode toolkit as is; `gl`/`glow`; keep GDI rasterization via `windows` first | **L** (10.5 k) | Medium: visual regressions | Yes, via preview screenshot diffs | 3rd |
| Game adapter (JNI) | `jni` crate; same bindings table, same fallbacks | **L** (1 300 call sites) | **High**: only observable in Lunar | No | 5th |
| Hooks + DllMain | `windows` crate; IAT patching and WndProc subclassing by hand | M | **Highest**: crashes the game if wrong; loader-lock rules | No | **Last** |

## 5. JNI, injection, rendering hooks and platform integration

| Piece | What it does today | Rust feasibility | Risk | Stay in C++ until |
|---|---|---|---|---|
| **Injection** (`launcher.cpp`) | `CreateRemoteThread(LoadLibraryW)` into the game, events + shared memory handshake | Straightforward with `windows` | Medium: AV heuristics may treat a Rust launcher differently; behavior otherwise identical | Phase 4 (after the UI, before JNI) |
| **DllMain / bootstrap** | Spawns the bootstrap thread, attaches to the JVM, defines the pump class | Feasible; `DllMain` must stay minimal (loader lock) | High: loader-lock deadlocks, thread attach | Last phase — except the bootstrap's **JNI steps** (attach, the Minecraft class and loader, the pump class and its native, scheduling), which move with the JNI layer in P9 (P9_PLAN G5); the thread, the claim and the window wait stay for P10 |
| **SwapBuffers IAT hook** | Patches import slots of loaded modules (skipping overlays) to call Vigil before present | Feasible with `windows` + `unsafe` | **Highest**: wrong patch = game crash; interaction with other overlays | Last phase |
| **WndProc subclass + probe** | Routes input while the menu is open; re-hooks only when out of the chain | Feasible | High: recursion with other tools (fixed in dev.8; must not regress) | Last phase |
| **JNI adapter** (`game/`) | Resolves classes/fields/methods by MCP name with confirmed obfuscated fallbacks; reads entities each tick; global refs; exception clearing | `jni` crate covers everything used (`GetFieldID`, `Call*Method`, global/weak refs, `DefineClass`, `RegisterNatives`) | **High**: 1 300 call sites, only verifiable live; `JNIEnv` is thread-bound; every exception must be cleared | Phase 5 |
| **Bytecode shims** (`java/` → `bytecode/*.h`) | `VigilClientPump`, menu host screen, render hooks defined into Lunar's loader | Unchanged: bytes are data; `include_bytes!` | Low | Moves with JNI |
| **Rendering** (`ui/gfx`, fonts) | OpenGL 1.x immediate drawing in the game's context; GDI glyph atlas | `gl` bindings work in a foreign context; GDI via `windows` | Medium: GL state leakage into the game (must save/restore exactly as today) | Phase 3 |
| **Clipboard, shell, PlaySound** | Win32 calls | Trivial with `windows` | Low | With the UI |

**Panic policy (non-negotiable).** Every `extern "C"`/`extern "system"` entry point (JNI natives,
hook callbacks, WndProc, exported functions) wraps its body in `std::panic::catch_unwind` and
converts a panic into "do nothing this frame" plus a log line. The crate is built with
`panic = "unwind"` so this is possible; `panic = "abort"` would turn any bug into a crash of the
user's game.

**Why not JNI first.** It is tempting because JNI is where C++ is most dangerous. But it is also
where a port can be checked least: there is no offline oracle for "Lunar returned the right
field". Porting it first would replace well-tested, live-confirmed code with code that can only be
confirmed by hand, one release at a time, while giving no leverage to the rest of the migration.
The engine, by contrast, can be proven equivalent on every commit.

## 6. Migration strategy and interop

### 6.1 Strangler pattern with a narrow C ABI

```
Vigil.dll (C++)                                   vigil_rs.lib (Rust staticlib)
┌──────────────────────────────┐   C ABI        ┌─────────────────────────────────┐
│ game/ sampler → WorldFrame   │──────────────▶ │ vigil_engine_frame(&FrameFfi)   │
│ ui/ reads records            │◀────────────── │ vigil_engine_records_since(rev) │
│ settings registry            │──────────────▶ │ vigil_engine_set_config(json)   │
└──────────────────────────────┘                └─────────────────────────────────┘
```

* **Boundary types are flat and versioned**: `FrameFfi`/`PlayerFrameFfi` are `#[repr(C)]` mirrors
  of `WorldFrame`/`PlayerFrame` (strings as `ptr+len`), generated headers via `cbindgen`, a
  `vigil_abi_version()` checked at startup.
* **Outputs cross as data, not pointers**: the UI keeps its C++ `PlayerRecord` mirror, updated
  incrementally from the engine's `Session::revision()` (only changed records are serialized). This
  keeps the UI port independent of the engine port. ✅ P5: the **view** (`src/shadow/view.*`,
  `vigil-detection/src/view.rs`) — a C++ `Engine` that never computes, updated after every Rust call
  with only what changed (changed records by a signature of every field; list items by id or by the
  push counts of `Fifo`/`Series`, exact by construction), and proven equal to the Rust engine after
  every call with the P4 digests.
* **Settings cross as one config document** (JSON or a flat key/value array) on change, replacing
  the `Setting*` reads inside checks (preparation step P1, §7). ✅ P1: `EngineConfig` +
  `configToJson` (`vigil-engine-config` format 1); the C++ host already hands the engine a new
  snapshot between frames (`SettingsSync`), which is exactly where `vigil_engine_set_config` will go.
* `cxx` was considered; a hand-written C ABI is preferred because the boundary is small, data-only
  and must be stable across many releases with two independent build systems.

### 6.2 Build integration

* Cargo workspace under `rust/` (`vigil-detection`, `vigil-formats`, later `vigil-ui`, `vigil-game`).
* CMake invokes `cargo build --release --target x86_64-pc-windows-msvc` (via `corrosion` or a
  custom command) and links the `staticlib` into `Vigil.dll`; the same CRT (`/MT`) on both sides.
* CI adds `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and the parity job (§8).

**Status after P2:** the workspace exists (`rust/`, toolchain pinned to 1.98.1 in
`rust/rust-toolchain.toml`, `unsafe_code = "forbid"`, `panic = "unwind"`, no third-party crates);
`-DVIGIL_BUILD_RUST=ON` builds it from CMake with a custom command and adds the Rust tests and the
C++ ↔ Rust round trips to CTest; CI runs fmt, clippy, tests, the round trips and `replay-check` in
the required build job. Linking a `staticlib` (and `corrosion` vs. the custom command) is decided
in P4, when there is something to link.

**Status after P3A:** `crates/vigil-detection` holds the engine (no dependencies besides
`vigil-formats`); `replay-check` moved there and gained `--engine`; `vigil-parity` is the twin of
`VigilParity`. CI adds `replay-check --strict --engine` and `tools/ci/engine_parity.py` (corpus ×
416 configurations and 1 000 generated scenarios, full state, byte for byte) to the required build
job; CTest runs the same with `-DVIGIL_BUILD_RUST=ON`.

**Status after P3B:** `vigil-detection` holds all of `src/detection` except the registry binding
(marks with their file, profile capture and store, history, journal, "detections" log channel),
with the wall clock and local time injected by the host (`clock`). `engine_parity.py` also compares
every generated scenario's sinks and 300 marks scripts; `tools/ci/test_parity.py` (CI build job,
CTest `test_parity`) requires every C++ engine test to have a passing Rust twin of the same name
with the same expectations and the same frames. Still no dependencies, no `unsafe`.

**Status after P4:** decided — a custom command, not `corrosion` (no third-party build tooling; one
`cargo build -p vigil-ffi --lib` with its inputs declared). `-DVIGIL_RUST_ENGINE=ON` builds
`vigil_rs.lib` (crate `vigil-ffi`, `staticlib` + `rlib`) and links it, with the system libraries
Rust's `std` names (`kernel32 ntdll userenv ws2_32 dbghelp`), into `Vigil.dll`; every Rust target
links the static CRT (`rust/.cargo/config.toml`, `+crt-static`), matching `/MT`. CI configures with
it, so every release contains the shadow, and checks the DLL for the library's build string. The
boundary is hand-written (`src/shadow/vigil_rs.h`; no `cbindgen`), versioned (ABI 1) and checked at
every start by a layout digest. `unsafe` exists in exactly one module (`vigil-ffi/src/abi.rs`).
Frames cross as `#[repr(C)]` mirrors (not trace text: the trace format writes non-finite numbers
as 0); configuration and marks cross as documents; outputs are digests.

**Status after P5:** ABI 2 (`VigilRsWStr` for UTF-16 paths; `set_paths`, `set_user_marks`,
`flush_history`, `view`, `take_log`; every ABI 1 function unchanged). CMake refuses
`VIGIL_RUST_ENGINE` without `rust/.cargo/config.toml` (it was untracked after P4, so CI had built the
library on the dynamic CRT; P5_PLAN §1.3 A2). The C ABI wrapper is shared by the shadow and the
engine host (`src/shadow/rust_engine.*`).

**Status after the completion of P5:** `VIGIL_RUST_ENGINE` is on by default and required by
everything that runs an engine (the DLL, the preview, the engine-level suites, VigilParity,
VigilReplay, VigilFormats, VigilShadow); `vigil_shadow` is the engine host and the wrapper, with no
shadow. The Rust side is unchanged (ABI 2, its layout digest, the DLL marker); the shadow-role
functions stay in ABI 2, unused by the host.

**Status after P6:** `crates/vigil-services` (no dependency but `vigil-formats`, no `unsafe`): the
utilities, the identity tools with their state machine and a threaded service with an injectable
fetcher and clock, the services' settings declaration, the services digests and the *services
script* — one text language for events and results shared by the shadow, the offline harness and
the native runner (`vigil-services run`). ABI 3 adds the services handle (`vigil_rs_services_*`);
no struct changed (the layout digest is ABI 2's). CMake: `vigil_services_shadow` (the mirrors, the
identity tap's lines, the services' ABI wrapper, the shadow), linked into `Vigil.dll`;
`VigilServices` (the harness) and `services_shadow_tests`; CTest `services_shadow`,
`services_mode`, `services_parity`; CI runs `services_parity.py`, and `test_parity.py` now includes
the `features` suite. The HTTPS transport stays C++ (`net/http.cpp`) until the services switch
(P6_PLAN §3.6).

**Status after the P7A switch:** ABI 4 adds the Rust identity service behind its own handle
(`vigil_rs_identity_*`), the first boundary where Rust calls the host: `VigilRsIdentityHost` (settings,
transport, log, tap, clock callbacks; in the layout digest). The transport is decided — the C++
`net::get`, injected (P7_PLAN §3.5). CMake: `vigil_services_shadow` gains `rust_identity.cpp` and
`services_driver.cpp`; CTest `services_switch` (`VigilServices --switch`); CI checks "C ABI 4" and runs
the switch harness. `vigil-services` gains `view` and the tap; still no dependency, no `unsafe`.

**Status after P7B:** `crates/vigil-ui` (depends only on `vigil-detection`, for the UCRT `printf`) — the
toolkit, the gallery's scene language and the `vigil-preview` binary. It is the first crate with
platform bindings: `unsafe` is *denied* crate-wide and allowed in one module, `sys.rs` (Win32, WGL,
OpenGL 1.x, GDI, winmm), every block with a `SAFETY:` note, as `abi.rs` is in `vigil-ffi`. It is not a
dependency of `vigil-ffi`, so `vigil_rs.lib` and `Vigil.dll` are unchanged. CMake: `VigilPreview` gains
`gallery.cpp` (`--gallery`, `--raw`); `VigilUiFixtures` writes and checks the UI fixtures (CTest
`ui_fixtures`); CTest `toolkit_parity` (skipped, code 77, without OpenGL framebuffer objects); CI's UI
smoke job runs the toolkit parity, and `test_parity.py` now includes the `ui_logic` suite.

**Status after the P7C switch:** `crates/vigil-app` (the interface: depends on `vigil-ui`,
`vigil-detection`, `vigil-formats`, `vigil-services`; `unsafe` forbidden) is a dependency of
`vigil-ffi`, so `vigil_rs.lib` and `Vigil.dll` contain the Rust interface; `vigil-ui` is linked without
its embedded fonts (feature `embedded-fonts` off: the host passes the DLL's font resources). **ABI 5**
adds the interface's handle (`vigil_rs_ui_*`), `VigilRsUiHost` (query and action callbacks answered
with `wire` records, the font ranges) and `VigilRsUiState`, which join the layout digest; ABI 4 is
unchanged. CMake: `vigil_ui_driver` (`rust_ui.cpp`, `ui_driver.cpp`), linked into `Vigil.dll` and
`VigilPreview`; the Rust sources of `vigil-ui` and `vigil-app` join the library's inputs; CTest
`page_parity`, `ui_workflows`, `ui_switch` (skipped, code 77, without framebuffer objects); CI checks
"C ABI 5" and runs the instruments in the UI job; `ui_logic`'s Rust twin moved to `vigil-app`.

**Status after P7C-1:** the C++ interface is gone; `vigil_ui` became `vigil_toolkit` (the launcher's
drawing core, 12 files: `gfx`, `font`, `icons`, `theme`, `anim`, `motion`, `resources.h`), linked by
`Vigil.exe`, `VigilPreview` (GL helpers) and `VigilUiFixtures` — **not by `Vigil.dll`**.
`vigil_ui_driver` holds `rust_ui.cpp`, `ui_driver.cpp` and `ui_settings.cpp` (the interface's settings
declarations, moved from the C++ App); the runtime's chat language is `src/game/chat_language.cpp`, key
names `src/core/key_names.cpp` (`vigil_core`). **ABI 6** adds `vigil_rs_theme_highlight` (the world
highlight's colors from the Rust theme; no handle) and interface commands 16 (fixed tick cost, harness
only) and 17 (resume after a restart); every ABI 5 function and struct is unchanged. `VigilPreview` drives
the Rust interface only, with a reference mode (`--reference`) and the failure tests (`--fail-at
F[,F…]:P`, `--unavailable`); `--declarations` writes the settings declarations. CTest: `page_parity`,
`ui_workflows`, `toolkit_parity` compare with `tests/fixtures/ui-reference`; `ui_declarations` is new;
`ui_switch` checks restart, stop and unavailable; the C++ `ui_logic` suite is retired (its record in
`tests/test-parity.json`). CI checks "C ABI 6".

**Status after the P8 switch:** `crates/vigil-launcher` (depends on `vigil-ui` without its embedded
fonts and on `vigil-formats`; `unsafe` only in `src/sys.rs`) builds two binaries: `vigil-launcher`
(`Vigil.exe`, windows subsystem) and `vigil-launcher-harness` (its offscreen and temporary-folder twin
of the C++ `VigilLauncherHarness`). CMake compiles `assets/launcher.rc` and the generated `301 RCDATA`
line in an object library (`vigil_launcher_res`) and runs `cargo build --profile launcher -p
vigil-launcher --bins` with `VIGIL_LAUNCHER_RES`, `VIGIL_VERSION` and `VIGIL_BUILD_ID` (read by
`build.rs`: the `.res` files are linked into `Vigil.exe` only, `/MANIFEST:NO`); the `launcher` profile
inherits `release` but has its own output folder, so the workspace's `--bins` build never overwrites it.
Target `VigilApp` copies the binary to `build/<config>/Vigil.exe`. The C++ launcher is target
`VigilLauncherCpp` (`launcher.cpp` over `vigil_launcher_cpp`: `launcher_core.cpp`, the work, and
`launcher_view.cpp`, the frame — split out of `launcher.cpp` unchanged so they could be frozen).
`resources.h` moved to `assets/`; the preview's GL helpers are its own (`tools/preview/preview_gl.*`), so
`VigilPreview` no longer links `vigil_toolkit`. `Vigil.dll` signals the launcher through
`platform::signalLauncher` (the same events). CTest `launcher_parity`; CI checks that `Vigil.exe` is the
cargo-built launcher and that the C++ launcher's self-check report equals it, and uploads the C++
launcher as an artifact.

**Status after the P8 completion:** there is no C++ launcher and no C++ drawing code. Removed: target
`VigilLauncherCpp` and library `vigil_launcher_cpp` (`launcher.cpp`, `launcher_core.*`,
`launcher_view.*`), library `vigil_toolkit` (`src/ui`, 11 files), `VigilLauncherHarness`
(`tools/launcher`), `VigilUiFixtures` (`tools/ui_fixtures`) and CTest `ui_fixtures`; `runtime_guard`
keeps only the runtime's half (`claimRuntime`, `publishFailureReason`, `signalLauncher`), `paths` loses
`runtimeDirectory`, and `Vigil` no longer links `bcrypt` or `version`. `VigilLauncherProbe` links only
`vigil_core` and `runtime_guard.cpp`. `launcher_parity.py` checks the Rust launcher against
`tests/fixtures/launcher-reference` alone (now with `perf.json`, the C++ frame cost per machine);
`--cpp-dir` takes a 1.0-dev.31 build to re-record from C++ (`--freeze`, `--freeze-perf`). The UI
fixtures (`tests/fixtures/ui`) are frozen. The launcher's panic boundaries are `flow::run_guarded`
(worker) and `flow::run_window_guarded` (window), unit-tested. CI no longer builds, compares or uploads
a C++ launcher.

**Status after P10's port:** no C++ in the product. cargo links `Vigil.dll` from `vigil-dll` (profile `dll`), with
`assets/vigil.rc` compiled by CMake, as it links `Vigil.exe` from `vigil-launcher`. New crates: `vigil-dll` (the entry and the join),
`vigil-platform` (the entry thread and the hooks), `vigil-handshake` (what the launcher and the DLL agree on) and, for the launcher's
tests, `vigil-testgame`. `unsafe` is allowed in `sys.rs` of the last three and in `vigil-dll/src/lib.rs`. C ABI 10 is gone: the
runtime's entries are Rust functions (`vigil-runtime/src/sys/entries.rs`).

**Status after the P9 completion:** the only C++ in the product is `src/platform`. `Vigil.dll` is its three source
files and `vigil_runtime.lib`, which `cargo build --release -p vigil-runtime --lib` makes from all crates but
`vigil-launcher` and `vigil-testgen`. The boundary is C ABI 10 (`src/platform/vigil_runtime_abi.h` and `vigil_tape.h`); `vigil-ffi`,
the C ABI of P4–P8, is an `rlib` inside the library with no exported names, still at version 8, which is on every
tape. Removed: libraries `vigil_core`, `vigil_detection`, `vigil_services`, `vigil_runtime`, `vigil_shadow`,
`vigil_services_driver`, `vigil_ui_driver`; the C++ tools and suites. Of the options, `VIGIL_RUST_ENGINE` and
`VIGIL_BUILD_PREVIEW` are gone; `VIGIL_BUILD_RUST` builds the Rust tools and registers the tests and instruments, and CI sets
it. cargo is always needed; a JDK only for `tests/jni` and the probe game.

### 6.3 Shadow mode before switching

For the engine (and later utilities), the DLL runs **both** implementations on every frame for at
least one release: C++ drives the product, Rust runs in the shadow, and every outcome difference is
counted and logged (Status → Diagnostics shows "engine parity: N differences"). Only a release with no 
meaningful behavioral differences and successful offline parity validation may switch the default.

Observed differences must be reviewed and classified as:

- Expected implementation differences
- Benign differences
- Actual regressions

Only actual regressions block promotion.

**As implemented in P4** ([P4_PLAN.md](P4_PLAN.md) §3): the shadow mirrors the host's engine calls
(configuration, world change, frame, session reset, and the marks the UI edits) at the same points;
it compares binary digests after every frame — the *pulse* (everything in the `VigilParity` dump
that is not an unbounded list), one *sweep* slot (a record or the global lists in full; every slot
at least every 100 frames) and the *marks* — and the configuration bit for bit after every change.
"N differences" is per run: on the first difference the engines no longer hold the same state, so
the shadow stops comparing and writes a difference report (both full dumps, the first differing
line, the documents, the last 200 frames); Diagnostics shows "N frames · no differences" until
then. The classification procedure is LIVE_VALIDATION §6. Safety: the shadow never writes the C++
engine or the user's files, every Rust entry point catches panics (a panic stops the shadow, not
Vigil), it suspends itself above 2 ms per frame, and `diagnostics.engineShadow` switches it off.

**After the switch (P5)** the roles are exchanged: the Rust engine drives and the C++ engine runs
beside it as the *standby* — the same inputs, compared after every frame with the same digests,
reported in the same Diagnostics row and difference report; `diagnostics.engineShadow` still
switches the other engine off. The standby has no path; its "detections" lines are kept aside and
written only if it takes over. If the Rust engine fails (a caught panic, a refusal, a view it
cannot be shown through), the standby takes over within the same pump (*failover*); without a
standby a fresh C++ engine does (P5_PLAN §3.7). The P4 shadow remains as the C++ fallback mode.

**At the completion of P5** (one release later, no regression reports) the C++ engine was removed
with both its roles. Live, the host still checks the view against the Rust engine after every call;
a Rust failure starts a fresh Rust engine with a new session (once per game start), a second one
stops detection with the user's records kept (P5_COMPLETION_PLAN §3.2). Offline, the comparison with
the C++ engine continues against its recorded outputs (`tests/fixtures/engine-reference`).

**The services (P6)** follow the same rule: the C++ services drive and the Rust services run beside
them in `Vigil.dll` (`shadow/services_shadow.*`). Every call the runtime makes on a utility object
goes through a mirror, and every section the identity service runs under its mutex reaches a tap;
each is recorded as an event with its C++ result, and once per pump the Rust services run the pump's
events and must return the same results line for line (state digests included). The Rust services
never send a request: an identity event carries the C++ service's request and response, and the
Rust state machine must compute the same URL. On the first difference the shadow stops comparing and
writes `shadow/services-difference-<time>.txt` (the Bordic key masked); a caught panic, a refused
chunk, a tap overflow or a cost above budget stops it; `diagnostics.servicesShadow` switches it off.
Status → Diagnostics shows *Services shadow* "N events · no differences" (LIVE_VALIDATION L23). The
switch (Rust services drive, C++ standby for one release) is the first step of P7, the removal one
release later (§11.4).

**The services switch (P7A)** exchanged the roles once L23 held: the Rust services drive and the C++
services are the **standby**. Each utility call is answered by the Rust services and run by the C++
object first, the two result lines compared; the threaded Rust identity service drives the C++
`identity::Service` as a façade (its reads are a **view** of the Rust state, checked against every
section's digest) and its tap hands every section to a C++ identity service in replay mode, compared
once per pump. A difference writes a report and stops the standby while Rust keeps driving (as in P5);
a Rust failure — a caught panic or refusal, a panic on the Rust worker, a view that does not match — is
a **take-over**: the C++ services continue from the Rust state (P7_PLAN §3.6). Diagnostics *Services*:
"Rust · N events · no differences" (LIVE_VALIDATION L24). `diagnostics.cppServices` is the fallback
mode (C++ drives, the P6 shadow beside it); `diagnostics.servicesShadow` still switches the other
implementation off.

**At the completion of P7A** the C++ services were removed with both roles, the fallback mode and
the P6 shadow (both hidden settings are no longer registered). Live, the façade's view is still
checked on every section; a Rust failure restarts fresh Rust services once per game start, a second
one stops them (P7A_COMPLETION_PLAN §3.4). Offline, the comparison with the C++ services continues
against their recorded results (`tests/fixtures/services-reference`).

**The UI switch (P7C)** has no shadow: two interfaces cannot both draw the game's frame, and a hidden
one would double every action. Its evidence is offline and stronger than a shadow's — both interfaces
in one process, from the same state, frames and input, every pixel and probe compared (VALIDATION.md
§15) — and the switch keeps the C++ interface as the **hidden fallback** (`diagnostics.cppUi`) and the
**take-over partner** for one release: the C++ App is initialized beside the Rust interface and follows
it without drawing; a caught panic or refusal in any Rust interface call hands the frame to it for the
rest of that game start, with the GL state restored and the menu kept open (`shadow::UiDriver`).
Diagnostics *Interface* says which one draws. The live item is L26.

**At P7C-1** (after L26 passed) the C++ interface was removed with the fallback and the take-over;
`diagnostics.cppUi` is no longer registered. The rule follows the engine's and the services': a caught
panic or refusal in any interface call **restarts a fresh Rust interface at once** (the failing input
not replayed; an open menu reopened on Overview; alerts and the briefing already announced not
announced again), **once per game start**; a second failure **stops** it — no menu or HUD for that game
start, open requests answered in chat, the menu's host screen released — while detection, the files,
chat alerts, the chat briefing, alert sounds and the world highlight continue (P7C_COMPLETION_PLAN
§3.3). Offline, the comparison with the C++ interface continues against its frozen references
(`tests/fixtures/ui-reference`). The live item is L27 (passed).

**At the P7D switch** the runtime stopped reading the C++ view: three ABI 7 queries (the state, the
alerts after a sequence, the session's players with their marks) and the Rust declaration
(`vigil_rs_schema_document`, its warning predicates through `vigil_rs_schema_warns`) replace every
read; the host owns the configuration. The view stays one release as the **checked reference** — after
every engine call the host compares the Rust answers with the view's, field by field, and reports the
first difference (`runtime.log`, `shadow/queries-difference-*.txt`) while the runtime keeps reading
Rust — and as the hidden fallback read path (`diagnostics.viewQueries`). The live item is L28 (passed).
**At the P7D completion** the view, its checks, the fallback and the engine model were removed
(docs/RUST_P7D_COMPLETION_REPORT.md): no C++ copy of the engine's state remains; the host checks the
configuration the Rust engine runs after every call; the tools read the engine through its dump, its
digests and the ABI 8 parity readouts, and edit marks through the interface's own code (ABI 8). The
live item is L29.

## 7. Roadmap

Each phase ends with a release. No phase starts before the previous one's exit criteria hold.

| Phase | Scope | Exit criteria |
|---|---|---|
| **P0 — Preparation** ✅ (this pass) | Library split; traces + replay + outcome comparison; golden trace; determinism tests; exact JSON numbers; engine contract documented | Done (§10) |
| **P1 — Decouple config** (C++) ✅ | Checks read an immutable `EngineConfig` snapshot built from the registry on change, instead of `Setting*`; engine owns no globals | All suites + golden unchanged; config snapshot serializable — met: [P1_PLAN.md](P1_PLAN.md), [report](docs/RUST_P1_P2_REPORT.md) |
| **P2 — Rust toolchain, formats** ✅ | Cargo workspace; `vigil-formats` (traces, outcomes, snapshots, marks) with fixtures generated by the C++ side; Rust `replay-check` that reads a trace and an outcome | Rust parses every committed fixture; C++ ↔ Rust round trips identical — met: [P2_PLAN.md](P2_PLAN.md), [report](docs/RUST_P1_P2_REPORT.md) |
| **P3 — Rust engine (offline)** ✅ | Port `detection/` check by check behind the same outcome; property tests for confidence invariants; differential testing | No meaningful behavioral differences on the golden trace and on ≥ 1 000 generated scenarios. Detection outcomes, evidence generation and confidence trends must remain equivalent. Every C++ detection test mirrored. Met when **P3A and P3B** are both met ([P3_PLAN.md](P3_PLAN.md) §5) — met |
| ↳ **P3A — Engine port, differential proof** ✅ | The complete per-frame engine in Rust; engine-facing marks; differential harness; ≥ 1 000 generated scenarios; `replay-check --engine`; tick-cost benchmark ([P3A_PLAN.md](P3A_PLAN.md)) | Full engine state byte-identical to C++ on the golden trace, the corpus under all 416 configurations and ≥ 1 000 generated scenarios; golden outcome reproduced; declaration identical; deterministic; no panic on hostile input; falsification recorded — met: [report](docs/RUST_P3A_REPORT.md) |
| ↳ **P3B — Test parity, rest of `detection/`** ✅ | Rust simulator; every C++ engine test mirrored by name; property tests for the confidence invariants; full marks state machine, profile capture, history/journal/log sinks ([P3B_PLAN.md](P3B_PLAN.md)) | Test parity matrix complete and green; every invariant property-tested and falsified; sinks write the C++ bytes; P3A parity still holds — met: [report](docs/RUST_P3B_REPORT.md) |
| **P4 — Engine in the DLL (shadow)** ✅ | Link `vigil_rs.lib`; C ABI; run in shadow mode; parity counter in diagnostics | One release with no meaningful live differences across the live checklist sessions. All observed differences must be reviewed and classified. No unresolved regressions may remain. — met: implementation ([P4_PLAN.md](P4_PLAN.md) §6.1, [report](docs/RUST_P4_REPORT.md)); live: 1.0-dev.16/17, no differences (L20, the user's report; nothing to classify) |
| **P5 — Engine switch** ✅ | Rust engine drives; C++ engine kept one release as fallback (hidden setting), then deleted | No regression reports for one release; C++ engine removed. — met: implementation ([P5_PLAN.md](P5_PLAN.md) §7.1, [report](docs/RUST_P5_REPORT.md)); live: 1.0-dev.18–20, no regression reports, no differences (L21, the user's report; nothing to classify); C++ engine removed ([P5_COMPLETION_PLAN.md](P5_COMPLETION_PLAN.md), [report](docs/RUST_P5_COMPLETION_REPORT.md)): every instrument green against the C++ engine's frozen outputs, the C++ suites green through the engine host, falsification recorded |
| **P6 — Services** ✅ | Utilities and identity (fetcher injectable, same tests) | Feature tests ported and green; network behavior identical (requests logged) — met: [P6_PLAN.md](P6_PLAN.md) §7, [report](docs/RUST_P6_REPORT.md): the 7 `features` tests mirrored (52 = 52 expectations) and in the test parity matrix; on 1 000 generated sessions every event and every one of 1 613 requests identical (C++, Rust natively, Rust through the ABI; the request logs compared); every text function equal on the fixture corpus; in `Vigil.dll` in shadow mode (live: L23, the gate of the switch) |
| **P7 — Services switch + UI** ✅ | **First the services switch**: the Rust services are promoted to driving status; the C++ services remain as standby for one release and are then removed. After the switch, port widgets, pages, HUD, theme, fonts, and the preview harness to Rust. **Split into P7A, P7B, P7C** ([P7_PLAN.md](P7_PLAN.md) §2.3: the UI is 10.6 k lines, twice the engine port; one kind of proof per subphase — the services' live-gated switch, pixel parity of the toolkit, then pages and the UI switch; the services need a standby release a UI port cannot share; three is the fewest subphases that separate these) | Services: no differences in the shadow release (L23), then no regression for one release. UI: every page, workflow and user action available in the Rust UI; keyboard and accessibility tests ported. Page screenshots are compared on every page × 3 themes × 2 scales and reviewed for regressions. Visual, layout and presentation differences are acceptable, including intentional improvements, provided functionality, accessibility, workflow, readability and Vigil's overall visual identity are preserved. Met when **P7A, P7B, P7C and P7D** are met (P7D: the final subphase, [P7D_PLAN.md](P7D_PLAN.md)) — **met** (the P7D completion, [report](docs/RUST_P7D_COMPLETION_REPORT.md)) |
| ↳ **P7A — Services switch** ✅ | The Rust services drive (utilities per call; the threaded identity service with the C++ transport injected; the UI reads a checked view of its state); the C++ services stand by for one release (compared on every event; the take-over partner); then the C++ services are removed and their generated-session results frozen as a reference | L23 — **met** (1.0-dev.22, the user's report). The switch — **met**: [P7_PLAN.md](P7_PLAN.md) §8, [report](docs/RUST_P7A_REPORT.md), shipped in 1.0-dev.23. No regression for one release (**L24**) — **not reported**; the completion proceeded on the user's decision (P7A_COMPLETION_PLAN §1.2), L25 carries its checks. The C++ services removed — **met**: [P7A_COMPLETION_PLAN.md](P7A_COMPLETION_PLAN.md), [report](docs/RUST_P7A_COMPLETION_REPORT.md) (1 000 utility and 500 quiescent identity sessions, regenerated as `Vigil.dll` runs the services, reproduce the C++ services' frozen results; the frozen full sessions replay natively and through the ABI; the features suite on the product path with its counts unchanged; restart and stop proven; falsification recorded) |
| ↳ **P7B — UI toolkit and preview harness** ✅ | The render backend (OpenGL 1.x, the GDI glyph atlas), themes, icons, motion, sounds, widgets with focus and numeric entry; the Rust preview harness (toolkit gallery, fixed scenes); `ui_logic` tests ported ([P7B_PLAN.md](P7B_PLAN.md)) | Gallery and primitive screenshots × 3 themes × 2 scales within tolerance of the C++ toolkit's; `ui_logic` mirrored by name in the test parity matrix; nothing in the DLL changes — met: 10 scenes × **9** themes × 2 scales, 774 captures, **0 differing bytes** (tolerance 0); CRT math, themes, sounds and motion bit-identical; `ui_logic` mirrored (one test host-only until P7C); `Vigil.dll` unchanged but for the build ID; falsification recorded ([report](docs/RUST_P7B_REPORT.md)) |
| ↳ **P7C — Pages, HUD, shell; the UI switch** ✅ (its removal's last two steps: P7D) | Every page, the HUD, onboarding, the app shell, records/search/suspicion; the data boundary (the Rust UI reads the Rust engine and services directly; settings registry, marks store and saved profiles as P7C's audit decides); the Rust UI drives with the C++ UI as a hidden fallback for one release, then the C++ UI, the engine model and the views are removed | Every page, workflow, setting, export/import path, search path and shell action available in the Rust UI; keyboard and accessibility behavior preserved; page screenshots reviewed on every page × 3 themes × 2 scales; live checklist (L14–L16 and a UI item) green; no regression for one release; C++ UI removed. Visual and layout differences are acceptable, including intentional improvements, when functionality, accessibility, workflow, readability and visual identity are preserved. The switch — **met**: [P7C_PLAN.md](P7C_PLAN.md) §8, [report](docs/RUST_P7C_REPORT.md): every inventoried page, workflow, setting, export/import path, search path and shell action proven in the Rust UI; 62 views × **9** themes × 2 scales, 17 key sequences and 58 search queries with **0 differing pixels and probes** (tolerance 0); 13 workflows equal; switch, fallback, take-over and B1 proven; frame cost ≤ C++; falsification recorded. Live (**L26**) — **met** (1.0-dev.25, released again as 1.0-dev.28; the user's report). The removal — **split** ([P7C_COMPLETION_PLAN.md](P7C_COMPLETION_PLAN.md) §2): "C++ UI removed" reads *the C++ interface removed (P7C-1, met; L27 passed); the runtime's data boundary and the engine model and the views removed (formerly P7C-2 and P7C-3: now **P7D**); the launcher's toolkit with P8* |
| ↳ **P7C-1 — Interface removal** ✅ | The C++ interface (pages, HUD, shell, records, search, suspicion), the interface-only toolkit (widgets, sounds) and the C++ gallery removed; the fallback, the take-over and `diagnostics.cppUi` removed; what the runtime took from `src/ui` moved (settings declarations, `ui::Host`, the chat language, key names, the motion level); the highlight's colors from the Rust theme (ABI 6); the Rust interface's failure handling without a fallback (restart once, then stop); every C++ interface output frozen first | Every instrument green against the frozen references (pages, workflows, gallery, settings declarations, the retired `ui_logic` record); failure handling proven; no C++ interface or toolkit code in `Vigil.dll`; falsification recorded — **met**: [report](docs/RUST_P7C_COMPLETION_REPORT.md) |
| ↳ **P7D — Runtime data boundary; model and view removal** ✅ ([P7D_PLAN.md](P7D_PLAN.md), [P7D_COMPLETION_PLAN.md](P7D_COMPLETION_PLAN.md)) | The final subphase of P7: the two remaining steps of P7C's completion (formerly P7C-2 and P7C-3), one subphase. **The switch**: the runtime (chat alerts, marks flags, the highlight's players and hook, `/vigil <player>`, the briefing, check names, the declaration, the configuration push), the preview and the tools read the **Rust engine** through query functions (ABI 7); the view stays, checked after every call, as the runtime's reference and the hidden fallback read path for one release. **The completion**: the view, its digests and checks, the engine model's state and declaration types in `src/detection`, the model-reading tools (frozen or replaced by their Rust twins) and the C++ engine-level suites (retired against their records); the C++ settings registry stays (P9) | The switch: every runtime query equal to the view's answer after every call over the golden trace, the corpus and the generated sessions; the runtime's outputs equal to the pre-switch code's; failure handling of the new path — **met**: [report](docs/RUST_P7D_REPORT.md). Live **L28** and one release without regression — **met** (1.0-dev.29, the user's report). The completion: every instrument green against the frozen references; the declaration still proven; the removal inventory (report §7) done — **met**: [report](docs/RUST_P7D_COMPLETION_REPORT.md) (fresh-copy gate green; the inventory done with six audited additions; ABI 8; falsification 16/16; live item of its release: L29). **P7 complete** |
| **P8 — Launcher** ✅ (the switch, L13 on 1.0-dev.31, the completion) | `Vigil.exe` in Rust (self-check, extraction, handshake, injection) — **and its window on `vigil-ui`**: the launcher draws with the C++ toolkit that stays after P7C-1 (`vigil_toolkit`), so P8 removes `src/ui`, the preview's use of its GL helpers and `VigilUiFixtures`' C++ side (freezing `crt`, `themes`, `motion`, `highlight`) ([P8_PLAN.md](P8_PLAN.md): the switch, then after L13 the completion) | `--self-check` parity; the launcher's window against frozen captures of the C++ one; live checklist L13; AV spot checks. The switch — **met**: [report](docs/RUST_P8_REPORT.md): self-check reports byte-identical on 10 intact and damaged executables; 49 window states × 5 scales, 245 captures, **0 differing bytes** (tolerance 0), frozen; 44 flow scenarios identical and frozen; window score and string catalog equal; frame cost 0.985–1.004× C++; resources byte-identical; the preview's GL helpers its own; Defender clean; falsification recorded. **L13** — **passed** on 1.0-dev.31 (the user's report). The completion — **met**: [plan](P8_COMPLETION_PLAN.md), [report](docs/RUST_P8_COMPLETION_REPORT.md): the C++ launcher, its fallback and harness, `src/ui` and `VigilUiFixtures` removed (18 files deleted, 4 490 lines of C++); UI fixtures reproduced by their last C++ build, then frozen; the launcher references re-proven against the 1.0-dev.31 C++ launcher, then checked against the frozen references alone (245 captures 0 differing bytes, 44 flows, self-check, score, catalog); the C++ frame cost frozen (`perf.json`), Rust 1.03× it; `Vigil.dll`'s and `Vigil.exe`'s imports and sizes unchanged; panic boundaries unit-tested; 17 of 17 behavioural faults caught, the frame-cost budget falsified (80 µs: 2 of 2; 40 µs, at its edge: 3 of 4); fresh-copy gate green |
| **P9 — Game runtime** ✅ ([P9_PLAN.md](P9_PLAN.md); Stage 1 done as 1.0-dev.33, L30 passed; Stage 2 done as 1.0-dev.34, L31 passed: [report](docs/RUST_P9_REPORT.md); Stage 3, the removal: [plan](P9_COMPLETION_PLAN.md), [report](docs/RUST_P9_COMPLETION_REPORT.md), released as 1.0-dev.35, L32 passed) | JNI layer in Rust, bindings table + fallbacks, binding report — since the P7D switch the runtime reads the Rust engine through queries, not the view, so P9 ports the runtime's logic onto Rust data directly; the settings registry (C++ since P1, read by the interface through the host bridge) moves with the runtime. **As planned**: everything in `Vigil.dll` but P10's platform — `src/game`, the bootstrap's JNI steps, `src/core`, `src/detection`, `src/identity`, `src/utilities`, `src/net`, `src/shadow` (the drivers' logic ported, the ABI glue deleted) — in two new crates (`vigil-jni`, `vigil-runtime`); `vigil-app` unchanged. Three stages: **build and shadow** (1.0-dev.33: the whole Rust runtime built and proven in the probe game; C++ drives with the Rust adapter as a live read-only JNI shadow and a tape recorder), **the switch** (1.0-dev.34: Rust drives after every live tape replays; C++ the hidden fallback), **the completion** (1.0-dev.35: C++ removed, ABI 10) | Live checklist fully green on two Lunar versions; binding report identical — as planned: L30 (shadow: 0 differences, binding reports identical, every live tape replays strictly against Rust), L31 (Rust drives) and L32 (C++ removed), each on two Lunar Client builds (one is enough since 2026-12-22, the user's decision); every probe script × variant replays strictly; no new CheckJNI warning; cost ≤ 1.10 × C++ |
| **P10 — Platform hooks** ([P10_PLAN.md](P10_PLAN.md); Stage 1, the port and the removal: done, [report](docs/RUST_P10_REPORT.md), released as 1.0-dev.36 and, with fixes, 1.0-dev.37, L33 open; Stage 2, the game close: code done on the branch `p10-close`) | DllMain, IAT and WndProc hooks in Rust; C++ removed. After P9 this is pure Win32: the bootstrap thread and its loop, the claim (`runtime_guard`), the window search, the two hooks — and the game-close path, which no code reaches today (P9_PLAN G4: `Runtime::shutdown` has no caller); `Vigil.dll` becomes a Rust library, the probe game (P9) proves the bootstrap and hooks offline. **As planned**: two releases: the port together with the removal, after which cargo links `Vigil.dll` (1.0-dev.36), and the game close (1.0-dev.38) | Live checklist + overlay compatibility (L12) green; no crashes over a few days of use — as planned: L33 (a few days on one Lunar Client build, with the user's own overlay; other overlays by a test overlay) and L34 |

**Migrate first:** engine, formats, utilities (pure, offline-verifiable, highest leverage).
**Migrate later:** UI (large but verifiable by screenshots), launcher.
**Keep in C++ longest:** JNI adapter, then DllMain/hooks (only live-verifiable, highest crash
impact, lowest marginal benefit).
**Need more validation before migrating:** the JNI adapter (more live coverage of L3–L12 first:
several ⚠️ items in [docs/LIVE_VALIDATION.md](docs/LIVE_VALIDATION.md) must become ✅ before
porting code that depends on them), and hooks (an overlay compatibility matrix). *P9 plans this*: L30
runs L3–L12 on the C++ runtime while the Rust adapter shadows it, and the switch waits for it
(P9_PLAN §5, §8).

## 8. Validation requirements for every migration step

| Quality | Requirement | How |
|---|---|---|
| **Detection quality** | Equivalent outcomes on all traces. Evidence generation, confidence trends and final detection behavior must remain materially equivalent. Minor floating-point differences are acceptable if they do not meaningfully affect user-facing behavior. | Golden + generated traces through both engines (`compareOutcomes`) in CI; shadow mode live |
| **Testability** | Every C++ test has a Rust counterpart with the same name before the C++ code is removed; coverage never drops | Test parity matrix in the phase's report |
| **Reliability** | No panic can escape an FFI entry point; no new crash class | `catch_unwind` audit (grep for `extern`), fuzzing of every parser (`cargo fuzz` on traces, snapshots, JSON), live checklist |
| **Performance** | Engine tick cost ≤ C++ on the golden trace; UI frame time ≤ C++ | Bench harness on traces; Status tick cost in live sessions |
| **Determinism** | Same trace → same outcome in Rust, run twice and across builds | `validation` determinism test ported |
| **Formats** | Files written by either side read by the other | Fixture round trips in both directions |
| **User experience** | No material user-facing regression unless intended. Visual, layout and presentation changes are acceptable, including intentional improvements, when functionality, accessibility, workflow, readability and visual identity are preserved. | Preview screenshot diffs; live checklist |
| **Documentation** | ARCHITECTURE, VALIDATION and this plan updated in the same pass as the code | Link check in CI |

**Floating-point parity.** C++ (MSVC, `/fp:precise`, no FMA contraction) and Rust (no implicit
FMA) evaluate the same `f64` expressions identically when the operation order is identical. Two
traps: (1) transcendental functions (`sin`, `atan2`, `pow`, `exp`) may come from different
implementations — the Rust MSVC target calls the same CRT, but this must be verified by a test that
compares a table of values; (2) `f32` vs `f64` promotion must be mirrored exactly (several fields
are `float` in C++). Port expression-by-expression first; refactor only after parity holds.

**Verified in P2:** `tests/fixtures/formats/math.txt` holds 2 000 results of `sin`, `cos`, `atan2`,
`pow`, `sqrt`, `fmod`, `floor`, `ceil`, `round` and `fmax` computed by the MSVC CRT on the engine's
input ranges (angles, decay and friction exponents, yaws); Rust's `f64` functions on
`x86_64-pc-windows-msvc` return the same bits for all of them (`cargo test`). The test stays in CI,
so a toolchain or CRT change that breaks this is caught before P3 relies on it.

**Verified in P3A:** `powf` (the confidence gain is `std::pow(float, float)`) and `pow(double, int)`
are bit-exact too, and — beyond arithmetic — the two other sources of output differences the audit
found are reproduced exactly: MSVC `std::unordered_map` iteration order and UCRT `printf` text
(P3_PLAN §2.1). The port needed no tolerance: the full engine state is byte-identical.

**Verified in P3B:** two more facts of the MSVC toolchain are fixtures now — `std::sort`'s order of
equal elements (introsort, including the heap fallback: `sort-order.txt`) and the test suites'
random number generators (`random.txt`; MSVC's `generate_canonical` takes the top 53 bits of two
`mt19937` draws, it does not sum in `double`). A third fact was found and recorded, not mirrored:
MSVC's `localtime_s` terminates the process for a time outside `0 … 32 536 799 999 s`
(docs/TECH_DEBT.md; the Rust port uses the current time instead).

**Verified in P4:** with every Rust target on the static CRT (the one the DLL uses), all CRT
fixtures (math, `powf`, printf, hash order, sort order, random) still match, and the corpus, the
1 000 generated scenarios with their sinks, and the marks scripts are still byte-identical. Through
the C ABI, a frame drives the Rust engine exactly as the frame itself, NaN payloads and −0 included.

**Verified in P5:** the view of the Rust engine equals it after every one of 533 252 calls over the
golden trace, the corpus and 1 000 generated sessions with live-like host events (every sweep slot
after every call for the first 200), and its full state equals the Rust engine's in the parity
format at the end of each session; the C++ standby agreed on every frame; the files the Rust
engine writes as the driver (marks, history, journal, detections log) are byte-identical to the
C++ engine's on 208 sessions (wall clock masked). The Rust engine's clock is the C++ engine's
(`SystemTime` and `system_clock` both read `GetSystemTimePreciseAsFileTime`), and nothing it writes
needs local time once log timestamps come from the host's `core/log`: no clock crosses the ABI.

**Verified at the completion of P5:** before anything was removed, the C++ engine's outputs were
recorded from the last build that had it and checked against the Rust engine (1 008 host sessions
with live-like events, recorded once with each engine driving alone: identical line for line).
After the removal, the Rust engine reproduces them exactly — through the engine host and natively
on the corpus under 416 configurations, on 1 000 generated scenarios with their files and digests
and on 300 marks scripts, and through the host on every one of the 1 008 sessions, after every
frame and in the files it writes — and the C++ engine suites, now driving the Rust engine through
the host, pass with their expectations and frames unchanged.

**Verified in P6:** the services' text functions — including the two `std::regex` patterns, replaced
by matchers that follow MSVC's backtracking order — equal the C++ ones on 4 100+ corpus inputs (all
256 byte values in every position class); MSVC's ECMAScript classes were measured (`.` refuses only
`\n`, `\r`; `\w`, `\s`, `\d`, `icase` are ASCII, `\s` includes `\v`), and one input on which MSVC
throws `error_complexity` is the documented divergence. On 1 000 generated sessions (≈ 800 000
events: the utilities as the runtime calls them, with time steps at every limit; the identity service
with its real worker, quiescent and free-running, hostile responses) the Rust services reproduce
every C++ result and every request, natively and through the ABI.

**Verified in P7A (the services switch):** with the Rust services driving through ABI 4 exactly as the
DLL runs them, every quiescent identity session gives the same event stream, results and requests as
the same session driven by the C++ service (one counting clock for both) — the switch changes nothing
a session produces; on 1 000 generated sessions the C++ standby agrees with every Rust answer and
every identity section, and the façade's copy of the Rust state is checked after every section. Two
races in the harness's idea of "quiescent" were found and closed on the way (P7A report §6); neither was
a services difference.

**Verified at the completion of P7A:** before anything was removed, the C++ services' results were
recorded from the last build that had them (1.0-dev.23) and checked against the Rust services in the
same runs (797 635 events and 1 612 requests through the ABI; 500 quiescent identity sessions driven
both ways: identical). After the removal, the Rust services as `Vigil.dll` runs them — the clients,
the driver, the threaded identity service and the view — reproduce them on every one of 1 000 utility
sessions (696 350 calls) and 500 quiescent identity sessions (31 367 lines), and the frozen full
sessions (≈ 81 000 events, free-running interleavings included) replay to the C++ results natively
and through the ABI, every request included. One defect of the switch release was found on the way
(the Party Queue Detector never ran with the hidden standby switch off) and fixed.

**Verified in P7C (the UI switch):** the Rust interface and the C++ interface in one process, from the
same engine state, frames, clock and input, drew the same pixels on 62 views (every page, tab, overlay
and state) × the 9 themes × 2 scales, with equal focus order, navigation state, labels and search
results, and 0 view repairs; 17 keyboard sequences and a 58-query search corpus equal; 13 mutating
workflows run on each interface left equal marks, settings, records and host actions; the switch, the
fallback, the take-over (frame, input, command; the GL state unchanged) and the marks failure proven;
the Rust interface's frame cost at or below C++'s on every view (cycles, one process). On the way, one
port defect (a selection lost while edits were pending), one failure-path defect present in both
interfaces (B1, the alert cursor after an engine restart) and six harness defects were found and fixed;
the cost criterion led to a linear `ellipsize` and a per-frame cache of the host's answers.

**Verified at P7C-1 (the C++ interface removed):** before anything was removed, the C++ interface's
outputs were frozen from the last build that had it (1.0-dev.28), with both interfaces required equal
at freeze time: 1 214 page captures (62 views × 9 themes × 2 scales, every view at scale 1, 17 key
sequences, the search corpus) with their probes, 13 workflows and the untouched state, 774 gallery
captures, and 283 settings declarations. After the removal the Rust interface, alone, reproduces every
one (0 differences, tolerance 0). The highlight's colors from the Rust theme equal the C++ theme's on
2 717 points. The failure handling without a fallback (restart with resume, stop, unavailable; the GL
state across a failure) is proven. `Vigil.dll` holds no C++ interface or toolkit code (−849 920 bytes,
imports unchanged, no TLS callback). The engine, services and format instruments are unchanged.
Falsification is recorded in the report.

## 9. Risks

| Risk | L | I | Mitigation |
|---|---|---|---|
| Float differences flip a borderline threshold | M | H | Expression-identical port, CRT math table test, generated traces around thresholds, shadow mode |
| A Rust panic crosses into the JVM or a hook | M | H | `catch_unwind` at every entry; `panic = "unwind"`; audit in review |
| Two runtimes/allocators in one DLL (C++ and Rust heaps) | M | M | Never free across the boundary; ownership stays on the allocating side; data copied at the ABI |
| JNI port misses an exception check | M | H | Wrapper type that clears and logs exceptions on every call; binding report parity; live checklist |
| Hook port changes timing or GL state | M | H | Port last; identical state save/restore; overlay matrix (L12) |
| AV heuristics react to the new binary | M | M | Keep the same transparent behavior (no packing, plain resource, signed releases if possible); spot-check with common AV before switching the launcher |
| Long hybrid period doubles maintenance | H | M | Strict phase exit criteria; delete the C++ side one release after each switch |
| Build complexity (CMake + Cargo) | M | L | One documented build command; CI builds both; `corrosion` or a single custom command |
| Scope creep during porting | M | M | Behavior must be preserved. UI improvements are permitted only when they do not reduce functionality, accessibility, readability, user understanding or visual identity. |

## 10. Preparation completed in 1.0-dev.9

| Preparation | Why it matters for the port |
|---|---|
| **Linker-enforced library split** (`vigil_core`, `vigil_detection`, `vigil_services`, `vigil_ui`) | The first port target (`vigil_detection`) is exactly one library with no Windows, UI or network dependency; tests and the replay tool prove it links alone |
| **Diagnostic trace format** (`detection/trace.*`) with exact number round trips | The common input language of both engines; real sessions become parity fixtures |
| **Outcome comparison** (`detection/replay.*`, `VigilReplay`) | The parity oracle: "do two engines agree?" is one function call |
| **Golden trace + committed outcome** in CI | A fixed reference the Rust engine must reproduce |
| **Determinism tests** (two engines; through the trace format) | Establishes that the C++ engine *is* a function of its input — the property the port relies on |
| **Exact JSON numbers** (`core/json`) | Formats written by C++ are bit-exact fixtures for Rust readers |
| **Versioned formats with guards** (marks v2, snapshots v1, traces v1, settings keep unknown keys) | Either implementation can read the other's files without destroying data |
| **Engine contract documented** ([docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) §6) | Defines precisely what "the same behavior" means |
| **Envelopes derived centrally** (`deriveEnvelope`) rather than per check | One function to port instead of eleven |
| **Shared test framework and simulator** (`tests/test_framework.h`, `tests/sim.h`, `tests/scenarios.h`) | Scenario generation for differential testing exists already |

### 10.1 Added by P1 and P2

| Preparation | Why it matters for P3 and later |
|---|---|
| **`EngineConfig` snapshot + schema** (P1) | The Rust engine receives one configuration document, exactly what the C++ engine runs on; `vigil-engine-config` documents round-trip in both languages |
| **Engine owns no globals** (P1, CI-enforced) | The engine is a pure function of frames + configuration, the property parity rests on |
| **Scenario corpus** (`tests/corpus.h`, 7 scenarios, all 11 checks and 24 indicators) | The starting set of the ≥ 1 000 generated scenarios P3 must agree on |
| **`VigilParity`** (full-state digests under 416 configurations) | The detailed C++ reference P3 compares a Rust engine against, beyond the outcome summary |
| **`vigil-formats`** (P2) | The Rust engine reads traces and configurations and writes outcomes without new format code |
| **`compare` (outcome oracle) in Rust** (P2) | `replay-check` only needs the engine added to become the P3 differential tester |
| **CRT math table** (P2) | Floating-point parity of the engine's transcendental functions is already proven on this toolchain |

### 10.2 Added by P3A

| Preparation | Why it matters for P3B and later |
|---|---|
| **`vigil-detection`** (the engine in Rust, full-state parity with C++) | P3B ports tests onto an engine already proven identical; P4 links it and needs only the C ABI around it |
| **Differential harness** (`VigilParity --export/--generate`, `vigil-parity`, `engine_parity.py`) | Any later engine change is checked against C++ on every build until the C++ engine is removed (P5); the shadow mode of P4 can reuse the dump to explain a live difference |
| **Generated scenarios** (`tests/generator.h`) | ≥ 1 000 random sessions per run that reach all 24 indicators, stalls, pruning, binding and name collisions — paths the hand-made corpus does not |
| **C++ semantics fixtures** (`hash-order.txt`, `printf.txt`, `powf`/`powi` rows, `checks.json`) | The facts about MSVC/UCRT behavior the engine's output depends on, re-checked whenever the toolchain changes |

### 10.3 Added by P3B

| Preparation | Why it matters for P4 and later |
|---|---|
| **The rest of `detection/` in Rust** (marks and their file, profile capture and store, history, journal, log channel) | P4 can link one crate that does everything the C++ library does; the host keeps only the registry binding and the platform |
| **Injected clock and local time** (`clock`) | The only host inputs besides frames and configuration; P4 passes the host's local-time conversion across the ABI |
| **Sink parity in generated scenarios and marks scripts** | Every file the engine writes is compared on every build until the C++ engine is removed (P5) |
| **Test parity matrix** (`test_parity.py`, `tests/test-parity.json`, `--counts` frame digests) | No C++ engine test can be added, changed or removed without its Rust twin; when the C++ engine goes (P5), the Rust suites already say everything the C++ suites said |
| **Property tests** (`properties.rs`) | The invariants hold beyond the few fixed cases of the suites; any later engine change is checked against them |

### 10.4 Added by P4

| Preparation | Why it matters for P5 and later |
|---|---|
| **`vigil_rs.lib` in `Vigil.dll`** (`vigil-ffi`, C ABI 1, layout-checked, panics contained) | P5 switches which engine drives; the build, the boundary and the panic policy are already in the shipped binary and proven |
| **The shadow host** (`src/shadow`) and its offline twin (`VigilShadow`) | The same host code runs in the game and on 1 000 generated sessions on every build; P5 can keep the C++ engine as the shadow of the Rust one for its fallback release |
| **Shadow digests** (pulse, sweep, marks, configuration; twins proven every build) | A cheap, exact per-frame comparison usable for as long as two engines exist |
| **Live parity counter and difference reports** (Status → Diagnostics, `shadow/`) | The live exit criterion is measurable per session; any difference arrives with what is needed to classify it |
| **Static CRT everywhere in Rust** | One C runtime in the DLL; the CRT fixtures prove the engine under the runtime it actually uses |

### 10.5 Added by P5

| Preparation | Why it matters for the removal of the C++ engine and for P6–P7 |
|---|---|
| **The engine host** (`src/shadow/host.*`) | One place decides which engine drives; removing the C++ engine means removing its two roles there (standby, fallback) and nothing in the runtime or the UI |
| **The view** (`view.rs`, `view.cpp`, `EngineAccess`) | The UI already reads nothing but Rust's state; when the UI is ported (P7) the view goes, and with it the last reader of C++ engine types |
| **Counted lists** (`Fifo`, `Series`) and the session's membership epoch | Any future incremental consumer of the engine's state (a Rust UI, a remote viewer) can follow it exactly without diffing |
| **Failover and the offline host harness** (`VigilShadow --primary/--sinks/--failover/--host-sensitivity/--host-bench`) | The same host code that runs in the game is proven on every build, including what happens when the engine fails |
| **The Rust engine owns the files** | Marks, history and journal have one writer, the Rust engine; the UI-side marks store stays C++ until P7 (TECH_DEBT) |

### 10.6 Added by the completion of P5

| Preparation | Why it matters for P6 and later |
|---|---|
| **The frozen C++ reference** (`tests/fixtures/engine-reference`) | Every later change to the engine, the host or the view is still compared with what the C++ engine did, on every build, without a C++ engine |
| **Everything runs the product's path** (`tests/engine_world.h`; VigilParity, VigilReplay, VigilFormats, the preview through the engine host) | A port of the host or the UI (P7–P10) is tested by the same C++ suites and tools on the same path the game uses; nothing tests an engine the product does not run |
| **The engine model** (`src/detection`: state and declaration only) | The boundary P7 removes is explicit: what the UI reads (the model, the declaration) and what it edits (the marks store), nothing else |
| **One engine, with restart and stop** | The host's failure handling no longer depends on C++; P9/P10 can port the host without carrying a second engine |

### 10.7 Added by P6

| Preparation | Why it matters for P7 and later |
|---|---|
| **`vigil-services`** (utilities, identity state machine and threaded service, settings declaration) | The services switch needs no new port: the threaded service with an injected transport is ready; a Rust UI can read the services directly |
| **The services script** (events and results, one language for the shadow, the harness and the native runner) | Any later change to the services is checked against the C++ results on every build until the C++ services go; then the generated sessions' results become a frozen reference, as the engine's did |
| **The identity tap** (every locked section with what it read) | The pattern for the remaining threaded C++ code: replay a component exactly by recording its inputs, not by re-running its threads |
| **`checkRustLibrary`**, a second handle on the same ABI | Further Rust subsystems (UI, launcher pieces) can join the library behind their own handles without touching the engine's |

### 10.8 Added by the P7A switch

| Preparation | Why it matters for the P7A completion and later |
|---|---|
| **The services driver and the identity façade's view** | Removing the C++ services means removing the standby and the replay mode; what the UI reads (the view) and how the runtime calls the services stay as they are |
| **Host callbacks across the C ABI** (`VigilRsIdentityHost`: exception-free callbacks, a context that outlives an abandoned worker, lock order Rust → host) | The pattern for any later Rust subsystem that needs the host (the launcher's Win32, the UI's GL context, the game adapter's JNI) |
| **The tap's stream is a script** (the same events and results in both directions) | When the C++ services go, the quiescent sessions' streams become the frozen reference, and the Rust service alone must reproduce them — as the engine's reference did |
| **The C++-driven/Rust-driven pairing** (one counting clock) | A behavior-preservation proof that compares whole runs, not single steps; reusable for any switch with threads |

### 10.9 Added by the completion of P7A

| Preparation | Why it matters for P7B and later |
|---|---|
| **The frozen C++ services reference** (`tests/fixtures/services-reference`: a digest line per session, the first sessions in full) | Every later change to the services, the clients, the driver or the view is compared with what the C++ services did, on every build, without C++ services — at 1.5 MB instead of 65 MB |
| **Clients over the services script** (each call an event, each getter a query) | The utilities need nothing from C++ but the call sites; a Rust UI or runtime can send the same events, or call `vigil-services` directly |
| **One implementation with restart and stop** | The services' failure handling no longer depends on C++; the platform phases (P9/P10) can move the driver without carrying a second implementation |

### 10.10 Added by P7B

| Preparation | Why it matters for P7C and later |
|---|---|
| **`vigil-ui`**, the toolkit in Rust (renderer, typography, themes, icons, motion, sounds, widgets with focus and numeric entry) | The pages, the HUD and the shell can be ported onto a toolkit already proven to draw the C++ toolkit's pixels; nothing below them has to be re-proven |
| **The gallery's scene language and its two interpreters** (`VigilPreview --gallery`, `vigil-preview --gallery`) | A page port can be checked the same way: one scene description, both implementations, raw RGBA byte for byte — and the scenes keep guarding the toolkit until the C++ toolkit goes |
| **Bit-exact C++ semantics where they differ from Rust's** (`std::max`/`min`/`clamp` on ±0 and NaN, `static_cast<int>` truncation, UCRT `printf`, the CRT `float` functions measured) | The pattern for the remaining C++: which standard-library behaviors must be reproduced, and a fixture that proves the CRT agrees |
| **One module of bindings** (`sys.rs`, `unsafe` denied elsewhere) | The template for the platform phases (P9/P10): Win32 and GL behind one audited module, the rest of the crate safe |

### 10.11 Added by the P7C switch

| Preparation | Why it matters for the P7C completion and later |
|---|---|
| **`vigil-app`**, the whole interface in Rust, driving `Vigil.dll` | At the completion only C++ is removed: the C++ interface, the engine model and the views, the take-over; nothing in Rust has to change |
| **The host bridge** (`host.rs`/`wire.rs`, `rust_ui.cpp`: settings, identity, activity, status as queries and actions) | The exact list of what the interface still needs from C++ — the agenda of P9 (the runtime) and of moving the settings registry |
| **`VigilPreview --ui compare`** and the probes (`trace`: focus, state, labels, search) | A page change can be proven equal on both sides until the C++ interface goes; afterwards the same harness drives the Rust interface alone (`--ui rust`, scripts, dumps) |
| **The workflow and switch instruments** (`ui_workflows.py`, `ui_switch.py`) | Regression tests of every mutating path and of failure handling that stay useful after the removal (one side) |
| **Cost measured in one process** (`ui_cost.py`) | A reliable frame-cost comparison where separate runs are too noisy (retired at P7C-1: nothing left to compare with) |

### 10.12 Added by P7C-1

| Preparation | Why it matters for P7D and later |
|---|---|
| **The frozen interface references** (`tests/fixtures/ui-reference`: page digests and probes, workflows, the gallery, the settings declarations) with **reference mode** and renderer anchoring | Every later change to the interface or the toolkit is compared with what the C++ interface drew and did, without a C++ interface; P8's launcher window can be frozen the same way before the C++ toolkit goes |
| **Failure handling without a fallback** (restart once with *resume*, then stop; the chat notice; detection independent of the interface) | The pattern every subsystem now follows (engine, services, interface); P7D's runtime queries and P9's adapter can rely on an interface that never takes the game down |
| **`ui::Host` and the interface's settings outside the interface** (`shadow/ui_host.h`, `shadow/ui_settings.cpp`) | The contract P9 must keep when the runtime moves: what the interface asks the host and which settings exist, declared in one place |
| **`vigil_rs_theme_highlight`**, a handle-free query of Rust state | The shape of P7D's runtime queries (ABI 7): small, panic-contained functions the runtime calls for data it used to read from C++ |
| **Retired suites in the test parity matrix** | The P7D completion retires the C++ engine-level suites the same way, against their recorded counts |

### 10.13 Added by P7D (the switch and the completion)

| Preparation | Why it matters for P8 and later |
|---|---|
| **The runtime's queries** (ABI 7: state, alerts after a sequence, players with marks; cached per call) and `vigil_runtime`, the runtime's decisions as pure functions over them | P9 ports the runtime onto Rust data directly: its inputs are already Rust records, its logic is already offline-tested (`VigilShadow --runtime` against `runtime-outputs.txt`) |
| **No C++ copy of the engine's state** (the P7D completion) | Nothing on the C++ side mirrors or checks engine state any more; the host is the C ABI's thin C++ side (configuration, frames, queries, restart and stop), which P9 replaces |
| **ABI 8's tool functions** (`vigil_rs_engine_edit_marks`: one marks edit by the interface's own code; `vigil_rs_engine_parity`: `vigil-parity`'s readouts) | The offline harnesses drive the product's code through the DLL's ABI; when the host moves to Rust they call the crates instead |
| **The C++ `host` suite** (`tests/host_tests.cpp`) | The settings registry, the configuration documents and binding, and traces — the C++ host code P9 moves — have their own tests on the Rust declaration, ready to be ported with them |
| **Every engine reference frozen** (`host-sessions.txt`, `runtime-outputs.txt`, the corpus, generated and marks references; the retired suites' records) | Every later pass compares the product with what the C++ engine and the pre-switch runtime did, without either |

### 10.14 Added by the P8 switch

| Preparation | Why it matters for P9 and later |
|---|---|
| **A second Rust binary with its own resources** (`build.rs` linking CMake-compiled `.res` files; the `launcher` cargo profile) | Any later Rust executable or DLL that needs Windows resources (version information, icons, embedded files) is built the same way, without third-party build tooling |
| **`vigil-launcher`'s `sys.rs`**: processes, remote threads, events, shared memory, module snapshots, version resources, COM shortcuts | P10's hooks and P9's runtime bootstrap need the same kernel32 surface; the handshake's launcher half is already Rust, so moving `runtime_guard.cpp`'s DLL half (P10) has its twin to test against |
| **The probe game and the test runtimes** (`tests/launcher/`) | An offline stand-in for "a process the launcher injects into" that runs the DLL's real handshake code; when the DLL side moves to Rust the same scenarios prove it |
| **Launcher references** (`tests/fixtures/launcher-reference`) | The C++ launcher's behaviour and frames outlive it; since the P8 completion the instruments check against them alone |

### 10.15 Added by the P8 completion

| Preparation | Why it matters for P9 and later |
|---|---|
| **No C++ drawing code and no C++ launcher**: every pixel Vigil draws and every byte `Vigil.exe` executes is Rust | P9 and P10 touch only the runtime; nothing outside `Vigil.dll` still needs a C++ twin |
| **`runtime_guard` is the runtime's half only** (`claimRuntime`, `publishFailureReason`, `signalLauncher`) | P10 ports one small file whose other half (Rust `guard.rs`) and offline scenarios (the probe game) already exist |
| **A machine-keyed frozen cost** (`perf.json`: renderer + CPU) | A cost criterion survives the removal of the implementation it was measured against, the way frozen behaviour does |
| **Panic boundaries as named, unit-tested functions** (`run_guarded`, `run_window_guarded`) | The pattern for P9/P10's Rust code that runs on threads the process cannot afford to lose |

### 10.16 Added by P9

| Preparation | Why it matters for P10 and later |
|---|---|
| **The platform's whole interface in two small headers** (C ABI 10: `vigil_runtime_abi.h`, `vigil_tape.h`) | P10 ports about 700 lines of pure Win32 against a fixed list of entries; the hooks touch no JNI any more |
| **The runtime tape** (`vigil-jni`) with strict replay, and the C++ runtime's frozen tapes | Every call across the runtime's boundary, the platform's own calls included, can be compared before and after a change |
| **The probe game** (`tests/probe-game`) | The product's `Vigil.dll` in a real JVM, with a window and an import table of its own: P10's hooks and its game-close work are tested in it |
| **`vigil-testgen`** | The input of every frozen reference no longer depends on a C++ tool |
| **The failure policy for a runtime entry** (`game/failure.rs`): one restart, then a stop that leaves the game running | The same rule for the hooks (P10_PLAN D8) |

## 11. Working agreements for future passes (Claude)

1. Read this document, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
   [docs/VALIDATION.md](docs/VALIDATION.md) before starting a phase.
2. One phase per pass by default. Write the phase's plan (audit + exit criteria) before code, as with every Vigil pass.

   Adjacent low-risk phases may be combined when:
   - Exit criteria remain independent
   - Validation remains clear
   - Risk remains acceptable

   Examples:
   - P1 + P2 may be combined
   - P3, P4 and P5 should remain separate

3. Port behavior first, improve later: no threshold changes inside a port. For UI pages, HUDs and shells, visual, layout and structural improvements are permitted during the port when functionality, accessibility, readability, user understanding and Vigil's visual identity are preserved.
4. Never remove the C++ implementation of a subsystem in the same release that switches to Rust.
5. Keep every file format and the C ABI versioned; bump versions instead of changing meaning.
6. Record falsification for new parity tests (break the Rust side on purpose, see the test fail).
7. Update the phase table in §7 (✅) and the live checklist when a phase lands.

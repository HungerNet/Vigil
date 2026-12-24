# P8 — The launcher in Rust (RUST_PLAN.md §7, P8)

Plan written before any implementation code, as RUST_PLAN §11.2 requires. Read with
[RUST_PLAN.md](RUST_PLAN.md) §7–§11, [docs/ARCHITECTURE.md](../ARCHITECTURE.md),
[docs/VALIDATION.md](../VALIDATION.md), [docs/LIVE_VALIDATION.md](../LIVE_VALIDATION.md),
[docs/TECH_DEBT.md](../TECH_DEBT.md) and [docs/history/RUST_P7D_COMPLETION_REPORT.md](RUST_P7D_COMPLETION_REPORT.md).

**Starting point.** P7 is complete; L29 passed on 1.0-dev.30 with no regressions (the user's report).
`Vigil.exe` is the C++ launcher (`src/platform/launcher.cpp`) drawing with the C++ toolkit that stayed
after P7C-1 (`src/ui`, library `vigil_toolkit`). Nothing of P9 or P10 is in scope.

> **Outcome.** The switch shipped in 1.0-dev.31 ([docs/history/RUST_P8_REPORT.md](RUST_P8_REPORT.md)); L13
> passed on it; the completion removed the C++ launcher and toolkit ([P8_COMPLETION_PLAN.md](P8_COMPLETION_PLAN.md),
> [docs/history/RUST_P8_COMPLETION_REPORT.md](RUST_P8_COMPLETION_REPORT.md)). §2.3's inventory was audited
> there: `migrateLegacyData` stays (`Vigil.dll` calls it).

---

## 1. Audit

### 1.1 The C++ launcher (`Vigil.exe`)

| Piece | Where | What it does | Notes for the port |
|---|---|---|---|
| Entry and CLI | `launcher.cpp` `wWinMain` | `--self-check <report>` and `--version <out>` before anything else; otherwise the window and the worker | Both flags are release-process contracts (Validate and Release workflows); exit codes 0/1 |
| Self-check | `selfCheck` | JSON report (`core/json`, indent 2, no trailing newline): exe version and build, the six checks (exe version resource, runtime embedded, x64 DLL, version, build, hash), the runtime's SHA-256, size, version, build; `ok`. Reads the embedded runtime's version resource from a copy in `%TEMP%` (`Vigil-selfcheck-<pid>.dll`, removed) | CI compares `runtimeSha256` with the built DLL and `exeBuild` with the commit; the Release job re-runs it on the artifact |
| Shared state | `Shared g` | Four steps (title, detail, state, changedAt), headline, message, finished, success, alreadyRunning, finishedAt — one mutex between the worker and the window | — |
| Worker | `work()` | (0) `launcher.log` opened; "Vigil.exe V (build B) starting"; the pinned taskbar label updated; legacy data migrated from `<exe dir>\vigil`. (1) Extraction. (2) Find the game: poll every 500 ms, detail "Start Minecraft 1.8.9 in Lunar Client", "Found the game". (3) A runtime already in the game? Same/Unknown → "Vigil is already running"; other version/build → "Restart Lunar Client to update". Else inject. (4) Wait for Ready / Failed / process exit, 120 s | 25 distinct user-visible strings (frozen as a catalog, §4.2) |
| Extraction | `extractRuntime` | Resource 301 (`RT_RCDATA`) → `%LOCALAPPDATA%\Vigil\runtime\Vigil-<ver>.dll`: reuse an existing file only if its SHA-256 equals the embedded bytes **and** its version resource names this exe's version and build (then *no* cleanup); else write `.partial`, check its version resource (mismatch: delete, log, "damaged"), `MoveFileEx(REPLACE_EXISTING)` (failure: accept an in-use file that is this build, else "a game is using an older copy"), then delete other `Vigil-*.dll` (case-sensitive extension `.dll`; in-use files fail silently) | Never writes to `%TEMP%`, never a random name (PLAN.md §10) |
| Process detection | `findGameWindow` | `EnumWindows`: visible, class `LWJGL` or prefix `GLFW`; score 1 + 100 "lunar" + 40 "minecraft" + 20 "1.8.9" (lower-cased ANSI title); the highest score wins (ties: first enumerated) | Pure scoring is testable without windows |
| Injection | `work()` step 3 | Events `Local\Vigil.Ready.<pid>` / `Local\Vigil.Failed.<pid>` (manual reset) and the failure channel created **before** injecting; `OpenProcess(CREATE_THREAD | QUERY_INFORMATION | VM_OPERATION | VM_WRITE | VM_READ | SYNCHRONIZE)`; `VirtualAllocEx` + `WriteProcessMemory` of the UTF-16 path; `CreateRemoteThread(LoadLibraryW)`; wait 20 s; exit code 0 = not loaded | The exact access mask and the timeouts are kept |
| Handshake | `runtime_guard.*` (launcher half) | `findRunningRuntime` (shared block `Local\Vigil.RuntimeInfo.<pid>` "version\nbuild\n", 256 bytes; else the module list: `Vigil.dll` or `Vigil-*.dll`, version resource, else the version from the file name, else "unknown"), `compareRuntime`, the failure channel `Local\Vigil.FailReason.<pid>` (512 bytes), `readModuleVersion` (`040904b0` `ProductVersion`, `VigilBuild`), `sha256Hex` (BCrypt) | The **DLL half stays C++** until P10 (`claimRuntime`, `publishFailureReason`, the events in `dllmain.cpp`/`runtime.cpp`): the Rust launcher must read what that code writes, byte for byte |
| Menu key | `menuKeyName` | `config.json` → `settings["ui.menuKey"]` as a number (default `VK_RSHIFT`), `static_cast<int>`, `keyName` | `vigil_ui::widgets::key_name` is already the twin of `core/key_names` |
| Taskbar label | `updatePinnedTaskbarLabel` | For every `.lnk` in `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar` whose target is this exe (ordinal, case-insensitive, lexically normal): description "Vigil V", rename to "Vigil V.lnk" (collisions " (2)", " (3)" …), `SHChangeNotify`; every failure logged, never fatal | COM (`IShellLinkW`, `IPersistFile`) through hand-written vtables in Rust |
| Window | `wWinMain` | DPI-aware (per-monitor v2, `GetDpiForSystem`), 480×340 dp popup centred in the work area, class `VigilLauncher`, icon resource 1, DWM round corners and dark mode, WGL context (32-bit colour, no depth), theme 0; frame loop: messages, snapshot, draw, `SwapBuffers`, clicks, sleep 12/16 ms; success closes itself 3.2 s after finishing; close button, Escape, `WM_CLOSE`; "Open logs" → `ShellExecuteW`; drag anywhere but a button (`HTCAPTION`), hand cursor on buttons | Drawn with `vigil_toolkit`; `vigil-ui` draws the same pixels (P7B, 0 differing bytes) |
| Exit | — | Window closed while the worker waits: `ExitProcess(0)` without waiting; otherwise join | — |
| Resources | `assets/launcher.rc` + the generated `301 RCDATA` | Icon, four Inter faces (RCDATA 201–204), manifest (asInvoker, PerMonitorV2), version info (`ProductVersion`, `VigilBuild`), the DLL | One `.rc`, kept and reused by the Rust launcher |
| Errors | — | Every failure is a step marked failed + headline + message; logged reasons; nothing throws to the user | Rust: the worker also catches panics (§3.6) |

### 1.2 Dependencies of the C++ launcher

`vigil_toolkit` (`gfx`, `font`, `icons`, `theme`, `anim`, `motion`, `resources.h`), `vigil_core` (`json`,
`log`, `paths`, `key_names`), `runtime_guard.cpp`, Win32 (`user32`, `gdi32`, `opengl32`, `dwmapi`,
`shell32`, `ole32`, `bcrypt`, `version`, `kernel32`). Every one of these has a Rust equivalent already in
the workspace except the process, handshake, COM, resource, version-resource and BCrypt bindings, which
the new crate adds in one module (§3.2).

### 1.3 The remaining C++ toolkit (`src/ui`, `vigil_toolkit`) and who uses it

| User | What it uses | Leaves |
|---|---|---|
| The C++ launcher | everything | With the C++ launcher (§2) |
| `VigilPreview` | four GL helpers (`glx::load`, `createTextureRGBA`, `createFramebuffer`, `deleteFramebuffer`) | **Now**: moved into the preview (a tool) |
| `VigilUiFixtures` | `theme`, `anim`, `motion` (generates `crt`, `themes`, `highlight`, `motion`) | With the C++ toolkit: the four files are frozen first |
| `assets/vigil.rc`, `assets/launcher.rc`, `shadow/rust_ui.cpp` | `resources.h` (resource ids) | **Now**: moved to `assets/resources.h` (it is not toolkit code) |
| `tools/make_brand_assets.py` | a comment naming `icons.cpp` | Comment updated to `vigil-ui/src/icons.rs` |

Also launcher-only and removable with the C++ launcher: the launcher half of `runtime_guard`
(`findRunningRuntime`, `createFailureChannel`, `readFailureReason`, `compareRuntime`, `readModuleVersion`,
`sha256Hex` — the DLL uses none of them, but links `bcrypt` and `version` for them), and in `core/paths`
`runtimeDirectory` and `migrateLegacyData`. `core/key_names` stays (the runtime's chat notices, P9).

### 1.4 Findings that change the plan

| # | Finding | Consequence |
|---|---|---|
| A1 | RUST_PLAN §11.4: never remove the C++ implementation in the release that switches | P8 has two steps like P5/P7A/P7C: **the switch** (this pass: the Rust `Vigil.exe` ships; the C++ launcher is still built, as `VigilLauncherCpp.exe`, the reference and the fallback for one release) and **the completion** (after L13: the deletion inventory of §2.3, mechanical, no new design). Not a subphase: one plan, one report, one set of exit criteria with a gated last item |
| A2 | The C++ launcher has no seam: `work()` reads the real `%LOCALAPPDATA%`, the real embedded resource and every window on the desktop, and the user's real Vigil data is on the development machine | Before freezing, the C++ launcher is split (mechanically, behavior unchanged) into `launcher_core` (the worker over an explicit environment), `launcher_view` (one frame) and `launcher.cpp` (the window). The C++ harness then runs the **real** C++ flow in temporary folders against a probe process, and draws any state offscreen. Nothing ever runs against the user's data |
| A3 | The DLL half of the handshake is C++ until P10 | The flow instrument's probe (the fake game) links the real `runtime_guard.cpp`, and the two event signals of `dllmain.cpp`/`runtime.cpp` move into `runtime_guard` (`signalLauncher`) so the probe signals with the DLL's own code. `Vigil.dll` behaves identically (§3.7) |
| A4 | `fs::path::string()` (ANSI) is used for every path the C++ launcher shows or logs; a profile path outside the ANSI code page shows `?` or throws | The Rust launcher uses UTF-16 paths and UTF-8 text: an intended correction, invisible for ASCII paths (every instrument and the frozen references use ASCII paths) |
| A5 | The interface instruments are renderer-bound and this machine's driver (AMD 23.11.1) is not the one the UI references were frozen on | The launcher's pixels are proven **C++ against Rust in the same run** (tolerance 0) on this renderer, then frozen for it; probes are renderer-independent |
| A6 | The Rust launcher must embed the DLL and the `.rc` resources; the workspace has no third-party crates | CMake compiles `launcher.rc` + the `301 RCDATA` line to a `.res` with its RC compiler; `build.rs` of the new crate hands that `.res` to the linker (`cargo:rustc-link-arg-bin`) with the version and build ID; a dedicated cargo profile (`launcher`) keeps this build apart from the workspace's `--bins` build (no race over one output) |

## 2. Scope

### 2.1 Implemented in this pass (the switch)

1. `rust/crates/vigil-launcher`: the launcher as a library (worker, extraction, detection, injection,
   handshake, self-check, menu key, taskbar label, log, paths, window, frame drawing on `vigil-ui`) and
   the binary `vigil-launcher` that CMake builds and copies to `Vigil.exe`. One `unsafe` module
   (`sys.rs`), as in `vigil-ui` and `vigil-ffi`.
2. The C++ launcher split for the freeze (A2); built as `VigilLauncherCpp.exe` (not published).
3. Twin harnesses with one CLI: `VigilLauncherHarness` (C++) and `vigil-launcher-harness` (Rust) —
   `--render` (scenes offscreen, raw RGBA and probes), `--flow` (the real worker in temporary folders
   against the probe), `--score` (window scoring), `--catalog`.
4. `VigilLauncherProbe` (the fake game, the real DLL-side guard code) and the test runtimes
   `VigilTestRuntime.dll` (version resource of the build), `VigilTestRuntimeBare.dll` (none),
   `VigilTestRuntimeOld.dll` (1.0-dev.8) and `VigilTestRuntimeOtherBuild.dll` (this version, another build).
5. Frozen references in `tests/fixtures/launcher-reference/` (§4.2) recorded from the C++ launcher.
6. `tools/ci/launcher_parity.py`: visuals, flows, self-check fault matrix, `--version`, scoring —
   Rust against C++ (while it exists) and against the frozen references (always). One CTest,
   `launcher_parity` (frames skipped with exit 77 where there are no framebuffer objects); the CI job also
   compares the two executables' `--self-check` reports.
7. Decoupling that does not wait for the completion: the preview's GL helpers, `resources.h`.
8. Build, packaging, CI, documentation.

### 2.2 Not in this pass

P9 (the runtime, the settings registry, `key_names` in the runtime), P10 (hooks, `DllMain`), any change of
the DLL's behavior, any visual change of the launcher, a release or commit.

### 2.3 The completion (after L13 passes; inventory fixed now)

Delete `src/platform/launcher.cpp`, `launcher_core.*`, `launcher_view.*`; `src/ui` (11 files, 2 667 lines; `resources.h` already moved to `assets/`);
`VigilLauncherCpp`, `VigilLauncherHarness` (C++), `vigil_toolkit`; `tools/ui_fixtures` (after freezing
`crt`, `themes`, `highlight`, `motion` — `ui_fixtures` CTest becomes the Rust check only); the launcher half
of `runtime_guard` and its `bcrypt`/`version` links in the DLL; `paths::runtimeDirectory`,
`migrateLegacyData`. `launcher_parity.py` then compares the Rust launcher with the frozen references only.
`VigilLauncherProbe` and the test runtimes stay (they exercise the DLL-side C++ until P10).

## 3. Architecture

### 3.1 Crate and binaries

```
rust/crates/vigil-launcher            (depends on vigil-ui [no embedded fonts], vigil-formats)
  src/sys.rs        the only unsafe module: kernel32, user32, gdi32/WGL, opengl32, dwmapi, shell32,
                    ole32 (COM vtables), version.dll; every block with a SAFETY note
  src/guard.rs      RuntimeInfo, compare, shared block, module-list fallback, failure channel,
                    version resource
  src/flow.rs       Shared, Step, the worker over an `Env`: extraction, the menu key, window scoring
                    and search, injection, the handshake wait; every message verbatim
  src/selfcheck.rs  the report (vigil-formats JSON, byte-identical writer), --version
  src/logfile.rs    launcher.log; src/paths.rs (data folder, migration, lexically_normal);
  src/taskbar.rs    the pinned label; src/sha256.rs (no BCrypt binding for one hash)
  src/view.rs       draw_frame(snapshot, now, opened_at, mouse, version) -> buttons
  src/bin/vigil-launcher.rs           Vigil.exe (windows subsystem): the window and the frame loop
  src/bin/vigil-launcher-harness.rs   the Rust harness (twin of VigilLauncherHarness)
  build.rs          VIGIL_VERSION, VIGIL_BUILD_ID, VIGIL_LAUNCHER_RES → env and link args
```

`Env` is the only seam: data folder, runtime folder, executable folder, pinned-taskbar folder, embedded
bytes, version and build, the window search (all windows, or one process's for the harness), the two
timeouts, the quit flag. `Vigil.exe` fills it from the real sources; the harness from its arguments.

### 3.2 Build

CMake (`VIGIL_BUILD_DLL`): `launcher.res` = `launcher.rc` + `301 RCDATA "<Vigil.dll>"` compiled by
`CMAKE_RC_COMPILER` (as built: an OBJECT library `vigil_launcher_res`, whose `$<TARGET_OBJECTS>` are the
two `.res` files); then `cargo build --profile launcher -p vigil-launcher --bins` (both binaries, so the
harness has this build's version and build ID) with
`VIGIL_LAUNCHER_RES`, `VIGIL_VERSION`, `VIGIL_BUILD_ID`, then copy to `$<TARGET_FILE_DIR:Vigil>/Vigil.exe`
(target `VigilApp`, as before, so every script that names `build/Release/Vigil.exe` is unchanged). The
static CRT (`.cargo/config.toml`) and `panic = "unwind"` apply. The legacy C++ launcher keeps its target
(`VigilLauncherCpp`, output `VigilLauncherCpp.exe`).

### 3.3 Fonts

As in `Vigil.dll`: the launcher reads RCDATA 201–204 from its own module and calls
`vigil_ui::font::set_font_data`; `vigil-ui` is linked without embedded fonts (no second copy in the
executable). The Rust harness reads the four files from `assets/fonts` (same bytes).

### 3.4 Drawing

`view::draw_frame` is `wWinMain`'s frame body expression for expression on `vigil-ui` (the toolkit is
proven pixel-identical, P7B). Version text is a parameter (the harness fixes it); time is a parameter.

### 3.5 Panic policy

The worker runs inside `catch_unwind`: a panic becomes "Vigil could not start" with "Vigil hit an
internal error. The log explains why." and a log line (C++ had no equivalent: an exception there
terminated the process). The window loop's panic is caught in `main`, logged, exit code 1. Nothing of the
launcher runs inside the game.

### 3.6 The DLL

Only `signalLauncher` (A3) and the moved `resources.h` include path. No behavior change: the same events,
the same names, the same order; `Vigil.dll` checked for the ABI marker, imports and exports.

## 4. Validation

### 4.1 Instruments

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| V1 | `--self-check` parity | `launcher_parity.py selfcheck`: both executables of one build, and copies with resource 301 removed, replaced by another build's DLL, by a resourceless DLL, by a 32-bit/non-PE blob (`UpdateResourceW`) | Reports byte-identical (C++ vs Rust), exit codes equal, and equal to the frozen matrix modulo version/build/hash fields |
| V2 | `--version` parity | same | Identical files |
| V3 | Visual parity | `launcher_parity.py render`: ≥ 40 scenes (opening, every step state, spinner phases, done animation, success countdown, already running, every failure message, hovers) × scales 1, 1.25, 1.5, 1.75, 2 | Raw RGBA identical C++ vs Rust (tolerance 0) on this renderer; frozen digests per renderer; buttons and wrapped-message probes identical everywhere |
| V4 | Behavior parity | `launcher_parity.py flows`: ≥ 25 scenarios (every branch of §1.1) with the probe and the test runtimes in temporary folders | Transcripts (steps, headline, message, outcome, runtime folder, data folder, pinned folder, log lines with times masked) identical C++ vs Rust and equal to the frozen ones |
| V5 | Message catalog | `--catalog` | Every user-visible string of the C++ launcher appears in the Rust launcher's catalog verbatim |
| V6 | Window scoring | `--score` over a corpus of class/title pairs | Equal |
| V7 | Cross-language handshake | V4 with the probe's real `runtime_guard.cpp` | The Rust launcher reads the C++ DLL side's info block, failure channel and events |
| V8 | Unit tests | `cargo test -p vigil-launcher` | Scoring, compare, info parsing, version-from-name, extraction branches, lexical normalisation, JSON report, menu key, log rotation |
| V9 | Gates | Fresh copy, CI configuration | Build without warnings; every CTest; `cargo fmt/clippy/test`; `validate_repo`; every earlier instrument unchanged |
| V10 | Performance | Harness timing, sizes, imports | Frame cost ≤ C++ + 10 % (same scenes); window-to-first-frame comparable; executable size and imports recorded |
| V11 | AV spot check | Microsoft Defender custom scan of both executables | No detection (other engines: L13) |
| V12 | Falsification | Planted faults in the Rust launcher | Each caught by a named instrument |

### 4.2 Frozen references (`tests/fixtures/launcher-reference/`)

`render.json` (renderer → digests; sizes; probes), `flows.txt` (transcripts), `selfcheck.txt` (fault matrix),
`catalog.txt` (strings), `score.txt`, `scenes.json` and `flows.json` (the inputs). Recorded from the C++
launcher of this tree, with C++ and Rust required equal at freeze time. Like every frozen reference, they
change only with an intended, reviewed change.

### 4.3 Live (cannot be proven offline)

Injection into Lunar Client, the real DLL's handshake end to end, Lunar running as administrator,
antivirus products other than Defender, the window on real monitors (DPI, multiple monitors, drag),
the taskbar pin. Exact checklist: **L13** in LIVE_VALIDATION (rewritten for P8).

## 5. Risks

| Risk | L | I | Mitigation |
|---|---|---|---|
| AV heuristics treat a Rust injector differently | M | H | Same technique, no packing, plain resources, the same manifest; Defender scan offline (V11); L13 asks for the user's AV; the C++ launcher stays buildable for one release |
| The split of the C++ launcher changes it before the freeze | L | M | Mechanical move; the product C++ executable built and its self-check compared with the baseline's; the window drawn from the same function |
| Hidden behavior in COM or path handling differs | M | L | Pinned-folder scenarios in V4 with real `.lnk` files; failures are logged and never fatal, as in C++ |
| A Rust launcher binary without its resources | L | H | `--self-check` in CI (as before) fails if the exe lacks resource 301 or its version resource |
| Timing-dependent flows flake | M | L | Probe signals after it sees the module loaded; timeouts are arguments; transcripts exclude times |
| GL captures unavailable on CI | H | L | Exit 77 (skipped) as every GL instrument; flows and self-check need no GL and run in CI |

## 6. Falsification (planned; as run: docs/history/RUST_P8_REPORT.md §6)

F1 extraction reuses a file whose hash differs · F2 cleanup removes the current runtime · F3 the score
ignores "1.8.9" · F4 `compare` treats another build as the same · F5 the failure reason is not read ·
F6 the "game closed" branch reports a timeout · F7 the self-check skips the build comparison · F8 the
report writes `ok` before `checks` · F9 a step's detail drawn in the wrong colour · F10 the success
countdown bar runs the wrong way · F11 a message's wording changed · F12 the menu key ignores
`config.json` · F13 the taskbar rename ignores collisions · F14 the injection waits for Failed only.
Each must be caught by V1–V8.

## 7. Exit criteria

**The switch (this pass):** V1–V12 pass on a fresh copy; the frozen references committed in the tree;
`Vigil.exe` is the Rust launcher in the build, CI and release packaging; documentation updated.
**P8 complete:** the switch, **L13 passed** on the release that carries it (the live criteria of
RUST_PLAN §7: injection, handshake, AV), then the completion inventory (§2.3) removed with every
instrument green against the frozen references. Until L13 passes, P8 is not complete.

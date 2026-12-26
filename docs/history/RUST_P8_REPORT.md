# Rust migration — P8: the launcher in Rust (the switch)

The launcher step of the migration ([RUST_PLAN.md](RUST_PLAN.md) §7, P8). Plan:
[P8_PLAN.md](P8_PLAN.md). Before it: P7, complete since the P7D completion
([RUST_P7D_COMPLETION_REPORT.md](RUST_P7D_COMPLETION_REPORT.md)), whose live item **L29 passed** on
1.0-dev.30 (the user's report: no regressions). **P9 and P10 were not started.** Nothing was committed or
released; `version.yaml` is unchanged.

| | |
|---|---|
| Outcome | **The switch is done; P8 is not complete.** `Vigil.exe` is the Rust launcher in the build, CI and the release packaging, and every offline exit criterion of the switch passes on a fresh copy (§4). P8 completes only after **L13** (LIVE_VALIDATION §6.10) passes on the release that carries the switch, and the completion inventory (§8) is removed — RUST_PLAN §11.4 forbids removing the C++ implementation in the release that switches |
| What changes for the user | Nothing they should notice: the same window pixel for pixel, the same steps, messages, files, log lines and taskbar label, the same self-check report byte for byte. `Vigil.exe` is 7 350 272 bytes (C++: 7 248 896) |
| What was added | `rust/crates/vigil-launcher` (3 199 lines; one `unsafe` module); the C++ launcher split into a worker, a frame and a window (behavior unchanged) and built as `VigilLauncherCpp.exe` (the reference and fallback for one release; not published); twin harnesses; the probe game and four test runtimes; `tools/ci/launcher_parity.py` (CTest `launcher_parity`); frozen references (`tests/fixtures/launcher-reference/`) |
| What was decoupled now | The preview's GL helpers (`tools/preview/preview_gl.*`) — the preview no longer links the C++ toolkit; `resources.h` moved from `src/ui` to `assets/`; the DLL's two launcher signals moved into `runtime_guard` (`signalLauncher`) so the probe signals with the DLL's own code |
| Evidence | §4 (instruments), §5 (performance, sizes, imports, AV), §6 (falsification) |

---

## 1. The audit and what it changed

P8_PLAN §1 audits the C++ launcher (every branch of its flow, its resources, its dependencies), the
remaining C++ toolkit and who uses it. Six findings changed the plan (§1.4 there, A1–A6); the three that
shaped the work:

* **No seam (A2).** `work()` read the real `%LOCALAPPDATA%`, the real embedded resource and every window
  on the desktop — and the user's real Vigil data is on the development machine. The C++ launcher was
  split mechanically into `launcher_core` (the worker over an explicit `Env`), `launcher_view` (one
  frame) and `launcher.cpp` (the window). Both harnesses then run the **real** flow of each launcher in
  temporary folders against a probe process. Nothing in this pass ran the launcher flow against the
  user's data: the real executables ran only `--self-check` and `--version`.
* **The DLL half of the handshake is C++ until P10 (A3).** The probe game links `Vigil.dll`'s own
  `runtime_guard.cpp`; the DLL's Ready/Failed signals moved there (`signalLauncher`, behavior unchanged),
  so every flow scenario is a cross-language handshake (V7).
* **Switch, then completion (A1).** One plan, one report, one set of exit criteria whose last item —
  removing the C++ launcher and toolkit — is gated by L13, as P5, P7A and P7C were.

## 2. What was built

| Area | Files | What |
|---|---|---|
| `rust/crates/vigil-launcher` | 13 | `sys` (the only `unsafe` module: kernel32, user32, gdi32/WGL, opengl32, dwmapi, shell32, ole32 by COM vtable, version.dll; 62 `unsafe` blocks, each with a SAFETY note), `guard` (runtime info, compare, shared block, module scan, failure channel, version resource), `flow` (the worker over `Env`, every message verbatim), `selfcheck`, `logfile`, `paths` (data folder, 2.0 migration, MSVC's `lexically_normal`), `taskbar` (the pinned label), `sha256`, `view` (one frame on `vigil-ui`), `bin/vigil-launcher.rs` (the window), `bin/vigil-launcher-harness.rs`, `build.rs` |
| C++ launcher | 5 | `launcher_core.*`, `launcher_view.*` (split out of `launcher.cpp`, unchanged); `launcher.cpp` now only the window; built as `VigilLauncherCpp.exe` |
| Instruments | 9 | `VigilLauncherHarness` (C++) and `vigil-launcher-harness` (Rust) with one CLI; `VigilLauncherProbe`; test runtimes `VigilTestRuntime`, `…Bare`, `…Old` (1.0-dev.8), `…OtherBuild` (this version, another build); `launcher_parity.py`; `scenes.json` (49 window states), `flows.json` (44 scenarios), `score_corpus.txt` (32 pairs) |
| References | 6 | `tests/fixtures/launcher-reference/`: `selfcheck.txt`, `render.json` (digests per renderer), `probes.txt`, `flows.txt`, `score.txt`, `catalog.txt` — recorded from the C++ launcher with C++ = Rust required at the freeze |

**Build.** CMake compiles `assets/launcher.rc` and the embed line (`301 RCDATA` = `Vigil.dll`) into an
OBJECT library (`vigil_launcher_res`) and runs `cargo build --profile launcher -p vigil-launcher --bins`
with the version, build ID and the resource objects in the environment; `build.rs` hands them to the
linker (`/MANIFEST:NO`: the manifest is the `.rc`'s, as for the C++ executable). The result is copied to
`Vigil.exe` (target `VigilApp`). The resources of both executables are **byte-identical**: icons (7),
version block, manifest, the four fonts and the embedded runtime (§5).

**Fonts.** `Vigil.exe` reads its four faces from its own RCDATA 201–204 (`vigil_launcher::fonts_of`), as
the C++ launcher and `Vigil.dll` do; `vigil-ui` is built without embedded fonts. The Rust harness takes
the faces from the built `Vigil.exe` through the same function (`--fonts-exe`), so the frames are drawn
with the fonts the product ships.

**Panics.** The worker runs behind `catch_unwind`: a panic becomes "Vigil could not start" / "Vigil hit an
internal error. The log explains why." The window loop runs behind its own boundary: a panic is logged
(`launcher.log`) and the process exits with code 1. (Corrected at the P8 completion: this report first
called the worker boundary "the C++ `catch (...)`"; the C++ launcher had no exception handling at all,
so both boundaries are new. The completion made them unit-tested, docs/history/RUST_P8_COMPLETION_REPORT.md.)

**Intended differences (none visible in the instruments).** Paths are UTF-16 and text UTF-8 where the C++
launcher used the ANSI code page (A4: a profile path outside it showed `?` or threw); every instrument
uses ASCII paths, where both agree. Everything else reproduces the C++ behavior, MSVC's included:
`static_cast<int>(double)` (INT_MIN for NaN and out of range), `fs::is_directory` on a missing folder
(the error logged), `lexically_normal` (27 pairs recorded from MSVC), the case-sensitive cleanup name
test.

## 3. Build, packaging, CI and documents

* **CMake:** `vigil_launcher_res`, `VigilApp` (the Rust `Vigil.exe`), `VigilLauncherCpp`,
  `vigil_launcher_cpp`; the instruments under `VIGIL_BUILD_TESTS`; CTest `launcher_parity` with the DLL's
  other tests, so the CI configuration (which does not set `VIGIL_BUILD_RUST`) runs it — the final review
  found it first registered under `VIGIL_BUILD_RUST`, where CI would have skipped it. A render-only run
  exits 77 (skipped) where frames cannot be captured; a full run still runs everything else. `VigilPreview` no longer links
  `vigil_toolkit`.
* **CI (`validate.yml`):** the self-check step checks that `Vigil.exe` is the cargo output, runs
  `VigilLauncherCpp --self-check` and requires the two reports to be identical; `VigilLauncherCpp.exe` and
  its report are uploaded as a 14-day artifact (`vigil-launcher-cpp`), not as a release asset. The release
  packaging is unchanged: it publishes `Vigil.exe`, now the Rust one.
* **Documents:** RUST_PLAN (status, §6.2, the P8 row, §10.14), ARCHITECTURE (layers, linkage, "The
  launcher in Rust", file table, invariants 12–13), VALIDATION (layer row, CI, §16), LIVE_VALIDATION
  (L13 rewritten, §6.10, L29 recorded as passed), TECH_DEBT (the switch's accepted items), README.

## 4. Validation

Every instrument on the final build of this tree (C++ and Rust of the same build, then the Rust
launcher against the frozen references).

| # | Requirement | Result |
|---|---|---|
| V1 | `--self-check` parity | Both executables, intact and rewritten with `UpdateResourceW` (10 cases: intact, no runtime, this build's test runtime, a runtime without version, an older version, another build, truncated, header only, an executable, no version resource of their own): exit codes and reports **byte-identical** C++ ↔ Rust and equal to `selfcheck.txt`. The product executables: identical reports, exit 0 |
| V2 | `--version` | `1.0-dev.30 <build>` from both executables and both harnesses |
| V3 | Visual parity | 49 window states × scales 1, 1.25, 1.5, 1.75, 2 = **245 captures, 0 differing bytes** (tolerance 0) C++ ↔ Rust; equal to `render.json` on this renderer (AMD Radeon, driver 23.11.1); probes (buttons, wrapped lines) equal to `probes.txt` |
| V4 | Behavior parity | **44 flow scenarios**: transcripts (steps and details, outcome, headline, message, every file and its hash, every log line, every pinned shortcut with target and description) identical C++ ↔ Rust and equal to `flows.txt`; the timeout scenarios within their time bounds |
| V5 | Message catalog | 62 user-visible strings of the C++ launcher, every one in the Rust sources |
| V6 | Window scoring | 32 class/title pairs equal to `score.txt` |
| V7 | Cross-language handshake | V4: the probe uses `Vigil.dll`'s `runtime_guard.cpp` (shared block, failure channel, events) |
| V8 | Unit tests | `cargo test -p vigil-launcher`: 9 tests (SHA-256 vectors, `lexically_normal` against MSVC, the MSVC cast, the score, block parsing, module names, compare, the PE test) |
| V9 | Gates on a fresh copy | §4.1 |
| V10 | Performance | §5 |
| V11 | Antivirus | Microsoft Defender custom scan of both executables: no threats |
| V12 | Falsification | §6: every planted fault caught |

### 4.1 The final gate

A fresh copy of the working tree (every tracked and new file, no build or cargo output of this work),
configured as CI does (`-A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_RUST_ENGINE=ON`), every CI step run in
order (`C:/tmp/vigil-p8/gen/gate.sh`):

| Step | Result |
|---|---|
| `validate_repo.py` metadata, links, golden, engine-globals | Pass (1.0-dev.30; links in 60 documents; 600-frame golden trace; 7 engine files) |
| Configure and build (Release, `/W4 /WX`) | Pass, 0 warnings |
| CTest | **10 / 10** (`ui_fixtures`, `host`, `format_fixtures`, `shadow`, `shadow_mode`, `shadow_runtime`, `features`, `services`, `services_mode`, `launcher_parity`) |
| `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test --release` | Pass; 174 tests passed, 0 failed |
| Format round trips, `replay-check --strict --engine`, engine parity (1 000 scenarios, 300 marks scripts), test parity, services parity | Pass, unchanged |
| The CI self-check step (with the version and commit filled in) | Pass: `Vigil.exe` is the cargo output, its report equals `VigilLauncherCpp`'s, the embedded runtime is the built DLL |
| `launcher_parity.py --time 100` | Pass; frame cost 0.992× C++ |
| `launcher_parity.py --no-cpp` (the references alone, as after the completion) | Pass |

The first gate run found two defects, both fixed and the affected steps run again on the same copy
(rebuilt): `cargo fmt --check` failed on two of this pass's last edits (formatted), and the two extra
instrument runs, given a relative `--scratch`, failed one flow line because the pinned-shortcut targets were
written relative (the script now resolves every path argument; CTest, which passes absolute paths, had
passed).

## 5. Performance, size, imports

| | C++ (`VigilLauncherCpp.exe`) | Rust (`Vigil.exe`) |
|---|---|---|
| Size | 7 248 896 | 7 350 272 (+101 376; the embedded runtime, 5 042 176, in both) |
| Frame cost (49 scenes at scale 1, best of 3 × 100 frames) | 146.9 µs | 147.6 µs (**1.004×**; 0.985× and 0.992× in the other two measurements, the last on the fresh copy; budget 1.10) |
| Imports | KERNEL32, USER32, GDI32, OPENGL32, dwmapi, SHELL32, ole32, VERSION, bcrypt | KERNEL32, USER32, GDI32, OPENGL32, dwmapi, SHELL32, ole32, VERSION, ntdll, api-ms-win-core-synch-l1-2-0 (the last two from Rust's standard library; `Vigil.dll` imports both already). No `bcrypt`: the one hash is `sha256.rs` |
| Header | GUI, ASLR, NX, high-entropy VA | GUI, ASLR, NX, high-entropy VA |
| Resources | 15 | 15, byte-identical |
| Defender | No threats | No threats |

Single scenes vary between 0.88× and 1.21× from run to run (the worst scene changes between runs), with
the total at 0.985–1.004×; this is measurement noise on 120–190 µs frames, not a scene-specific cost.

## 6. Falsification

Every fault was planted in the Rust launcher's sources (`C:/tmp/vigil-p8/gen/falsify*.py`: one edit,
a build of every target, then `launcher_parity.py --no-cpp` against the frozen references, then the source
restored) — so each is caught by the references alone, as after the completion. The plan's 14 faults
(P8_PLAN §6) are all among them (planned → run: F1→G1, F2→G2, F3→G11, F4→G12, F5→G8, F6→G13, F7→F4,
F8→G3, F9→G4, F10→G5, F11→F1, F12→G14, F13→G6, F14→G15).

| # | Fault | Caught by | First evidence |
|---|---|---|---|
| F1 | A message reworded ("Vigil is now active") | flows | `headline Vigil is active` → `… is now active` |
| F2 | The close button 1 dp to the right | render | probe `button 1 434` → `435`; 240 of 245 captures |
| F3 | A window-score weight (100 → 99) | score | `121 LWJGL Lunar Client 1.8.9` → `120` |
| F4 | The self-check ignores the runtime's build | selfcheck | case `runtime-other-build`: exit 0, expected 1 |
| F5 | The cleanup's name test case-insensitive | flows | `vigil-lower.dll` deleted |
| F6 | Rust's saturating cast for the menu key instead of MSVC's | flows | `Key -2147483648` → `Key 2147483647` |
| F7 | Failed read as the game closing | flows | `Vigil did not come online` → `The game closed` |
| F8 | The cleanup's extension test case-insensitive | flows | `Vigil-X.DLL` deleted |
| F9 | The spinner's speed (5 → 4.9 rad/s) | render | 60 captures |
| F10 | A tampered reference (one message in `flows.txt`) | flows | the reference line named |
| F11 | The pinned shortcut's description not updated | flows | the shortcut's description |
| F12 | The default menu key (Right → Left Shift) | flows | `Press Right Shift` → `Left Shift` |
| F13 | Hidden windows count as the game | flows | `hidden-window` never ends (harness limit) |
| F14 | The online wait uses the load timeout | flows | `online-timeout` took 20.1 s, more than 8 s |
| F15 | The running runtime's build not read | flows | `already loaded: <version> (build <build>)` changed |
| F16 | The extracted runtime's version resource not checked | flows | `step 0 failed` → `done` |
| G1 | Reuse ignores the hash (same version, other bytes) | flows (new scenario `replace-same-version-other-bytes`) | the kept file `<runtime+trailing>` instead of `<embedded>` |
| G2 | The cleanup removes the current runtime | flows | the load fails at once: `online-timeout` and `load-slow` end in 0.1 s, below their bounds |
| G3 | The self-check writes `ok` before `checks` | selfcheck | line 9 |
| G4 | A step's detail in the faint colour | render | 195 captures |
| G5 | The success countdown runs the wrong way | render | 25 captures (`success-end`, `already-running`) |
| G6 | The taskbar rename ignores collisions | flows | `could not update pinned taskbar label (error 183)` |
| G7 | The online wait: Ready and Failed swapped | flows | `step 3 done` → `failed` |
| G8 | The runtime's failure reason not read | flows | the 1.0-dev.8 message → the generic one |
| G9 | The version from a module name sliced wrong | flows | `Vigil 1.0-dev.8 is running` → `1.0-dev.8.` |
| G10b | The display face read from the wrong resource (203 twice, 204 never) | render | 235 captures |
| G11 | The window score ignores "1.8.9" | score | `121` → `101` |
| G12 | Compare treats another build as the same | flows | `Vigil <version> is running` → `Already running` |
| G13 | The game closing reported as a timeout | flows | `The game closed` → `Vigil did not come online` |
| G14 | The menu key ignores `config.json` | flows | `Press F6` → `Press Right Shift` |
| G15 | The online wait ignores Ready | flows | `fresh-ready` never ends (harness limit) |

**31 of 31 caught.** Three things the falsification found, all fixed before the final gate:

* **A missing scenario.** Before G1 no scenario had a runtime file of this version with other bytes: a
  reuse that ignored the hash would have passed. Added `replace-same-version-other-bytes` (flows frozen
  again from the C++ launcher, C++ = Rust).
* **An equivalent fault.** The first G10 (the four font resources passed in another order) changed no
  pixel and was not caught — correctly: `vigil-ui`, like the C++ toolkit, registers all four faces with GDI
  and selects them by family name, so their order cannot matter. G10b plants a real resource fault instead.
  To make resource faults visible at all, the Rust harness now draws with the fonts it reads from
  `Vigil.exe` through the product's own reader (`--fonts-exe`), not from `assets/fonts`.
* **A misleading instrument report.** In the first run of G12–G15 (and possibly G2 and G9), a
  reconfiguration during the run had given the Rust launcher a new build ID while the test runtimes kept the
  old one: every flow failed for that reason, and the instrument reported the time bounds instead of the
  harness's message. Those six were run again after a full build (all caught, each for its own reason, as
  above); the driver now builds every target, and `launcher_parity.py` reports a harness failure before a
  time bound.


## 7. What only the game proves: L13

LIVE_VALIDATION §6.10 is the exact checklist, on the release that carries the switch:

1. `Vigil.exe --self-check` on the downloaded release: exit 0, `"ok": true`.
2. Fresh start with Lunar Client 1.8.9 running: the four steps, "Vigil is active", the menu key named;
   the overlay opens in game.
3. Start `Vigil.exe` again while it is active: "Vigil is already running".
4. With 1.0-dev.30 (the C++ launcher) already injected: the other-version message.
5. The window: Close, Open logs, dragging, Escape.
6. Close the game while Vigil is waiting for it to load: "The game closed".
7. Close the window (×) while it waits for the game: the process ends.
8. A second DPI scale (or a second monitor): the window sharp and the same layout.
9. A pinned taskbar shortcut: renamed to "Vigil <version>".
10. The user's antivirus: no detection, no block of the injection.
11. `launcher.log`: the same lines as before, nothing new or missing.

Optional: Lunar Client run as administrator (the launcher's `OpenProcess` denied). **Fallback:** if any
item fails, `VigilLauncherCpp.exe` from the CI artifact of the same build is the C++ launcher of that
release.

## 8. The completion (after L13)

Fixed now (P8_PLAN §2.3); mechanical, no new design:

| Remove | Why it can go |
|---|---|
| `src/platform/launcher.cpp`, `launcher_core.*`, `launcher_view.*`; target `VigilLauncherCpp`, library `vigil_launcher_cpp` | Replaced by `vigil-launcher` |
| `src/ui` (11 files, 2 667 lines), library `vigil_toolkit` | Its last user is the C++ launcher (the preview no longer links it) |
| `tools/launcher/launcher_harness.cpp` (`VigilLauncherHarness`) | The references are frozen; `launcher_parity.py --no-cpp` |
| `tools/ui_fixtures`' C++ side | After freezing `crt`, `themes`, `highlight`, `motion`; the `ui_fixtures` CTest becomes the Rust check only |
| The launcher half of `runtime_guard` (`findRunningRuntime`, the module scan, `compareRuntime`, the failure channel's reader) and `Vigil.dll`'s `bcrypt`/`version` links if nothing else needs them; `paths::runtimeDirectory`, `migrateLegacyData` | Only the C++ launcher calls them |
| The CI step that compares the two self-check reports and the `vigil-launcher-cpp` artifact | Nothing to compare |

`VigilLauncherProbe` and the test runtimes stay: they exercise the DLL-side C++ until P10.

## 9. Assessment

* **The switch: done.** Every offline exit criterion (P8_PLAN §7) passes on a fresh copy; the references
  are frozen in the tree; `Vigil.exe` is the Rust launcher in the build, CI and packaging; the documents
  are updated.
* **P8: not complete.** Two items remain, both gated: **L13** (§7) on the release that carries the
  switch, then the completion (§8), after which every launcher instrument runs `--no-cpp` against the
  frozen references.
* **Readiness for P9.** P9 (the runtime in Rust) does not depend on the completion's code: it touches
  `Vigil.dll`, not the launcher. It can be planned once L13 passes; starting it before would put two
  unvalidated switches in one release, which RUST_PLAN §11.4 avoids. Recommended order: release with the
  switch → L13 → the completion → P9.

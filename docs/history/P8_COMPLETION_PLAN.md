# P8 completion — plan

The last step of P8 ([RUST_PLAN.md](RUST_PLAN.md) §7): remove the C++ launcher, its fallback and the
remaining C++ UI toolkit, now that the Rust launcher has passed **L13** on 1.0-dev.31 (the user's report:
injection into Lunar Client works, every launcher function behaves normally, no regressions, no
antivirus warning or block). The switch: [P8_PLAN.md](P8_PLAN.md), [docs/history/RUST_P8_REPORT.md](RUST_P8_REPORT.md)
(1.0-dev.31, commit 882a1ce). The inventory was fixed there (P8_PLAN §2.3, report §8); this plan audits it
against the tree before anything is removed. **P9 and P10 are not in scope.** Nothing is committed or
released.

---

## 1. Audit

### 1.1 What is left of the C++ launcher and toolkit

| What | Files | Lines | Built as | Used by |
|---|---|---|---|---|
| The C++ launcher | `src/platform/launcher.cpp`, `launcher_core.{h,cpp}`, `launcher_view.{h,cpp}` | 952 | `VigilLauncherCpp.exe` (+ library `vigil_launcher_cpp`) | CI (the self-check comparison, artifact `vigil-launcher-cpp`), the C++ harness |
| The C++ toolkit | `src/ui/` — `anim`, `font`, `gfx`, `icons`, `theme` (`.h`/`.cpp`), `motion.h` | 2 667 | `vigil_toolkit` | The C++ launcher, `VigilLauncherHarness`, `VigilUiFixtures` — nothing else (`git grep`: no other includer; the preview stopped linking it in P8) |
| The C++ launcher harness | `tools/launcher/launcher_harness.cpp` | 420 | `VigilLauncherHarness` | `launcher_parity.py` (the C++ side, `--freeze`, `perf`) |
| The C++ side of the UI fixtures | `tools/ui_fixtures/ui_fixtures.cpp` | 318 | `VigilUiFixtures`, CTest `ui_fixtures` | Regenerates `crt`, `themes`, `highlight`, `motion` from the C++ toolkit and compares them with the committed files |
| The launcher half of the runtime guard | `runtime_guard.{h,cpp}`: `findRunningRuntime`, `createFailureChannel`, `readFailureReason`, `compareRuntime`/`RuntimeMatch`, `readModuleVersion`, `sha256Hex` | ≈ 90 | in `Vigil.dll`, the probe and `vigil_launcher_cpp` | Only `launcher_core.cpp` (the DLL calls none of them; `readModuleVersion` only through `findRunningRuntime`) |
| `paths::runtimeDirectory` | `src/core/paths.{h,cpp}` | 2 | `vigil_core` | Only `launcher_core.cpp` |

### 1.2 Findings

| # | Finding | Consequence |
|---|---|---|
| C1 | The inventory (P8_PLAN §2.3) lists `migrateLegacyData` for removal, but **`Vigil.dll` calls it** (`runtime.cpp`: the 2.0 data migration from the game folder) | It stays. Only `runtimeDirectory` goes. The inventory was wrong |
| C2 | `bcrypt` and `version` are linked into `Vigil.dll` and the probe only for `sha256Hex` and `readModuleVersion` — and the linker already drops both from the DLL (its imports name neither `bcrypt.dll` nor `VERSION.dll`) | Both links leave; `Vigil.dll`'s imports must stay exactly as they are (checked: before/after) |
| C3 | The four generated UI fixtures are committed and the Rust side checks every one (`vigil-ui/tests/fixtures.rs`: crt, themes, motion, sounds; `vigil-ffi/tests/ui_abi.rs`: highlight). Freezing them means proving, on the last build that has the C++ toolkit, that the committed files are exactly what it generates | `VigilUiFixtures check` on 1.0-dev.31 (the baseline build) must pass; then the tool, its CTest and the toolkit go. The files keep their header lines (the Rust tests regenerate the same text) |
| C4 | `launcher_parity.py` needs the C++ launcher for `--freeze`, `perf` and the catalog (it parses the C++ sources) | The C++ side becomes optional: `--cpp-dir <a 1.0-dev.31 build>` (as `toolkit_parity --cpp` names a 1.0-dev.28 preview). Without it every instrument compares the Rust launcher with the frozen references (what `--no-cpp` did). `catalog.txt` is frozen for good (the C++ strings); `--freeze` never rewrites it |
| C5 | The frame-cost instrument compared C++ and Rust in one run; without the C++ launcher it compares nothing (P7C's precedent retired its cost tool) | Freeze the C++ launcher's per-scene cost **on this machine** before removal (`perf.json`, keyed by renderer and CPU, best of 5 × 100 frames); on that machine the Rust cost is checked against it (budget 1.10 of the total); elsewhere it is reported. With `--cpp-dir` the live comparison still runs |
| C6 | Panic containment (the worker's and the window's boundaries) has **no instrument**: it was reviewed, never tested | Move both boundaries into the library as functions over a closure (`flow::run_guarded`, `run_window_guarded`) and unit-test them with a panicking closure: the worker's headline, message, step state and log line; the window's exit code 1 and log line |
| C7 | `rust/README.md` has no row for `vigil-launcher` (a gap left by the switch) | Added |
| C8 | Rust doc comments and `assets/resources.h` name C++ files that leave (and `resources.h` names a `resources.rs` that does not exist: the ids are `vigil_launcher::res`) | Corrected to say where the code was and that it was removed |
| C9 | CI's ctest step lists "UI fixtures" among its suites; the self-check step compares with the C++ launcher | Step texts updated; the comparison and the artifact removed; the Rust launcher's own checks stay (cargo output = `Vigil.exe`, embedded hash, version, build ID) |
| C10 | `VigilLauncherProbe` and the four test runtimes are C++ but exercise the **DLL's** half of the handshake (`claimRuntime`, `publishFailureReason`, `signalLauncher`) | They stay until P10 moves the DLL side to Rust |

## 2. Scope

### 2.1 Removed

`src/platform/launcher.cpp`, `launcher_core.{h,cpp}`, `launcher_view.{h,cpp}`; `src/ui/` (11 files);
`tools/launcher/launcher_harness.cpp`; `tools/ui_fixtures/ui_fixtures.cpp`; targets `VigilLauncherCpp`,
`vigil_launcher_cpp`, `vigil_toolkit`, `VigilLauncherHarness`, `VigilUiFixtures`, CTest `ui_fixtures`;
the launcher half of `runtime_guard` and `paths::runtimeDirectory`; the `bcrypt`/`version` links of
`Vigil.dll` and the probe; CI's C++ self-check comparison and the `vigil-launcher-cpp` artifact.

### 2.2 Kept

The Rust launcher (unchanged in behavior); `assets/launcher.rc`, `assets/resources.h`; the probe and the
test runtimes; `launcher_parity.py` and every frozen reference; `migrateLegacyData`; the DLL's half of
`runtime_guard`; `toolkit_parity.py`, `page_parity.py` (they already run against frozen references).

### 2.3 Added

`tests/fixtures/launcher-reference/perf.json` (C5); the panic-boundary functions and their tests (C6);
`--cpp-dir` (C4).

## 3. Order of work

1. **Freeze first, on the baseline** (a build of 882a1ce = 1.0-dev.31 in a temporary folder):
   `VigilUiFixtures check` (C3); the C++ launcher's cost (C5); `Vigil.dll`'s imports and size (C2); a full
   `launcher_parity.py` run (C++ = Rust = references) as the last proof with both sides.
2. Remove (§2.1), adapt the script (C4, C5), the boundaries (C6), comments (C8), CMake, CI.
3. Validate (§4), falsify (§5), the final gate on a fresh copy, documents.

## 4. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| W1 | Every launcher instrument without the C++ launcher | `launcher_parity.py` (no `--cpp-dir`): about, self-check fault matrix, frames (245, tolerance 0) and probes, 44 flows, score, catalog | Equal to the frozen references |
| W2 | The same Rust launcher as the C++ one of 1.0-dev.31 | `launcher_parity.py --cpp-dir <baseline>` | C++ (1.0-dev.31) = Rust (now) on every instrument where versions do not show (frames use the scenes' fixed version) |
| W3 | Performance | `perf` against `perf.json` (this machine) and against the baseline live | Total ≤ 1.10 × the C++ launcher's |
| W4 | Panic containment | `cargo test -p vigil-launcher` | The new boundary tests pass |
| W5 | The DLL unchanged | `dumpbin /dependents`, size; `shadow*`, `services*`, `features`, `host` suites | Imports identical; every suite passes |
| W6 | The toolkit gone without loss | `cargo test` (vigil-ui fixtures, vigil-ffi highlight); `toolkit_parity.py`, `page_parity.py` where frames can be captured | Pass |
| W7 | Nothing references what left | `git grep` for the removed names outside history documents | Only history (plans, reports of earlier phases) |
| W8 | Gates on a fresh copy, CI configuration | configure, build (`/W4 /WX`), CTest, cargo fmt/clippy/test, every CI tool, the CI self-check step, `validate_repo` | All pass |
| W9 | Executables | Size, imports, resources of `Vigil.exe`; Defender | Recorded; no detection |

## 5. Falsification

Planted in the Rust launcher after the removal, each must be caught by the references alone: a message
reworded; the close button moved; the window score's "1.8.9" weight; the self-check's build comparison;
the cleanup's case rule; the extraction's hash check; the handshake's wait order; the taskbar collision
rule; a font resource id. Planted in what this pass touches: the worker's panic boundary (the message,
the step state, catching at all) and the window's (the exit code); the DLL's half of the handshake
(`signalLauncher` signalling the wrong event, `claimRuntime` publishing the wrong build) — caught by the
flows through the probe; a frame made slower (a busy loop in the frame) — caught by `perf` on this
machine; a frozen reference tampered with.

## 6. Exit criteria (P8 complete)

W1–W9 pass on a fresh copy; every fault in §5 caught; the inventory removed (§2.1) with the C1 correction;
documents updated (RUST_PLAN §7 P8 ✅, ARCHITECTURE, VALIDATION, LIVE_VALIDATION, TECH_DEBT, READMEs).

## 7. Risks

| Risk | Mitigation |
|---|---|
| A reference can no longer be re-recorded after an intended change | `--freeze --cpp-dir` with a 1.0-dev.31 build (commit 882a1ce), as the toolkit's references are re-recorded from 1.0-dev.28; or a reviewed edit (VALIDATION §16) |
| Removing the `bcrypt`/`version` links breaks the link of `vigil_rs.lib` (Rust std) | Measured: the DLL imports neither today; the build is the test |
| `perf.json` is machine-bound | Keyed by renderer and CPU; elsewhere reported, not failed (as the renderer-bound frame digests) |
| A removed C++ file still compiled somewhere | W7 and a clean configure from scratch |

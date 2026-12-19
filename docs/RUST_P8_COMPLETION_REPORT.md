# Rust migration — the P8 completion: the C++ launcher and the C++ UI toolkit removed

The last step of P8 ([RUST_PLAN.md](../RUST_PLAN.md) §7). Plan: [P8_COMPLETION_PLAN.md](../P8_COMPLETION_PLAN.md).
Before it: the P8 switch ([RUST_P8_REPORT.md](RUST_P8_REPORT.md), [P8_PLAN.md](../P8_PLAN.md)), shipped in
1.0-dev.31 (commit 882a1ce), whose live item **L13 passed**: injection into Lunar Client works, every
launcher function behaves normally, no regressions, no antivirus warning or block (the user's report).
**P9 and P10 were not started. There is no further P8 subphase.** Nothing was committed or released.

| | |
|---|---|
| Outcome | **The P8 completion is done, and with it P8 is complete.** Every exit criterion of P8_COMPLETION_PLAN §6 passes: W1–W9 on a fresh copy (§4, §6), every planted behavioural fault caught (§5), the inventory removed with the C1 correction (§2), the documents updated |
| What changes for the user | Nothing they should notice. `Vigil.exe` is the same Rust launcher as on 1.0-dev.31: the same messages, files, log lines, kernel objects and pixels. `Vigil.dll` has the same imports and size. The only behavioural code change is structural: the worker's and the window's panic boundaries moved into named library functions (`flow::run_guarded`, `flow::run_window_guarded`) with the same effect |
| What was removed | 18 files deleted (4 357 lines) and the launcher's half of `runtime_guard` and `paths::runtimeDirectory` — **4 490 lines of C++** (§2). Targets `VigilLauncherCpp`, `vigil_launcher_cpp`, `vigil_toolkit`, `VigilLauncherHarness`, `VigilUiFixtures`; CTest `ui_fixtures`; the `bcrypt`/`version` links; CI's C++ self-check comparison and the `vigil-launcher-cpp` artifact |
| What was added | `tests/fixtures/launcher-reference/perf.json` (the C++ launcher's frame cost, frozen per machine); `launcher_parity.py --cpp-dir` / `--freeze-perf`; the panic boundaries as functions with a unit test; the `vigil-launcher` row of `rust/README.md` |
| Evidence | §3 (freezing before removal), §4 (validation W1–W9), §5 (falsification), §6 (the gate on a fresh copy) |

---

## 1. The audit

The plan audited the switch's removal inventory (P8_PLAN §2.3, report §8) against the tree before
anything was removed (P8_COMPLETION_PLAN §1, findings C1–C10). What it changed:

| # | Finding | Handled |
|---|---|---|
| C1 | The inventory listed `migrateLegacyData` for removal, but `Vigil.dll` calls it (`runtime.cpp`, the 2.0 data migration) | Kept; only `runtimeDirectory` left `paths` |
| C2 | `bcrypt` and `version` were linked only for the launcher's half of `runtime_guard`; the DLL's imports already named neither | Both links removed; the DLL's, the exe's and the probe's imports compared name for name with 1.0-dev.31: identical (§4 W5) |
| C3 | Freezing the UI fixtures needs proof that the committed files are what the C++ toolkit generates | `VigilUiFixtures check tests/fixtures/ui` on the 1.0-dev.31 build: "4 UI fixtures: all match the committed fixtures" (exit 0); then removed |
| C4 | `launcher_parity.py` needed the C++ launcher for `--freeze`, perf and the catalog (which parsed the C++ sources) | The C++ side is optional (`--cpp-dir <1.0-dev.31 build>`); without it every instrument checks the frozen references; `catalog.txt` frozen for good |
| C5 | The frame-cost instrument compared C++ and Rust in one run | The C++ cost frozen per machine (`perf.json`, renderer + CPU, best of 5 × 100 frames × 49 scenes); the Rust cost checked against it (≤ 1.10×) on that machine, reported elsewhere |
| C6 | Panic containment had no instrument (reviewed only) | `run_guarded` / `run_window_guarded` with the unit test `panic_boundaries_contain_and_report` (headline, message, step states, exit codes, the three log lines, non-string payloads) |
| C7 | `rust/README.md` had no `vigil-launcher` row | Added |
| C8 | Comments named files that leave; `assets/resources.h` named a non-existent `resources.rs` | Corrected (provenance kept: "removed at the P8 completion") |
| C9 | CI's step texts and the self-check comparison with the C++ launcher | Updated; the comparison and the artifact removed; the Rust launcher's own checks stay |
| C10 | The probe game and the four test runtimes are C++ but exercise the **DLL's** half of the handshake | Kept until P10 moves the DLL half to Rust |

One correction to the switch report was found and made: [RUST_P8_REPORT.md](RUST_P8_REPORT.md) §2 called the
Rust worker's boundary "the C++ `catch (...)`". The C++ launcher had **no exception handling at all** (an
exception on its worker ended the process); both Rust boundaries are new, and now tested.

## 2. What was removed

| Area | Files | Lines | What |
|---|---|---|---|
| The C++ launcher | `src/platform/launcher.cpp`, `launcher_core.{h,cpp}`, `launcher_view.{h,cpp}` | 952 | `VigilLauncherCpp.exe` and `vigil_launcher_cpp`: the reference and the fallback of 1.0-dev.31 |
| The C++ UI toolkit | `src/ui/` — `anim.{h,cpp}`, `font.{h,cpp}`, `gfx.{h,cpp}`, `icons.{h,cpp}`, `theme.{h,cpp}`, `motion.h` | 2 667 | `vigil_toolkit`: the C++ launcher's drawing core, the last C++ drawing code |
| The C++ launcher harness | `tools/launcher/launcher_harness.cpp` | 420 | `VigilLauncherHarness`: the C++ side of `launcher_parity.py` |
| The UI fixtures tool | `tools/ui_fixtures/ui_fixtures.cpp` | 318 | `VigilUiFixtures` and CTest `ui_fixtures` |
| The launcher's half of the guard | `src/platform/runtime_guard.{h,cpp}` | 128 | `findRunningRuntime`, `createFailureChannel`, `readFailureReason`, `compareRuntime`/`RuntimeMatch`, `readModuleVersion`, `sha256Hex` (and the `bcrypt`/`tlhelp32` includes). The runtime's half stays: `claimRuntime`, `publishFailureReason`, `signalLauncher` |
| `paths::runtimeDirectory` | `src/core/paths.{h,cpp}` | 4 | Only the C++ launcher wrote the runtime folder (the Rust launcher's is `paths.rs`) |
| Build, CI | `CMakeLists.txt`, `.github/workflows/validate.yml` | — | The five targets and the CTest; the `bcrypt`/`version` links; CI's report comparison and artifact |

Net: 23 C++ files changed, 4 490 lines removed, 9 added (comments). `src/ui`, `tools/launcher` and
`tools/ui_fixtures` no longer exist. The build now produces `Vigil.exe`, `Vigil.dll`, `VigilFormats`,
`VigilLauncherProbe`, `VigilParity`, `VigilPreview`, `VigilServices`, `VigilShadow` and the four C++ test
suites (and the probe's test runtimes) — no C++ launcher, no C++ harness, no fixtures tool.

`launcher_parity.py` was restructured around a `Side` (the Rust launcher, and with `--cpp-dir` the C++
one of a 1.0-dev.31 build): every instrument runs per side, compares the sides when both are present, and
always compares the Rust side with the frozen references. `--no-cpp` is gone (it is the default).

## 3. Freezing before removal (on 1.0-dev.31)

Everything the C++ code still generated was proven and frozen on a build of commit 882a1ce (1.0-dev.31,
`git archive` of HEAD; build ID 882a1ce348.20261219203457) **before** a file was removed:

| What | Evidence |
|---|---|
| UI fixtures (`crt`, `themes`, `highlight`, `motion`; `sounds` frozen since P7C-1) | `VigilUiFixtures check tests/fixtures/ui`: all 4 match, exit 0 |
| The launcher references, against the C++ launcher | `launcher_parity.py --cpp-dir` (both sides on the baseline): about agree; self-check equal to the reference; 245 captures C++ = Rust at tolerance 0, probes identical, 245 equal to the reference; 44 flows, score and catalog (62 strings) equal |
| The C++ frame cost | `--freeze-perf`: 49 scenes, best of 5 × 100 frames, mean 162.1 µs per frame on "ATI Technologies Inc. \| AMD Radeon (TM) Graphics \| 4.6.0 Compatibility Profile Context 23.11.1.231017 \| AMD Ryzen 7 5825U with Radeon Graphics"; Rust 164.8 µs in the same run (1.017×) |
| Imports and sizes of `Vigil.dll`, `Vigil.exe`, `VigilLauncherProbe.exe` | Recorded for W5/W9 |

## 4. Validation (P8_COMPLETION_PLAN §4)

| # | Requirement | Result |
|---|---|---|
| W1 | Every launcher instrument without the C++ launcher | **Pass** (fresh copy): about (harness = exe); self-check fault matrix (10 executables) equal to `selfcheck.txt`; 245 captures at 5 scales equal to the frozen digests (same renderer) and probes equal; 44 flows equal to `flows.txt`; 32 windows equal to `score.txt`; 62 strings all in the Rust launcher. Also CTest `launcher_parity` in the work build and the fresh copy |
| W2 | The same launcher as the C++ one of 1.0-dev.31 | **Pass**: `--cpp-dir` = the 1.0-dev.31 build, against the work build with every removal applied: 245 captures C++ = Rust (tolerance 0), probes identical, every flow scenario "C++ and Rust identical", 32 windows identical, self-check and references equal |
| W3 | Performance (≤ 1.10× C++) | **Pass**: against the live 1.0-dev.31 C++ launcher 0.984× (169.9 vs 167.3 µs); against `perf.json` 1.032× (work build) and 1.075× (fresh copy, 174.2 µs) |
| W4 | Panic containment | **Pass**: `cargo test -p vigil-launcher` 10 of 10 including `panic_boundaries_contain_and_report`; falsified (K10–K13) |
| W5 | The DLL unchanged | **Pass**: `Vigil.dll` 5 042 176 bytes (= 1.0-dev.31), 263 imported names identical; `Vigil.exe` 7 350 272 bytes, 228 names identical; `VigilLauncherProbe.exe` 95 names identical (212 480 → 211 968 bytes: the launcher half of the guard left it); `host`, `shadow`, `shadow_mode`, `shadow_runtime`, `features`, `services`, `services_mode` pass |
| W6 | The toolkit gone without loss | **Pass**: `cargo test` (vigil-ui fixtures: CRT, themes, motion, sounds; vigil-ffi highlight); `toolkit_parity` 774 captures 0 differences; `page_parity` 1 214 captures, 4 240 probes, 0 differences; `ui_workflows` 13 workflows 0 differences; `ui_switch` every check; `ui_declarations` 283 settings. (As before this pass, the gallery and page digests were recorded on another renderer, so on this one those two tools compare sizes and probes, not pixels — VALIDATION §14/§15) |
| W7 | Nothing references what left | **Pass**: `git grep` for every removed file, target and function: only history (earlier plans and reports, the switch's report), provenance comments ("removed at the P8 completion") and the frozen fixtures' header lines (which the Rust tests regenerate byte for byte, so they keep naming their generator). `docs/UI_UX.md`, a 1.0-dev.7 design record, got a note that its file names are historical |
| W8 | Gates on a fresh copy | **Pass** (§6) |
| W9 | Executables | `Vigil.exe` 7 350 272 bytes, Windows GUI subsystem, `.rsrc` 0x664000 bytes (the embedded runtime, fonts, icon, version), SHA-256 `80633c72…f70595` for this build; Microsoft Defender custom scan: **no threats** |

## 5. Falsification

Planted after the removal, one at a time, each on a full rebuild of every target (the work build, CI
configuration), checked by the named instrument **against the frozen references alone** (no C++
launcher present), the source restored after each (all 17 sites verified restored; the build rebuilt
clean). Driver: a script outside the repository; logs kept with the pass's evidence.

| # | Fault | Instrument | Result |
|---|---|---|---|
| K1 | A message reworded ("Vigil is now active") | flows, catalog | **Caught**: flows.txt line 9, `headline Vigil is active` → `… is now active` |
| K2 | The close button 1 dp to the right | render | **Caught**: probes.txt line 2 (`button 1 434` → `435`); 240 of 245 captures differ |
| K3 | The window score ignores "1.8.9" | score | **Caught**: score.txt line 1, 121 → 101 |
| K4 | The self-check ignores the runtime's build | selfcheck | **Caught**: `runtime-other-build` exits 0 instead of 1; selfcheck.txt line 176 |
| K5 | The cleanup's name test case-insensitive | flows | **Caught**: flows.txt line 455 (`vigil-lower.dll` deleted) |
| K6 | Reuse of a runtime file ignores its hash | flows | **Caught**: flows.txt line 438 (`<runtime+trailing>` kept instead of replaced) |
| K7 | The online wait: Ready and Failed swapped | flows | **Caught**: flows.txt line 5, `step 3 done` → `failed` |
| K8 | The taskbar rename ignores collisions | flows | **Caught**: flows.txt line 534 (`error 183` instead of the label update) |
| K9 | The display face read from the wrong resource (204 → 203) | render | **Caught**: 235 of 245 captures differ |
| K10 | The worker boundary's message changed | `cargo test -p vigil-launcher` | **Caught**: `panic_boundaries_contain_and_report` fails |
| K11 | The worker boundary removed (the closure runs outside `catch_unwind`) | `cargo test` | **Caught**: the panic escapes; the test fails |
| K12 | The window boundary exits 0 on a panic | `cargo test` | **Caught** |
| K13 | A worker panic reported as success | `cargo test` | **Caught** |
| K14 | `Vigil.dll`'s `signalLauncher` signals Failed for every event (`runtime_guard.cpp`) | flows (the probe runs the DLL's code) | **Caught**: flows.txt line 5, `step 3 done` → `failed` |
| K15 | `Vigil.dll`'s `claimRuntime` publishes the version as the build | flows | **Caught**: flows.txt line 115, "Already running" → "Vigil <version> is running" |
| K16 | The frame 40 µs slower (a busy loop in `draw_frame`) | perf (`--time 100`, against `perf.json`) | **Caught 3 of 4 runs**: 1.131×, 1.168×, 1.109× the frozen C++ cost; one run measured under the 1.10 budget (see below) |
| K16b | The frame 80 µs slower | perf | **Caught 2 of 2 runs**: 1.502×, 1.287× |
| K17 | A frozen reference tampered with (`score.txt` 121 → 122) | score | **Caught**: score.txt line 1 |

**17 of 17 behavioural faults caught on every run** (K1–K15, K17). On cost, K16 sits at the edge of
what the budget can see: 40 µs of CPU work per ~162 µs frame shows only as +11–17 % on this GPU-bound
measurement (the CPU work partly overlaps the GPU's), and run-to-run noise put one run below 1.10×.
A regression clearly beyond the budget (K16b) is caught every time. The clean build measures 1.017×–1.032×
(§3, §4 W3). This is the nature of a timed budget, recorded in TECH_DEBT; it is not a gap in the
references.

## 6. The final gate on a fresh copy

A copy of the working tree (`git ls-files -co --exclude-standard`, 1 293 files, no build or cargo
output, no `__pycache__`), configured as CI does (`-A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON
-DVIGIL_RUST_ENGINE=ON`), 14:56–15:27:

| Step | Result |
|---|---|
| `validate_repo` metadata, links, golden, engine-globals | all exit 0 (version 1.0-dev.31) |
| configure; build Release (`/W4 /WX`) | exit 0; exit 0 |
| CTest | **9 of 9** (host, format_fixtures, shadow, shadow_mode, shadow_runtime, features, services, services_mode, launcher_parity) |
| `cargo fmt --check`, `clippy --all-targets -D warnings`, `test --release`, `build --release --bins` | exit 0; exit 0; **175 passed, 0 failed**; exit 0 |
| `cross_formats` | 43 inputs: 19 identical round trips, 24 refused alike, 1 documented divergence, 0 problems |
| replay-check | the Rust engine reproduces the golden outcome |
| `engine_parity` (1 000 + 300 marks scripts) | identical to the frozen results |
| `test_parity` | complete (59 retired, matched against their last C++ run) |
| `services_parity` | every event and request reproduced |
| CI's self-check step (version 1.0-dev.31, commit 882a1ce) | exit 0, `"ok": true` |
| UI instruments (W6) | all exit 0 |
| `launcher_parity --time 100` (no C++) | **every instrument passed**; perf 1.075× the frozen C++ cost |
| Build products | no `VigilLauncherCpp.exe`, `VigilLauncherHarness.exe` or `VigilUiFixtures.exe`; imports identical to 1.0-dev.31 (W5) |

Not run here: GitHub Actions itself (it runs when the change is pushed; nothing was pushed). The documents
edited after the copy was taken (this report, RUST_PLAN, TECH_DEBT, P8_PLAN) were link-checked again on
the working tree.

## 7. An incident during this pass

While building the 1.0-dev.31 baseline, a script of mine ran `Vigil.exe --version` **without a file
argument**. That is not a launcher command, so the real launcher started (as the user's double-click
would) against the user's real data folder, `%LOCALAPPDATA%\Vigil`. It was stopped within the minute
(it had found no game). Its effect, assessed read-only:

* one line appended to `logs\launcher.log` ("… Vigil.exe 1.0-dev.31 (build 882a1ce348.20261219203457) starting");
* `runtime\` now holds `Vigil-1.0-dev.31.dll` (the baseline build's runtime, 5 042 176 bytes); the
  earlier runtime file there was removed by the launcher's own cleanup, as on any start;
* nothing was injected; `config.json`, history, profiles, sessions and traces were not touched; no
  taskbar label was changed.

The official launcher replaces a runtime file whose hash differs from the one it embeds on its next start,
so nothing needs repairing; the file may also be deleted by hand. Since then every launcher run in this
pass went through the harnesses in temporary folders, and `Vigil.exe` was only ever given
`--self-check <file>` or `--version <file>`.

## 8. Assessment

**P8 is complete.** The switch shipped and passed L13 on 1.0-dev.31; the completion removed the C++
launcher, its fallback, its harness, the last C++ UI toolkit and the fixtures tool, and the Rust launcher
passes every retained instrument against the frozen references alone, with `Vigil.dll` and `Vigil.exe`
byte-for-byte unchanged in imports and size. No blocker remains.

What stays open, none of it blocking:

* **L13 per release.** The launcher's live checklist (LIVE_VALIDATION §6.10) stays the per-release
  regression check. The completion adds no live item: the binaries behave as on 1.0-dev.31.
* **Re-recording.** A launcher reference can be re-recorded from C++ only with a 1.0-dev.31 build
  (`--freeze --cpp-dir`); otherwise an intended change edits the reference in review, as every earlier
  completion's references.
* **Frame cost** is enforced only on the machine `perf.json` was recorded on, and catches a regression
  near the budget only usually (§5, TECH_DEBT).
* **C++ that stays for P9/P10**: the runtime's half of the handshake (`runtime_guard.cpp`), the probe
  game and the test runtimes that exercise it, `key_names`, `chat_language`, the HTTPS transport and the
  whole game adapter.

**Readiness for P9 (the game adapter): ready.** Nothing outside `Vigil.dll` needs a C++ twin any more;
the engine, services, interface, toolkit and launcher are Rust and proven against frozen references; the
runtime already reads the Rust engine through queries (P7D), so P9 can port the runtime's logic onto Rust
data directly. Preparations P9 inherits are listed in RUST_PLAN §10.14–§10.15 (resource-linked Rust
binaries, the kernel32 bindings of `vigil-launcher/src/sys.rs`, the probe game, tested panic boundaries).
P9 needs its own plan (RUST_PLAN §11.2) and its own live gate on two Lunar versions; it was not started.

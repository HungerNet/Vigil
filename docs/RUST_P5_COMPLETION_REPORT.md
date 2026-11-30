# Rust migration — P5 completion report: the C++ engine removed

The final step of phase P5 of [RUST_PLAN.md](../RUST_PLAN.md) §7 ("…then deleted"). Plan:
[P5_COMPLETION_PLAN.md](../P5_COMPLETION_PLAN.md). The switch itself: [P5_PLAN.md](../P5_PLAN.md),
[RUST_P5_REPORT.md](RUST_P5_REPORT.md). **P6 was not started.**

| | |
|---|---|
| Status | ✅ **P5 complete**: the live criterion (one release with the Rust engine driving, no regression reports — L21) is met on the user's report, and the C++ engine is removed. P6 (services) is the next phase |
| What changed for the user | Nothing in detection, alerts, records or files: everything shown and kept was already the Rust engine's since 1.0-dev.18, and the parity instruments prove it unchanged. Status → Diagnostics: *Engine* reads "Rust" (or "restarted", "stopped", "unavailable"); *Engine parity* — which described the C++ engine beside the Rust one — is now *Engine view* ("N updates · verified"); the report section `[Engines]` is `[Rust engine]`. If the Rust engine fails, a fresh one takes over once with a new session, and a second failure stops detection until the game restarts, with the records kept — there is no C++ engine to fall back on. Per frame the engine work costs ≈ 35 % less (no standby) |
| What was removed | The C++ engine's computation (the pipeline, tracks, classification, combat attribution, every check's evaluation, the confidence arithmetic, the match tracker's update, history and journal I/O, the engine's log lines): 3 001 lines of `src/detection`, 6 files. The standby, the failover, the fallback mode and its P4 shadow, the difference report, the cost budget (`src/shadow/shadow.*`, most of `host.cpp`). The settings `diagnostics.cppEngine` and `diagnostics.engineShadow`. `log::DivertScope`. Three C++ tests of removed units |
| What was kept | The engine **model** and **declaration** the C++ UI reads (until P7), the UI-side marks store, profiles, traces, outcomes; the view, `EngineAccess`, the digests and the dump; the engine host (one engine); ABI 2 unchanged; every instrument — VigilParity, VigilShadow, VigilReplay, VigilFormats, the preview, `engine_parity.py`, `test_parity.py`, `replay-check`, the corpus, the generator, the golden trace — and the C++ engine suites, all now running the Rust engine **through the DLL's engine host** |
| Evidence | The C++ engine's last outputs were recorded before anything was removed (and the 1 008 host sessions checked once more with each engine driving alone: identical). After the removal the Rust engine reproduces all of them byte for byte — through the host and natively — on the corpus under 416 configurations, 1 000 generated scenarios with their files and digests, 300 marks scripts and 1 008 host sessions with live-like events; the C++ suites pass through the host with every expectation count and frame digest unchanged; CTest 12/12; 10 injected faults, each caught |

---

## 1. Audit of P5 and the live evidence

Done before any change; details in [P5_COMPLETION_PLAN.md](../P5_COMPLETION_PLAN.md) §1.

| Item | Result |
|---|---|
| P5 implementation criteria, re-run on a clean build of `HEAD` (`8a3d2b4`, 1.0-dev.20) | ✅ CTest 12/12 (677 s); suites 80 tests / 631 expectations; `VigilShadow --all`: fallback = P4 (no differences, 8/8 sensitivity faults), Rust drives (533 854 view updates, 1 425 753 slots verified, the standby agreed on 1 425 545), sinks identical on 208 sessions, failover on 100; engine parity identical (corpus 2 912 digests, 1 000 generated, 300 marks scripts); test parity complete (54 tests, 438 = 427 + 11); `VigilParity` twice `BD8432B1…3FDFBB`; golden ✓; self-check ✓; `fmt`/`clippy` clean; `validate_repo` ✓ |
| Since the P5 commit (`5acae09`) | Only `src/platform/launcher.cpp` (the user's taskbar fixes, 1.0-dev.19/20) and the committed `rust/.cargo/config.toml` (`9deb582`; P5 finding A2 resolved) |
| Live criterion L21 | ✅ on the user's report ("ran it: all clean"): 1.0-dev.18 (and dev.19/20, runtime unchanged) with *Engine* "Rust" and *Engine parity* "no differences" in every session, nothing took over, no regression noticed. Per-session counts and the one-time fallback-switch trial were not reported; no difference report exists, so nothing needed classifying. Not verifiable from here: no live data on this machine, `gh` not authenticated |
| RUST_PLAN §11.4 | Holds: the switch shipped in 1.0-dev.18, the removal ships in a later release |

## 2. What was done

| Area | Change |
|---|---|
| `src/detection` | `Engine` is the model: `initialize` (the declaration), `setConfig`, `playerState`, `monitoringEnabled`, the getters, the state; no `onFrame`, `onWorldChanged`, `resetSession`, `flushHistory`, paths, `CheckContext`. The ten check files keep their constructors, `registerSettings` (parameters, presets, warnings — every literal unchanged), `requirements`, `supportsTickSampling`; evaluation, per-player state and helpers removed. `check.*` without `CheckContext`, `Exemptions`, `PlayerCheckState`, `fmt`. `ConfidenceModel` keeps its displayed value; `confidence.cpp` → `evidence.cpp` (`deriveEnvelope`, used by profile import). `session.*` the container; `match.*` the state and `gamePhaseName`; `roster.*` the entity kinds and name/UUID rules; `combat.h` `CombatEvent`; `replay.*` without its engine runner. Deleted: `track.*`, `combat.cpp`, `confidence.cpp` |
| `src/shadow` | `host.*`: one engine, four states (Running, Restarted, Stopped, Unavailable — plan §3.2); the P5 call path, inputs, view checks and log handling otherwise unchanged. `rust_engine.*`: no "not built" stubs, no shadow-role calls. `view.*`: `EngineAccess::setMarksPath` (the stopped host's marks writer) and `extrasDigest` (the reference); `copyMarks`, `setFiles`, `extrasDifference` removed. Deleted: `shadow.*` |
| `src/core/log` | `DivertScope` removed: the files are byte-identical to 1.0-dev.17's |
| DLL | `runtime.*`: the two settings no longer registered; the host started without options; the status mapping; `followEngine` follows a restart. `ui/app.h` `EngineInfo` (was `ShadowInfo`); `page_status.cpp`: *Engine*, *Engine view*, `[Rust engine]` |
| Tests | `tests/sim.h`: `FrameWorld` (frames only; the corpus, scenarios and generator use it). `tests/engine_world.h` (new): `EngineRun`, the engine-backed `World`, `replayThroughHost` — a test fails if its host ever repairs, restarts or stops. The three suites converted (include, two setups take the marks path); three tests retired (`tests/test-parity.json`, class `retired`, with their last C++ counts). `shadow_tests` rewritten: 13 host tests |
| Tools | VigilParity, VigilReplay, VigilFormats (session profiles) and the preview run the engine through the host. VigilShadow rewritten for one engine: `--trace`, `--primary` with `--expect` (the reference), `--reference`, `--restart`, `--host-sensitivity`, `--host-bench`, `--all` |
| The reference | `tests/fixtures/engine-reference/` (new, ≈ 450 KB): `corpus.txt.gz`, `generated-1000-20261127.txt.gz`, `marks-300-20261128.txt.gz`, `host-sessions.txt`, README with provenance, SHA-256 sums and the rule for changing them |
| CI scripts | `engine_parity.py`: host output = Rust output = reference (prefixes for smaller counts of the same seed). `test_parity.py`: retired tests from their record; a retired test the C++ suite still runs is an error |
| Build, CI | `VIGIL_RUST_ENGINE` on by default and required by the DLL, the preview, the engine-level suites and the tools; `vigil_shadow` = host + wrapper; the shadow-mode test passes `--expect`. `validate.yml`: `--reference`, step names and messages |
| Rust | Doc comments of `vigil-ffi` only (`lib.rs`, `handle.rs`); no code |
| Docs | This report and the plan; RUST_PLAN (status, §6.2, §6.3, §7 — P5 ✅, P6 next —, §8, §10.6), ARCHITECTURE, VALIDATION (§1, §2, §4, §6, §9, §10, §11–§12), LIVE_VALIDATION (L21 ✅, L22, §6.1–§6.2), TECH_DEBT, README, rust/README, P5_PLAN §7.3, RUST_P5_REPORT status |

## 3. Design decisions

1. **The model stays, the engine goes.** The C++ UI reads `detection::Engine` at ~150 call sites,
   edits its marks, and registers the declaration the checks carry. Keeping the type and its read
   API (and the declaration) while removing every evaluation path removes the engine without
   touching the UI; the view already filled the model since P5. The checks' declarations are proven
   equal to the Rust ones twice: by `engine-schema.json` (validation `config schema`) and by the
   registry dump inside the corpus reference.
2. **A frozen reference instead of a live oracle.** Every comparison that ran against a live C++
   engine now runs against what it produced on the same inputs, recorded from the baseline build.
   Three files are exactly what the committed tools of `8a3d2b4` write (`VigilParity` default,
   `--generate`, `--marks`), so they are reproducible by checking that commit out. The fourth —
   one line per VigilShadow session: folds of the pulse, the extras and the marks after every
   frame, every sweep slot and the full state at the end, and the files written (wall clock
   masked) — needed a per-session line the baseline tool did not print: the baseline VigilShadow
   was given a `--reference cpp|rust` mode (the same `SessionTrace`/`sessionLine` code the new
   tool has, plus `EngineAccess::extrasDigest`), and recorded twice — the C++ engine driving the
   baseline host alone, then the Rust engine alone, in separate runs: **the 1 008 lines were
   identical**, so the reference is both the C++ engine's and deterministic. The patch lived only
   in the scratchpad sandbox; the post-removal tool computes the line with the same code.
3. **Everything runs the product's path.** Rather than deleting the C++ engine suites (P5_PLAN
   §7.3 expected that), `tests/engine_world.h` gives them the Rust engine through the DLL's own
   engine host, with the view checked in every slot after every call. Every remaining test kept its
   name, expectations and frames (§4, V4), so `test_parity.py` now compares the same engine reached
   two ways — through the host, the ABI and the view, and natively. Likewise VigilParity,
   VigilReplay, VigilFormats and the preview: nothing tests an engine the product does not run.
4. **Failures without a C++ engine.** P5 answered a Rust failure with the standby, or — without one
   in agreement — a fresh engine with a new session. The fresh engine is now a fresh Rust engine,
   at most once per game start (a deterministic failure must not loop); a second failure stops
   detection for that game start. The user's marks are never lost: a fresh engine receives any edit
   the failed one never got, and a stopped host makes the UI-side store the file's writer without
   reloading it. A Rust engine that cannot start leaves the Records working (the store loads and
   saves the file). The "cannot start" case is tested without a new hook: a `tamperView` that breaks
   every update makes the start's first, full update fail.
5. **ABI 2 unchanged.** The shadow-role functions are unused by the host but stay: removing them
   would change ABI 2's meaning (§11.5) for nothing; the Rust side has no code change at all.
6. **Diagnostics keeps its layout.** Two rows before, two rows after: *Engine parity* became
   *Engine view*, the live check that remains.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | The C++ engine is gone | ✅ §4.1 |
| V2 | The Rust engine reproduces the C++ engine everywhere it was compared | ✅ `engine_parity.py`: corpus — VigilParity through the host = `vigil-parity` = reference (2 912 digests, the registry declaration, the default dumps); generated — deterministic (plan and results), identical to the reference (1 000 scenarios, 525 982 frames, 24 of 24 indicators, sinks: 654 journals, 521 logs, 311 marks files, 6 659 profiles, 0 round-trip failures); marks — the C++ store = the Rust engine = reference (300 scripts, 100 read-only). `replay-check --strict --engine` ✓. CTest `engine_parity` 508 s (baseline 473 s) |
| V3 | The host with live-like events reproduces the C++ engine | ✅ `VigilShadow --primary --expect`: 8 fixed + 1 000 generated sessions, 531 338 frames, 2 134 UI marks actions, 300 world changes, 200 resets; 533 854 view updates (1.68 GB), 1 425 753 slots verified, 0 repairs; **1 008 sessions identical to the C++ engine's reference** (after every frame, at the end, the files) |
| V4 | The C++ suites still say what they said | ✅ detection 30 / 137, validation 10 / 199, records 11 / 78 through the host — exactly the baseline's per-test expectation counts and frame digests, minus the three retired tests (§4.3); `test_parity.py`: 54 C++ tests, 53 mirrored, C++ 438 = Rust 427 + host-only 11 (the baseline's totals), 3 retired matched against their record |
| V5 | Restart and stop | ✅ `VigilShadow --restart`: 100 sessions, a panic at a different frame in each — a fresh engine took over in the same frame and ran every later one, the view exact, the marks file = what the user sees; a second panic stopped it and a later marks edit was saved. `shadow_tests`: restart (new session, own journal), stop (no frame after, edit saved), unavailable (Records work) |
| V6 | Faults | ✅ `--host-sensitivity`: the clean session = the reference; a corrupted byte, a value-altered and a truncated update repaired once each; permanently corrupted updates restarted, then stopped; a Rust-only configuration replaced by a fresh engine; Rust-only world change, reset and marks change — the view exact — caught by the reference |
| V7 | Performance | ✅ §4.4 |
| V8 | Host behavior | ✅ `shadow_tests` 13 / 62 |
| V9 | Golden trace | ✅ `VigilReplay --expect` (through the host), `replay-check --strict --engine`, `validation_tests` `golden trace` |
| V10 | Formats unchanged | ✅ `VigilFormats check`: 14 generated files, 56 canonical files, all match the committed fixtures (session profiles now captured from the Rust engine's view); `cross_formats.py`: 64 inputs, 29 identical round trips both ways, 35 refused alike, 0 problems; `cargo test` |
| V11 | Diagnostics and settings | ✅ The status mapping and rows (code); the removed keys are unknown keys, which the registry keeps and writes back (records `settings keep unknown keys`); the preview's Status page shows the renamed row only below the fold |
| V12 | User experience | ✅ Preview, every page at 1280×800, baseline vs this pass, two runs each for a noise mask: players, records, checks, settings identical; overview and status differ only in the measured tick cost (0.24 → 0.18 ms, wall-clock), utilities only in the pulsing Monitoring dot (clock-driven) |
| V13 | Build, binary, gates | ✅ §4.2 |
| V14 | Falsification | ✅ §5 |

### 4.1 The removal, audited (V1)

`grep` over `src` after the pass:

| Looked for | Found |
|---|---|
| `onFrame`, `onTick(`, `onCombat(`, `onHitTaken(`, `PlayerTrack`, `CombatResolver`, `classifyEntity`, `ConfidenceModel::add`, `saveHistory`, `loadHistory` | Nothing but one comment naming the Rust function a check's explanation refers to |
| `cppEngine`, `engineShadow`, `standby`, `failover`, `EngineMode`, `ShadowStatus`, `writeDifferenceReport`, `DivertScope` | Only the comment in `runtime.cpp` saying the two keys are no longer registered (`Health::Standby` is an unrelated UI state) |
| Files | `src/detection/{track.h,track.cpp,combat.cpp,confidence.cpp}`, `src/shadow/{shadow.h,shadow.cpp}` deleted |
| Size | `src/detection` −3 001 lines (+323, the declarations' new comments and the model's), `src/shadow` + `src/core` −1 070 (+224); `Vigil.dll` 4 705 280 → 4 460 032 bytes (−245 KB) |

### 4.2 Build and binary (V13)

| Check | Result |
|---|---|
| Build of the working tree (one configure, NMake Release, `/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON`, `VIGIL_RUST_ENGINE` default) | ✅ no warning, no error |
| CTest | ✅ **12/12** (653 s; baseline 677 s): `shadow_mode` 110 s (167), `engine_parity` 508 s (473) |
| The final tree, CI-equivalent clean build of a fresh copy (one configure) | ✅ no warning; CTest 12/12 (647 s; `engine_parity` 509 s, `shadow_mode` 102 s). The first run failed three format tests because the copy had left out the two fixture folders named `config` (a `robocopy /XD` exclusion of the harness, not the code); with them copied, all three passed |
| `Vigil.exe --self-check` | ✅ ok (working-tree build and the final clean build) |
| The DLL | contains "(Vigil Rust engine, C ABI 2)"; imports **identical** to the baseline (WINHTTP, OPENGL32, GDI32, USER32, WINMM, SHELL32, ole32, api-ms-win-core-synch-l1-2-0, bcryptprimitives, KERNEL32, ntdll) |
| Rust gates | `cargo fmt --check`, `clippy --all-targets -D warnings` clean; `cargo test --release` (CTest `rust_tests`) ✓ |
| `validate_repo` | see §8 (run on the final tree) |

### 4.3 Test parity matrix (V4)

| Suite | Baseline (C++ engine) | Now (Rust engine through the host) | Difference |
|---|---|---|---|
| detection | 32 tests / 152 | 30 / 137 | `confidence model` (4) and `match tracker phases` (11) retired |
| validation | 11 / 208 | 10 / 199 | `confidence invariants` (9) retired |
| records | 11 / 78 | 11 / 78 | none |
| Per test (`--counts`) | 64 + 22 + 22 lines | 60 + 20 + 22 | Exactly the retired tests' lines missing; every other expectation count and frame digest identical |

### 4.4 Performance (V7)

`VigilShadow --host-bench --count 100`, best of 3, per frame; the baseline's tool run right after
on the same machine (this machine varies ±20 % between runs).

| Configuration | Compute only: avg / p99 | With the data folder: avg / p99 |
|---|---|---|
| Baseline: C++ alone | 5.6 / 41 µs | 82.8 / 2 349 µs |
| Baseline: Rust alone | 25.5 / 177 µs | 52.7 / 761 µs |
| Baseline: **Rust + C++ standby (the shipped default of dev.18–20)** | 37.8 / 276 µs | 64.8 / 812 µs |
| **Now: the Rust engine through the host** | **24.4 / 174 µs** | **48.5 / 713 µs** |

Within the budget (≤ 0.25 ms average, ≤ 1 ms p99); 35 % (compute) and 25 % (with files) below
what the last release ran.

## 5. Falsification

Each fault alone in a sandbox copy of the tree (`fals.ps1`), rebuilt, the instrument run, the file
restored. Every fault was caught:

| # | Fault | Caught by | What it showed |
|---|---|---|---|
| F60 | Rust engine: carry-over 0.75 instead of 0.5 | V3, V2, V4 | `corpus-phases-and-roles` differs from the C++ engine's reference; engine parity: host and Rust differ from the reference at line 2; `carry-over to the next game`: "carried suspicion 90.4 from 99.4" |
| F61 | View reader drops `matchStartedMs` (P5's F45) | V3 only | `trace-golden-arena`: the extras fold differs from the reference, every other field equal. **`shadow_tests` pass and the live digests cannot see it** — the per-frame extras fold is the only instrument that does, as plan finding C8 anticipated |
| F62 | The host never pushes a UI marks edit | V3, V4 | The live view check sees it first ("the view differs from the Rust engine in the marks", repaired); `records_tests`: the host repair is reported and two expectations fail |
| F63 | The restart does not run the failed frame on the fresh engine | V5 | "frame 11: the fresh engine did not run it" |
| F64 | The stopped host does not make the marks store the writer | V5, V8 | "a marks edit after the stop was not saved" (and `shadow_tests` `a second failure stops the engine`) |
| F65 | The host drops the Rust engine's log lines | V3, V2, V8 | The files differ from the reference; generated sinks differ at line 4; "each detection logged once (0 lines, 4 detections)" |
| F66 | One digit of one reference line edited | V3 | `corpus-duels` differs from the reference; the 7 other fixed sessions identical |
| F67 | One byte of the generated reference changed | V2 | Host and Rust both differ from line 2 |
| F68 | A retired test's recorded count changed (4 → 5) | V4 | "confidence model: 4 Rust + 0 host-only expectations, C++ has 5" |
| F69 | One view update per test corrupted (repaired by the host; every expectation still passes) | V4 | "FAIL the engine host had to repair the view" — the engine world fails the test without counting an expectation |

## 6. Findings

| # | Finding | Action |
|---|---|---|
| C1 | `rust/.cargo/config.toml` committed after P5 (`9deb582`) | Recorded; P5-1 resolved (TECH_DEBT) |
| C2 | `.gitattributes`, `rust/.gitignore` still untracked | Unchanged (the user's) |
| C3 | The C++ engine was used far beyond the DLL (preview, 54 tests, four tools) | All moved onto the host (§3.3); nothing lost |
| C4–C11 | The model/declaration split, restart/stop, the reference, extras, settings, `DivertScope`, ABI | As planned (P5_COMPLETION_PLAN §1.3) |
| PC-1 | **Deviation from P5_PLAN §7.3**: the C++ engine suites were kept (through the host), not deleted | A stronger result: 51 C++ tests keep testing the product path; recorded in P5_PLAN §7.3 |
| PC-2 | Some committed files are CRLF in the index (TECH_DEBT); files rewritten with LF showed as whole-file diffs | Every rewritten file restored to its committed line endings; the diff is the real change (71 files, +2 068 / −5 865 lines) |
| PC-3 | F61 shows the live digests do not cover the match tracker's timing; only the offline reference does | Accepted (the view writer is exact by construction and the reference runs on every build); a future ABI could add an extras digest kind (TECH_DEBT candidate, not needed now) |
| PC-4 | Running the corpus through the host costs CI ≈ 35 s more in `engine_parity` | Within the 45-minute build budget |
| PC-5 | A failed Rust engine's queued log and journal lines of the failing call are lost | Accepted, TECH_DEBT (was P5-8 for the journal) |

## 7. Differences and their classification (RUST_PLAN §6.3)

| Difference | Class |
|---|---|
| Engine outputs, files, view, C++ suites — against the C++ engine's reference | **None** (V2–V4, V9, V10) |
| Diagnostics: *Engine* values, *Engine view* (was *Engine parity*), `[Rust engine]` (was `[Engines]`) | Expected implementation difference — the rows described the removed engine |
| A Rust failure: a fresh Rust engine (once), then no detection until restart; a start failure: no detection (P5: the C++ engine) | Expected implementation difference of the removal — never observed live (L21); records never lost (V5) |
| `diagnostics.cppEngine` / `diagnostics.engineShadow` no longer do anything | Expected; the keys are preserved in `config.json` |
| Preview: the tick-cost text and the Monitoring pulse | Benign — wall-clock-driven, varies run to run |
| Lower cost per frame | Expected (no standby) |

No regression; nothing blocks.

## 8. Exit criteria review

| Criterion | Result |
|---|---|
| RUST_PLAN §7 P5: "no regression reports for one release" (L21) | ✅ 1.0-dev.18–20, the user's report; nothing to classify |
| RUST_PLAN §7 P5: "C++ engine removed" | ✅ V1 (§4.1) |
| The standby, the fallback setting and path, the dual-engine parity infrastructure removed; what later phases need retained | ✅ §2; the model, declaration, view, digests, host, every instrument, the corpus, generator and golden trace retained |
| Behavior, formats and ABI preserved | ✅ V2–V4, V9–V12; ABI 2 unchanged |
| RUST_PLAN §8 Testability: "every C++ test has a Rust counterpart before the C++ code is removed" | ✅ test parity complete (V4) |
| RUST_PLAN §11.4: not in the release that switched | ✅ |
| Gates green; falsification recorded; docs updated | ✅ V13, §5, §2; `validate_repo` on the final tree: metadata, links, golden, engine globals ✓ |

**P5 is complete. P6 (services: utilities and identity) is the next phase** (RUST_PLAN §7).

## 9. Recommendations and next steps

1. **Commit** this pass (the user's), and bump the version and release notes.
2. **Release and run L22** (LIVE_VALIDATION): the first release without a C++ engine to fall back
   on — *Engine* "Rust" and *Engine view* "verified" in every session, records persist across a
   restart. Send any "restarted", "stopped", "unavailable" or "repaired" with the report and a trace.
3. **P6** — write `P6_PLAN.md` first (RUST_PLAN §11.2): utilities and identity behind an injectable
   fetcher, the feature tests ported (`features`: 7 tests / 52 expectations).
4. Candidates the C++ engine's removal makes possible, each a **deliberate, reviewed behavior
   change** against the reference (never inside a port): simplifying `hashorder` (MSVC
   `unordered_map` order) and `msvcsort`; idiomatic refactors of the expression-for-expression port
   (TECH_DEBT).
5. Older debts still open: the crafted-profile `localtime_s` crash (C++ profile store), the
   unchecked `Marks::save` stream, renormalizing line endings (commit `.gitattributes`), a trace
   format 2 with exact non-finite numbers.
6. At the next ABI version (when the host or the UI moves to Rust): drop the shadow-role functions.

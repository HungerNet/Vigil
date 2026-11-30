# P5 completion — removing the C++ engine (plan)

The last step of phase P5 of [RUST_PLAN.md](RUST_PLAN.md) §7 ("…then deleted"; P5_PLAN.md §7.3).
Written before any code of this pass, after an audit of the completed P5 work and its live
evidence (§1), as RUST_PLAN §11.2 requires. **P6 is not part of this pass.**

| | |
|---|---|
| **Scope (RUST_PLAN §7, P5_PLAN §7.3)** | Remove the C++ engine implementation, the standby, the fallback setting and its execution path, and the engine-side parity infrastructure that existed only for the dual-engine period. Keep what later phases need: the view and the UI-side engine model until P7, every offline instrument, the corpus, the generator, the golden trace |
| **Exit criterion (RUST_PLAN §7)** | "No regression reports for one release; C++ engine removed" — the first half is L21 (§1.2), the second is this pass (§7) |
| **Constraints** | Behavior-preserving: what the user sees and keeps is the Rust engine's output, unchanged (RUST_PLAN §8). No threshold, wording or layout change (§11.3), except Diagnostics rows that described the removed engine. Every file format and the C ABI unchanged (ABI 2 stays; §11.5). The game must not crash or stall because an engine is missing (RUST_PLAN §5, §9). Not in the release that switched (§11.4: the switch shipped in 1.0-dev.18) |
| **Baseline** | `git archive HEAD` (`8a3d2b4` = 1.0-dev.20; P5 committed by the user as `5acae09`, released as 1.0-dev.18; dev.19/20 changed only the launcher), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON -DVIGIL_RUST_ENGINE=ON`), one configure |

---

## 1. Audit of P5

### 1.1 P5 implementation criteria, re-verified on the committed tree

Every P5 implementation criterion (P5_PLAN §7.1) re-run on a clean build of `HEAD`, not taken from
the report.

| Criterion (P5_PLAN §7.1) | Re-run | Result |
|---|---|---|
| The Rust engine drives `Vigil.dll` through a view proven equal to it after every call; it is the only writer of the engine's files | CTest `shadow_mode` (`VigilShadow --all --count 1000`: `--primary`, `--sinks`) and `shadow` (host tests) | see §1.4 |
| The C++ engine remains as a hidden fallback (setting, start failure, failover), validated in every role | `VigilShadow --all` (P4 part = fallback, `--failover`), `shadow_tests` | see §1.4 |
| Parity and diagnostic infrastructure retained | CTest `engine_parity`, `test_parity`, `rust_tests`, `format_round_trips`, `format_fixtures`; `replay-check --strict --engine`; `VigilParity` twice | see §1.4 |
| No C++ engine code removed or changed in behavior; gates green; docs updated | `git diff da34d26 HEAD -- src/detection`; CTest 12/12; `cargo fmt/clippy`; `validate_repo` | see §1.4 |

### 1.2 The live exit criterion (P5_PLAN §7.2, LIVE_VALIDATION L21)

| Evidence | Finding |
|---|---|
| Repository | P5 committed as `5acae09` and released as **1.0-dev.18** (`version.yaml`); 1.0-dev.19 and dev.20 changed only `src/platform/launcher.cpp` (taskbar title and pins). LIVE_VALIDATION §2 still lists L21 as 🆕; no checklist block, session count or classification was committed |
| This machine | No `%LOCALAPPDATA%\Vigil` folder: no live session ran here (no `shadow\difference-*.txt`, no reports, no logs) |
| GitHub | `gh` is not authenticated in this environment; no tracking issue could be read |
| The user (asked before any work of this pass) | **"Ran it: all clean"** — the release was run in Lunar Client; *Engine* read "Rust" in every session, *Engine parity* "N frames · no differences", nothing "took over", no regression noticed. Per-session counts and the one-time fallback-switch trial were not reported |

**Conclusion.** The live criterion is met on the user's report: one release (1.0-dev.18, and
dev.19/20 with an unchanged runtime) with the Rust engine driving and no regression reports;
no difference report exists, so RUST_PLAN §6.3 classification has no entries and no regression is
unresolved. It is recorded in LIVE_VALIDATION §2 (L21 ✅, counts "not recorded"). The fallback
switch's live trial was not reported; it is moot, because this pass removes the switch (§3.6).
RUST_PLAN §11.4 holds: the switch shipped in dev.18, the removal ships in a later release.

### 1.3 Findings of the code and documentation audit (what this pass must respect)

| # | Finding | Consequence for this pass |
|---|---|---|
| C1 | `rust/.cargo/config.toml` was committed after P5 (`9deb582`): P5 finding A2 / P5-1 is resolved; the CMake guard stays | Nothing to do; recorded |
| C2 | `.gitattributes` and `rust/.gitignore` are still untracked (P4 A8, P5 A3) | Unchanged: repository policy is the user's |
| C3 | The C++ engine is used far beyond the DLL: the **preview** renders every page from a real C++ engine fed synthetic frames; the three engine **suites** (54 tests) drive it through `tests/sim.h`; **VigilParity**, **VigilReplay** (the golden `--expect` step of CI), **VigilFormats** (the session-profile fixtures) and **VigilShadow** run it | Deleting it naively would drop the preview's content, 51 live tests, CI's golden replay and two fixtures. Each of these switches to the Rust engine **through the DLL's own engine host** (§3.4) — the product path |
| C4 | The UI (C++ until P7) needs the engine **model**, not the engine: the record types, the session container, the match tracker's state, the marks store it edits, the check catalog, and the **declaration** (248 parameters, presets, indicators, warning predicates) that `config_binding` registers in the settings registry. The checks declare their parameters in the same classes that evaluate them | `src/detection` keeps the model and the declaration; every evaluation path goes (§3.1). The view and `EngineAccess` stay until P7 (P5_PLAN §7.3, TECH_DEBT) |
| C5 | Without a C++ engine, the P5 failover has no partner. P5 already had the answer when the standby was not in agreement: a fresh engine and a new session | A Rust failure restarts a **fresh Rust engine** once per game start; a second failure stops detection for that game start, and the user's marks stay editable (the UI-side store writes them) (§3.2) |
| C6 | Without a C++ engine, a Rust engine that cannot start means no detection for that game start (P5: the C++ fallback drove). It never happened live (L21) | Diagnostics says so, Records keep working (§3.2); an *expected implementation difference* of the removal, documented |
| C7 | `engine_parity.py`, `test_parity.py`, `shadow_mode` and three CI steps compare against a **live** C++ engine | The C++ engine's last outputs become a committed, frozen **reference** recorded from `HEAD` (§3.3); every comparison is kept, against it |
| C8 | Some P5 checks had no anchor but the standby: the view's "extras" (match timing, session start, marks read-only state — not in any digest), and the host-level files with live-like host events (`--sinks`) | They move into a per-session reference line recorded from the C++ engine (§3.3) |
| C9 | `diagnostics.cppEngine` and `diagnostics.engineShadow` are only meaningful with two engines | Both registrations go; `config.json` keeps unknown keys, so existing files are preserved byte for byte in meaning (§3.6) |
| C10 | `log::DivertScope` (core/log) exists only for the standby (TECH_DEBT) | Removed |
| C11 | The C ABI's shadow-role functions (`set_marks`, `load_history`) become unused by the host | Kept: removing them is an ABI change (§11.5) for no behavioral gain; the Rust side is untouched by this pass (§3.8) |

### 1.4 Audit results

Run on a separate copy of `HEAD` (`git archive`), one configure, NMake Release, `/W4 /WX`, DLL +
launcher + preview, `-DVIGIL_BUILD_RUST=ON -DVIGIL_RUST_ENGINE=ON`.

| Check | Result |
|---|---|
| Build | no warning, no error |
| CTest | **12/12 passed** (677 s; `engine_parity` 473 s, `shadow_mode` 167 s) |
| C++ suites | detection 32 / 152, features 7 / 52, records 11 / 78, validation 11 / 208, ui_logic 5 / 60, shadow 14 / 81 — 80 tests, 631 expectations, 0 failed |
| Fallback mode = P4 (`VigilShadow --all`, C++ drives) | golden 600 frames, corpus 7 / 4 756 frames, 1 000 generated / 525 982 frames / 535 864 sweep slots with 2 134 marks actions, 300 world changes, 200 resets: no differences; all 8 sensitivity faults reported (7 at +0, the one-ulp position at +9) |
| Rust drives (`--primary`) | 8 fixed + 1 000 generated sessions, 531 338 frames, 533 854 view updates (1.68 GB), 1 425 753 slots verified, 1 425 545 standby slots compared: the view = the Rust engine = the C++ standby on every call |
| One writer, the C++ bytes (`--sinks`) | 208 sessions: marks, history, journal and detections log identical (wall clock masked) |
| Failover (`--failover`) | 100 sessions, a panic at a different frame in each: the standby took over in the same frame, every later frame, the final state and the files = the C++ engine alone's; without a standby a new C++ engine took over (100) |
| Host sensitivity | 3 transfer faults repaired once each; permanent corruption and a Rust-only configuration handed over; Rust-only world change, reset and marks change seen by the standby at frame 201 with a complete report |
| Engine parity (`engine_parity.py`) | corpus 2 912 digests identical; generated deterministic and identical (1 000 scenarios, 525 982 frames, sinks and shadow lines); marks 300 scripts identical |
| Test parity | 54 C++ tests, 53 mirrored (1 host-only); expectations C++ 438 = Rust 427 + host-only 11; frames identical |
| `src/detection` since P3B | `git diff da34d26 HEAD -- src/detection`: the five `friend struct EngineAccess;` declarations only (P5 V1); since the P5 commit only `src/platform/launcher.cpp` changed in `src`, and `rust/.cargo/config.toml` was added |
| `validate_repo` | metadata (1.0-dev.20), links (37 files), golden (600 frames), engine globals (39 files): ok |
| The DLL | 4 705 280 bytes (= the P5 report's); contains "(Vigil Rust engine, C ABI 2)" |
| `VigilParity` twice | byte-identical, SHA-256 `BD8432B1…3FDFBB` — the value P3A, P3B, P4 and P5 recorded |
| Golden trace | `VigilReplay --expect` matches |
| `Vigil.exe --self-check` | ok (1.0-dev.20) |
| Rust gates | `cargo fmt --check` and `clippy --all-targets -D warnings` clean (`cargo test --release` is CTest `rust_tests`, passed) |
| The reference, recorded | `corpus.txt` = the line above; generated `expected.txt` SHA-256 `9C97E24A…676944` (582 838 bytes); marks `expected.txt` `30FFE6B7…64F3FC`; retired tests: `confidence model` 4 expectations, `match tracker phases` 11, `confidence invariants` 9 (no frames each); host sessions: 1 008 lines from the baseline host with the C++ engine driving alone, **identical, line for line, to a second run with the Rust engine driving alone** (`A2AF1816…` for the file) |

**Conclusion: every P5 implementation criterion holds on the committed tree, and the live exit
criterion is met on the user's report (§1.2). The completion step may start.** The baseline's
outputs are kept: they become the frozen reference (§3.3).

## 2. What "the C++ engine removed" means

| Removed | Kept (and why) |
|---|---|
| `Engine::onFrame` and the whole pipeline: tracks (`track.*`), classification (`roster.cpp`'s classifier), exemptions, records' relevance and carry-over, stall detection, combat attribution (`combat.cpp`), every check's evaluation (`onTick`, `onCombat`, `onHitTaken`, per-player states), evidence emission, the confidence model's arithmetic (`confidence.cpp`), the match tracker's update, pruning, statistics, history load/merge/save, the journal, the engine's "detections" log lines | The **model** the UI reads through the view: `PlayerRecord`, `Session` (container, counters), `MatchTracker` (state, getters), `ConfidenceModel` (value), alerts, debug lines, combat events, filtered entities, statistics, `Engine` getters, `playerState`, `monitoringEnabled` — until P7 |
| `Engine::resetSession`, `onWorldChanged`, `flushHistory`, `setHistoryPath`, `setMarksPath`, `setJournalDirectory`; the `CheckContext` interface | The **declaration**: `Engine::initialize`, every check's identity, indicators, parameters, presets and warning predicates (`registerSettings`), `config.*`, `config_binding.*` — the settings registry shows them (UI, until P7) |
| The standby, the failover, the fallback mode, the P4 shadow (`shadow.*`), the difference report, the cost budget | The **marks store** (`marks.*`, UI-side until P7), saved profiles (`snapshot.*`), traces (`trace.*`), outcomes (`replay.*` minus its engine runner), `deriveEnvelope` (profile import) |
| `diagnostics.cppEngine`, `diagnostics.engineShadow` | The **view** (`view.*`), `EngineAccess`, the digests and the dump: the host checks the view against the Rust engine after every call, offline tools compare full states |
| `log::DivertScope` | The engine host (one engine), `RustEngine`, ABI 2 |
| The C++ tests of removed units: `confidence model`, `match tracker phases` (detection), `confidence invariants` (validation) — their Rust twins stay, their C++ record is frozen (§3.3) | Every other C++ engine test, now **driving the Rust engine through the DLL's host** (§3.4); VigilParity, VigilShadow, VigilReplay, VigilFormats, the preview, `engine_parity.py`, `test_parity.py`, `replay-check`, the corpus, the generator, the golden trace, every Rust test |

## 3. Design

### 3.1 The engine model (`src/detection` after the pass)

`detection::Engine` keeps its name and its read API, so the ~150 UI call sites and the view do not
change; it no longer computes anything. It is `initialize()`d (the declaration), takes
configurations (`setConfig`, which the settings sync calls), answers `playerState` and
`monitoringEnabled` from its configuration and marks, and holds the state the view writes. The
checks keep their constructors (identity, summary, about, confidence defaults), `registerSettings`
(parameters, presets, warnings), `requirements()` and `supportsTickSampling()` — what the catalog,
Checks page, Status and the `checks.json` fixture read — and lose `createState`, `onTick`,
`onCombat`, `onHitTaken` and their helpers. `track.*` and `combat.cpp` go; `roster.cpp` keeps
`entityKindName` and `isValidPlayerName`; `match.cpp` keeps `gamePhaseName`; `confidence.cpp`
becomes `evidence.cpp` with `deriveEnvelope` only; `session.cpp` keeps the container.

`validate_repo.py engine-globals` keeps checking that the model owns no mutable global.

### 3.2 The engine host with one engine

| State | When | Detection | The view | The user's files |
|---|---|---|---|---|
| **Running** | The Rust engine started (ABI, layout, panic policy, schema, paths) | Rust | Updated and checked after every call (unchanged from P5) | Written by the Rust engine |
| **Restarted** | The Rust engine failed while running (a caught panic, a refusal, a view it cannot be shown through) and a fresh one started — at most once per game start | A fresh Rust engine, a new session (as after `/vigil reset`; P5's "no standby in agreement" path) | Replaced by the fresh engine's full update; the UI and the alert sequence follow it (`engineGeneration`) | The fresh engine gets the paths (loads marks and history as at start) and any marks edit the failed engine never received |
| **Stopped** | A second failure, or the restart failed | None for the rest of this game start | Keeps the last state | The UI-side marks store gets the marks path (without reloading) and saves the user's edits itself, so none is lost |
| **Unavailable** | The Rust engine could not start | None for this game start | Empty | The marks store loads and writes the marks file (Records work as before) |

The host's calls, inputs, view checks, log handling and cost accounting are P5's, minus everything
that served the standby. Diagnostics and `runtime.log` say which state and why.

### 3.3 The frozen C++ reference (`tests/fixtures/engine-reference/`)

The C++ engine's last outputs, recorded from the baseline build of `HEAD` (the C++ engine of
1.0-dev.20) and committed; every instrument that compared with a live C++ engine compares with
them instead. Nothing may regenerate them silently: they change only with an intended behavior
change, reviewed like the golden expectation (VALIDATION.md), and from then on describe the Rust
engine.

| File | What the C++ engine produced | Compared by |
|---|---|---|
| `corpus.txt.gz` | `VigilParity out.txt` (registry declaration, corpus shapes, 2 912 full-state digests, full default dumps; SHA-256 `BD8432B1…3FDFBB`) | `engine_parity.py`: = VigilParity (now through the host) = `vigil-parity` |
| `generated-1000-20261127.txt.gz` | `VigilParity --generate --count 1000 --seed 20261127`'s `expected.txt` (digest, summary, sinks and shadow lines per scenario) | the same, per scenario (any count ≤ 1 000 with that seed) |
| `marks-300-20261128.txt.gz` | `VigilParity --marks --count 300 --seed 20261128`'s `expected.txt` | the same (the marks store is still C++, so both sides stay live too) |
| `host-sessions.txt` | One line per VigilShadow session (golden trace, corpus, 1 000 generated with live-like host events): folds of the pulse, the extras and the marks after every frame, every sweep slot and the full state at the end, the files written (masked) — recorded with the C++ engine driving the baseline host, and checked equal with the Rust engine driving it before anything was removed | `VigilShadow --primary` (CTest `shadow_mode`) |
| `tests/test-parity.json` (*retired* entries) | The `--counts` lines (expectations, frame digest) of the three removed C++ tests | `test_parity.py` |

### 3.4 Tools and tests through the engine host

The one rule: **wherever the C++ engine ran, the Rust engine now runs through the DLL's engine host
and the C++ side reads the view** — exactly the product's path.

| Was | Becomes |
|---|---|
| `tests/sim.h` `World` feeds a C++ `Engine` | `World` builds frames only (the corpus, scenarios and generator use it); `tests/engine_world.h` adds the engine: an `EngineHost` in its own pathless (or marks-file) data, `w.engine` = the view, every sweep slot verified after every call. The detection, validation and records suites keep their tests, expectations and frames |
| `replayFrames(Engine&, frames)` (`detection/replay.cpp`) | `tests/engine_world.h` `replayThroughHost(frames, config)`; `summarize` and the outcome formats stay |
| VigilParity: the C++ engine | The host (Rust engine + view); output format unchanged, compared with the reference and with `vigil-parity` |
| VigilReplay: the C++ engine | The host; `--expect` (CI's golden step) unchanged |
| VigilFormats: session profiles from a C++ replay | From a host replay (the C++ capture over the view); `format_fixtures` must stay byte-identical |
| VigilShadow: both engines | One engine: `--primary` (with the reference), `--trace`, `--restart`, `--host-sensitivity`, `--host-bench`; `--all` runs the first four |
| The preview: a C++ engine | The host, in the preview's temporary folder; the marks it seeds are written by the UI-side store before the Rust engine loads them |

### 3.5 Diagnostics

The card keeps its two engine rows (no layout change): **Engine** — "Rust", "Rust · restarted",
"stopped" or "unavailable" with the reason in the tooltip — and **Engine view** (was *Engine
parity*, which described the other engine): "N updates · verified" / "… · M repaired". The report
section `[Engine]` keeps its lines; `[Engines]` becomes `[Rust engine]`: state and reason,
restarts, the view (updates, bytes, checks, repairs), host cost, library and ABI.

### 3.6 Settings

`diagnostics.cppEngine` and `diagnostics.engineShadow` are no longer registered. A `config.json`
that holds them keeps them (unknown keys are kept and written back, VALIDATION §5), so a downgrade
still finds them; they do nothing.

### 3.7 Build

`VIGIL_RUST_ENGINE` defaults to ON and is required by the DLL, the preview, the engine suites,
`shadow_tests`, VigilParity, VigilReplay, VigilFormats and VigilShadow (CMake says so); a build
without cargo builds the core, services and UI-logic tests only. `vigil_detection` stays pure (std
+ `vigil_core`); `vigil_shadow_core` (digests, dump, view) too; `vigil_shadow` = the host + the
Rust wrapper + `vigil_rs.lib`.

### 3.8 The Rust side and the ABI

Unchanged: no Rust source changes are needed (comments that mention the standby or the fallback
are updated). ABI 2, its layout digest and the DLL marker "(Vigil Rust engine, C ABI 2)" stay. The
shadow-role functions stay in the ABI, unused by the host, so nothing about ABI 2 changes meaning.

## 4. Inventory

| # | Work | Where | Verified by |
|---|---|---|---|
| W1 | Record the reference from the baseline (corpus, generated, marks, host sessions, retired tests) | `tests/fixtures/engine-reference/`, `tests/test-parity.json` | V2, V3 |
| W2 | Engine → model: remove the pipeline, the checks' evaluation, tracks, combat resolver, classifier, confidence arithmetic, match update, history/journal | `src/detection/*` | V1, V4, V13 |
| W3 | Host with one engine: Running / Restarted / Stopped / Unavailable; remove standby, failover, fallback, shadow, report, budget | `src/shadow/host.*`, `rust_engine.*`, `view.*`; delete `shadow.*` | V5–V8 |
| W4 | DLL: settings removed, status mapping, follow on restart | `src/game/runtime.*` | V8, V11 |
| W5 | Diagnostics rows and report | `src/ui/app.h`, `page_status.cpp` | V11 |
| W6 | `core/log`: remove `DivertScope` | `src/core/log.*` | build |
| W7 | Frame-only `World`, host-backed engine world, `replayThroughHost`; suites converted; retired tests removed | `tests/sim.h`, `tests/engine_world.h`, `tests/*_tests.cpp` | V4 |
| W8 | VigilParity, VigilReplay, VigilFormats, preview through the host | `tools/*` | V2, V9, V10, V12 |
| W9 | VigilShadow: one engine, reference lines, restart, sensitivity, bench | `tools/shadow/shadow.cpp` | V3, V5–V7 |
| W10 | Host tests rewritten for one engine | `tests/shadow_tests.cpp` | V8 |
| W11 | `engine_parity.py` and `test_parity.py` against the reference | `tools/ci/*` | V2, V4 |
| W12 | Build and CI | `CMakeLists.txt`, `validate.yml` | V13 |
| W13 | Docs: this plan, the completion report, RUST_PLAN (P5 ✅, P6 next), ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L21 ✅, L22), TECH_DEBT, README, rust/README | — | `validate_repo links` |

## 5. Validation

| # | Requirement | Method | Pass |
|---|---|---|---|
| V1 | The C++ engine is gone | No evaluation path left in `src/detection` (no `onFrame`, check `onTick`/`onCombat`/`onHitTaken`, `PlayerTrack`, `CombatResolver`, `classifyEntity`, `ConfidenceModel::add`, `saveHistory`, `journal`); no `cppEngine`/`engineShadow`/standby/failover/`DivertScope` in `src`; `grep` audit table in the report | None left |
| V2 | The Rust engine still reproduces the C++ engine, everywhere it was compared | `engine_parity.py`: corpus × 416, 1 000 generated (sinks, shadow lines), 300 marks scripts — VigilParity (through the host) = reference = `vigil-parity`; `replay-check --strict --engine`; `cargo test` | Byte-identical |
| V3 | The host with live-like events still reproduces the C++ engine | `VigilShadow --primary`: every session's line = the reference; view = Rust after every call (every slot for 200 sessions); full state = Rust's dump | Identical; 0 repairs, 0 restarts |
| V4 | The C++ suites still say what they said | detection, validation, records through the host: every remaining test passes with the baseline's expectation counts and frame digests; `test_parity.py` complete (live tests vs their Rust twins, retired tests vs their record) | Green, counts identical |
| V5 | Restart | `VigilShadow --restart` and host tests: a Rust panic at a random frame of 100 sessions | A fresh engine runs every later frame; the view stays exact; one restart; files consistent (one journal per session, marks kept); a second panic stops it and a later marks edit is still saved |
| V6 | The host's checks still see what they must | `VigilShadow --host-sensitivity`: transfer faults repaired once; permanently corrupted updates restart then stop; a Rust-only configuration is repaired by the restart; Rust-only world change, reset and marks change are caught by the reference | As specified |
| V7 | Performance | `VigilShadow --host-bench`, best of 3: the Rust engine alone through the host, compute only and with the data folder | ≤ 0.25 ms average and ≤ 1 ms p99 per frame (P4/P5 budgets); compared with P5's figures |
| V8 | Host behavior | `shadow_tests`: start (Running, ABI), the user's files untouched at start and an edit saved = the bytes the C++ store writes, one writer, restart, stop, unavailable, repair, ABI refusals and panics | Green |
| V9 | Golden trace | `VigilReplay --expect` (through the host), `replay-check --strict --engine`, `validation_tests golden trace` | Matches |
| V10 | Formats unchanged | `format_fixtures` (VigilFormats check, session profiles through the host), `format_round_trips`, `cargo test` | Identical |
| V11 | Diagnostics and settings | Host status mapping; preview Status page; old `config.json` with both removed keys loads and keeps them | Only the intended text differs; keys preserved |
| V12 | User experience | Preview screenshots of every page, baseline vs this pass, two runs each for the noise mask | No difference outside clock-driven regions and the renamed row |
| V13 | Build, binary, gates | CI-equivalent clean build; `--self-check`; DLL marker, imports and size vs baseline; `cargo fmt --check`, `clippy -D warnings`, `cargo test`; `/W4 /WX`; CTest; `validate_repo` | Green; differences recorded |
| V14 | Falsification | §6 | Each fault caught |

## 6. Falsification plan

Each fault alone in a sandbox copy, rebuilt, the instrument run, the file restored.

| # | Fault | Expected to be caught by |
|---|---|---|
| F60 | Rust engine: carry-over 0.75 instead of 0.5 (a behavior change on the Rust side) | V2 (reference), V3 (reference), V4 (C++ suites through the host) |
| F61 | View reader drops `matchStartedMs` (P5's F45, which only the standby saw) | V3 (extras fold vs the reference) |
| F62 | The host never pushes a UI marks edit | V3 (marks fold, files), V4 (records/validation suites) |
| F63 | The restart does not pass the failed frame to the fresh engine | V5 |
| F64 | The stopped host does not give the marks store its path | V5 / V8 (the edit is lost) |
| F65 | The host drops the Rust engine's log lines | V3 (files), V2 (generated sinks through VigilParity) |
| F66 | A reference line edited (one digit of one session) | V3 — the reference is really read |
| F67 | `engine_parity.py` reference: one byte of the generated reference changed | V2 — the reference is really compared |
| F68 | A retired test's recorded count changed | V4 (`test_parity.py`) |
| F69 | The test engine world ignores a host that stopped (a Rust panic injected into one detection test) | V4 — the suite fails although no expectation was added |

## 7. Criteria

| Criterion | Evidence |
|---|---|
| L21: one release with the Rust engine driving and no regression reports, every difference classified | §1.2 (the user's report; nothing to classify) |
| The C++ engine, the standby, the fallback setting and path, and the dual-engine parity infrastructure are removed | V1 |
| What the user sees and keeps is unchanged; formats and ABI unchanged | V2–V4, V9–V12 |
| Every retained instrument is green against the frozen C++ reference; nothing that later phases need was removed | V2–V4, V9, V10; §2 |
| Failures are handled without the C++ engine (restart, stop, unavailable) and never lose the user's marks | V5, V6, V8 |
| Gates green; falsification recorded; docs updated | V13, V14, W13 |

When all hold, RUST_PLAN marks **P5 complete** and **P6 (services)** becomes the next phase.

## 8. Notes for the user

* Version and release notes are yours to bump. The release that ships this pass should run the
  live checklist once more (LIVE_VALIDATION L22: *Engine* "Rust", *Engine view* verified, records
  persist) — it is the first release without a C++ engine to fall back on.
* `.gitattributes` and `rust/.gitignore` are still untracked (C2).

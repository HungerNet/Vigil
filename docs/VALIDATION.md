# Validation

For developers: how Vigil is tested, what each layer proves, how to add tests, and how CI uses
them. Live (in-game) validation is in [LIVE_VALIDATION.md](LIVE_VALIDATION.md); the release
pipeline in [RELEASE_PROCESS.md](RELEASE_PROCESS.md).

## 1. Layers

| Layer | Proves | Where | Runs |
|---|---|---|---|
| Unit & scenario suites | The engine host, the C++ host code (settings registry, configuration documents, traces), the services and their clients behave as specified (detection, records, lifecycle and UI logic: the Rust twins, §10, §14) | `tests/*.cpp`, `cargo test` | Every build (CTest), CI |
| Golden trace | The engine still reaches the committed outcome on a recorded session | `tests/traces/` + `replay-check --engine` (CTest `golden_outcome`) | Every build with `-DVIGIL_BUILD_RUST=ON`, CI |
| Determinism | Same frames → same outcome (one engine or two; through the trace format; the whole corpus under 416 configurations, run twice) | `cargo test` (`vigil-detection`), `host` suite, `VigilParity` | CI |
| Full-state parity | Two builds of the engine produce identical state — every evidence value, contribution, timeline entry, alert — on a scenario corpus covering all 24 indicators, under every parameter | `VigilParity` (tools/parity) | Every engine refactor or port, by hand against a baseline build (§4.1) |
| Engine owns no globals | Nothing in `src/detection` (since the P7D completion: the configuration, its registry binding, the frame types and traces) reads the settings registry outside `config_binding.*` or keeps mutable static state | `validate_repo.py engine-globals` | CI |
| Format fixtures | The committed format fixtures are exactly what the C++ code writes (JSON, traces, configuration documents; the outcome, marks and profile fixtures are frozen since the P7D completion and checked by the Rust suites), and every canonical form is a fixed point | `VigilFormats check` (CTest `format_fixtures`) | Every build, CI |
| Rust formats | The Rust readers/writers produce the C++ bytes for every fixture, number and refusal; the engine's math functions match the CRT | `cargo test` (rust/), `cross_formats.py` | CI (§8) |
| Rust engine parity | The Rust engine's entire state — natively and through the DLL's engine host — equals what the C++ engine produced (the frozen reference) on the corpus under 416 configurations and on 1 000 generated scenarios, and so do its persistence sinks (journal, history, log channel, marks file, profiles) and the marks state machine; it reproduces the golden outcome byte for byte | `engine_parity.py`, `replay-check --engine`, `cargo test` | CI (§9) |
| Rust test parity | Every C++ engine test has a Rust counterpart of the same name that passes, counts the same expectations and feeds the engine the same frames (since the P7D completion every engine-level C++ suite is retired: each test's last C++ run is its record); property tests of every §5 invariant | `test_parity.py`, `cargo test` | CI (§10) |
| Engine host | The Rust engine as Vigil.dll runs it: with live-like host events every session equals the C++ engine's reference after every frame, at the end and in the files written; the runtime's outputs on its queries equal the frozen ones; a Rust failure restarts a fresh engine, a second one stops it without losing the user's marks; every injected fault is handled or seen; the ABI refuses hostile input and contains panics | `VigilShadow --all`, `VigilShadow --runtime`, `shadow_tests`, `vigil-ffi` tests | CI (§12); in game: Status → Diagnostics "Engine", "Engine view" |
| Rust services | The Rust utilities and identity tools — Vigil's only ones since the P7A completion — reproduce what the C++ services produced (the frozen reference): 1 000 utility sessions and 500 quiescent identity sessions regenerated as `Vigil.dll` runs them (clients, driver, threaded service, view), the frozen full sessions natively and through the ABI with every request, every text function on the frozen corpus, the settings declaration; the features suite on the product path, mirrored in Rust; the view checked on every section; restart and stop tested | `cargo test` (`vigil-services`, `vigil-ffi`), `VigilServices --all`, `services_parity.py`, `services_tests`, `feature_tests` | CI (§13); in game: Status → Diagnostics "Services" |
| Rust UI toolkit | The Rust toolkit (`vigil-ui`, in Vigil.dll under the interface) draws the C++ toolkit's pixels exactly: every gallery scene (primitives, text, icons, themes, controls, interaction, scroll, motion, lowfps, backdrop) under all 9 themes at scales 1 and 1.5 against the C++ gallery's frozen digests (since P7C-1); the CRT math it calls, every theme, sound and motion curve and the highlight colors bit-identical to C++; hostile scenes refused | `toolkit_parity.py`, `VigilUiFixtures check`, `cargo test` (`vigil-ui`, `vigil-ffi`) | Every build with OpenGL framebuffer objects (CTest `toolkit_parity`); CI UI smoke (skipped on software GL); the rest every build, CI (§14) |
| Rust interface | Vigil's only interface (since P7C-1) draws and does what the C++ interface did — the frozen references of every view × 9 themes × 3 scales, key sequence, search query, workflow and settings declaration — and handles its own failure (restart once, then stop; detection never depends on it) | `page_parity.py`, `ui_workflows.py`, `ui_declarations.py`, `ui_switch.py`, `cargo test` (`vigil-app`, `vigil-ffi`) | Every build (CTest; the GL instruments skipped without framebuffer objects), CI (§15); in game: Status → Diagnostics "Interface" |
| Rust launcher | `Vigil.exe` (the Rust launcher since P8) does and draws what the C++ launcher did: the self-check on intact and damaged executables, 44 flow scenarios against a probe game using `Vigil.dll`'s handshake code (steps, outcome, files, log lines, taskbar shortcuts), 49 window states × 5 scales pixel for pixel, the game-window score, every user-visible string, the frame cost on the recording machine — against the references frozen from the C++ launcher (removed at the P8 completion); its panic boundaries | `tools/ci/launcher_parity.py` (CTest `launcher_parity`), `cargo test -p vigil-launcher` | CI (frames skipped without framebuffer objects); §16 |
| Self-check | `Vigil.exe` embeds the runtime of the same version and build | `Vigil.exe --self-check` | CI (build + publish) |
| UI smoke | Every page renders | `VigilPreview --shot` | CI (informational) |
| Preview review | Layout, language, motion look right | `VigilPreview` screenshots | Each UI change, by hand |
| Live validation | JNI paths, hooks and timing in Lunar Client | [LIVE_VALIDATION.md](LIVE_VALIDATION.md) | Each release, by hand |

## 2. Suites (current)

| Suite | Tests | Expectations | Covers |
|---|---|---|---|
| `detection` (retired, P7D completion) | 30 | 137 | Every check against vanilla physics: legitimate play stays quiet, cheating traces are detected; latency, lag catch-ups, stalls, potions, ceilings, walls; NPCs and duplicates; post-game, carry-over, queues — the C++ suite was removed with the C++ engine model; its last run (30bde92) is recorded in `tests/test-parity.json` and its Rust twins (`vigil-detection/tests/detection.rs`) must still match it |
| `features` | 7 | 52 | Auto Who (incl. "disabled means disabled"), party detectors, Fast Buy, identity helpers, denicker service — since the P7A completion on the product path: the Rust services through the DLL's clients, driver and façade |
| `records` (retired, P7D completion) | 11 | 78 | Marks (confirm/watch/exempt rules, notes, reasons, search), add-by-name binding, engine exemption, marks/settings format guards, JSON round trip, saved profiles (round trip, check remapping, hostile files, store) — retired as `detection`; twins in `vigil-detection/tests/records.rs` |
| `validation` (retired, P7D completion) | 10 | 199 | Match lifecycle, player-state table, envelopes, determinism, trace round trip, golden trace; engine configuration (declaration = committed fixture, registry changes only between frames, engines share nothing, exact config documents, hostile documents refused) — retired as `detection`; twins in `vigil-detection/tests/validation.rs` |
| `host` (P7D completion) | 10 | 245 | The C++ code that stays (P9 moves it): the settings registry (snapping, clamping, save and load, unknown keys kept), JSON numbers, the Rust engine's declaration as the host reads it (= `engine-schema.json` and `engine-config.default.json`; registry defaults = the engine's; every warning predicate asked of Rust), the Sensitivity presets through the registry (Balanced = defaults, every value in range), registry changes reaching the Rust engine only between frames and bit for bit, two engine hosts sharing nothing and never touching the registry, configuration documents (exact round trips, 14 hostile documents refused, tolerant reads), the trace format (frames exact, a replayed trace reproduces the session in the Rust engine, refusals, the committed trace = `goldenArena()`) and the trace recorder |
| `ui_logic` (retired, P7C-1) | 5 | 60 | Typed slider values, focus order, uncertain-finding wording, interface sounds, higher contrast — the C++ suite was removed with the C++ interface it tested; its last run is recorded in `tests/test-parity.json` and its Rust twins (`vigil-app/tests/ui_logic.rs`) must still match it |
| `services` (P7A completion) | 14 | 67 | The Rust services as Vigil.dll runs them: every utility call answered by Rust; the clients read the Rust state (the queue detector with no C++ object: the switch release's standby-off defect); the identity façade shows the Rust state (every view checked; full digest = Rust's); idle answers without the services or when they could not start; a panic in a utility call, a worker panic, a broken view and an unreadable result each restart fresh services; a second failure stops them; a restart during a request changes nothing; the hostile chat line (A10) is no counter line; secrets masked; shutdown; the cost within 1 ms per pump |
| `shadow` (the engine host) | 18 | 110 | Since the P7D completion, without the view: the Rust engine runs every frame and its state reads through the ABI, the game-close log line; the user's marks untouched at start and an edit through `edit_marks` saved = what the interface's standby store writes for the same edit; one writer per file; a failed engine restarts (new session, own journal), a second failure stops it (no frame after, the runtime reads nothing) and a later edit is saved by the standby store; an engine that cannot start leaves the Records working; a Rust engine running another configuration than it was given is replaced (once) or stopped (always); host events forwarded exactly (= a twin engine given the same calls); configuration changes reach Rust; the runtime's queries = a twin engine's answers after every frame, field by field; queries cached per call; a poisoned engine answers none, then restarts; the declaration from Rust (documents equal, every warning predicate on a value grid, the parser exact, malformed documents refused, an unknown unit among them); ABI and start checks; ABI 8's marks edits (every operation, saved and reread, what each means checked in the saved file; malformed records refused, changing nothing) and parity readouts; refusals; a caught panic poisons the handle (edits and readouts too) |

Until the P7D completion `detection`, `records` and `validation` drove the Rust engine through the
engine host and the view (`tests/engine_world.h`). With the view and the C++ engine model gone they
were retired whole: each test's last C++ run (expectations and frame digest, 30bde92 = 1.0-dev.29) is
its record in `tests/test-parity.json`, and its Rust twin must match it (§10). Their expectations on
C++ code that stays — the settings registry, the configuration documents and binding, traces — run
in the `host` suite, on the Rust engine's declaration.

Run them:

```powershell
ctest --test-dir build -C Release --output-on-failure
build\Release\host_tests.exe                  # one suite
build\Release\shadow_tests.exe marks          # tests whose name contains "marks"
build\Release\shadow_tests.exe --list
build\Release\feature_tests.exe --counts      # also expectations and frame digest per test (§10)
```

The engine-level suites (`detection`, `validation`, `records`) live on as their Rust twins in
`rust/crates/vigil-detection/tests` (§10); since the P7D completion the C++ side is retired, as
`ui_logic`'s is since P7C-1 (twin: `rust/crates/vigil-app/tests/ui_logic.rs`), so a change to one of
those tests changes its record in `tests/test-parity.json` in the same pull request, reviewed. Since P6
the `features` suite has its twin in `rust/crates/vigil-services/tests/features.rs`: adding or changing
a test there means doing the same on the other side in the same pull request.

All suites share [`tests/test_framework.h`](../tests/test_framework.h) (`EXPECT`, filters,
summary), and the tools share the simulator in [`tests/sim.h`](../tests/sim.h): a vanilla 1.8.9
movement model plus a `FrameWorld` that builds frames exactly as the game adapter does (server relay
delay, cadence and freezes included). Its Rust port (`vigil-testgen/src/sim.rs`) drives
the engine tests.

## 3. Writing a test

1. Pick the suite by subject (above). Engine behavior → a Rust test in
   `rust/crates/vigil-detection/tests` (build a `World`, add `Sim`s, step them, call `w.frame()`;
   assert on the records, detections and alerts); host behavior → `shadow_tests`; C++ host code →
   `host_tests`.
2. Assert **both sides**: the legitimate variant stays quiet *and* the cheating variant is caught.
   A false-positive fix without a cheat-still-detected assertion is not accepted.
3. State the behavior in the test name; explain the scenario in a comment.
4. **Falsify it once**: revert the fix (or remove the rule), rebuild, see the test fail, restore.
   Record the falsification in the change's report. An example (1.0-dev.9, the C++ engine then):
   removing the exemption rule in `Engine::shouldAnalyze` failed 2 expectations in `records` and 2
   in `validation`. Engine behavior now lives in `rust/crates/vigil-detection`; a change there is
   falsified the same way, on its Rust tests and the instruments of §9 and §12.

## 4. Traces and the golden test

A trace (`*.vtrace`, [`src/detection/trace.h`](../src/detection/trace.h)) is the exact sequence of
`WorldFrame`s the engine received, as JSON lines. Numbers round-trip exactly, so replaying a trace
reproduces the session bit-for-bit. `replay-check --engine` (rust/) replays it through the Rust
engine and compares the outcome; `VigilShadow --trace` replays it through the engine host as
Vigil.dll runs it. (`VigilReplay`, the C++ tool, went with the C++ engine model at the P7D completion.)

```powershell
rust\target\release\replay-check.exe trace.vtrace expected.json --strict --engine   # compare (exit 1 on a difference)
rust\target\release\replay-check.exe trace.vtrace out.json --engine --write out.json # record the current outcome
build\Release\VigilShadow.exe --trace trace.vtrace                                  # through the engine host
build\Release\VigilFormats.exe golden tests\traces\golden-arena.vtrace             # regenerate the golden scenario
```

`tests/traces/golden-arena.vtrace` is generated from `goldenArena()` in
[`tests/scenarios.h`](../tests/scenarios.h): 30 s of a match with a legitimate sprinter, a
low-hopping cheater, a player who leaves view and returns, and a game-end announcement. Its
committed outcome is `golden-arena.expect.json`.

**When the golden test fails:** decide whether the change in outcome is intended. If it is,
regenerate the expectation (`replay-check --write`), review the JSON diff in the pull request, and say why
it changed. If the simulator changed, regenerate the trace too. The files are marked `-text` in
`.gitattributes` so line endings never change.

**Real sessions as regression tests:** a trace recorded in game (Status → Diagnostics → Record a
trace) can be added the same way: commit `name.vtrace` + `name.expect.json` and add a
`replay-check` test for it (`CMakeLists.txt`, CTest `golden_outcome`). Traces contain player names; only commit traces from sessions where that is
acceptable, or synthetic ones.

**Other settings than the defaults:** a trace replays under any engine configuration document
(`replay-check trace.vtrace out.json --engine --config cfg.json`). `VigilFormats declaration
tests\fixtures` writes the defaults to start from (`engine-config.default.json`) and the declaration of
every parameter (`engine-schema.json`), as the engine host reads them from the Rust engine. The committed
files are checked by the `host` suite and the Rust declaration tests: adding or changing a parameter
means regenerating them and reviewing the diff.

### 4.1 Full-state parity (`VigilParity`)

`VigilParity out.txt` replays the scenario corpus ([`tests/corpus.h`](../tests/corpus.h): the
golden arena plus six scenarios that make all 11 checks and all 24 indicators fire, through every
game phase, teammates, the local player, ice, knockback, lag and teleports) through fresh engines
(since P5: the Rust engine behind the engine host; since the P7D completion read through the C ABI:
its dump, digests and the `vigil_rs_engine_parity` readouts)
under 416 configurations: defaults, Relaxed and Strict presets, **each of the 248 parameters moved
up and down on its own**, and settings changed mid-session the way the UI changes them. For each it
writes a digest of the engine's entire state, and it dumps the settings registry the engine
declares (order, labels, ranges, warning predicates). Two builds agree when the files are
byte-identical. Use it for every behavior-preserving engine change:

```powershell
# before the change: build the untouched tree (e.g. git archive HEAD into a scratch folder)
base\VigilParity.exe before.txt
# after the change
build\Release\VigilParity.exe after.txt
fc /b before.txt after.txt
```

It catches what the suites cannot: in P1, hard-coding one parameter to its default (`airTolerance`)
passed every suite and the golden trace, and `VigilParity` pinpointed exactly the two
`airTolerance` configurations. CI runs it twice per build to prove determinism.

## 5. Invariants the suites enforce

* Confidence stays within 0–100, never drops when evidence arrives, halves per half-life, reaches
  exactly 0 after long quiet, and needs the evidence gate (≥ N observations in the window) to
  detect. Carried confidence (a new game) cannot complete a detection by itself.
* Queue players are listed, never judged; post-game is never judged; confidence holds while a
  player is away and is halved (per check) in a new game.
* Teammates, the local player and exempt players are listed but not judged; NPCs are never listed;
  only judged players can produce alerts.
* Every observation carries an envelope, sits at or beyond its limit (never inside the legitimate
  envelope), and its vanilla expectation lies on the legitimate side.
* A marks file in a newer or unreadable format is never overwritten; settings from another version
  are kept.
* Saved profiles survive a round trip; unknown checks are dropped and listed; hostile files are
  bounded and refused cleanly.

Since P3B each invariant is also **property-tested** on the Rust side
(`rust/crates/vigil-detection/tests/properties.rs`): thousands of seeded random operation sequences
on the confidence model (any parameters, weights, severities, gaps, carry-overs), random simulated
sessions through the engine (random roles, phases, world changes, players leaving and returning),
random marks actions on read-only files and random mutations of real profiles. Each property was
falsified once (docs/RUST_P3B_REPORT.md §5).

## 6. CI

`.github/workflows/validate.yml` runs on every pull request and push, and is called by
`release.yml` before anything is published:

| Job | Required | What |
|---|---|---|
| Workflow lint | ✅ | `actionlint` (with shellcheck) on every workflow |
| Version, changelog, docs, golden trace, engine globals | ✅ | `tools/ci/validate_repo.py metadata · links · golden · engine-globals` |
| Build, test and self-check | ✅ | MSVC `/W4 /WX` with `-DVIGIL_RUST_ENGINE=ON` (the Rust engine is Vigil's only engine); all suites, the engine host tests and the engine host offline against the C++ reference (§12), the format fixtures; the DLL contains the Rust engine; corpus determinism (`VigilParity` twice); Rust `fmt --check`, `clippy -D warnings`, `cargo test`; C++ ↔ Rust round trips; `replay-check --strict --engine` on the golden pair; engine parity with sinks, shadow digests and marks scripts against the C++ engine's frozen outputs (§9); test parity (§10, with `features` and the retired `ui_logic`); the services against the C++ services' frozen results (§13: `services_mode` in CTest, `services_parity.py`); the UI fixtures (§14: frozen; `vigil-ui` and the highlight colors in `cargo test`); the interface's settings declarations against their frozen reference (§15, `ui_declarations` in CTest: no OpenGL needed); the interface's GL instruments in CTest (§14, §15, skipped without framebuffer objects); the launcher instruments (§16, `launcher_parity` in CTest, against the frozen references: everything but the frames runs on hosted runners); the DLL contains "C ABI 8"; `--self-check`; `Vigil.exe` is the Rust launcher cargo built; embedded runtime hash = built DLL hash; build ID = commit |
| UI smoke renders | informational | Every page rendered on the runner by the Rust interface (the only one since P7C-1); screenshots uploaded; the gallery reference (§14) and the interface's page and workflow references and failure handling (§15), reported skipped where the runner's OpenGL has no framebuffer objects |
| Java shims reproducible | informational | javac output differs across JDK patches |
| Validation complete | ✅ | One status for branch protection |

The UI smoke job is informational because hosted runners provide only a software OpenGL 1.1
driver. Promote it to required once it has passed reliably for several runs (move it into the
`complete` job's `needs`). **Known gap:** on hosted runners every GL instrument of §14 and §15 is
skipped (no framebuffer objects), so CI proves the interface's references only through
`ui_declarations`, the Rust tests and the retired-suite record; the page, workflow, gallery and
failure-handling references run on every machine with a GPU (each pass's local gate). Closing it needs a
no-FBO path in the Rust renderer or a GPU runner (docs/TECH_DEBT.md).

## 7. Local equivalent of CI

```powershell
cmake -S . -B build-ci -A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_RUST_ENGINE=ON   # needs cargo (rustup); ON is the default
cmake --build build-ci --config Release
ctest --test-dir build-ci -C Release --output-on-failure
rust\target\release\replay-check.exe tests\traces\golden-arena.vtrace tests\traces\golden-arena.expect.json --strict --engine   # cargo build --release in rust\
Start-Process build-ci\Release\Vigil.exe -ArgumentList '--self-check','selfcheck.json' -Wait
python tools\ci\validate_repo.py metadata; python tools\ci\validate_repo.py links; python tools\ci\validate_repo.py engine-globals
```

`--self-check` never extracts the runtime, opens a window or touches the game; it writes the
report and a temporary copy of the runtime in `%TEMP%` (deleted immediately).

## 8. Rust formats (RUST_PLAN P2)

`rust/crates/vigil-formats` reads and writes every Vigil file format — traces, outcomes, saved
profiles, marks, engine schema and configuration — **byte for byte like the C++ code**, with no
third-party crates and no `unsafe`. Strings are bytes (real traces can hold JNI modified UTF-8),
numbers are written with a mirror of the C++ `%.0f` / `%.15g` / `%.17g` rule, and every reader
normalizes exactly like its C++ counterpart (defaults, clamps, bounds, unknown ids dropped).

**The contract.** For any input, the *canonical form* (parse + write) is the same bytes in both
languages, or both refuse it with the same reason. [`tests/fixtures/formats`](../tests/fixtures/formats/README.md)
holds the inputs (hand-written edge cases and C++-generated files), the C++ canonical forms, a table
of 4 000+ doubles and a table of the engine's math functions on its input ranges.

| Check | Where | Proves |
|---|---|---|
| `format_fixtures` (CTest) | `VigilFormats check` | The committed fixtures are what this C++ build writes; C++ canonical forms are fixed points |
| `cargo test` | `rust/crates/vigil-formats/tests` | Rust canonical form = committed C++ form for every input (identical refusal messages); numbers and math bit-exact; 3 000+ mutated inputs never panic; `replay-check` behavior |
| `cross_formats.py` | CI, CTest with `-DVIGIL_BUILD_RUST=ON` | Live round trips in both directions (C++ → Rust → C++, Rust → C++ → Rust) over every fixture, the golden pair and the 7 corpus traces generated fresh |
| `replay-check --strict` | CI | Rust reads the golden trace and outcome, they agree, and both are canonical |

**Deliberate differences** are listed in `tests/fixtures/formats/divergences.txt`, each with its
classification; the tests check that each still diverges exactly as stated and that nothing else
does. Today there is one: hexadecimal float literals, which C's `strtod` reads and Rust refuses.

**Changing a format or adding a fixture:** change both sides in the same pull request, then
regenerate and review the diff:

```powershell
build\Release\VigilFormats.exe generate tests\fixtures\formats    # generated inputs and tables
build\Release\VigilFormats.exe canon-all tests\fixtures\formats   # C++ canonical forms
cd rust; cargo test --release
```

A format change bumps its format number (RUST_PLAN §11.5); readers keep accepting older formats.

## 9. Rust engine parity (RUST_PLAN P3A, P3B)

`rust/crates/vigil-detection` is the engine ported expression for expression. It is proven by one
claim, checked on every build: **for the same frames, marks and configuration snapshots, its
entire state is byte-identical to the C++ engine's**, in the `VigilParity` format (every evidence
value and text, contribution, envelope, detection, timeline entry, confidence history, statistic,
alert, debug line, combat event, filtered entity and player state) — **and so are the files it
writes** (P3B): the session journal, the cross-session history, the "detections" log, the marks
file and saved profiles, and the marks state after every user action.

```
VigilParity out.txt --export plan/      the engine through the engine host: as §4.1, plus the traces
                                        and, per run, every configuration snapshot that reached the
                                        engine and when
vigil-parity plan/ rust.txt             the Rust engine alone: replays the plan, writes the same format
VigilParity --generate gen/ --count N   N generated scenarios (tests/generator.h) + results, through the host
vigil-parity gen/ rust-gen.txt          the same N, the engine alone
```

**Since P5 completed there is no C++ engine to run.** What it produced on these inputs is the frozen
reference, [`tests/fixtures/engine-reference`](../tests/fixtures/engine-reference/README.md):
recorded from the last build with a C++ engine (`8a3d2b4`, 1.0-dev.20), with its SHA-256 sums.
`tools/ci/engine_parity.py` runs all four tools and requires the host's output, the Rust engine's
output and the reference to be byte-identical (CI, and CTest `engine_parity` with
`-DVIGIL_BUILD_RUST=ON`); a different seed or a larger count compares the two runs with each other
only. On a difference it names the first differing line and writes that run's full state from both
tools. A reference changes only with an intended, reviewed behavior change (its README); from then
on it describes the Rust engine.

| Instrument | Scope | Compared |
|---|---|---|
| Corpus × configurations | 7 scenarios × 416 configurations (defaults, presets, every parameter up and down, mid-session changes) = 2 912 runs | The whole `VigilParity` output: registry declaration (incl. every warning predicate probed across its range), corpus shapes, every digest, full default dumps |
| Generated scenarios | ≥ 1 000 scenarios from `tests/generator.h` (random behaviors, identities, phases, lag, marks, configurations changed mid-session; ≈ 0.5 M frames per 1 000) | One full-state digest and one summary line per scenario; the summary lines also report what was exercised (all 24 indicators fire) |
| Generated sinks (P3B) | The same scenarios, each with a history file (absent, unreadable, wrong shape, or hostile entries for its players), a journal directory, a log directory and its marks file; `data.journal` / `data.history` switched mid-session in some | One `sinks` line per scenario: the journal (all files, in name order), the history file after every flush, the "detections" log without timestamps, the final marks file, the profiles captured from the records (and their own round trip), the records' history fields |
| Shadow digests (P4) | The same scenarios | One `shadow` line per scenario: the pulse and marks digests after every frame, the configuration digest after every change and every sweep slot at the end, folded — the Rust engine's (`digest.rs`, through the ABI) against the C++ digests' frozen lines (`src/shadow/digest.cpp` until the P7D completion, §11) |
| Marks scripts (P3B) | `VigilParity --marks`: 300 random action scripts over every marks operation, from no file, format 1 and 2 files (ties, > 32 marks), newer and unreadable files | The whole state after every action: every mark in `all()` order, counts, revision, read-only state, searches, find-by-name, the file — `vigil-parity`'s, run twice (deterministic), against the C++ marks store's frozen record (`marks-300-20261128.txt.gz`; the C++ store went with the engine model at the P7D completion) |
| Golden trace | `replay-check --strict --engine` | Rust outcome file = committed `golden-arena.expect.json`, byte for byte |
| Declaration | `cargo test` (`tests/declaration.rs`) | Rust schema = `engine-schema.json`, defaults = `engine-config.default.json`, catalog, check metadata and presets = `checks.json` |
| C++ semantics | `cargo test` (`tests/foundations.rs`), fixtures from `VigilFormats generate` | `std::unordered_map` iteration order (`hash-order.txt`), `snprintf` (`printf.txt`), `powf` and `pow(double, int)` (`math.txt`), `std::sort` on ties incl. the heap fallback (`sort-order.txt`), the test suites' random number generators (`random.txt`) |
| Committed C++ files (P3B) | `cargo test` (`tests/sinks.rs`) | The Rust capture of the golden arena's low hopper = `inputs/profile/session-hopper.json` byte for byte; the Rust simulator's golden arena = the committed trace, frame for frame |
| Engine properties | `cargo test` (`tests/engine.rs`) | Determinism, two engines share nothing, hostile frames and configurations never panic |

**What "the same" means.** RUST_PLAN §8 would accept minor floating-point differences that do not
change user-facing behavior; the port does not need that allowance — every result is bit-exact —
so any difference is a bug until classified otherwise (RUST_PLAN §6.3).

**When the parity check fails:** a difference is either a Rust engine (or host, or ABI) bug — fix
it — or a change to the tooling or the generator, or an intended behavior change, which replaces the
reference in the same pull request with the reason (tests/fixtures/engine-reference/README.md).
Never regenerate the reference to make a check pass. Since the P7D completion every part of the
reference is frozen, the marks scripts' included (the C++ marks store is gone).

**Wall-clock values** (a history flush's `lastSeen`, a binding's `updated`, the journal's file
name, a profile's save time, log timestamps) are the only things not compared byte for byte: the C++
tool records its run's wall-clock window and the Rust tool injects a clock (2100-01-01, one
millisecond per read); both write `NOW` (or, in marks scripts, the index of the action that set the
time) for values inside their window, compare journal files in name order without their names and
log lines without their timestamp prefix (whose shape is checked). None of these values
influences a decision (ARCHITECTURE §6).

## 10. Rust test parity (RUST_PLAN P3B)

Every C++ engine test (`detection`, `validation`, `records`: 54 tests) has a Rust counterpart in
`rust/crates/vigil-detection/tests/<suite>.rs` that carries the C++ name (`Expect::new("<name>")`)
and counts its expectations like `EXPECT`. `tools/ci/test_parity.py` (CI, and CTest `test_parity`
with `-DVIGIL_BUILD_RUST=ON`) runs both sides and requires, for every C++ test:

* a Rust test of the same name that passes;
* the same number of expectations — counts can depend on behavior (a loop over evidence), so equal
  counts are themselves evidence of equal behavior;
* the same frames: `--counts` prints a digest of every frame the test fed to an engine through
  `tests/sim.h` (`World::frame`), and the Rust simulator (`vigil-testgen/src/sim.rs`) prints the same
  digest. With the engines proven identical (§9), identical frames mean the Rust test exercises
  exactly what its C++ original does.

```powershell
python tools\ci\test_parity.py --cpp-dir build\Release --rust-dir rust --markdown matrix.md
```

Exceptions are listed, with their reason, in [`tests/test-parity.json`](../tests/test-parity.json):
tests that touch the C++ settings registry (host code) either use a stand-in of the registry
(`vigil-testgen/src/registry.rs`), or leave those expectations to the C++ suite (`host`), and one test
(`settings keep unknown keys`) tests the registry alone. The simulator port is itself proven: its
golden arena equals the committed trace frame for frame, and its random number generators
reproduce `random.txt`.

**Adding a C++ engine test** means adding its Rust twin in the same pull request (the matrix fails
otherwise); a test that changes its expectations or frames on one side only fails it too.

**From the P5 completion to the P7D completion** the C++ suites drove the Rust engine through the
DLL's engine host (`tests/engine_world.h`), so the matrix compared the same engine reached two ways:
through the host, the C ABI and the view, and directly. The three tests that exercised removed C++ units
directly (`confidence model`, `match tracker phases`, `confidence invariants`) are class `retired`
in `tests/test-parity.json`, with the expectations and frames of their last C++ run: their Rust
twin must still match that record, and the C++ suite must not run them any more.

**Since P7C-1** a whole suite can be retired: `ui_logic` (`"retired": true` in its suite entry) has no
C++ executable any more (`test_parity.py` reports a problem if one is still built); its five tests are
`retired` records with the expectations and frames of the last C++ run (1.0-dev.28), and the Rust twins
in `vigil-app` must match them.

**Since the P7D completion** `detection`, `validation` and `records` are retired the same way: their
C++ executables went with the view and the engine model, and every one of their 51 tests is a record of
its last C++ run (30bde92 = 1.0-dev.29) — whatever its class: a mirrored test's twin must match its
expectations and frames, a partial test's its Rust share. The registry expectations of the partial and
host-only tests (the `host` counts) run in the `host` suite (§2), which tests C++ host code and has no
Rust twin. `--cpp-dir` still runs `features` (mirrored) and checks that no retired suite is built.

**The suites that leave with P9** (`host`, `shadow`, `services`, `features`: 51 tests) and the two comparisons
with the C++ writers (`runtime_log`, `runtime_text`) have a line each in the `retiring` block of
`tests/test-parity.json`: the Rust tests that expect the same (`twin`), the CTests that prove the same
(`instrument`), or why nothing is left to test. While those suites still run, `test_parity.py` requires a line for
every test they have and none for a test they do not have, the counts of their run in it, every named Rust test to
pass, and every named CTest to exist and to stay after P9. It checks names and results, not meaning: whoever writes
a line reads both tests. A changed C++ test needs its line, and its twin, changed too.

## 11. Shadow mode and the engine switch (RUST_PLAN P4, P5) — history

From 1.0-dev.16 the Rust engine ran in `Vigil.dll` **beside** the C++ engine (shadow mode, P4): the
C++ engine drove, the Rust engine received the same inputs and was compared after every frame
with three binary digests (pulse, sweep, marks), any difference written to
`shadow/difference-*.txt`. From 1.0-dev.18 the roles were exchanged (P5): the Rust engine drove,
the C++ engine ran beside it as the standby and was the hidden fallback (`diagnostics.cppEngine`).
Both releases ran their live checklists without a difference (LIVE_VALIDATION L20, L21), and the
C++ engine was removed (P5 completion). The digests then checked the view against the Rust engine
after every call (§12) until the P7D completion removed the view; the C++ digests went with it, and
`engine_parity.py` compares the Rust digests with their frozen `shadow` lines. Plans and results: P4_PLAN.md, P5_PLAN.md, docs/RUST_P4_REPORT.md,
docs/RUST_P5_REPORT.md, docs/RUST_P5_COMPLETION_REPORT.md.

## 12. The engine host (RUST_PLAN P5, P7D)

The Rust engine is Vigil's engine, behind the engine host (`src/shadow/host.*`, ARCHITECTURE §2).
Since the P7D switch the runtime reads it through three queries (ABI 7: the state, the players, the
alerts after a sequence; cached per call), and since the **P7D completion** nothing on the C++ side
holds a copy of its state: the view (a C++ `Engine` model updated after every call), its digests,
checks and repairs, the checked reference and the hidden fallback are gone, with the C++ engine model.
The interface edits the user's marks on the Rust engine (and on its own standby store when no engine
runs); the tools read the engine through its dump, its digests and the ABI 8 parity readouts.

**What the host checks, after every call, in the game.** The configuration the Rust engine runs equals
the one it was given (its digest, after every push and every call). A failure (a caught panic, a
refusal, another configuration) starts a fresh Rust engine with a new session, once per game start; a
second failure stops detection until the game restarts, and the interface's standby store saves the
user's edits. A Rust engine that cannot start leaves Vigil without detection for that game start, with
the Records working.

| Instrument | Where | Proves |
|---|---|---|
| The host against the C++ engine | `VigilShadow --primary --expect tests/fixtures/engine-reference/host-sessions.txt` (part of `--all`, CTest `shadow_mode`, CI): the golden trace, the corpus, 1 000 generated sessions with live-like host events (the user's marks edits between frames, through `vigil_rs_engine_edit_marks`, as the interface applies them; configuration changes, world changes reported directly and in the next frame, session resets, a history file), every sweep slot after every call for the first 200 | Every session's line — the pulse, the extras (match timing, session start, marks state, stall window) and the marks after every frame, every sweep slot and the full state at the end, the files written (marks, history, journal, detections log; wall clock masked as §9 masks it), read from the Rust engine — equals the line the C++ engine produced on the same session (frozen) |
| Restart and stop | `VigilShadow --restart` (100 sessions), `shadow_tests` | A Rust panic at a different frame of each session: a fresh engine takes over in the same frame and runs every later one, the marks file = what the user sees; a second panic stops it and a later marks edit is saved by the standby store |
| Faults | `VigilShadow --host-sensitivity` | One panic restarts, a panic in every engine stops; a Rust engine running another configuration than it was given is replaced by a fresh one; a Rust-only world change, session reset or marks change inside a call is caught by the frozen reference |
| Host behavior | `shadow_tests` | §2 |
| ABI | `cargo test` (`vigil-ffi/tests/abi.rs`) | Layout; a frame through the ABI drives the engine exactly as the frame itself (golden trace, NaN, −0, infinities, NaN payloads, non-UTF-8 names); paths, history flush, the queries, the marks edits (each the interface's own edit) and the parity readouts (each `vigil-parity`'s) and log queue; hostile frames, documents, paths, edit records and readout kinds refused, never a panic; a panic is caught and poisons the handle; the log queue is bounded |
| Cost | `VigilShadow --host-bench` (by hand) | Per frame, compute only and with the data folder: ≤ 0.25 ms average, ≤ 1 ms p99 |
| The release contains it | CI: the DLL holds "(Vigil Rust engine, C ABI 8)" | `VIGIL_RUST_ENGINE` was on |
| The runtime's queries (P7D) | `shadow_tests` (a twin engine), and every `VigilShadow` session line, folded from the Rust engine's digests (pulse, extras — digest kind 6 —, marks, sweep) and dump | After every frame the Rust engine's state, players and alerts as the runtime reads them equal a twin engine's given the same calls, field by field (floats by bits) |
| The runtime's outputs (P7D) | `VigilShadow --runtime --runtime-expect tests/fixtures/engine-reference/runtime-outputs.txt` (CTest `shadow_runtime`): the golden trace, the corpus and 1 000 generated sessions with live-like host events | After every frame the runtime's real decision code (`vigil_runtime`) on the queries — the chat alerts in dispatch order (JSON with and without the report click, legacy), the briefing clock and line, the highlight style of every entity under five settings, the hook trigger, `/vigil` lookups, the records note — folded per session, equals the frozen outputs (recorded at the P7D switch, where they equalled the pre-switch runtime code on the view output for output: 28.5 million outputs) |
| The declaration (P7D) | `shadow_tests`, `host`, `vigil-ffi/tests/abi.rs`, `ui_declarations` | The registry declares the Rust engine's declaration (`vigil_rs_schema_document`): equal to the committed `engine-schema.json`, parsed exactly (`schemaToJson(schemaFromJson(doc)) == doc`), every warning predicate through `vigil_rs_schema_warns` equal to the declaration's on a value grid (NaN and infinities included); the 283 settings declarations byte for byte |

```powershell
build\Release\VigilShadow.exe --all --count 1000 --trace tests\traces\golden-arena.vtrace --expect tests\fixtures\engine-reference\host-sessions.txt
build\Release\VigilShadow.exe --runtime --count 1000 --trace tests\traces\golden-arena.vtrace --runtime-expect tests\fixtures\engine-reference\runtime-outputs.txt
build\Release\VigilShadow.exe --trace session.vtrace [--marks marks.json --config cfg.json --history players.json]
build\Release\VigilShadow.exe --host-bench --count 100
```

**Live** (LIVE_VALIDATION L22, L29): Status → Diagnostics "Engine" says "Rust" (or "restarted",
"stopped", "unavailable" with the reason) and "Engine view" says "direct" — the interface and the
runtime read the Rust engine directly — with the count of the runtime's reads. `runtime.log` closes
with "the Rust engine stopped with the game (N frames, M runtime queries, R restarts)". A restart or
stop is a bug report: send the Diagnostics report, `runtime.log` and, where possible, a trace of the
session (reproduce with `VigilShadow --trace`).

## 13. The services (RUST_PLAN P6, P7A)

`rust/crates/vigil-services` holds Vigil's utilities and identity tools. They were ported from
`src/utilities` and `src/identity` (P6), ran beside the C++ services (P6), drove with the C++ services
as the standby (the switch, P7A), and since the **P7A completion** are the only implementation: the
C++ services were removed, and what they produced on the generated sessions is the **frozen reference**
(`tests/fixtures/services-reference`, recorded from 1.0-dev.23). Everything is expressed in one
language, the **services script** (`vigil-services/src/script.rs`, `src/shadow/services_script.*`): an
*event* is a call the runtime makes on a utility (each through a client) or a section the identity
service ran under its lock with the settings, clock value and fetch result it read; its *result* is the
return values and a digest of the state it touched; the identity service's **tap** writes each section
with its **view** (`vigil-services/src/view.rs`), which the C++ façade applies and checks.

| Instrument | Where | Proves |
|---|---|---|
| The product path | `VigilServices --reference` (CTest `services_mode`, CI) | 1 000 generated sessions regenerated **as `Vigil.dll` runs the services**: the utility calls through the clients and the driver (696 350 calls) and every quiescent identity session (500, 31 367 lines; one counting clock) through the façade and the threaded Rust service give **the C++ services' frozen events and results** (a digest line per session). The free-running identity sessions (500): the tap replays to its results through the ABI, every view is checked (61 000+ per run), the transport's requests are the sections' URLs. The activity log (C++ until P7C) equals its Rust twin on every session |
| The frozen sessions in full | `tools/ci/services_parity.py` (CTest `services_parity`, CI) | The first 100 generated sessions (≈ 78 000 events, free-running identity interleavings included) and 50 identity sessions, recorded from the C++ services, replay **byte for byte** natively (`vigil-services run`) and through the ABI (`VigilServices --replay`); **every request** is identical in order and bytes; the full files agree with the digest lines |
| Text functions | `tests/fixtures/services/parsers.txt` (frozen: the C++ text functions' results), `cargo test` (`tests/fixtures.rs`); `VigilServices --fixtures` (the `uuid` lines against the UI's C++ helpers) | Every text function — `stripFormatting`, `trim`, the Auto Who triggers, join/quit, final kill, bed break, Quick Buy, modes, UUIDs, base64, textures, the nick pool — equals C++ on 4 100+ inputs. One input on which MSVC's `std::regex` threw is the documented divergence |
| Settings | `settings.json` (checked against the C++ registration on every build), `nick-pool.txt` (frozen) | The Rust declaration and pool are the registry's and the C++ set |
| Feature tests | `feature_tests` (on the product path), `vigil-services/tests/features.rs`, `test_parity.py` | The 7 `features` tests, 52 = 52 expectations, by name |
| The driver | `services_tests` (CTest `services`) | §2 |
| Queries | `vigil-services/tests/queries.rs` | `aw.state`, `qp.state` answer the getters and change nothing |
| The view and the tap | `vigil-services/tests/tap.rs`, `services_tests` | After every section, the façade's digest over the section's scope equals the digest in the Rust result line; a copy rebuilt from the views has every section's digest |
| ABI | `vigil-ffi/tests/abi.rs` | ABI 4: a script through the ABI = the native runner; hostile scripts refused atomically; the identity handle calls the host's callbacks, its views are exact, a panic poisons, a worker panic is reported, a free never waits |
| Robustness | `vigil-services/tests/robustness.rs` | No panic on 30 000 random and mutated inputs to every parser and the script runner; the bed-break matcher linear on lines that made MSVC give up |
| Cost | `VigilServices --bench`, `services_tests` | The driver's pump (≈ 7 utility calls, identity sections) ≈ 10–25 µs (budget 1 ms) |

```powershell
build\Release\VigilServices.exe --all --count 1000 --work services-work --fixtures tests\fixtures\services --reference tests\fixtures\services-reference
python tools\ci\services_parity.py --cpp build\Release\VigilServices.exe --rust rust\target\release\vigil-services.exe --reference tests\fixtures\services-reference --work services-parity
build\Release\VigilServices.exe --write-fixtures tests\fixtures\services   # settings.json only, with an intended, reviewed change
```

**When it fails:** `--reference` names the first differing session and writes its regenerated stream;
for a session held in full, `python tools\ci\services_reference.py diff --reference
tests\fixtures\services-reference --kind u|i --session N --stream <work>\regenerated-u|i-N` names the
first differing line. `services_parity.py` prints the first differing event with both results. A
Rust bug is fixed on the Rust side; an intended behavior change changes the reference in the same
pull request (its README). Never regenerate it to make a check pass.

**Live** (LIVE_VALIDATION L25): Status → Diagnostics "Services" reads "Rust · N events · verified";
"restarted", "stopped" or "unavailable" is always a bug report (send the Diagnostics report and
`runtime.log`).

## 14. The UI toolkit (RUST_PLAN P7B)

`rust/crates/vigil-ui` is the C++ UI toolkit (`src/ui`: `gfx`, `font`, `theme`, `icons`, `anim`/`motion`,
`sound`, `widgets`) ported expression for expression ([P7B_PLAN.md](../P7B_PLAN.md)). It issues the same
OpenGL 1.x calls with the same values in the same order, so on the same driver it draws the same
pixels — and that is what is checked, with **no tolerance**. Since P7C it is linked into `Vigil.dll`
under the Rust interface (§15), without its embedded fonts. **Since P7C-1** the C++ `widgets` and
`sound` and the C++ gallery interpreter are removed: the gallery's last C++ captures are a frozen
reference (`tests/fixtures/ui-reference/gallery.json`). Since the P8 switch `Vigil.exe` is the Rust
launcher on `vigil-ui` (§16), and **since the P8 completion** the rest of the C++ toolkit (`gfx`, `font`,
`theme`, `icons`, `anim`, `motion` — library `vigil_toolkit`) is gone with the C++ launcher, and with it
`VigilUiFixtures`, which wrote the UI fixtures: on its last build (1.0-dev.31) it reproduced every
committed fixture exactly, and the fixtures are frozen since. Every instrument below runs against frozen
references.

| Instrument | Where | Proves |
|---|---|---|
| Gallery reference | `tools/ci/toolkit_parity.py` (CTest `toolkit_parity`; CI UI smoke) | Every scene of `tests/fixtures/ui/gallery`, interpreted by `vigil-preview --gallery` (Rust toolkit), under all 9 built-in themes at scales 1 and 1.5: every capture's raw RGBA digest **equal** to the C++ toolkit's frozen one (774 captures; frozen from 1.0-dev.28's `VigilPreview --gallery`, where both toolkits were proven identical at freeze time). The scenes cover every primitive, face and style, all 78 icons, every theme role, every control at rest and in use (hover, press, drag, wheel, Tab focus and its wrap, typing, a number snapped to its step and an invalid one, an open dropdown, a tooltip, key capture), scrolling, springs and a theme crossfade mid-flight at 60 and 25 fps, reduced and no motion, and the backdrop blur. Digests are compared on the renderer they were recorded on (below); the capture sizes everywhere |
| Hostile scenes | `tests/fixtures/ui/hostile-scenes.txt`; `toolkit_parity.py` (the interpreter exits 1 with a message, nothing written), `vigil-ui/tests/gallery.rs` | 49 malformed scenes refused, never a crash; numbers are bounded (±100 000) and polygons ≤ 256 points, so no scene can ask for unbounded work |
| CRT math | `tests/fixtures/ui/crt.txt` (written by `VigilUiFixtures` with the MSVC CRT; frozen since the P8 completion), `vigil-ui/tests/fixtures.rs` | Every `float` and `double` function the toolkit calls (`sinf`, `cosf`, `tanf`, `acosf`, `atan2f`, `powf`, `expf`, `sqrtf`, `fmodf`, `floorf`, `ceilf`, `roundf`, `lroundf` and their `double` forms) gives the same bits in Rust on 6 011 inputs, including the glyph gamma on every coverage level and the arc subdivisions |
| Themes, sounds, motion, highlight | `themes.txt`, `motion.txt`, `highlight.txt` (same tool; frozen since the P8 completion), `sounds.txt` (frozen since P7C-1: its C++ generator was removed), `vigil-ui/tests/fixtures.rs`, `vigil-ffi/tests/ui_abi.rs` | The 9 built-in themes field by field, higher contrast, blends, 24 Custom themes, `hsv`, accents; every sound at six volumes (length, FNV-1a, header); easing curves, the approach, all seven springs at four frame rates and three motion levels, tweens — regenerated in Rust as the same text; the world highlight's severity and verdict colors (ABI 6 `vigil_rs_theme_highlight`) equal to what the runtime computed from the C++ theme, bit for bit, on 13 themes × 209 confidences, and independent of the accent and of higher contrast |
| `ui_logic` | `vigil-app/tests/ui_logic.rs`, `test_parity.py` | The C++ suite is **retired** (P7C-1, with the C++ interface it tested): its last run (5 tests, 60 expectations, 1.0-dev.28) is recorded in `tests/test-parity.json`, and the 5 Rust twins must still count exactly those expectations |
| Scene parser, PNG | `vigil-ui/tests/gallery.rs` | Every committed scene parses; the PNG writer's output decodes to the input |

```powershell
python tools\ci\toolkit_parity.py --rust rust\target\release\vigil-preview.exe --scenes tests\fixtures\ui\gallery --work toolkit-parity --png
```

**When it fails:** `toolkit_parity.py` names the scene, theme, scale and capture whose digest differs;
`--png` also writes the Rust rendering for review. A toolkit change that alters a frozen capture is a
regression unless it is an intended, reviewed visual change — then the reference is re-recorded with
`--anchor` in the same pull request and the change is named in its description. A new toolkit feature
gets a scene line (`vigil-ui/src/gallery.rs`) and a re-anchored reference. Without OpenGL framebuffer
objects (GDI's software OpenGL 1.1) the harness exits 77 and CTest reports the test skipped; the
fixtures, the parser and the `ui_logic` twins run everywhere.

**Renderer-bound digests.** A frame digest is only comparable on the renderer it was recorded on: two
GPUs or drivers rasterize the same calls differently. `gallery.json` and `pages.json` keep digests per
renderer (`renderer <vendor> | <renderer> | <version>`, printed by both harnesses). On a renderer the
reference does not know, the instruments compare what is renderer-independent (sizes, probes, files)
and report the pixels as not comparable. To anchor a new renderer, run the instrument with `--anchor`
using a build that matches the frozen digests on a known renderer (that build was proven equal to the
C++ interface; the anchor stays transitive): every probe must still match, and the new renderer's
digests are recorded.

## 15. The interface (RUST_PLAN P7C)

`rust/crates/vigil-app` is the C++ interface (`src/ui`: the pages, the HUD, onboarding, the shell,
search, records, the suspicion language) ported expression for expression onto `vigil-ui`
([P7C_PLAN.md](../P7C_PLAN.md), [report](RUST_P7C_REPORT.md)). It drives `Vigil.dll` (ABI 6). **Since
P7C-1 it is Vigil's only interface** ([P7C_COMPLETION_PLAN.md](../P7C_COMPLETION_PLAN.md),
[report](RUST_P7C_COMPLETION_REPORT.md)): the C++ interface, its fallback (`diagnostics.cppUi`) and
the take-over were removed, and every instrument that compared the two interfaces now compares the
Rust interface with the C++ interface's **frozen references** (`tests/fixtures/ui-reference/`),
recorded from 1.0-dev.28 before anything was removed, each freeze checked (C++ = Rust at freeze time;
reference mode reproducible: every view captured twice, 80 of 80 sweeps identical). The instruments run `VigilPreview` — the simulated arena under the engine
host, the interface through the driver as the DLL runs it — in **reference mode** (`--reference`: a
fixed clock and record dates, the world band cleared every frame, a fixed version and build, the log
tail's times and the measured tick cost masked: nothing in a capture depends on when or how fast it
ran).

| Instrument | Where | Proves |
|---|---|---|
| Page reference | `tools/ci/page_parity.py` (CTest `page_parity`) against `pages.json` | 62 views (every page, profile tab, records tab and overlay, onboarding steps, the HUD's toasts, notices and activation, menus opening and closing mid-flight, scrolled cards, an open dropdown, a typed value, hover and focus, higher contrast, reduced motion, the theme editor) × the 9 themes × scales 0.8 and 1.4, **and every view at scale 1 in theme 0**: each frame's digest equal to the frozen one (on the recorded renderer; tolerance **0**), and after each capture the **state**, **focus** (focused control and the focus order with rectangles) and **labels** (tier, suspicion, concern, presence, marks, trend per player; the briefing; health) probes equal to the frozen ones; the engine host ran throughout without a restart (until the P7D completion: **0 view repairs**). 17 keyboard sequences (Tab and Shift+Tab on every page, Ctrl+1…7, Ctrl+K, `/`, Backspace, Escape layering with a popup open, arrows and Enter in lists, search and the picker, onboarding) with the probes after every key. A 58-query search corpus, before and after the saved profiles are scanned. The captures that show the version or the tick cost (`version_views`) were frozen in reference mode and proven equal to the C++ interface's by their probes (the version substituted) |
| Workflow reference | `tools/ci/ui_workflows.py` (CTest `ui_workflows`) against `workflows.json` | 13 scripted workflows and the untouched state: `marks.json`, every setting, the records folders (file by file, each kept as its masked name and the SHA-1 of its masked text), the host's actions and the navigation state equal to what the C++ interface left (frozen where both interfaces left the same), wall-clock times, ids and the version that wrote a profile masked; each workflow must also change what it is for (watch, confirm with two reasons, unconfirm, exempt, remove, add by name, notes; slider, keyboard and typed values, choices, key capture with a conflict, presets, indicators; save, export, a nicked player's profile, import of valid and refused files; new session, open folder, report; onboarding). `diagnostics.cppUi`, no longer registered, is filtered from the frozen settings |
| Settings declarations | `tools/ci/ui_declarations.py` (CTest `ui_declarations`; needs no OpenGL, so it also runs on hosted runners) | `VigilPreview --declarations`: every registered setting's declaration (key, type, label, group, advanced, deferred, default, range, choices, warning predicate, tooltip, warning text) in registry order, byte for byte equal to `settings-declarations.txt` (283 settings), frozen from the C++ interface's registration before it moved to `src/shadow/ui_settings.cpp` |
| Failure handling | `tools/ci/ui_switch.py` (CTest `ui_switch`) | The Rust interface draws by default; `--ui cpp` and `--ui compare` are refused; a panic injected in its frame, input or command → a fresh interface draws that very frame ("Rust · restarted"), the menu open again on Overview, the failing input (Ctrl+3) not replayed, the log naming the panic, the GL state after the failed frame equal to before it (stack depths, bindings, viewport, blend, scissor, depth); the fresh interface does not take the alerts the failed one took; a second panic → "Stopped" (nothing drawn, the menu closed, GL unchanged both times, the engine still running); a refused start → "Unavailable"; a panic while its marks edits are applied restarts the engine and nothing else; after an engine restart the interface takes the fresh engine's alerts (B1) |
| `ui_logic` | `vigil-app/tests/ui_logic.rs`, `test_parity.py` | Retired C++ suite (§14): 5 tests by name, 60 = 60 expectations against the record |
| Hostile records, ABI 6 | `vigil-app/tests/hostile_host.rs`, `vigil-ffi/tests/ui_abi.rs` | 210 hostile host records in every decoder and the settings cache: defaults, never a panic; null handles and outputs, null and oversized ranges, unknown kinds and commands, invalid UTF-8, extreme input: refused or accepted without poisoning; a panic in a call poisons the handle; the frame cache keeps answers until an action; `vigil_rs_theme_highlight` refuses null outputs and non-finite confidences |

```powershell
python tools\ci\page_parity.py --preview build\Release\VigilPreview.exe --work page-parity            # --themes 0 --scales 1 --only players for a quick run
python tools\ci\ui_workflows.py --preview build\Release\VigilPreview.exe --work ui-workflows
python tools\ci\ui_switch.py --preview build\Release\VigilPreview.exe --work ui-switch
python tools\ci\ui_declarations.py --preview build\Release\VigilPreview.exe --work ui-declarations
build\Release\VigilPreview.exe --reference --page players --player Kestrel --shot shot.png --trace labels
```

**When it fails:** `page_parity.py` names the view, theme and scale whose digest differs (the run's
folder keeps the PNG) or the probe and its first differing line; `ui_workflows.py` names the workflow,
the file and the first differing line; `ui_declarations.py` prints the differing declarations. A
difference is a regression unless it is an intended, reviewed change — then the affected references
are re-recorded (`--anchor` for digests on this renderer; a reviewed edit of `workflows.json` or
`settings-declarations.txt`) in the same pull request, with the change named in its description. A new
page element gets a view or a workflow step and an anchored reference; a new key, a keyboard sequence.
Without OpenGL framebuffer objects the GL instruments exit 77 and CTest reports them skipped.

**UI cost.** `ui_cost.py` compared both interfaces' CPU cycles in one process; with one interface there
is nothing to compare (its last table, Rust/C++ median ≤ 1.03, is in docs/RUST_P7C_REPORT.md). The
Diagnostics row *Interface* keeps the live frame time, and `VigilPreview` prints the interface's cost
and cycles per capture.

## 16. The launcher (RUST_PLAN P8)

`rust/crates/vigil-launcher` is `Vigil.exe`: the C++ launcher (`src/platform/launcher*.cpp` and the
launcher's half of `runtime_guard.cpp`) ported expression for expression, its window drawn by `vigil-ui`
([P8_PLAN.md](../P8_PLAN.md)). CMake compiles its resources (`assets/launcher.rc`: icon, fonts, manifest,
version information; the generated `301 RCDATA` line: `Vigil.dll`) and cargo links them in
(`build.rs`, profile `launcher`); the result is copied to `build/<config>/Vigil.exe`, so every script that
names that path is unchanged. **Since the P8 completion** ([P8_COMPLETION_PLAN.md](../P8_COMPLETION_PLAN.md);
L13 passed on 1.0-dev.31) the C++ launcher and its harness are gone: every instrument compares the Rust
launcher with the references frozen from the C++ launcher, and `--cpp-dir` brings the C++ side back from
a build of 1.0-dev.31 (commit 882a1ce) when one is wanted.

The launcher's work is a function of an environment (data, runtime, executable and pinned-taskbar
folders; the embedded runtime; version and build; whose windows count; the two timeouts), so its
**harness** (`vigil-launcher-harness.exe`, the twin of the C++ `VigilLauncherHarness.exe` of 1.0-dev.31;
the same command line) runs the real work in temporary folders and draws the real frame offscreen. The **probe game**
(`VigilLauncherProbe.exe`) is a process with a game window that plays the runtime's part of the
handshake with `Vigil.dll`'s own code (`runtime_guard.cpp`): it claims a runtime, signals Ready or
Failed, publishes a failure reason, exits, or preloads modules — once it sees the launcher's runtime
loaded. The **test runtimes** are what is injected instead of `Vigil.dll`: this build's version and build
(`VigilTestRuntime.dll`), none (`…Bare`), an older version (`…Old`, 1.0-dev.8) and this version under
another build (`…OtherBuild`); their `DllMain` refuses or delays loading on request.

| Instrument | `launcher_parity.py` | Proves |
|---|---|---|
| About | `about` | The harness and the executable (`--version`) report this build's version and build |
| Self-check | `selfcheck` | `--self-check` on copies of the executable, intact and with its resources rewritten (`UpdateResourceW`): no runtime, this build's test runtime, a runtime without version, an older version, another build, a truncated file, a header only, an executable, no version resource of its own — exit codes and reports equal to `selfcheck.txt` (frozen from the C++ launcher, with which they were byte-identical; hashes, sizes, version and build masked) |
| Frames | `render` | The 49 window states of `tests/launcher/scenes.json` (opening, every step state, spinner phases, the done animation, the success countdown, already running, every failure message, long, unbroken and non-Latin messages, hovers) × scales 1, 1.25, 1.5, 1.75, 2, the Rust harness drawing with the fonts `Vigil.exe` carries (its RCDATA through the product's reader, `--fonts-exe`): raw RGBA equal to `render.json` (the C++ launcher's frames, identical to the Rust ones at the freeze, tolerance 0) on every renderer it holds (per renderer; `--anchor` adds one); the probes (buttons, wrapped lines; renderer-independent) equal to `probes.txt` everywhere. Exit 77 inside: skipped without framebuffer objects, the rest still runs |
| Flows | `flows` | The 44 scenarios of `tests/launcher/flows.json` with the probe game: a fresh start, menu keys from `config.json` (and broken ones), already running (same, unknown build), another version or build running (published or only loaded), failures with and without a reason, the game closing, the online and load timeouts, a refused load, no / damaged embedded runtimes, a blocked folder, reuse and replacement of runtime files (a copy of this version with other bytes is replaced) and the cleanup's name rules, runtime files in use, the 2.0 migration, pinned-taskbar labels (rename, collisions, already named, case, `./` in the target), waiting for the game, GLFW windows, other classes, hidden windows. Each transcript (steps and details, outcome, headline, message, every file with its hash, every log line without its time, every shortcut with its target and description) equal to `flows.txt` (the C++ launcher's, identical to the Rust ones at the freeze); scenarios that end by a timeout also within their time bounds |
| Score | `score` | The game-window score of every line of `tests/launcher/score_corpus.txt` equal to `score.txt` |
| Catalog | `catalog` | Every user-visible string of the C++ launcher (`catalog.txt`, 62) appears in the Rust launcher's sources |
| Cost | `perf` (`--time N`) | The Rust frame costs at most 10 % more than the C++ frame over every scene at scale 1 (best of five runs): against `perf.json`, the C++ launcher's cost frozen per machine (renderer and CPU; recorded on the development machine before the C++ launcher was removed), and with `--cpp-dir` against the C++ launcher measured in the same run. On a machine `perf.json` does not hold, without `--cpp-dir`, the cost is reported only |
| Unit tests | `cargo test -p vigil-launcher` | SHA-256 vectors; `lexically_normal` against 27 pairs recorded from MSVC's `std::filesystem`; the MSVC `double`→`int` conversion; the window score; the shared block's parsing; module names; `compareRuntime`; the PE test; **the panic boundaries** (a planted panic in the worker ends the start with the internal-error failure, the steps as they were, the reason logged; in the window, exit code 1 and a log line, for `&str`, `String` and other payloads) |

```powershell
python tools\ci\launcher_parity.py --build build\Release --rust-dir build\cargo\launcher --scratch launcher-parity
python tools\ci\launcher_parity.py ... --only flows --flow fresh-ready,game-closed     # chosen scenarios (no reference check)
python tools\ci\launcher_parity.py ... --time 100                                     # also the frame cost
python tools\ci\launcher_parity.py ... --cpp-dir <1.0-dev.31 build>\Release          # also against the C++ launcher, live
```

**When it fails:** the instrument names the case, scenario or capture and the first differing line (the
reference vs now; with `--cpp-dir`, C++ vs Rust). A difference is a regression unless it is an intended,
reviewed change of the launcher — then the reference is changed by a reviewed edit in the same pull
request, or re-recorded with `--freeze --cpp-dir` from a 1.0-dev.31 build (only while the intended
behaviour is still the C++ launcher's; `catalog.txt` is never re-recorded: it is the C++ launcher's
strings). On a renderer `render.json` does not know, `--anchor` records its digests, provided every probe
matches; on a machine `perf.json` does not know, `--freeze-perf --cpp-dir` records the C++ launcher's cost
there.

**What only the game proves** (L13, [LIVE_VALIDATION.md](LIVE_VALIDATION.md) §6.10): injection into
Lunar Client and the real runtime's handshake, the window on real monitors, the taskbar, antivirus
products, a game run as administrator (`OpenProcess` denied: not reproducible offline).

## 17. The game runtime (RUST_PLAN P9)

`rust/crates/vigil-runtime` is the game runtime in Rust, and drives since 1.0-dev.34. The C++ runtime is still the
reference: every instrument compares the Rust runtime with it ([P9_PLAN.md](../P9_PLAN.md) §4, §6;
[report](RUST_P9_REPORT.md)). The `runtime_*` CTests are registered with `VIGIL_BUILD_RUST=ON`, and those of
the probe game also need a JDK and a window. CI configures without that option, so they run locally and in the
fresh-copy gate. `jni_layout`,
`jni_forwarding` and `runtime_log` run everywhere, and CI replays the frozen tapes in a step of its own.

**The tape.** With `diagnostics.recordTape` on, `Vigil.dll` records every call across the runtime's
boundary: JNI, the component ABI, clocks, window and platform calls, files, log lines. **Strict replay**
(`vigil-runtime-harness replay`) runs the Rust runtime against a tape instead of the game: every call it
makes must equal the tape's next one, in order and with the same values, and is answered from it.

**The probe game** (`tests/probe-game`) is a small Java program with Minecraft 1.8.9's class, method and
field names, run in a real JVM under `-Xcheck:jni`. It loads the product's `Vigil.dll` and plays a script:

| Script | Covers |
|---|---|
| `idle` | The bootstrap, the bindings, no world |
| `bedwars` | A Bed Wars game: players, teams, blocks, inventory, Fast Buy, chat, the first-run introduction, the menu |
| `lobby` | The 16 team colours, another server, single player, respawn, tick jumps, a host with a port and a dot |
| `queue` | The party detectors by entity ids and by chat, a fresh server, replay and unknown places |
| `commands` | Every `/vigil` command, the utilities' shortcuts, mouse, keys and typing in the menu, a forced close |
| `match` | A cheater and his alerts, a nicked player, the briefing, a report, the game's end, a world change with the menu open |

Each script runs under ten **variants** of the game's names (as in MCP; obfuscated; one member class
missing at a time) and with **faults** (a Java exception or a null at one call). `tests/probe-game/expected`
holds what the game saw (`*.events.txt`) and the JVM's CheckJNI warnings (`*.checkjni.txt`): the script's
file, and a variant's own where it differs. Percentages in events are written `N%`, and the match briefing
is listed last: both depend on real time, and strict replay compares them exactly.

| Instrument | Command | Proves |
|---|---|---|
| Probe | `runtime_parity.py probe --runtime cpp\|rust\|plain` | The events; no new CheckJNI warning; strict replay of the tape. `plain`: no tape, no shadow |
| Planted JNI failures | `runtime_parity.py probe --runtime cpp --variant jni-<seed>` | The same error handling: calls into Java fail all over the C++ runtime, and its tape still replays strictly |
| Frozen tapes | `runtime_parity.py replay` (CTest `runtime_reference`, CI) | The Rust runtime still does what the C++ runtime did in `tests/fixtures/runtime-reference`. No Java, window or C++ code |
| Live tapes | `runtime_parity.py live --tapes <folder>` (one folder in it per Lunar Client build) | V6 and V8 on L30's tapes: each replays strictly (a Rust one twice, with the same outcome), and both builds and both runtimes find the same game members. Lists what no tape reached. Prints no names or chat; its details stay outside the repository |
| Live shadow | `runtime_parity.py shadow` | The Rust adapter reads the same as the C++ one in the same tick, and its cost. Runs alone |
| Failure policy | `runtime_parity.py failure` | A panic planted at each entry: restart once, then stop; the game goes on. Planted in the start or the initialization: the C++ runtime takes over |
| World pass | `runtime_parity.py gl` | OpenGL state and calls equal to `tests/fixtures/runtime/highlight-gl.txt` |
| Cost | `runtime_parity.py perf` | Frame and world-pass cost, Rust ≤ 1.10 × C++: the C++ runtime of the same run, and its cost frozen in `tests/fixtures/runtime/perf.json` for this machine (renderer and processor; on another one the cost is only reported). `--frozen` runs the Rust runtime alone. Runs alone |
| Host, runtime, services | `host_parity.py --mode host\|runtime\|services` | The same scripted sessions through the C++ harnesses and `vigil-runtime-harness` |
| Interface | `page_parity.py --preview vigil-app-preview.exe --against VigilPreview.exe`; `ui_workflows.py`, `ui_switch.py`, `ui_declarations.py` | Pages, workflows and declarations on the Rust host equal to those on the C++ host |
| Fixtures | `runtime_fixtures.py` | Chat language, commands, contexts, configuration scripts, the log's files and lines |
| Transport | `transport_parity.py` (`--network` also contacts Mojang) | Both transports give the same status, body and error, and offline the 14 answers frozen from C++ (`tests/fixtures/runtime/transport.txt`). Without `--cpp`: the Rust transport against those alone |
| Session generators | `testgen_parity.py` (`--mode` for one kind, `--count` for fewer) | `vigil-testgen` writes the test sessions of `VigilShadow`, `VigilParity` and `VigilServices` byte for byte, so the frozen references keep their input when those tools are removed |

Every probe run also checks in `vigil.log` that the runtime it is of really drove. The Rust runs of `probe` have no
`diagnostics.runtime` in their configuration, as a new install, so they prove the default.

`--jobs N` runs that many probes at once (they share nothing). `--update-events` records the expected
files from the C++ runtime; review the change. `--frame-ms N` sets the game's pause between frames (16 by
default): with 150 the probe behaves as on a busy machine, and every run must still give its events. A run whose
events differ after a pause of more than 200 ms is repeated alone, up to twice, if its tape replays (Vigil's timers
count real time); the output says so. `--stall TICK MS` plants such a pause. After a change to a script, run the
whole matrix at both speeds.

**Planted JNI failures.** `VIGIL_PROBE_JNI_FAULTS=<seed>` (only with `VIGIL_DATA_DIR` set) makes the tape's JNI
proxy fail some of the runtime's calls: a Java exception, or a null where the call can return one. The seed picks
the calls. A member called often fails rarely, so every member fails now and then without stopping the script. What
the game sees then depends on the failures, so these runs compare no events: only the tape, which must hold at
least one exception and replay strictly. They reach most of the runtime's error handling, which the other runs do
not: three mistakes planted there passed all 74 normal tapes, and 20, 19 and 4 of 24 of these tapes caught them.

**When it fails**, strict replay prints the first difference with the last 200 records of both sides. The
C++ side is the reference: fix the Rust runtime, unless the environment is not on the tape at all.

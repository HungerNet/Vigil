# Validation

For developers: how Vigil is tested, what each layer proves, how to add tests, and how CI uses
them. Live (in-game) validation is in [LIVE_VALIDATION.md](LIVE_VALIDATION.md); the release
pipeline in [RELEASE_PROCESS.md](RELEASE_PROCESS.md).

## 1. Layers

| Layer | Proves | Where | Runs |
|---|---|---|---|
| Unit & scenario suites | Detection, utilities, records, lifecycle and UI logic behave as specified | `tests/*.cpp` (5 executables) | Every build (CTest), CI |
| Golden trace | The engine still reaches the committed outcome on a recorded session | `tests/traces/` + `VigilReplay` | CI, `validation_tests` |
| Determinism | Same frames → same outcome (one engine or two; through the trace format; the whole corpus under 416 configurations, run twice) | `validation_tests`, `VigilParity` | CI |
| Full-state parity | Two builds of the engine produce identical state — every evidence value, contribution, timeline entry, alert — on a scenario corpus covering all 24 indicators, under every parameter | `VigilParity` (tools/parity) | Every engine refactor or port, by hand against a baseline build (§4.1) |
| Engine owns no globals | Nothing in `src/detection` reads the settings registry or keeps mutable static state | `validate_repo.py engine-globals` | CI |
| Format fixtures | The committed format fixtures are exactly what the C++ code writes, and every canonical form is a fixed point | `VigilFormats check` (CTest `format_fixtures`) | Every build, CI |
| Rust formats | The Rust readers/writers produce the C++ bytes for every fixture, number and refusal; the engine's math functions match the CRT | `cargo test` (rust/), `cross_formats.py` | CI (§8) |
| Rust engine parity | The Rust engine's entire state — natively and through the DLL's engine host — equals what the C++ engine produced (the frozen reference) on the corpus under 416 configurations and on 1 000 generated scenarios, and so do its persistence sinks (journal, history, log channel, marks file, profiles) and the marks state machine; it reproduces the golden outcome byte for byte | `engine_parity.py`, `replay-check --engine`, `cargo test` | CI (§9) |
| Rust test parity | Every C++ engine test has a Rust counterpart of the same name that passes, counts the same expectations and feeds the engine the same frames (the C++ suites drive the Rust engine through the host; three retired tests keep their last C++ record); property tests of every §5 invariant | `test_parity.py`, `cargo test` | CI (§10) |
| Engine host | The Rust engine as Vigil.dll runs it: the view equals it after every call; with live-like host events every session equals the C++ engine's reference after every frame, at the end and in the files written; a Rust failure restarts a fresh engine, a second one stops it without losing the user's marks; every injected fault is handled or seen; the ABI refuses hostile input and contains panics | `VigilShadow --all`, `shadow_tests`, `vigil-ffi` tests | CI (§12); in game: Status → Diagnostics "Engine", "Engine view" |
| Rust services | The Rust utilities and identity tools equal the C++ services: every text function on a corpus (all 256 byte values in every position class), every event and every request of 1 000 generated sessions (natively and through the ABI), the settings declaration, the feature tests mirrored. **Since the switch (P7A) they drive**: on 1 000 generated sessions driven through ABI 4 the C++ standby agrees on every event, the view on every section, and every quiescent session driven by Rust equals the same session driven by C++, event for event and request for request; take-over, differences and the fallback are tested | `cargo test` (`vigil-services`, `vigil-ffi`), `VigilServices --all` and `--switch`, `services_parity.py`, `services_shadow_tests` | CI (§13); in game: Status → Diagnostics "Services" |
| Self-check | `Vigil.exe` embeds the runtime of the same version and build | `Vigil.exe --self-check` | CI (build + publish) |
| UI smoke | Every page renders | `VigilPreview --shot` | CI (informational) |
| Preview review | Layout, language, motion look right | `VigilPreview` screenshots | Each UI change, by hand |
| Live validation | JNI paths, hooks and timing in Lunar Client | [LIVE_VALIDATION.md](LIVE_VALIDATION.md) | Each release, by hand |

## 2. Suites (current)

| Suite | Tests | Expectations | Covers |
|---|---|---|---|
| `detection` | 30 | 137 | Every check against vanilla physics: legitimate play stays quiet, cheating traces are detected; latency, lag catch-ups, stalls, potions, ceilings, walls; NPCs and duplicates; post-game, carry-over, queues |
| `features` | 7 | 52 | Auto Who (incl. "disabled means disabled"), party detectors, Fast Buy, identity helpers, denicker service |
| `records` | 11 | 78 | Marks (confirm/watch/exempt rules, notes, reasons, search), add-by-name binding, engine exemption, marks/settings format guards, JSON round trip, saved profiles (round trip, check remapping, hostile files, store) |
| `validation` | 10 | 199 | Match lifecycle, player-state table, envelopes, determinism, trace round trip, golden trace; engine configuration (declaration = committed fixture, registry changes only between frames, engines share nothing, exact config documents, hostile documents refused) |
| `ui_logic` | 5 | 60 | Typed slider values, focus order, uncertain-finding wording, interface sounds, higher contrast |
| `services_shadow` (P6, P7A) | 19 | 88 | **The switch (P7A):** the Rust services drive the utilities (every call compared) and the identity façade (the view = the Rust state = the standby's; the announcements from Rust); Rust decides (standby off: the C++ objects are never called); a difference stops the standby and Rust keeps driving; a panic in a utility call, a panic on the Rust worker, a take-over during a request and a broken view each make the C++ services take over from the Rust state; the hostile chat line (A10) is no counter line on every path; the driver within budget. **The fallback (P6's shadow):** they agree over pumps of utility calls and the identity scenario (every request compared), a difference is found and reported (both results, the key masked), a Rust panic, a refused chunk and a tap overflow stop the shadow and nothing else, off means off, the C++ services behave the same with or without it, secrets are masked, the cost stays within budget |
| `shadow` (the engine host) | 13 | 62 | The Rust engine runs (every frame, every view update checked, view = Rust's full state), the user's marks untouched at start and an edit saved = what the C++ store writes, one writer per file, a failed engine restarts (new session, own journal), a second failure stops it and later marks edits are still saved, an engine that cannot start leaves the Records working, a broken view repaired or (unrepairable) restarted then stopped, host events, configuration changes; ABI and start checks, the user-marks bytes, refusals, a caught panic poisons the handle |

`detection`, `records` and `validation` drive the engine through `tests/engine_world.h`: the Rust
engine as Vigil.dll runs it, behind the engine host, with the view checked in every sweep slot after
every call (a repair, restart or stop fails the test). Their tests, expectations and frames are the
C++ era's; three tests of removed C++ units (`confidence model`, `match tracker phases`,
`confidence invariants`) were retired with the C++ engine and live on as their Rust twins (§10).

Run them:

```powershell
ctest --test-dir build -C Release --output-on-failure
build\Release\validation_tests.exe            # one suite
build\Release\validation_tests.exe golden     # tests whose name contains "golden"
build\Release\validation_tests.exe --list
build\Release\validation_tests.exe --counts   # also expectations and frame digest per test (§10)
```

The engine-level suites (`detection`, `validation`, `records`) have Rust twins of the same names in
`rust/crates/vigil-detection/tests` (§10), and since P6 the `features` suite has its twin in
`rust/crates/vigil-services/tests/features.rs`: adding or changing a test there means doing the same
on the other side in the same pull request.

All suites share [`tests/test_framework.h`](../tests/test_framework.h) (`EXPECT`, filters,
summary) and engine-level suites share the simulator in [`tests/sim.h`](../tests/sim.h): a vanilla
1.8.9 movement model plus a `FrameWorld` that builds frames exactly as the game adapter does (server
relay delay, cadence and freezes included); [`tests/engine_world.h`](../tests/engine_world.h)'s
`World` feeds them to the engine as Vigil.dll runs it.

## 3. Writing a test

1. Pick the suite by subject (above). Engine behavior → build a `World`, add `Sim`s, step them,
   call `w.frame()`; assert on `w.rec(sim)`, `w.detections(sim, "check")`, `w.engine.alerts()`.
2. Assert **both sides**: the legitimate variant stays quiet *and* the cheating variant is caught.
   A false-positive fix without a cheat-still-detected assertion is not accepted.
3. State the behavior in the test name; explain the scenario in a comment.
4. **Falsify it once**: revert the fix (or remove the rule), rebuild, see the test fail, restore.
   Record the falsification in the change's report. An example (1.0-dev.9, the C++ engine then):
   removing the exemption rule in `Engine::shouldAnalyze` failed 2 expectations in `records` and 2
   in `validation`. Engine behavior now lives in `rust/crates/vigil-detection`; a change there is
   falsified the same way, on the C++ suites (through the host) and their Rust twins alike.

## 4. Traces and the golden test

A trace (`*.vtrace`, [`src/detection/trace.h`](../src/detection/trace.h)) is the exact sequence of
`WorldFrame`s the engine received, as JSON lines. Numbers round-trip exactly, so replaying a trace
reproduces the session bit-for-bit. `VigilReplay` replays it through the Rust engine as Vigil.dll
runs it (the engine host); `replay-check --engine` (rust/) through the engine alone.

```powershell
VigilReplay trace.vtrace                              # what the engine concludes
VigilReplay trace.vtrace --expect expected.json       # compare (exit 1 on a difference)
VigilReplay trace.vtrace --write-expect expected.json # record the current outcome
VigilReplay --synthesize tests\traces\golden-arena.vtrace   # regenerate the golden scenario
```

`tests/traces/golden-arena.vtrace` is generated from `goldenArena()` in
[`tests/scenarios.h`](../tests/scenarios.h): 30 s of a match with a legitimate sprinter, a
low-hopping cheater, a player who leaves view and returns, and a game-end announcement. Its
committed outcome is `golden-arena.expect.json`.

**When the golden test fails:** decide whether the change in outcome is intended. If it is,
regenerate the expectation (`--write-expect`), review the JSON diff in the pull request, and say why
it changed. If the simulator changed, regenerate the trace too. The files are marked `-text` in
`.gitattributes` so line endings never change.

**Real sessions as regression tests:** a trace recorded in game (Status → Diagnostics → Record a
trace) can be added the same way: commit `name.vtrace` + `name.expect.json` and list it in
`validation_tests`. Traces contain player names; only commit traces from sessions where that is
acceptable, or synthetic ones.

**Other settings than the defaults:** a trace replays under any engine configuration document
(`VigilReplay trace.vtrace --config cfg.json`). `VigilReplay --engine-config out.json` writes the
defaults to start from; `--engine-schema out.json` writes the declaration of every parameter. The
committed `tests/fixtures/engine-schema.json` and `engine-config.default.json` are checked by
`validation_tests`: adding or changing a parameter means regenerating them and reviewing the diff.

### 4.1 Full-state parity (`VigilParity`)

`VigilParity out.txt` replays the scenario corpus ([`tests/corpus.h`](../tests/corpus.h): the
golden arena plus six scenarios that make all 11 checks and all 24 indicators fire, through every
game phase, teammates, the local player, ice, knockback, lag and teleports) through fresh engines
(since P5: the Rust engine behind the engine host, read through the view)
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
| Build, test and self-check | ✅ | MSVC `/W4 /WX` with `-DVIGIL_RUST_ENGINE=ON` (the Rust engine is Vigil's only engine); all suites, the engine host tests and the engine host offline against the C++ reference (§12), the format fixtures; the DLL contains the Rust engine; golden replay; corpus determinism (`VigilParity` twice); Rust `fmt --check`, `clippy -D warnings`, `cargo test`; C++ ↔ Rust round trips; `replay-check --strict --engine` on the golden pair; engine parity with sinks, shadow digests and marks scripts against the C++ engine's frozen outputs (§9); test parity (§10, with `features`); services parity and the services switch (§13); `--self-check`; embedded runtime hash = built DLL hash; build ID = commit |
| UI smoke renders | informational | Every page rendered on the runner; screenshots uploaded |
| Java shims reproducible | informational | javac output differs across JDK patches |
| Validation complete | ✅ | One status for branch protection |

The UI smoke job is informational because hosted runners provide only a software OpenGL 1.1
driver. Promote it to required once it has passed reliably for several runs (move it into the
`complete` job's `needs`).

## 7. Local equivalent of CI

```powershell
cmake -S . -B build-ci -A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_RUST_ENGINE=ON   # needs cargo (rustup); ON is the default
cmake --build build-ci --config Release
ctest --test-dir build-ci -C Release --output-on-failure
build-ci\Release\VigilReplay.exe tests\traces\golden-arena.vtrace --expect tests\traces\golden-arena.expect.json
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
| Shadow digests (P4) | The same scenarios | One `shadow` line per scenario: the pulse and marks digests after every frame, the configuration digest after every change and every sweep slot at the end (`src/shadow/digest.cpp` vs `digest.rs`, §11), folded — so the digests the DLL compares live are proven to be twins |
| Marks scripts (P3B) | `VigilParity --marks`: 300 random action scripts over every marks operation, from no file, format 1 and 2 files (ties, > 32 marks), newer and unreadable files | The whole state after every action: every mark in `all()` order, counts, revision, read-only state, searches, find-by-name, the file |
| Golden trace | `replay-check --strict --engine` | Rust outcome file = committed `golden-arena.expect.json`, byte for byte |
| Declaration | `cargo test` (`tests/declaration.rs`) | Rust schema = `engine-schema.json`, defaults = `engine-config.default.json`, catalog, check metadata and presets = `checks.json` |
| C++ semantics | `cargo test` (`tests/foundations.rs`), fixtures from `VigilFormats generate` | `std::unordered_map` iteration order (`hash-order.txt`), `snprintf` (`printf.txt`), `powf` and `pow(double, int)` (`math.txt`), `std::sort` on ties incl. the heap fallback (`sort-order.txt`), the test suites' random number generators (`random.txt`) |
| Committed C++ files (P3B) | `cargo test` (`tests/sinks.rs`) | The Rust capture of the golden arena's low hopper = `inputs/profile/session-hopper.json` byte for byte; the Rust simulator's golden arena = the committed trace, frame for frame |
| Engine properties | `cargo test` (`tests/engine.rs`) | Determinism, two engines share nothing, hostile frames and configurations never panic |

**What "the same" means.** RUST_PLAN §8 would accept minor floating-point differences that do not
change user-facing behavior; the port does not need that allowance — every result is bit-exact —
so any difference is a bug until classified otherwise (RUST_PLAN §6.3).

**When the parity check fails:** a difference is either a Rust engine (or host, or view) bug — fix
it — or a change to the tooling or the generator, or an intended behavior change, which replaces the
reference in the same pull request with the reason (tests/fixtures/engine-reference/README.md).
Never regenerate the reference to make a check pass. The marks scripts still compare two live
implementations: the UI-side C++ marks store and the Rust engine's.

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
  `tests/sim.h` (`World::frame`), and the Rust simulator (`tests/common/sim.rs`) prints the same
  digest. With the engines proven identical (§9), identical frames mean the Rust test exercises
  exactly what its C++ original does.

```powershell
python tools\ci\test_parity.py --cpp-dir build\Release --rust-dir rust --markdown matrix.md
```

Exceptions are listed, with their reason, in [`tests/test-parity.json`](../tests/test-parity.json):
tests that touch the C++ settings registry (host code) either use a stand-in of the registry
(`tests/common/registry.rs`), or leave those expectations to the C++ suite (`host`), and one test
(`settings keep unknown keys`) tests the registry alone. The simulator port is itself proven: its
golden arena equals the committed trace frame for frame, and its random number generators
reproduce `random.txt`.

**Adding a C++ engine test** means adding its Rust twin in the same pull request (the matrix fails
otherwise); a test that changes its expectations or frames on one side only fails it too.

**Since P5 completed** the C++ suites drive the Rust engine through the DLL's engine host
(`tests/engine_world.h`), so the matrix compares the same engine reached two ways: through the
host, the C ABI and the view, and directly. The three tests that exercised removed C++ units
directly (`confidence model`, `match tracker phases`, `confidence invariants`) are class `retired`
in `tests/test-parity.json`, with the expectations and frames of their last C++ run: their Rust
twin must still match that record, and the C++ suite must not run them any more.

## 11. Shadow mode and the engine switch (RUST_PLAN P4, P5) — history

From 1.0-dev.16 the Rust engine ran in `Vigil.dll` **beside** the C++ engine (shadow mode, P4): the
C++ engine drove, the Rust engine received the same inputs and was compared after every frame
with three binary digests (pulse, sweep, marks), any difference written to
`shadow/difference-*.txt`. From 1.0-dev.18 the roles were exchanged (P5): the Rust engine drove,
the C++ engine ran beside it as the standby and was the hidden fallback (`diagnostics.cppEngine`).
Both releases ran their live checklists without a difference (LIVE_VALIDATION L20, L21), and the
C++ engine was removed (P5 completion). The digests remain: they check the view against the Rust
engine after every call (§12), and `engine_parity.py` still proves the C++ and Rust digests twins
(the `shadow` lines). Plans and results: P4_PLAN.md, P5_PLAN.md, docs/RUST_P4_REPORT.md,
docs/RUST_P5_REPORT.md, docs/RUST_P5_COMPLETION_REPORT.md.

## 12. The engine host (RUST_PLAN P5)

The Rust engine is Vigil's engine, behind the engine host (`src/shadow/host.*`, ARCHITECTURE §2).
The UI reads the **view**: a C++ `Engine` model, updated after every Rust call from
`vigil_rs_engine_view` (`vigil-detection/src/view.rs` writes it, `src/shadow/view.cpp` reads it).
Only what changed crosses; every delta is exact by construction (ids where the items have them; the
push counts of `Fifo`/`Series`, which allow no other mutation, where they do not), and the host
checks anyway.

**What the host checks, after every call, in the game.** The view against the Rust engine with
the digests (pulse, marks, one sweep slot per frame — every slot within 100 frames): a mismatch
triggers a full update, checked in every slot; a second mismatch is a failure. A failure (a caught
panic, a refusal, a view that cannot be repaired) starts a fresh Rust engine with a new session,
once per game start; a second failure stops detection until the game restarts, and the UI-side
marks store saves the user's edits. A Rust engine that cannot start leaves Vigil without detection
for that game start, with the Records working.

| Instrument | Where | Proves |
|---|---|---|
| The host against the C++ engine | `VigilShadow --primary --expect tests/fixtures/engine-reference/host-sessions.txt` (part of `--all`, CTest `shadow_mode`, CI): the golden trace, the corpus, 1 000 generated sessions with live-like host events (UI marks edits between frames, configuration changes, world changes reported directly and in the next frame, session resets, a history file), every sweep slot after every call for the first 200 | The view = the Rust engine on every call and in the full state at the end; every session's line — the pulse, the extras (match timing, session start, marks state, stall window) and the marks after every frame, every sweep slot and the full state at the end, the files written (marks, history, journal, detections log; wall clock masked as §9 masks it) — equals the line the C++ engine produced on the same session |
| Restart and stop | `VigilShadow --restart` (100 sessions), `shadow_tests` | A Rust panic at a different frame of each session: a fresh engine takes over in the same frame and runs every later one, the view exact, the marks file = what the user sees; a second panic stops it and a later marks edit is saved by the UI-side store |
| Faults | `VigilShadow --host-sensitivity` | A corrupted, a value-altered and a truncated view update are repaired (one full update each); permanently corrupted updates restart, then stop; a Rust engine running another configuration than the UI's is replaced by a fresh one; a Rust-only world change, session reset or marks change — which the view shows faithfully — is caught by the reference |
| Host behavior | `shadow_tests` | §2 |
| ABI | `cargo test` (`vigil-ffi/tests/abi.rs`) | Layout; a frame through the ABI drives the engine exactly as the frame itself (golden trace, NaN, −0, infinities, NaN payloads, non-UTF-8 names); paths, user marks, history flush, view and log queue; hostile frames, documents, paths and marks refused, never a panic; a panic is caught and poisons the handle; the log queue is bounded |
| Cost | `VigilShadow --host-bench` (by hand) | Per frame, compute only and with the data folder: ≤ 0.25 ms average, ≤ 1 ms p99 |
| The release contains it | CI: the DLL holds "(Vigil Rust engine, C ABI 2)" | `VIGIL_RUST_ENGINE` was on |

```powershell
build\Release\VigilShadow.exe --all --count 1000 --trace tests\traces\golden-arena.vtrace --expect tests\fixtures\engine-reference\host-sessions.txt
build\Release\VigilShadow.exe --trace session.vtrace [--marks marks.json --config cfg.json --history players.json]
build\Release\VigilShadow.exe --host-bench --count 100
```

**Live** (LIVE_VALIDATION L22): Status → Diagnostics "Engine" says "Rust" (or "restarted",
"stopped", "unavailable" with the reason) and "Engine view" counts the updates of what you see,
each verified. A restart, stop or repair is a bug report: send the Diagnostics report,
`runtime.log` and, where possible, a trace of the session (reproduce with `VigilShadow --trace`).

## 13. The services (RUST_PLAN P6)

`rust/crates/vigil-services` is `src/utilities` and `src/identity` in Rust. The C++ services drive
Vigil; the Rust ones run beside them in the DLL (shadow mode, RUST_PLAN §6.3) and are proven equal
offline. Everything is expressed in one language, the **services script**
(`vigil-services/src/script.rs`, `src/shadow/services_script.*`): an *event* is a call the runtime
makes on a utility object, or a section the identity service ran under its mutex with the settings
and clock values it read and the fetch result; its *result* is the return values and a digest of the
state it touched. The C++ side produces events and results; the Rust side runs the events and must
return the same results.

| Instrument | Where | Proves |
|---|---|---|
| Text functions | `tests/fixtures/services/parsers.txt` (written by `VigilServices --write-fixtures`, checked on every build by `VigilServices --fixtures`), `cargo test` (`tests/fixtures.rs`) | Every text function — `stripFormatting`, `trim`, the Auto Who triggers, join/quit, final kill, bed break, Quick Buy, modes, UUIDs, base64, textures, the nick pool — equals C++ on 4 100+ inputs: hand-written, all 256 byte values in every position class of every pattern, generated lines and mutations. One input on which MSVC's `std::regex` throws (`error_complexity`) is the documented divergence |
| Settings | `settings.json`, `nick-pool.txt` | The Rust declaration and pool are the registry's and the C++ set |
| Generated sessions | `VigilServices --all` (CTest `services_mode`), `tools/ci/services_parity.py` (CTest `services_parity`, CI) | 1 000 sessions (≈ 800 000 events): the utilities as `UtilitiesRuntime` calls them, with time steps at every limit and edge probes; the real identity service with its worker thread, quiescent and free-running, and a scripted fetcher (good, malformed, hostile, 204/401/403/404/429/500, transport failures). The Rust services — through the ABI as the DLL runs them, and natively — return every C++ result; **every request** (≈ 1 600 Mojang and Bordic URLs) is identical in order and bytes (`requests.txt` against the Rust `id.begin` results) |
| Feature tests | `vigil-services/tests/features.rs`, `test_parity.py` | The 7 `features` tests mirrored by name, 52 = 52 expectations, green; the Rust `identity service` runs the threaded Rust service with an injected fetcher |
| The shadow | `services_shadow_tests` (CTest `services_shadow`) | §2 |
| ABI | `vigil-ffi/tests/abi.rs` | ABI 3; a script through the ABI = the native runner; hostile scripts refused atomically, never a panic; a panic caught and the handle poisoned |
| Robustness | `vigil-services/tests/robustness.rs` | No panic on 30 000 random and mutated inputs to every parser and the script runner; the bed-break matcher linear on lines that make MSVC give up |
| Cost | `VigilServices --bench`, `services_shadow_tests` | ≈ 13 µs per pump (budget 1 ms) |

```powershell
build\Release\VigilServices.exe --all --count 1000 --work services-work --fixtures tests\fixtures\services
python tools\ci\services_parity.py --cpp build\Release\VigilServices.exe --rust rust\target\release\vigil-services.exe --work services-parity
build\Release\VigilServices.exe --write-fixtures tests\fixtures\services   # only with an intended, reviewed change
```

**When it fails:** the first differing event is printed with both results. A Rust bug is fixed on the
Rust side; a C++ change that is intended changes the fixtures in the same pull request (their
README). Never regenerate a fixture to make a check pass.

**Live** (LIVE_VALIDATION L23, met in 1.0-dev.22): Status → Diagnostics read "N events · no
differences". A difference writes `shadow/services-difference-<time>.txt` (chat lines and names —
private; the Bordic key masked) and stops the comparison; reproduce it from the report's chunk with
`vigil-services run`.

### 13.1 The services switch (RUST_PLAN P7A)

Since P7A the Rust services drive and the C++ services are the standby (ARCHITECTURE §1). The same
services script carries everything, now in the other direction: the threaded Rust identity service's
**tap** writes each section as an event (with the settings, clock value and fetch result it read), its
result (with the state digest) and its **view** (the state it touched, `vigil-services/src/view.rs`).

| Instrument | Where | Proves |
|---|---|---|
| The switch is invisible | `VigilServices --switch` (CTest `services_switch`, CI) | Every quiescent identity session (500 of 1 000) is run twice with one counting clock — driven by the C++ service as in 1.0-dev.22, and by the Rust service through ABI 4 — and the two event/result streams are **identical line for line**, the two request logs identical in order and bytes |
| The standby agrees | the same run | Every utility call of 1 000 generated sessions answered by Rust and compared with the C++ object's result; every identity section (quiescent and free-running) replayed by the C++ standby and compared; every request's URL equal |
| The view is exact | the same run, `services_shadow_tests`, `vigil-services/tests/tap.rs` | After every section, the façade's digest over the section's scope equals the digest in the Rust result line; at the end, the façade's full state = the Rust service's |
| The tap is complete | `--switch`, `tap.rs` | The Rust tap's events, run by the script runner (through the ABI and natively), reproduce its results; every request the transport received is a section's URL |
| Take-over, differences, modes | `services_shadow_tests` | A panic in a utility call, a panic on the Rust worker, a take-over during a request (the job in flight finished by C++) and a broken view each make the C++ services take over from the Rust state; a difference stops the standby while Rust keeps driving; Rust decides (standby off: the C++ objects are never called); the hostile chat line (A10) is no counter line on every path |
| ABI 4 | `vigil-ffi/tests/abi.rs` | The identity handle calls the host's callbacks, its views are exact, hostile input is refused, a panic in a call poisons it, a worker panic is reported, and a free never waits for a request in flight |
| Cost | `VigilServices --switch-bench`, `services_shadow_tests` | The driver's pump (Rust calls and the standby) within the standby's 1 ms budget |

```powershell
build\Release\VigilServices.exe --switch services-switch --count 1000
build\Release\VigilServices.exe --switch-bench --count 50
```

**When it fails:** the first difference is printed (for a C++-driven/Rust-driven pair, the first line
where the two runs part, both sides). A difference in the pair with none in the standby means the two
implementations took different paths on the same inputs — compare the requests first.

**Live** (LIVE_VALIDATION L24): Status → Diagnostics "Services" reads "Rust · N events · no
differences"; "C++ · took over from Rust" is always a bug report.

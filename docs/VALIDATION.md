# Validation

For developers: how Vigil is tested, what each layer proves, how to add tests, and how CI uses
them. Live (in-game) validation is in [LIVE_VALIDATION.md](LIVE_VALIDATION.md); the release
pipeline in [RELEASE_PROCESS.md](RELEASE_PROCESS.md).

## 1. Layers

Vigil's Rust code replaced a C++ program part by part (RUST_PLAN.md). What the C++ code did on a fixed set of
inputs is **frozen** in the repository, and most instruments compare the Rust code with it. The C++ side cannot
be run from this tree any more; the last commit with both sides is `227451b`, and each reference's README names
the build it was recorded from.

| Layer | Proves | Where | Runs |
|---|---|---|---|
| Rust tests | The engine, formats, services, interface, launcher and runtime behave as specified | `cargo test` (CTest `rust_tests`) | Every build, CI |
| Golden trace | The engine reaches the committed outcome on a recorded session | `tests/traces`, `replay-check --engine` (CTest `golden_outcome`) | Every build, CI |
| Determinism | The same frames give the same outcome, over the whole corpus under 416 configurations | `vigil-parity` twice; `cargo test` | CI |
| Engine owns no globals | `vigil-detection` has no mutable static and cannot reach the settings registry | `validate_repo.py engine-globals` | CI |
| Rust formats (§8) | The readers and writers produce the C++ bytes for every fixture, number and refusal | `cargo test -p vigil-formats` | Every build, CI |
| Engine parity (§9) | The engine's whole state, its files and the marks state machine equal the C++ engine's | `engine_parity.py` | Every build, CI |
| Test parity (§10) | Every C++ test that was removed has a Rust test, or an instrument, that stands for it | `test_parity.py` | Every build, CI |
| Engine host (§12) | The engine as `Vigil.dll` runs it, and the runtime's decisions on its answers | `host_parity.py` (CTest `runtime_host_parity`), `cargo test` | Every build, CI; in game: Status → Diagnostics "Engine" |
| Services (§13) | The utilities and identity tools give the C++ services' results, alone and behind the runtime's driver | `services_parity.py`, `host_parity.py --mode services` | Every build, CI; in game: Diagnostics "Services" |
| Toolkit (§14), interface (§15) | The pixels, focus, labels, workflows and declarations of the C++ interface; its own failure handling | `toolkit_parity.py`, `page_parity.py`, `ui_workflows.py`, `ui_switch.py`, `ui_declarations.py` | Every build with OpenGL framebuffer objects; CI: the declarations and the Rust tests |
| Launcher (§16) | `Vigil.exe` does and draws what the C++ launcher did | `launcher_parity.py`, `cargo test -p vigil-launcher` | Every build, CI (frames skipped) |
| Game runtime (§17) | The runtime makes the C++ runtime's calls to the game, call for call; `Vigil.dll` works in a real JVM; its failure policy and cost | `runtime_parity.py`, `runtime_fixtures.py`, `transport_parity.py`, `tests/jni` | Every build with a JDK and a window; CI: everything but the probe game, which is informational there |
| Platform (§18) | Every window message reaches Vigil and the game once, whatever other tools do; a refused or failed start leaves nothing behind; the shape of `Vigil.dll` | `vigil-platform`'s tests, `platform_checks.py` (CTest `platform_shape`, `platform_unload`) | Every build, CI |
| Self-check | `Vigil.exe` embeds the runtime of the same version and build | `Vigil.exe --self-check` | CI (build and publish) |
| UI smoke | Every page renders | `vigil-app-preview --shot` | CI (informational) |
| Preview review | Layout, language and motion look right | `vigil-app-preview` | Each UI change, by hand |
| Live validation | JNI paths, hooks and timing in Lunar Client | [LIVE_VALIDATION.md](LIVE_VALIDATION.md) | Each release, by hand |

## 2. Suites (current)

The tests are the Rust crates' (`cargo test`, or CTest `rust_tests`). Two programs in `tests/jni` stay C++, because
they check the Rust JNI layer against the JDK's own `jni.h` (§17).

| Crate | Tests of note |
|---|---|
| `vigil-detection` | `detection.rs`, `records.rs`, `validation.rs`: the C++ engine suites, test for test (§10); `properties.rs` (§5); `sinks.rs`, `foundations.rs`, `declaration.rs`, `engine.rs`, `replay_check.rs` (§9) |
| `vigil-formats` | Every format, number and refusal against the C++ fixtures (§8) |
| `vigil-services` | `features.rs`: the C++ `features` suite; `fixtures.rs`, `robustness.rs`, `tap.rs`, `queries.rs` (§13) |
| `vigil-ui`, `vigil-app` | `fixtures.rs`, `gallery.rs`; `ui_logic.rs`: the C++ suite; `hostile_host.rs` (§14, §15) |
| `vigil-ffi` | `abi.rs`, `ui_abi.rs`, `tape.rs`: the component boundary: hostile input refused, a panic caught, every call on the tape |
| `vigil-jni` | The tape's format, recorder, replay and hygiene rules |
| `vigil-runtime` | The settings and `config.json`, the engine host and its restart and stop, the services' and the interface's drivers, the log, the data folder, the entries and the swap's order of calls, the shims' bytes |
| `vigil-launcher`, `vigil-handshake` | §16 |
| `vigil-platform` | §18 |
| `vigil-testgen` | None of its own. `vigil-detection`'s `foundations.rs` checks its random number generators; a session that changed no longer gives the frozen references' results (§9, §12, §13) |

```powershell
ctest --test-dir build -C Release --output-on-failure     # everything; -N lists, -R <pattern> chooses
cd rust; cargo test --release -p vigil-detection marks    # tests whose name contains "marks"
```

## 3. Writing a test

1. Pick the crate by subject. Engine behavior → `rust/crates/vigil-detection/tests` (build a `World`, add `Sim`s,
   step them, call `w.frame()`; assert on the records, detections and alerts). What the runtime does in the game →
   a script of the probe game (§17).
2. Assert **both sides**: the legitimate variant stays quiet *and* the cheating variant is caught.
   A false-positive fix without a cheat-still-detected assertion is not accepted.
3. State the behavior in the test name; explain the scenario in a comment.
4. **Falsify it once**: revert the fix (or remove the rule), rebuild, see the test fail, restore.
   Record the falsification in the change's report.

## 4. Traces and the golden test

A trace (`*.vtrace`, `rust/crates/vigil-formats/src/trace.rs`; Status → Record this session) is the exact sequence of `WorldFrame`s the engine
received, as JSON lines. Numbers round-trip exactly, so replaying a trace reproduces the session bit for bit.
`replay-check --engine` replays it through the engine and compares the outcome; `vigil-runtime-harness host`
replays it through the engine host, as `Vigil.dll` runs it. (A runtime *tape*, `*.vtape`, is something else:
every call of the runtime, §17.)

A recording also holds what no check uses yet, for whoever makes a new one (`trace::More`): of a player `x`, the items in
both hands and on head, chest, legs and feet, when they change; of the user `sv`, the turn on the screen where the server was told another
one, and `kr`, the knockback resistance; of the frame `th`, crystals, charges, pearls and the like nearby. (1.8.9: `x` with the numbers of the items, and `th`.) A copy to send
(`vigil_formats::share`) has "Player1" for a name and no chat, and gives the same outcome.

```powershell
replay-check trace.vtrace expected.json --strict --engine                 # compare (exit 1 on a difference)
replay-check trace.vtrace out.json --engine --write out.json              # record the current outcome
replay-check trace.vtrace out.json --engine --config cfg.json             # under another engine configuration
```

`tests/traces/golden-arena.vtrace` is 30 s of a match with a legitimate sprinter, a low-hopping cheater, a player
who leaves view and returns, and a game-end announcement (`golden_arena()` in `vigil-testgen/src/corpus.rs`; a test
requires that the simulator still gives it frame for frame). Its committed outcome is `golden-arena.expect.json`.

**When the golden test fails:** decide whether the change in outcome is intended. If it is, regenerate the
expectation (`replay-check --write`), review the JSON diff in the pull request, and say why it changed. The files
are marked `-text` in `.gitattributes` so line endings never change.

**Real sessions as regression tests:** a trace recorded in game (Status → Record this session) can be
added the same way: commit `name.vtrace` + `name.expect.json` and a `replay-check` test for it (`CMakeLists.txt`,
CTest `golden_outcome`). Traces contain player names; only commit traces from sessions where that is acceptable,
or synthetic ones.

**The engine's parameters** are declared in `tests/fixtures/engine-schema.json`, with their defaults in
`engine-config.default.json`. Tests compare both with the engine's own declaration, so adding or changing a
parameter means changing them in the same pull request.

### 4.1 Full-state parity

`vigil-parity <plan> out.txt` replays a plan's scenarios through fresh engines and writes a digest of the engine's
**entire** state for each. The corpus plan (`vigil-testgen corpus <dir>`) is the golden arena plus six scenarios
that make all 11 checks and all 24 indicators fire, through every game phase, teammates, the local player, ice,
knockback, lag and teleports, under 416 configurations: defaults, Relaxed and Strict presets, **each of the 248
parameters moved up and down on its own**, and settings changed mid-session. Two builds agree when the files are
byte-identical, and both must equal the frozen reference (§9). It catches what the suites cannot: hard-coding one
parameter to its default (`airTolerance`) passed every suite and the golden trace, and this comparison named
exactly the two `airTolerance` configurations.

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

Each invariant is also **property-tested**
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
| Build, test and self-check | ✅ | MSVC `/W4 /WX`; every CTest but the probe game (§9–§17: engine, services, engine host, runtime fixtures, transport, the frozen tapes, test parity, the launcher, the Rust tests; the instruments that draw do so in memory); corpus determinism; `cargo fmt --check`, `cargo clippy -D warnings`; the DLL holds "C ABI 8"; `--self-check`; `Vigil.exe` is the launcher cargo built; embedded runtime hash = built DLL hash; build ID = commit |
| Probe game | informational | `Vigil.dll` in a real JVM: every script and the failure policy (§17) |
| UI smoke renders | informational | Every page drawn in memory; screenshots uploaded |
| Java shims reproducible | informational | javac output differs across JDK patches |
| Validation complete | ✅ | One status for branch protection |

The probe game follows Vigil's real-time timers and needs a window: it is informational until it has passed reliably for
several runs (then move it into the `complete` job's `needs`). Hosted runners have only a software OpenGL 1.1 driver: every
frame of §14 to §16 is drawn in memory there and compared exactly; that the graphics card's frames are close to those, and
that OpenGL's state and memory stay as they were, is checked on every machine with a graphics card (each pass's local gate).

## 7. Local equivalent of CI

```powershell
cmake -S . -B build-ci -A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_BUILD_RUST=ON
cmake --build build-ci --config Release
ctest --test-dir build-ci -C Release -j 5 --output-on-failure      # the probe game's tests run alone, after the others
cd rust; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cd ..
Start-Process build-ci\Release\Vigil.exe -ArgumentList '--self-check','selfcheck.json' -Wait
python tools\ci\validate_repo.py metadata; python tools\ci\validate_repo.py links; python tools\ci\validate_repo.py engine-globals
```

`--self-check` never extracts the runtime, opens a window or touches the game; it writes the
report and a temporary copy of the runtime in `%TEMP%` (deleted immediately).

These commands are the local gate. Only it checks the probe game, the pixels and the cost on real hardware: run it on a
fresh copy before a release.

## 8. Rust formats (RUST_PLAN P2)

`rust/crates/vigil-formats` reads and writes every Vigil file format — traces, outcomes, saved
profiles, marks, engine schema and configuration — **byte for byte like the C++ code did**, with no
third-party crates and no `unsafe`. Strings are bytes (real traces can hold JNI modified UTF-8),
numbers are written with a mirror of the C++ `%.0f` / `%.15g` / `%.17g` rule, and every reader
normalizes exactly like its C++ counterpart (defaults, clamps, bounds, unknown ids dropped).

**The contract.** For any input, the *canonical form* (parse + write) is the bytes the C++ code wrote, or
the input is refused with the same reason. [`tests/fixtures/formats`](../tests/fixtures/formats/README.md)
holds the inputs (hand-written edge cases and generated files), the C++ canonical forms, a table
of 4 000+ doubles and a table of the engine's math functions on its input ranges; all are frozen.

`cargo test -p vigil-formats` checks every input's canonical form (identical refusal messages), numbers and math
bit for bit, and that 3 000+ mutated inputs never panic. **Deliberate differences** are listed in
`tests/fixtures/formats/divergences.txt`; the tests check that each still diverges exactly as stated and that
nothing else does. Today there is one: hexadecimal float literals, which C's `strtod` reads and Rust refuses.

**Changing a format:** add the new input and its canonical form (`vigil-fmt canon`), review the diff, and bump the
format number (RUST_PLAN §11.5); readers keep accepting older formats, so the old fixtures stay.

## 9. Engine parity (RUST_PLAN P3A, P3B)

`rust/crates/vigil-detection` is the C++ engine ported expression for expression. One claim is checked on every
build: **for the same frames, marks and configuration snapshots, its entire state is byte-identical to the C++
engine's** (every evidence value and text, contribution, envelope, detection, timeline entry, confidence history,
statistic, alert, debug line, combat event, filtered entity and player state) — **and so are the files it
writes**: the session journal, the cross-session history, the "detections" log, the marks file and saved
profiles, and the marks state after every user action.

What the C++ engine produced is the frozen reference,
[`tests/fixtures/engine-reference`](../tests/fixtures/engine-reference/README.md), recorded from the last build
that had one (`8a3d2b4`, 1.0-dev.20). `tools/ci/engine_parity.py` (CTest `engine_parity`) writes the inputs with
`vigil-testgen` — byte for byte the C++ generators' output for the same seeds — runs `vigil-parity` on them, and
compares. On a difference it names the first differing line and writes that run's full state.

| Instrument | Scope | Compared |
|---|---|---|
| Corpus × configurations | 7 scenarios × 416 configurations = 2 912 runs | The registry declaration (every warning predicate probed across its range), corpus shapes, every digest, full default dumps |
| Generated scenarios | 1 000 scenarios (random behaviors, identities, phases, lag, marks, configurations changed mid-session; ≈ 0.5 M frames) | One full-state digest and one summary line per scenario; the summary lines also report what was exercised (all 24 indicators fire) |
| Generated sinks | The same scenarios, each with a history file (absent, unreadable, wrong shape, or hostile entries), journal, log and marks file; `data.journal` / `data.history` switched mid-session in some | One `sinks` line per scenario: every file written, and the profiles captured |
| Digests | The same scenarios | One `shadow` line per scenario: the pulse and marks digests after every frame, the configuration digest after every change, every sweep slot at the end |
| Marks scripts | 300 random action scripts over every marks operation, from no file, format 1 and 2 files, newer and unreadable files | The whole state after every action; run twice |
| Declaration, C++ semantics, committed files, properties | `cargo test -p vigil-detection` | Schema, defaults and catalog = the committed documents; `std::unordered_map` order, `snprintf`, `powf`/`pow`, `std::sort` on ties, the C++ random number generators; the golden arena and a captured profile byte for byte; two engines share nothing, hostile frames never panic |

**When it fails:** a difference is an engine bug — fix it — or an intended behavior change, which replaces the
reference in the same pull request with the reason (the reference's README). Never regenerate the reference to
make a check pass.

**Wall-clock values** (a history flush's `lastSeen`, a binding's `updated`, the journal's file name, a profile's
save time, log timestamps) are masked: `vigil-parity` injects a clock and writes `NOW` for values inside its
window. None of them influences a decision (ARCHITECTURE §6).

## 10. Test parity (RUST_PLAN P3B, P9)

The C++ suites are gone, and [`tests/test-parity.json`](../tests/test-parity.json) keeps what each of their tests
was: `tools/ci/test_parity.py` (CTest `test_parity`) fails when one no longer has its counterpart.

* **66 mirrored tests** (`detection`, `validation`, `records`, `features`, `ui_logic`): a Rust test of the same
  name must pass, count the expectations of the last C++ run — counts can depend on behavior (a loop over
  evidence), so equal counts are evidence of equal behavior — and feed the engine the same frames (a digest of
  every frame). Exceptions carry their class and reason in the file.
* **53 removed with the C++ runtime** (`removed`: the suites `host`, `shadow`, `services`, the engine-side half of
  `features`, and the comparisons with the C++ log and text writers): each line names the Rust tests that expect
  the same (`twin`, which must pass) or the CTests that prove the same (`instrument`, which must exist).

It checks names and results, not meaning: whoever changes a line reads both tests (the C++ ones in the git
history). A test that changes its expectations on purpose changes its record in the same pull request.

```powershell
python tools\ci\test_parity.py --rust-dir rust --markdown matrix.md
```

## 11. Two engines in one release — history

From 1.0-dev.16 to 1.0-dev.20 the Rust and the C++ engine ran side by side in `Vigil.dll`, compared after every
frame; the services, the interface and the game runtime went the same way later. Plans and results: RUST_PLAN.md §7
and the reports it links.

## 12. The engine host (RUST_PLAN P5, P7D)

`vigil-runtime/src/host.rs` runs the engine in `Vigil.dll` (ARCHITECTURE §2): it keeps the configuration pushed and
checked after every call, answers the runtime's queries, and after a failure starts a fresh engine once per game
start; a second failure stops detection until the game restarts, and the interface's standby store saves the
user's edits.

| Instrument | Where | Proves |
|---|---|---|
| The host's sessions | `host_parity.py --mode host` against `engine-reference/host-sessions.txt` | The golden trace, the corpus and 1 000 generated sessions with live-like host events (the user's marks edits between frames, configuration changes, world changes, session resets, a history file): every session's line — the pulse, the extras and the marks after every frame, every sweep slot and the full state at the end, the files written — equals the C++ engine's |
| The runtime's decisions | `host_parity.py --mode runtime` against `runtime-outputs.txt` | On the same sessions, after every frame: the chat alerts in dispatch order (JSON with and without the report click, legacy; the click that opens Vigil is compared as it was recorded, up to 1.0-dev.36 it went to the server), the briefing clock and line, the highlight style of every entity under five settings, `/vigil` lookups, the records note: 28.5 million outputs, folded per session |
| Restart and stop | `cargo test -p vigil-runtime` (`host.rs`), `runtime_ui_switch` (§15) | A panic: a fresh engine takes over in the same frame; a second one stops it; a marks edit after that is saved by the standby store |
| The boundary | `cargo test -p vigil-ffi` | A frame through it drives the engine exactly as the frame itself (NaN, −0, infinities, non-UTF-8 names); hostile frames, documents, paths and edit records refused; a panic caught and the handle poisoned |

Every line of a reference must be met: a session the generator no longer writes fails too.

**Live**: Status → Diagnostics "Engine" says "Rust", or "restarted", "stopped" or "unavailable" with the reason. A
restart or stop is a bug report: send the Diagnostics report, `runtime.log` and, where possible, a trace of the
session.

## 13. The services (RUST_PLAN P6, P7A)

`rust/crates/vigil-services` holds the utilities and identity tools, ported from C++; what the C++ services
produced is the frozen reference (`tests/fixtures/services-reference`, recorded from 1.0-dev.23). Everything is
expressed in one language, the **services script** (`vigil-services/src/script.rs`): an *event* is a call the
runtime makes on a utility, or a section the identity service ran under its lock with the settings, clock value
and fetch result it read; its *result* is the return values and a digest of the state it touched. The identity
service's **tap** writes each section with its **view**, which the runtime's façade applies and checks.

| Instrument | Where | Proves |
|---|---|---|
| The sessions as the runtime runs them | `host_parity.py --mode services` (CTest `runtime_services_parity`) | 1 000 generated sessions through the runtime's own utility clients and services driver (696 350 calls) and 500 quiescent identity sessions through the façade and the threaded service give the C++ services' events and results (a digest line per session) |
| The frozen sessions in full | `services_parity.py` (CTest `services_parity`) | The first 100 generated sessions (≈ 78 000 events) and 50 identity sessions replay byte for byte through `vigil-services run`; every request is identical in order and bytes; the full files agree with the digest lines |
| Text functions, settings, pool | `cargo test -p vigil-services` (`fixtures.rs`) | Every text function equals C++ on 4 100+ inputs (`parsers.txt`); the settings declaration and the nick pool are the C++ ones. One input on which MSVC's `std::regex` threw is the documented divergence |
| Features, robustness, queries, tap | `cargo test -p vigil-services` | The 7 `features` tests by name; no panic on 30 000 random and mutated inputs; the tap replays to its results and its views are exact |
| The driver | `cargo test -p vigil-runtime` (`services.rs`) | A panic in a call, a worker panic, a broken view and an unreadable result each restart fresh services; a second failure stops them; idle answers without them |

**When it fails:** the instrument names the first differing session and event. A bug is fixed; an intended
behavior change changes the reference in the same pull request (its README). Never regenerate it to make a check
pass.

**Live**: Status → Diagnostics "Services" reads "Rust · N events · verified"; "restarted", "stopped" or
"unavailable" is always a bug report (send the Diagnostics report and `runtime.log`).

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
| Gallery reference | `tools/ci/toolkit_parity.py` (CTest `toolkit_parity`; CI UI smoke) | Every scene of `tests/fixtures/ui/gallery`, interpreted by `vigil-preview --gallery` (Rust toolkit), under all 9 built-in themes at scales 1 and 1.5: every capture's raw RGBA digest **equal** to the reference (774 captures; see "What a frame is compared with" below). The scenes cover every primitive, face and style, all 78 icons, every theme role, every control at rest and in use (hover, press, drag, wheel, Tab focus and its wrap, typing, a number snapped to its step and an invalid one, an open dropdown, a tooltip, key capture), scrolling, springs and a theme crossfade mid-flight at 60 and 25 fps, reduced and no motion, and the backdrop blur. With a graphics card the scenes are also drawn on it, **while OpenGL is as a game may leave it** (a shader, vertex arrays, buffers, a sampler, clip planes, a stencil … about 100 values): the captures close to the ones in memory, every value afterwards as before |
| Modern OpenGL | `toolkit_parity.py --core 32,46` (CTest `toolkit_parity_core`; skipped without a graphics card) | The same scenes under two themes in contexts that have only the modern functions, as newer versions of Minecraft make them: the captures close to the ones in memory, every value afterwards as before, no OpenGL error |
| Hostile scenes | `tests/fixtures/ui/hostile-scenes.txt`; `toolkit_parity.py` (the interpreter exits 1 with a message, nothing written), `vigil-ui/tests/gallery.rs` | 49 malformed scenes refused, never a crash; numbers are bounded (±100 000) and polygons ≤ 256 points, so no scene can ask for unbounded work |
| CRT math | `tests/fixtures/ui/crt.txt` (written by `VigilUiFixtures` with the MSVC CRT; frozen since the P8 completion), `vigil-ui/tests/fixtures.rs` | Every `float` and `double` function the toolkit calls (`sinf`, `cosf`, `tanf`, `acosf`, `atan2f`, `powf`, `expf`, `sqrtf`, `fmodf`, `floorf`, `ceilf`, `roundf`, `lroundf` and their `double` forms) gives the same bits in Rust on 6 011 inputs, including the glyph gamma on every coverage level and the arc subdivisions |
| Themes, sounds, motion, highlight | `themes.txt`, `motion.txt`, `highlight.txt` (same tool; frozen since the P8 completion), `sounds.txt` (frozen since P7C-1: its C++ generator was removed), `vigil-ui/tests/fixtures.rs`, `vigil-ffi/tests/ui_abi.rs` | The 9 built-in themes field by field, higher contrast, blends, 24 Custom themes, `hsv`, accents; every sound at six volumes (length, FNV-1a, header); easing curves, the approach, all seven springs at four frame rates and three motion levels, tweens — regenerated in Rust as the same text; the world highlight's severity and verdict colors (ABI 6 `vigil_rs_theme_highlight`) equal to what the runtime computed from the C++ theme, bit for bit, on 13 themes × 209 confidences, and independent of the accent and of higher contrast |
| `ui_logic` | `vigil-app/tests/ui_logic.rs`, `test_parity.py` | The C++ suite is **retired** (P7C-1, with the C++ interface it tested): its last run (5 tests, 60 expectations, 1.0-dev.28) is recorded in `tests/test-parity.json`, and the 5 Rust twins must still count exactly those expectations |
| Scene parser, PNG | `vigil-ui/tests/gallery.rs` | Every committed scene parses; the PNG writer's output decodes to the input |

```powershell
python tools\ci\toolkit_parity.py --rust build\cargo\release\vigil-preview.exe --scenes tests\fixtures\ui\gallery --work toolkit-parity --png
```

**When it fails:** `toolkit_parity.py` names the scene, theme, scale and capture whose digest differs;
`--png` also writes the picture for review; where the graphics card's is far off, it lies beside it (`….card.png`). A toolkit
change that alters a capture is a regression unless it is an intended, reviewed visual change — then the references are
recorded again with `--record`, once the pictures were looked at, and the commit names the change. A new toolkit feature gets
a scene line (`vigil-ui/src/gallery.rs`) and a reference.

**What a frame is compared with.** Two graphics cards draw the same triangles slightly differently, so until 1.0-dev.38 the
references held digests per graphics card and driver, and other computers compared none. Now the references hold the frame
drawn in memory (`vigil-ui/src/soft.rs`: it uses only additions, multiplications and divisions, the same on every computer);
it is compared exactly, everywhere. The graphics card gets the same list of triangles and has to come close: at most 1 value in
20 000 more than 8 of 255 apart (`vigil-ui/src/stage.rs`; measured on the development machine: at most 2 apart in all but
one scene, 13 there, none counted). The first list-drawn version was proven equal to the C++ toolkit's frames, tolerance 0, on
the graphics card the old references were recorded on (2026-12-23: 774 gallery, 1 214 page and 245 launcher captures); after that lines
became one band and small dots eight corners, which moves edges by a fraction of a pixel.

## 15. The interface (RUST_PLAN P7C)

`rust/crates/vigil-app` is the C++ interface (`src/ui`: the pages, the HUD, onboarding, the shell,
search, records, the suspicion language) ported expression for expression onto `vigil-ui`
([P7C_PLAN.md](../P7C_PLAN.md), [report](RUST_P7C_REPORT.md)). It drives `Vigil.dll` (ABI 6). **Since
P7C-1 it is Vigil's only interface** ([P7C_COMPLETION_PLAN.md](../P7C_COMPLETION_PLAN.md),
[report](RUST_P7C_COMPLETION_REPORT.md)): the C++ interface, its fallback (`diagnostics.cppUi`) and
the take-over were removed, and every instrument that compared the two interfaces now compares the
Rust interface with the C++ interface's **frozen references** (`tests/fixtures/ui-reference/`),
recorded from 1.0-dev.28 before anything was removed, each freeze checked (C++ = Rust at freeze time;
reference mode reproducible: every view captured twice, 80 of 80 sweeps identical). The instruments run `vigil-app-preview` — the simulated arena under the engine
host, the interface through the driver as the DLL runs it — in **reference mode** (`--reference`: a
fixed clock and record dates, the world band cleared every frame, a fixed version and build, the log
tail's times and the measured tick cost masked: nothing in a capture depends on when or how fast it
ran).

| Instrument | Where | Proves |
|---|---|---|
| Page reference | `tools/ci/page_parity.py` (CTest `runtime_page_parity`) against `pages.json` | 70 views (every page, profile tab, records tab and overlay, the steps of the first start, page hints, the HUD's toasts, notices and activation, menus opening and closing mid-flight, scrolled cards, an open dropdown, a typed value, hover and focus, higher contrast, reduced motion, the theme editor) × the 9 themes × scales 0.8 and 1.4, **and every view at scale 1 in theme 0**: each frame's digest equal to the reference (drawn in memory, tolerance **0**; the graphics card's close to it, §14), and after each capture the **state**, **focus** (focused control and the focus order with rectangles) and **labels** (tier, suspicion, concern, presence, marks, trend per player; the briefing; health) probes equal to the frozen ones; the engine host ran throughout without a restart (until the P7D completion: **0 view repairs**). 17 keyboard sequences (Tab and Shift+Tab on every page, Ctrl+1…7, Ctrl+K, `/`, Backspace, Escape layering with a popup open, arrows and Enter in lists, search and the picker, onboarding) with the probes after every key. A 58-query search corpus, before and after the saved profiles are scanned. Without a graphics card the themes are 0 and 4 only |
| Workflow reference | `tools/ci/ui_workflows.py` (CTest `runtime_ui_workflows`) against `workflows.json` | 18 scripted workflows and the untouched state: `marks.json`, every setting, the records folders (file by file, each kept as its masked name and the SHA-1 of its masked text), the host's actions and the navigation state equal to what the C++ interface left (frozen where both interfaces left the same), wall-clock times, ids and the version that wrote a profile masked; each workflow must also change what it is for (watch, confirm with two reasons, unconfirm, exempt, remove, add by name, notes; slider, keyboard and typed values, choices, key capture with a conflict, presets, indicators; save, export, a nicked player's profile, import of valid and refused files; new session, open folder, report; the first start with every choice made, and left early; the menu key). `diagnostics.cppUi`, no longer registered, is filtered from the frozen settings |
| Settings declarations | `tools/ci/ui_declarations.py` (CTest `runtime_ui_declarations`) | `vigil-app-preview --declarations`: every registered setting's declaration (key, type, label, group, advanced, deferred, default, range, choices, warning predicate, tooltip, warning text) in registry order, byte for byte equal to `settings-declarations.txt` (283 settings), frozen from the C++ interface's registration before it was removed |
| Failure handling | `tools/ci/ui_switch.py` (CTest `runtime_ui_switch`) | The Rust interface draws by default; a panic injected in its frame, input or command → a fresh interface draws that very frame ("Rust · restarted"), the menu open again on Overview, the failing input (Ctrl+3) not replayed, the log naming the panic, the GL state after the failed frame equal to before it (stack depths, bindings, viewport, blend, scissor, depth); the fresh interface does not take the alerts the failed one took; a second panic → "Stopped" (nothing drawn, the menu closed, GL unchanged both times, the engine still running); a refused start → "Unavailable"; a panic while its marks edits are applied restarts the engine and nothing else; after an engine restart the interface takes the fresh engine's alerts (B1) |
| Memory | `tools/ci/ui_memory.py` (CTest `runtime_ui_memory`, `runtime_ui_memory_core` with modern OpenGL; skipped without a graphics card) | Four pages for 300 and for 1500 frames: the most memory the program had at any time differs by at most 40 MB and stays under 500 MB ([why](plans/DRAWING.md)) |
| `ui_logic` | `vigil-app/tests/ui_logic.rs`, `test_parity.py` | Retired C++ suite (§14): 5 tests by name, 60 = 60 expectations against the record |
| Hostile records, ABI 6 | `vigil-app/tests/hostile_host.rs`, `vigil-ffi/tests/ui_abi.rs` | 210 hostile host records in every decoder and the settings cache: defaults, never a panic; null handles and outputs, null and oversized ranges, unknown kinds and commands, invalid UTF-8, extreme input: refused or accepted without poisoning; a panic in a call poisons the handle; the frame cache keeps answers until an action; `vigil_rs_theme_highlight` refuses null outputs and non-finite confidences |

```powershell
python tools\ci\page_parity.py --preview build\cargo\release\vigil-app-preview.exe --work page-parity            # --themes 0 --scales 1 --only players for a quick run
python tools\ci\ui_workflows.py --preview build\cargo\release\vigil-app-preview.exe --work ui-workflows
python tools\ci\ui_switch.py --preview build\cargo\release\vigil-app-preview.exe --work ui-switch
python tools\ci\ui_declarations.py --preview build\cargo\release\vigil-app-preview.exe --work ui-declarations
build\cargo\release\vigil-app-preview.exe --reference --page players --player Kestrel --shot shot.png --trace labels
```

**When it fails:** `page_parity.py` names the view, theme and scale whose digest differs (the run's
folder keeps the PNG) or the probe and its first differing line; `ui_workflows.py` names the workflow,
the file and the first differing line; `ui_declarations.py` prints the differing declarations. A
difference is a regression unless it is an intended, reviewed change — then the affected references
are re-recorded (`--record` for frames and probes, once the pictures of `--keep` were looked at; a reviewed edit of `workflows.json` or
`settings-declarations.txt`) in the same pull request, with the change named in its description. A new
page element gets a view or a workflow step and a reference; a new key, a keyboard sequence.

**UI cost.** The Diagnostics row *Interface* keeps the live frame time, `vigil-app-preview` prints the interface's
cost per capture, and `runtime_perf` (§17) bounds the frame's.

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
handshake with `Vigil.dll`'s own code (`vigil-handshake`): it claims a runtime, signals Ready or
Failed, publishes a failure reason, exits, or preloads modules — once it sees the launcher's runtime
loaded (`rust/crates/vigil-testgame`). The **test runtimes** are what is injected instead of `Vigil.dll`: this build's version and build
(`VigilTestRuntime.dll`), none (`…Bare`), an older version (`…Old`, 1.0-dev.8) and this version under
another build (`…OtherBuild`); their `DllMain` refuses or delays loading on request.

| Instrument | `launcher_parity.py` | Proves |
|---|---|---|
| About | `about` | The harness and the executable (`--version`) report this build's version and build |
| Self-check | `selfcheck` | `--self-check` on copies of the executable, intact and with its resources rewritten (`UpdateResourceW`): no runtime, this build's test runtime, a runtime without version, an older version, another build, a truncated file, a header only, an executable, no version resource of its own — exit codes and reports equal to `selfcheck.txt` (frozen from the C++ launcher, with which they were byte-identical; hashes, sizes, version and build masked) |
| Frames | `render` | The 49 window states of `tests/launcher/scenes.json` (opening, every step state, spinner phases, the done animation, the success countdown, already running, every failure message, long, unbroken and non-Latin messages, hovers) × scales 1, 1.25, 1.5, 1.75, 2, the Rust harness drawing with the fonts `Vigil.exe` carries (its RCDATA through the product's reader, `--fonts-exe`): and the pages that ask something (`ask::samples`; buttons in `pages.txt`): raw RGBA, drawn in memory, equal to `render.json` (tolerance 0; `--record` after an intended change), and the graphics card's close to it (§14); the probes (buttons, wrapped lines) equal to `probes.txt` |
| Flows | `flows` | The 51 scenarios of `tests/launcher/flows.json` with the probe game: a fresh start, menu keys from `config.json` (and broken ones), already running (same, unknown build), an older version, a newer one or another build running (published or only loaded), failures with and without a reason, an earlier start that failed in the same game (since P10), the Vigil mod in the game, the game closing, the online and load timeouts, a refused load, no / damaged embedded runtimes, a blocked folder, reuse and replacement of runtime files (a copy of this version with other bytes is replaced) and the cleanup's name rules, runtime files in use, the 2.0 migration, pinned-taskbar labels (rename, collisions, already named, case, `./` in the target), waiting for the game, GLFW windows, other classes, hidden windows, another version of Minecraft, another program. Each transcript (steps and details, outcome, headline, message, every file with its hash, every log line without its time, every shortcut with its target and description) equal to `flows.txt` (the C++ launcher's, identical to the Rust ones at the freeze; the two failed-start scenarios are P10's, the last two step 3's, the newer version's and the two with the mod step 7's, written by hand); scenarios that end by a timeout also within their time bounds |
| Waiting | `background` | The Vigil beside the clock, without its icon, and probes as games: one after the other and two at once are each connected to once; a failure is told once and not tried again, also when the next game has the same one; a newer Vigil in the game is no failure; other versions of Minecraft, other programs and windows without a version are left alone; a game that closes meanwhile is no failure; the window and the waiting Vigil at the same game load once; only one waits; a look costs at most 5 ms of processor time, and thousands of them no memory |
| Updates | `update` | A server on this computer offers versions, signed with keys made for the run. Taken: a newer one that is signed, complete and passes its own `--self-check`; the program before it is kept. Refused, with the old program untouched: the same or an older version, another key, no signature, a changed offer, a page instead of an offer, no answer, another program than signed, a longer one, one that breaks off, one that does not run, one that names another version, an address inside the version. The waiting Vigil looks every few hours, only if asked to, and tells of a version once |
| Score | `score` | The game-window score of every line of `tests/launcher/score_corpus.txt` equal to `score.txt` |
| Catalog | `catalog` | Every user-visible string of the C++ launcher (`catalog.txt`, 62) appears in the sources of `vigil-launcher` or `vigil-handshake` |
| Cost | `perf` (`--time N`) | The Rust frame costs at most 10 % more than the C++ frame over every scene at scale 1 (best of five runs): against `perf.json`, the C++ launcher's cost frozen per machine (renderer and CPU; recorded on the development machine before the C++ launcher was removed), and with `--cpp-dir` against the C++ launcher measured in the same run. On a machine `perf.json` does not hold, without `--cpp-dir`, the cost is reported only |
| Unit tests | `cargo test -p vigil-launcher` | SHA-256 vectors; `lexically_normal` against 27 pairs recorded from MSVC's `std::filesystem`; the MSVC `double`→`int` conversion; the window score; the shared block's parsing; module names; `compareRuntime`; the PE test; **the panic boundaries** (a planted panic in the worker ends the start with the internal-error failure, the steps as they were, the reason logged; in the window, exit code 1 and a log line, for `&str`, `String` and other payloads); **installing** in temporary folders with a registry in memory (install, replace, remove with and without the data, a blocked folder, a program in use, another program's autostart); the pages' buttons; which game is picked; P-256 signatures against RFC 6979 |
| Linux and macOS | `tests/inject/on_linux.py`, `tests/inject/on_mac.py` | Vigil Inject there, used as a player uses it on a screen: the first start, the installation, the icon with its menu and notifications, games that open, the question before it connects, the start with the login, the removal. Linux in every run of CI; macOS in `apple-silicon.yml`. In the real game: `play.py --inject`, `play_1_8_9.py --inject` |
| By hand | — | The registry, the Start menu, the icon and Windows' notifications: LIVE_VALIDATION L35 |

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

`rust/crates/vigil-runtime` is the game runtime, ported from C++ ([P9_PLAN.md](../P9_PLAN.md) §4, §6;
[report](RUST_P9_REPORT.md), [completion report](RUST_P9_COMPLETION_REPORT.md)). It drives since 1.0-dev.34, and
since 1.0-dev.35 it is the only one. What the C++ runtime did in the probe game is frozen: its tapes
(`tests/fixtures/runtime-reference`), the game's events (`tests/probe-game/expected`), its text, log, transport
answers, world-pass pixels and cost (`tests/fixtures/runtime`).

**The tape.** With `diagnostics.recordTape` on, `Vigil.dll` records every call across the runtime's
boundary: JNI, the component boundary, clocks, window and platform calls, files, log lines. **Strict replay**
(`vigil-runtime-harness replay`) runs the runtime against a tape instead of the game: every call it
makes must equal the tape's next one, in order and with the same values, and is answered from it.

**The probe game** (`tests/probe-game`) is a small Java program with Minecraft 1.8.9's class, method and
field names, run in a real JVM under `-Xcheck:jni`. It loads the product's `Vigil.dll` and plays a script:

| Script | Covers |
|---|---|
| `idle` | The bootstrap, the bindings, no world; a `config.json` with the switches of 1.0-dev.33 and .34, which must do nothing |
| `bedwars` | A Bed Wars game: players, teams, blocks, inventory, Fast Buy, chat, the first-run introduction, the menu |
| `lobby` | The 16 team colours, another server, single player, respawn, tick jumps, a host with a port and a dot |
| `queue` | The party detectors by entity ids and by chat, a fresh server, replay and unknown places |
| `commands` | Every `/vigil` command, a click on an alert, the utilities' shortcuts, mouse, keys and typing in the menu, a forced close |
| `match` | A cheater and his alerts, a nicked player, the briefing, a report, the game's end, a world change with the menu open |

Each script runs under ten **variants** of the game's names (as in MCP; obfuscated; one member class
missing at a time) and with **faults** (a Java exception or a null at one call). `tests/probe-game/expected`
holds what the game saw (`*.events.txt`) and the JVM's CheckJNI warnings (`*.checkjni.txt`): the script's
file, and a variant's own where it differs. Percentages in events are written `N%`, and the match briefing
is listed last: both depend on real time, and strict replay compares them exactly.

| Instrument | CTest | Proves |
|---|---|---|
| `runtime_parity.py replay` | `runtime_reference` | The runtime still makes the C++ runtime's calls, on 38 of its tapes (6.8 million calls). No Java or window. These tapes hold two settings that left with the C++ runtime, so their replay declares them; settings that came later are left out, and the words of the interface may change (`replay.rs`, `SETTINGS`: one more with every setting that is added) |
| `runtime_parity.py probe` | `runtime_probe` | Every script and variant: the C++ runtime's events, no new CheckJNI warning, the world hook installed where it was needed, and the run's own tape replays strictly |
| `runtime_parity.py probe --variant jni-<seed>` | `runtime_probe_jni` | The error handling: calls into Java fail all over the runtime, and each tape replays strictly |
| `runtime_parity.py probe --overlay <VigilTestOverlay.dll>` | `runtime_probe_overlay` | Another overlay in the game (`tests/probe-game/overlay`), hooking by rewriting `gdi32!SwapBuffers`, by import, by window procedure or by all three, before or after Vigil, and leaving halfway: it sees every frame and message once, and the game's events stay the same |
| `runtime_parity.py endure` | by hand, before a release | A script again and again for half an hour: memory, handles, threads and window objects do not grow |
| `runtime_parity.py ends` | `runtime_ends` | The game's end in nine ways (the window closed and `System.exit`, `System.exit` alone, in another thread, inside a call of Vigil's; every thread returns; `halt`; killed; a crash planted in the stop; the shutdown hook switched off), right after a setting changed: what is on the disk, `vigil.log`'s last line, and that the process ends at most 2 s later than without the hook. Each tape replays |
| `runtime_parity.py failure` | `runtime_failure` | A panic planted at each entry: restart once, then stop; the game goes on. One in the middle of an entry's work (the pump, the interface's frame, the first frame before the launcher is told, a window message, the scheduled pump): the game then gets what it gets without a failure, and a click in whose handling Vigil failed. Planted in the start or the initialization: the start is refused and says why. A Java game without a window and a Java program that is not Minecraft (`Starts.java`): the launcher is told, the DLL unloads, the program ends by itself |
| `runtime_parity.py gl` | `runtime_probe_gl` | The world pass's pixels and the GL state it leaves equal `highlight-gl.txt`, on the renderer it was recorded on. With a panic in the middle of the highlight's drawing only that frame differs |
| `runtime_parity.py perf` | `runtime_perf` | Frame and world-pass cost at most 1.10 × the C++ runtime's (`perf.json`, by renderer and processor; elsewhere the cost is only reported); the DLL's size, imports and exports |
| `runtime_parity.py live --tapes <folder>` | by hand | Tapes of the real game (one folder per Lunar Client build): each replays strictly, twice with the same outcome, and every build finds the same game members. Prints no names or chat; its details stay outside the repository |
| `host_parity.py` | `runtime_host_parity`, `runtime_services_parity` | §12, §13 |
| `page_parity.py`, `ui_*.py` | `runtime_page_parity`, … | §15: the interface behind the runtime's own host and drivers |
| `runtime_fixtures.py` | `runtime_fixtures` | Chat language, commands, contexts, configuration scripts, the log's files and lines |
| `transport_parity.py` | `runtime_transport` | The HTTPS transport gives the C++ one's 14 offline answers; `--network` (by hand) also fetches from Mojang |
| `tests/jni` | `jni_layout`, `jni_forwarding` | The JNI function table against the JDK's `jni.h`; the recording proxy forwards every function unchanged |

`--jobs N` runs that many probes at once (they share nothing). `--frame-ms N` sets the game's pause between frames
(16 by default): with 150 the probe behaves as on a busy machine, and every run must still give its events. A run
whose events differ after a pause of more than 200 ms is repeated alone, up to twice, if its tape replays (Vigil's
timers count real time); the output says so. `--stall TICK MS` plants such a pause. After a change to a script, run
the whole matrix at both speeds. `--update-events` rewrites the expected files: only for an intended change,
reviewed line by line.

**Planted JNI failures.** `VIGIL_PROBE_JNI_FAULTS=<seed>` (only with `VIGIL_DATA_DIR` set) makes the tape's JNI
proxy fail some of the runtime's calls: a Java exception, or a null where the call can return one. The seed picks
the calls. A member called often fails rarely, so every member fails now and then without stopping the script. What
the game sees then depends on the failures, so these runs compare no events: only the tape, which must hold at
least one exception and replay strictly. They reach most of the runtime's error handling, which the other runs do
not.

**A failed call before the question.** In places the runtime makes another call before it asks whether the last one failed, as the C++
runtime did, and the tapes hold that order. JNI does not allow the call. So below the tape the call that failed clears
the exception in Java at once, and Vigil keeps it until it asks (`vigil-jni/src/sys/held.rs`): the same tape, and no such call.

**An intended change** of what the runtime does in the game makes the frozen tapes that reach it differ. A tape of
C++ cannot be recorded again: record the same script with the changed runtime, state in
`tests/fixtures/runtime-reference/README.md` which tapes are the Rust runtime's since when, and review the
difference call by call.

**When it fails**, strict replay prints the first difference with the last 200 records of both sides.

## 18. The platform (RUST_PLAN P10)

`rust/crates/vigil-platform` is what `Vigil.dll` does before and around the runtime: the thread `DllMain` starts, the window
search and the two hooks. It is ported from C++ ([P10_PLAN.md](../P10_PLAN.md), [report](RUST_P10_REPORT.md)); the last commit with
the C++ code is `2d150be`.

| Instrument | Where | Proves |
|---|---|---|
| Hook scenarios | `vigil-platform/tests/hook_scenarios.rs` (`rust_tests`; `--lines` prints them) | On real windows with other tools in the chain: every message reaches Vigil and the game exactly once. Tools that forward, do not forward, keep everything while their menu is open, or leave; the game makes a new window or returns to an old one; it is busy; 200 windows; a panic in the runtime; characters outside the code page. What Status says about the hook is right in each |
| Import tables | `vigil-platform/src/imports.rs`, unit tests | The slots of `SwapBuffers` in crafted modules: several libraries, no names, by number, cut short, offsets out of range |
| The handshake | `vigil-handshake`, unit tests; §16's flows | Both halves understand each other, and the bytes are those the C++ runtime wrote |
| `platform_checks.py shape` | CTest `platform_shape` | `Vigil.dll` exports `DllMain` alone, has no TLS callback, needs only the system libraries it always did, and carries four fonts, a version, a build and no path of the computer that built it |
| `platform_checks.py unload` | CTest `platform_unload` | A start that is refused (another runtime holds the game) or fails (no Java; the runtime cannot start), each in a process of its own: the launcher hears it, nothing is left behind, the process lives on |
| The probe game | §17 | The same DLL in a real JVM, with a window and an import table of its own, also with another overlay in it (`runtime_probe_overlay`) |

**When a hook scenario fails** it prints what each message did, with "WRONG" at the line. A message that goes round in circles
would end the game, so the test breaks the circle after 200 KB of stack and says so.

# P5 — The engine switch: Rust drives Vigil, the C++ engine is the hidden fallback (plan)

Phase P5 of [RUST_PLAN.md](RUST_PLAN.md) §7. Written before any P5 code, after an audit of the
completed P4 work (§1), as RUST_PLAN §11.2 requires. **P6 is not part of this pass.** No C++ engine
code is removed (RUST_PLAN §11.4: never in the release that switches).

| | |
|---|---|
| **Scope (RUST_PLAN §7)** | The Rust engine drives the product; the C++ engine is kept for one release as a fallback behind a hidden setting, then deleted |
| **Exit criterion (RUST_PLAN §7)** | No regression reports for one release; the C++ engine removed |
| **This pass** | The switch, the fallback and its validation (§7.1). The release, its live sessions and the removal of the C++ engine come after it (§7.2, §7.3) — exactly as P4 split its implementation from its live criterion |
| **Constraints** | Behavior-preserving: the user sees and keeps exactly what the C++ engine produced (RUST_PLAN §8 "no visible change unless intended"; the only intended change is the Diagnostics rows that say which engine drives). No threshold, wording or layout change (§11.3). No C++ engine logic change, nothing removed. Every format and the C ABI stay versioned (§11.5). The game can never crash or stall because of the switch (RUST_PLAN §5, §9) |
| **Baseline** | `git archive HEAD` (`2204a97` = 1.0-dev.17; P4 committed by the user as `8bf26b4`, released as dev.16), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON -DVIGIL_RUST_ENGINE=ON`), one configure |

---

## 1. Audit of P4

### 1.1 P4 implementation criteria, re-verified on the committed tree

Every P4 implementation criterion (P4_PLAN §6.1) re-run on a clean build of `HEAD`, not taken from
the report. The committed P4 report stops after §3 (§4–§9 say "filled in below" and were never
filled in, finding A1), so these results are also the first complete record of P4's validation.

| Criterion | Re-run | Result |
|---|---|---|
| `vigil_rs.lib` linked into `Vigil.dll`; ABI versioned and layout-checked; every entry point under `catch_unwind` | Build with `-DVIGIL_RUST_ENGINE=ON`; DLL string search; `cargo test -p vigil-ffi`; grep of every `extern "C"` in `abi.rs` | see §1.4 |
| The DLL runs the Rust engine in shadow mode, parity counter in Diagnostics | `runtime.cpp` / `page_status.cpp` review; `shadow_tests` | see §1.4 |
| The shadow, as built into the DLL, reports no difference offline and every injected one | CTest `shadow_mode` (`VigilShadow --all --count 1000`: golden, corpus, 1 000 generated, sensitivity) | see §1.4 |
| No C++ engine change; P3 parity holds; gates green | `git diff da34d26 HEAD -- src/detection`; CTest 12/12 incl. `engine_parity` and `test_parity`; `validate_repo` | see §1.4 |
| The P4 session's own final run | Its scratchpad logs (kept): `final-ctest.log` 12/12 passed (1 952 s), `final-selfcheck.json` ok, DLL import table | Recovered; recorded in the completed P4 report |

### 1.2 The live exit criterion (P4_PLAN §6.2, LIVE_VALIDATION L20)

| Evidence | Finding |
|---|---|
| Repository | LIVE_VALIDATION §2 still lists L20 as 🆕; no checklist block, session count or classification was committed |
| This machine | No `%LOCALAPPDATA%\Vigil` folder: no live session ran here (no `shadow\difference-*.txt`, no reports, no logs) |
| GitHub | `gh` is not authenticated in this environment; no tracking issue could be read |
| The user (asked before any P5 work) | **"Ran it: no differences"** — L20 sessions were run on the P4 release and Engine parity read "N frames · no differences" in each. Per-session counts were not supplied |

**Conclusion.** The live criterion is met on the user's report: one release (1.0-dev.16, and
dev.17, which changed only the launcher title) with no live differences, hence nothing to
classify and no unresolved regression. It is recorded in LIVE_VALIDATION §2 (L20 ✅, counts "not
recorded") and RUST_PLAN §7 (P4 ✅). Because no difference report exists, §6.3 classification has
no entries; the classification procedure is unchanged and stays in force for P5 (the C++ engine
becomes the shadow, §3.6).

### 1.3 Findings of the code and documentation audit (what P5 must respect)

| # | Finding | Consequence for P5 |
|---|---|---|
| A1 | `docs/history/RUST_P4_REPORT.md` §4–§9 are placeholders ("filled in below"): the validation results, falsification, findings, classification and criteria of P4 were never written down | Completed in this pass from the re-verification (§1.4), the P4 session's surviving logs and the live evidence (§1.2); what was not recorded is said to be not recorded |
| A2 | `rust/.cargo/config.toml` (`+crt-static`) is **untracked**: the P4 commit does not contain it. CMake lists it as an input of the cargo command, so a clean checkout fails with NMake (`U1073: don't know how to make …config.toml`, reproduced); the Visual Studio generator (CI) tolerates the missing input, so CI built `vigil_rs.lib` *without* the static CRT | Reproduced the CI build: the DLL's import table is identical (the final link resolves the CRT statically either way), so the shipped binary was not affected. But in CI `cargo test` checked the CRT fixtures against the runner's `ucrtbase.dll`, not the static UCRT the DLL uses — the P4 claim "every Rust target links the static CRT" did not hold in CI. Fix: CMake refuses to configure `VIGIL_RUST_ENGINE` without the file (a clear message instead of a silent difference); the file must be committed with P5 (§8) |
| A3 | `.gitattributes` and `rust/.gitignore` are still untracked (P4 A8) | Unchanged: repository policy is the user's. Listed again in the report |
| A4 | The UI and the runtime read the C++ `detection::Engine` directly — records, alerts, statistics, match, filtered entities, debug lines, checks — and **mutate only the marks** (`page_players`, `page_records`); every other UI access is `const` (records service, snapshot capture, briefing, search) | "Rust drives" needs a C++ object of the same type holding Rust's state: the **view** (§3.2). The marks the UI edits become an input of the Rust engine, like the settings registry already is (§3.4) |
| A5 | The engine's unbounded-looking lists are bounded and mutated in few places: evidence (600, ids), detections (ids, push only), alerts (64, seq), timeline (1 500, no id), debug lines (2 000, no id), recent speeds/reaches (120, no id), confidence histories (720, *compacted* in place — not a FIFO), combat events (64, ids restart after a reset) | A per-frame transfer must be incremental (a full copy of a long session is megabytes) and must be exact by construction, not by heuristics: id-based deltas where ids exist, counted lists the compiler protects where they do not (§3.2) |
| A6 | The C++ engine writes four kinds of files (marks on every change, history every 60 s and at reset/shutdown, the journal, the "detections" log); the Rust engine has all four sinks since P3B, proven byte-identical | In Rust mode the Rust engine is the **only** writer; the C++ engine beside it has no path and no sink (the P4 rule, mirrored). Log lines are queued by Rust and written by the host's `core/log`, which adds the same local-time prefix and rotation (§3.5) |
| A7 | Paths are ANSI-codepage `std::string`s (`fs::path(wide).string()`), opened by C++ through `fs::path(narrow)` | Rust receives the UTF-16 path C++ itself would open (`fs::path(p).wstring()`), so both engines can only ever mean the same file |
| A8 | The wall clock: C++ reads `system_clock` (`GetSystemTimePreciseAsFileTime`), Rust's `Clock::system()` reads `SystemTime` (the same call). Local time is used by no file the engine writes once log timestamps come from the host | No clock or local-time conversion crosses the ABI (RUST_PLAN §6.1 anticipated one; not needed). Recorded in TECH_DEBT |
| A9 | The UI holds one `Engine*` set before the settings are loaded (`App::initialize`), but the engine that drives is only known after they are loaded | `App::setEngine` (a pointer setter, no behavior); the host decides the mode after `Settings::load` and hands the UI its engine before the first frame |
| A10 | A Rust panic poisons the handle (P4 policy). In P4 that stopped only the shadow; with Rust driving it would stop detection for the rest of the session | Failover (§3.7): the C++ engine beside it — identical state, proven every frame — takes over within the same pump |

### 1.4 Audit results

Run on a separate copy of `HEAD` (`git archive`, so nothing written for P5 could influence it), one
configure, NMake Release, `/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON
-DVIGIL_RUST_ENGINE=ON`. The archive has no `rust/.cargo/config.toml` (A2); an empty one was added
so that NMake would build at all, which reproduces what CI built.

| Check | Result |
|---|---|
| CTest | **12/12 passed** (576 s; `engine_parity` 493 s, `shadow_mode` 40 s) |
| C++ suites | detection 32 / 152, features 7 / 52, records 11 / 78, validation 11 / 208, ui_logic 5 / 60, shadow 9 / 52 — 75 tests, 602 expectations, 0 failed |
| Shadow mode offline (`VigilShadow --all --count 1000`) | golden 600 frames, corpus 7 scenarios / 4 756 frames, 1 000 generated sessions / 525 982 frames / 535 864 sweep slots with 2 134 marks actions, 300 world changes, 200 resets: **no differences**; sensitivity: all 8 faults seen (7 on the frame they happened, the one-ulp position 9 frames later at the next speed sample), each with a complete report |
| `VigilParity` twice | byte-identical, SHA-256 `BD8432B1…3FDFBB` — the value P3A, P3B and P4 recorded |
| Golden trace | `VigilReplay --expect` matches |
| `src/detection` since P3B | `git diff da34d26 HEAD -- src/detection` empty; since the P4 commit only `src/platform/launcher.cpp` (the user's title fix) changed in `src` |
| ABI | 18 exported functions in `abi.rs`; each that does work runs inside `catch_unwind` (the four constants and `vigil_rs_engine_message`, a bounded copy, need none); the DLL contains "(Vigil Rust engine, C ABI 1)" |
| `Vigil.exe --self-check` | ok |
| `validate_repo` | metadata (1.0-dev.17), links (35 files), golden, engine globals (39 files): ok |
| Baseline DLL | 4 534 272 bytes; imports WINHTTP, OPENGL32, GDI32, USER32, WINMM, SHELL32, ole32, api-ms-win-core-synch-l1-2-0, bcryptprimitives, KERNEL32, ntdll — identical to the P4 session's static-CRT DLL (A2) |

**Conclusion: every P4 implementation criterion holds on the committed tree, and the live exit
criterion is met on the user's report (§1.2). P5 may start.** The baseline's parity outputs are
kept to prove V1/V2 (the P3/P4 lines must not move).

## 2. What "Rust drives Vigil" means

Everything the user sees or keeps comes from the Rust engine:

| Output | P4 (C++ drives) | P5 (Rust drives) |
|---|---|---|
| Players, evidence, confidence, detections, timeline, statistics on every page and the HUD | C++ `Engine` | The **view**: a C++ `Engine` object that never computes, holding the Rust engine's state, updated after every Rust call (§3.2) |
| Chat alerts, sound, notifications, briefing, Suspect Highlight, over-head markers | C++ `alerts()`, records | The view (= Rust) |
| `history/marks.json`, `history/players.json`, `sessions/*.jsonl` | C++ engine | Rust engine (only writer) |
| `logs/detections.log` | C++ `log::writef` | Rust message, host `log::write` (same bytes, same prefix) |
| Status → Engine: tick cost | C++ statistics | Rust statistics (its own measured `on_frame` time) |
| Saved profiles, exports | C++ capture over the C++ engine | The same C++ capture over the view (UI code, P7; proven identical to Rust's capture in P3B) |

The C++ engine is still in the DLL, in two roles: the **fallback** that drives when the user asks
for it (hidden setting) or when Rust cannot start, and — while Rust drives — the **standby**: it
receives the same inputs, is compared with Rust after every frame exactly as the Rust shadow was
in P4, and takes over if the Rust engine ever fails (§3.7).

## 3. Design

### 3.1 Modes

| Mode | Chosen when | Drives | Beside it | UI reads |
|---|---|---|---|---|
| **Rust** (default) | Rust built, `diagnostics.cppEngine` off, ABI / layout / panic policy / schema checks pass, paths accepted | Rust | C++ standby, compared every frame (`diagnostics.engineShadow`, default on) | View |
| **C++ fallback** | `"diagnostics.cppEngine": true` in `config.json`, a build without Rust, or Rust refused to start | C++ | Rust shadow, compared every frame — P4 exactly | C++ engine |
| **C++ after failover** | Rust failed while driving (panic, refusal, transfer failure) | The standby, promoted | — | C++ engine |

The new hidden setting `diagnostics.cppEngine` (default off, no group: not shown in Settings, like
`diagnostics.engineShadow`) is read once at start. It is the one-release escape hatch RUST_PLAN §7
asks for; LIVE_VALIDATION documents it.

### 3.2 The view: Rust state in a C++ `Engine`

The view is a `detection::Engine` that is `initialize()`d (checks, schema) and given its
configuration by the settings sync, like any engine, but whose `onFrame` is never called. After
every Rust call the host asks Rust for a **view update** (ABI `vigil_rs_engine_view`) and applies it
(`src/shadow/view.cpp`) through `detection::EngineAccess`, a `friend` declared in `Engine`,
`Session`, `MatchTracker`, `Marks` and `ConfidenceModel` (five one-line declarations; no logic in
`src/detection` changes).

**Format** (binary, little endian, versioned `view 1`; Rust writes, C++ reads with bounds checks):
the engine scalars (tick, time, context and detail, active, recording, alert sequence, stall
window), statistics, the match tracker's full state, the session's counters and revision; alerts,
debug lines, combat events and filtered entities; the marks (every field, including the times, the
read-only state and its note) whenever Rust's marks revision changed; the roster; and one entry per
record that changed.

**Incremental and exact by construction.** A long session's full state is megabytes, so only
changes cross:

| Data | Delta | Why it is exact |
|---|---|---|
| Records changed | A record is sent when its *signature* changed: a digest of every scalar field plus the counters below. Unchanged records are not touched | The signature covers every field the record holds; a list change always changes a counter |
| Roster | Appended records, or the whole key list when the session's **membership epoch** changed | Records are only appended (`Session::record`), removed (`prune`) or cleared (`reset`); the last two bump the epoch (new, `vigil-detection`) |
| Evidence, detections, alerts | Items with an id (sequence) above the last one sent, then trim the front to the current length | Ids strictly increase within a record (session-wide counters) and items are never modified after they are pushed |
| Timeline, debug lines, recent speeds and reaches | `Fifo<T>` (new, `vigil-detection`): a deque with a push counter that offers only `push_back`, `pop_front` and `clear` — no mutable access. Delta: the last *n* pushed items, then trim the front to the current length | For any sequence of pushes, front pops and clears, the last *n = pushed − sent* items followed by a trim to the current length reproduces the list. The compiler rejects any other mutation |
| Confidence histories | `Series` (new): `push` counts, the in-place compaction bumps a generation. Delta: the new points, or the whole series after a compaction | Same argument; compaction is the only other mutation and it resends |
| Combat events, filtered entities | The whole (≤ 64) list when its digest changed | Small |

The engine-side refactor (`Fifo`, `Series`, the membership epoch) changes no value the engine
computes; the whole P3/P4 parity suite proves it (V2).

**Verified, live and offline.** After every update the host compares the view with Rust using the
P4 digests — the pulse after every call, one sweep slot per frame (every slot within 100 frames)
and the marks — computed on the view by the C++ twins (`digest.cpp`) and on Rust by `digest.rs`.
The digests cover every `PlayerRecord` field and everything the UI reads except the match tracker's
timing and the statistics' wall-clock tick cost, which offline harnesses compare directly (V4).
A transfer mismatch is never shown to the user as a "difference": the host requests a **full**
update, compares again, and only if that also fails treats it as a Rust failure (§3.7).

### 3.3 The C ABI, version 2

Additions (`src/shadow/vigil_rs.h`, `vigil-ffi/src/abi.rs`); every entry point inside `catch_unwind`,
inputs bounded and validated as in P4; the layout digest covers the new struct.

| Function | Purpose |
|---|---|
| `vigil_rs_engine_set_paths(e, history, marks, journal)` | UTF-16 paths (`VigilRsWStr`, A7); loads the history and the marks from their files and makes this engine the writer of all four sinks; switches on the log queue |
| `vigil_rs_engine_set_user_marks(e, bytes)` | The marks after a UI edit (view encoding, every field); replaces the store's marks, keeps its path and read-only state, saves as `Marks::changed()` would |
| `vigil_rs_engine_flush_history(e)` | `flushHistory` (shutdown) |
| `vigil_rs_engine_view(e, full, &buf)` | The view update since the last call (`full`: everything) |
| `vigil_rs_engine_take_log(e, &buf)` | The "detections" messages queued since the last call (length-prefixed; at most 10 000 kept) |

ABI 1 functions are unchanged; `VIGIL_RS_ABI_VERSION` becomes 2 and the build string says "C ABI 2"
(CI's DLL check follows).

### 3.4 Inputs in Rust mode

| Input | How |
|---|---|
| Configuration | The settings sync sets the view's snapshot at the top of every pump (unchanged code); before every engine call the host pushes it to Rust (document) and to the standby (snapshot) if its digest changed, then checks Rust's configuration digest (P4) |
| Marks edited in the UI | The UI edits the view's marks (unchanged code). Before every engine call, if the view's marks revision differs from the one the host last set, the host pushes them to Rust (`set_user_marks`, which saves the file) and copies them into the standby |
| Marks changed by the engine (name binding during a frame) | Arrive with the next view update (Rust's marks revision changed); the host applies them and records the view's new revision as its own |
| History | Rust reads `history/players.json` at `set_paths`; the standby reads the same file into its session without a path (`Session::loadHistory`), before the first reset, so it never writes it |
| Frames, world changes, session resets | Same calls, same arguments, same points as P4; frames cross as the P4 `#[repr(C)]` mirrors |

### 3.5 Files in Rust mode

Rust writes the marks file (on every change, atomically, never when read-only), the history (every
60 s, at reset and shutdown), and the journal; it queues each "detections" message (the exact
`vsnprintf` output P3B proved), and the host writes it with `log::write("detections", …)` after each
Rust call — the same function `log::writef` ends in, so the file gets the same local-time prefix and
rotation. The view and the standby have no path; the standby's own "detections" lines are diverted
(`log::DivertScope`, added while implementing: report finding P5-4) and written only if it takes
over before the Rust engine's lines of that call were written. **One writer per file, in every mode.**

### 3.6 The C++ engine beside Rust (standby)

With `diagnostics.engineShadow` on (default), the standby receives what Rust receives (§3.4) and is
compared with it after every call by the P4 digests — the P4 instrument with the roles exchanged.
Diagnostics shows "Engine parity: N frames · no differences". On the first difference it stops
comparing and writes the P4 difference report (both full dumps, documents, last 200 frames; the
report says which engine drove). The P4 cost budget (2 ms average over 200 frames) applies to the
standby. With the switch off there is no standby (and no failover partner).

### 3.7 Failure handling

| Failure | Behavior |
|---|---|
| Rust cannot start (not built, ABI/layout/panic policy/schema mismatch, paths refused) | C++ fallback mode; Diagnostics says why; the Rust shadow is not started (it would fail the same way) |
| Rust panics or refuses while driving | **Failover** in the same pump: the standby (if it is still in agreement) becomes the engine the UI and runtime read; it receives the file paths without reloading anything (`EngineAccess`), any marks edit not yet pushed, and the frame Rust failed on, so it is exactly where Rust would have been. Diagnostics: "C++ (took over: <reason>)" |
| …and there is no standby in agreement | A fresh C++ engine takes over (marks from the view, paths set normally) — a new session, as after `/vigil reset`; Diagnostics says so |
| The view transfer fails twice (full update included) | Treated as a Rust failure (above) |

### 3.8 Fallback mode is P4

`diagnostics.cppEngine` on (or Rust unavailable): the code path of 1.0-dev.17 — the C++ engine with
its paths, the Rust engine as a pathless shadow compared every frame — unchanged except that it now
runs inside the host class. `VigilShadow --all` keeps proving it (V3).

### 3.9 Diagnostics

* New row **Engine**: `Rust` / `C++ (fallback: switched on in config.json)` / `C++ (fallback: <why
  Rust could not start>)` / `C++ (took over: <reason>)`; tooltip with the library build and ABI.
* **Engine parity** keeps its P4 meaning ("the other engine agrees"): in Rust mode it describes the
  C++ standby. The report section becomes `[Engines]`: mode and reason, the view transfer (updates,
  bytes, full updates, verified slots), the comparison (as P4), failover if any. No player names.

### 3.10 Build

* `VIGIL_RUST_ENGINE` refuses to configure without `rust/.cargo/config.toml` (A2).
* CI: the DLL must contain "(Vigil Rust engine, C ABI 2)"; CTest `shadow_mode` also runs the Rust
  primary host (`VigilShadow --all` includes it).

## 4. Inventory

| # | Work | Where | Verified by |
|---|---|---|---|
| W1 | `Fifo<T>`, `Series`, session membership epoch; engine sites use them | `vigil-detection/src/lists.rs`, `session.rs`, `engine.rs` | V2 (nothing moves), F-tests |
| W2 | View writer (delta state, encoding), user-marks reader, `Marks::replace_from_user` | `vigil-detection/src/view.rs`, `marks.rs` | V4, V5 |
| W3 | ABI 2: paths, user marks, flush, view, log queue | `vigil-ffi/src/{abi,handle}.rs`, `lib.rs` | V9 |
| W4 | `EngineAccess` friends | `src/detection/{engine,session,match,marks,evidence}.h` | V1 |
| W5 | View reader and marks encoder (C++) | `src/shadow/view.{h,cpp}` (`vigil_shadow_core`) | V4 |
| W6 | `RustEngine`: the handle, checks, marshalling, documents (shared by the shadow and the host) | `src/shadow/rust_engine.{h,cpp}` | V3, V8 |
| W7 | `EngineHost`: modes, view, standby, comparison, failover, files, status | `src/shadow/host.{h,cpp}` | V4–V8 |
| W8 | DLL integration and Diagnostics | `src/game/runtime.*`, `src/ui/app.*`, `page_status.cpp` | V8, V12 |
| W9 | `VigilShadow`: `--primary`, `--sinks`, `--failover`, `--transfer-sensitivity`, bench modes | `tools/shadow/shadow.cpp` | V3–V7, V10 |
| W10 | Tests: host tests (C++), ABI 2 tests (Rust), `Fifo`/`Series` and view unit tests | `tests/shadow_tests.cpp`, `vigil-ffi/tests`, `vigil-detection` | V8, V9 |
| W11 | Build: guard, sources, CI marker | `CMakeLists.txt`, `validate.yml` | V11 |
| W12 | Docs: this plan, the P5 report, the completed P4 report, RUST_PLAN, ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L20 result, L21, the fallback switch), TECH_DEBT, README, rust/README | — | `validate_repo links` |

## 5. Validation

| # | Requirement | Method | Pass |
|---|---|---|---|
| V1 | C++ engine and its outputs unchanged | `git diff -- src/detection` = the five `friend` lines; suites (66 tests / 550 expectations); golden; `format_fixtures`; default `VigilParity` output byte-identical to the baseline | Identical |
| V2 | P3/P4 parity still holds after the Rust refactor | `engine_parity.py --count 1000 --marks-count 300` — corpus, `variant`/`summary`/`sinks`/`shadow` lines and marks scripts byte-identical to the baseline's; `test_parity`; `cargo test` | Identical |
| V3 | Fallback mode = P4 | `VigilShadow --all` (C++ drives, Rust shadow): golden, corpus, 1 000 generated, sensitivity | 0 differences; every fault reported |
| V4 | Rust drives exactly | `VigilShadow --primary`: the DLL's host in Rust mode over the golden trace, the corpus and ≥ 1 000 generated sessions with live-like host events (UI marks edits, configuration changes, world changes, resets, history files); offline every sweep slot after every call | View = Rust on every frame (all digests, plus match timing and statistics compared directly); standby = Rust on every frame; 0 refusals, 0 panics, 0 full resyncs needed |
| V5 | Rust writes the C++ bytes, alone | `VigilShadow --sinks`: each session run twice through the host — C++ mode (the C++ engine writes) and Rust mode (Rust writes) — in fresh data folders; marks file, history after every flush, journal, detections log compared (wall clock masked as in VALIDATION §9); in Rust mode no file is written by C++ | Identical; one writer |
| V6 | The checks can see what they must | `VigilShadow --sensitivity` in Rust mode: faults injected into the view (a field, a list item, a record) and between the engines (a frame, a configuration, a mark one side does not get) | Transfer faults detected and repaired by a full update (reported as such); engine faults reported as differences with a report |
| V7 | Failover | `VigilShadow --failover` and host tests: a Rust panic (test entry) at random frames of generated sessions | The standby takes over in the same pump; from then on the UI engine's state equals a C++-only run's frame for frame; files written once; without a standby a fresh C++ engine takes over |
| V8 | Host behavior | `shadow_tests`: mode selection (switch, not built, ABI/schema mismatch → C++), marks round trip (UI → Rust → file → view), standby comparison, budget, kill switch, failover, no C++ writer in Rust mode | Green |
| V9 | ABI 2 safety | `vigil-ffi` tests: layout; hostile paths, marks bytes and view requests refused; seeded random use never panics; panics caught; `catch_unwind` audit of every export | Green; audit table in the report |
| V10 | Performance | `VigilShadow --bench`, alternating, best of N: C++ alone; Rust primary alone; Rust primary + standby; P4 (C++ + Rust shadow) | Rust primary alone ≤ C++ alone + 0.25 ms average per frame; Rust + standby ≤ P4 + 0.25 ms; 99th percentile overhead ≤ 1 ms |
| V11 | Build and binary | CI-equivalent clean build; `--self-check`; DLL marker "C ABI 2"; imports and sections vs baseline; the guard refuses a tree without `config.toml` | Green; differences recorded |
| V12 | Diagnostics | Report section and rows (host tests on `runtimeStatus`); preview Status page unchanged (the preview is not hosted) | Only the intended text differs |
| V13 | Gates | `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test --release`, `/W4 /WX`, CTest, `validate_repo` | Green |
| V14 | Falsification | §6 | Each fault caught |

## 6. Falsification plan

Each fault applied alone to a sandbox copy, rebuilt, the instrument run, the file restored.

| # | Fault | Expected to be caught by |
|---|---|---|
| F40 | View writer omits one record scalar (`scenes_seen`) | V4 (pulse, view vs Rust) |
| F41 | `Fifo` delta sends one item too few | V4 (sweep) |
| F42 | C++ view reader does not trim the evidence front | V4 (pulse: evidence size) |
| F43 | A mutation that bypasses `Fifo` (`timeline` as a plain deque) | Compile error — exactness by construction |
| F44 | `Fifo::push_back` does not count | V4 |
| F45 | View reader ignores the match tracker's `matchStartedMs` | V4 (direct comparison; not a digest field) |
| F46 | Host does not push a UI marks edit to Rust | V4 (standby vs Rust marks), V5 (marks file) |
| F47 | Host does not push configuration changes to Rust | V4 (configuration digest) |
| F48 | `set_user_marks` does not save | V5 |
| F49 | Host drops Rust's queued log lines | V5 |
| F50 | Rust primary does not flush history at shutdown | V5 |
| F51 | Failover does not pass the failed frame to the standby | V7 |
| F52 | Rust engine fault while driving (carry-over 0.75) | V4 (standby difference), V2 |

## 7. Criteria

### 7.1 Implementation criteria (this pass)

| Criterion | Evidence |
|---|---|
| The Rust engine drives `Vigil.dll`: every result the user sees comes from it through a view proven equal to it after every call, and it is the only writer of the engine's files | V4, V5, W8 |
| The C++ engine remains as a hidden fallback (setting, automatic on start failure, failover) and is validated in every role | V3, V7, V8 |
| Parity and diagnostic infrastructure retained: P4 shadow in fallback mode, C++ standby compared in Rust mode, all offline instruments | V2–V6 |
| No C++ engine code removed or changed in behavior; gates green; falsification recorded; docs updated | V1, V13, V14, W12 |

### 7.2 Live exit criterion (after the release)

One release with the Rust engine driving and **no regression reports** across the live checklist
(new item L21: Engine reads "Rust"; Engine parity — now the C++ standby — "N frames · no
differences"; tick cost and fps as before), every observed difference classified (RUST_PLAN §6.3).
Until then RUST_PLAN marks P5 "implemented, awaiting live validation".

### 7.3 Completion of P5 (a later pass, after §7.2)

RUST_PLAN's P5 exit includes "C++ engine removed". That deletion is its own pass after the live
release (§11.4): `src/detection` engine code, the standby, the fallback setting and the C++ engine
suites go (the Rust suites already say everything they say, VALIDATION §10); the view stays until
the UI is Rust (P7). It is not started here.

**Done** after the live release: [P5_COMPLETION_PLAN.md](P5_COMPLETION_PLAN.md),
[docs/history/RUST_P5_COMPLETION_REPORT.md](RUST_P5_COMPLETION_REPORT.md). One deviation from the
sentence above, recorded there: the C++ engine suites were not deleted — they now drive the Rust
engine through the engine host, with their expectations and frames unchanged; only the three tests
of removed C++ units were retired.

## 8. Notes for the user

* **Commit `rust/.cargo/config.toml`** with this pass (A2): it has been untracked since P4, and the
  build now refuses to configure without it.
* Version and release notes are yours to bump (as for every phase).

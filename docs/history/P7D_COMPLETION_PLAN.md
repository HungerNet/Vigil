# P7D completion — plan: the view and the engine model removed

The last implementation step of P7 ([RUST_PLAN.md](RUST_PLAN.md) §7, [P7D_PLAN.md](P7D_PLAN.md) §7,
[docs/history/RUST_P7D_REPORT.md](RUST_P7D_REPORT.md) §7). Written before any code of this pass, after an
audit of the tree at the P7D switch (commit `30bde92`), as RUST_PLAN §11.2 requires. **P8, P9 and P10
are not part of this pass. There is no P7E.**

| | |
|---|---|
| **Gate** | Met. The P7D switch shipped and its live item **L28 passed on Dev 29**: no regressions, no runtime query differences, the hidden view fallback tested (the user's report, this pass's instruction). RUST_PLAN §11.4 holds: the view is removed in a later release than the switch |
| **What this pass does** | Removes the C++ view, its digests, dump and checks, the checked reference, the query fallback, the C++ engine model (state, declaration, marks store, profiles, outcomes) and the obsolete compatibility infrastructure that only existed to feed or test them — in C++ and on the Rust side of the C ABI. Every instrument keeps running, on the Rust product path, against its frozen reference |
| **Nature** | Deletions, and the mechanical changes they force. Behavior-preserving: every detection output, runtime output, setting, mark, saved record and file format unchanged. **ABI 8** (§3.1). No threshold changes |
| **Baseline** | The working tree at `30bde92`, built in the scratchpad with the CI configuration in one configure (`-DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_RUST_ENGINE=ON -DVIGIL_BUILD_RUST=ON`): clean, 0 warnings. Its suites' `--counts` are recorded before anything is deleted (detection 30 tests / 137 expectations, records 11 / 78, validation 10 / 199, shadow 17 / 82) |

---

## 1. Audit: what the removal inventory missed

The inventory of the switch report (§7) is correct in what it lists. Checked against the tree, it is
incomplete in six places; each changes what this pass must do.

| # | Finding | Consequence |
|---|---|---|
| **A1** | **The view has a Rust half in the ABI.** `vigil_rs_engine_view` and `vigil-detection/src/view.rs` (791 lines, the `ViewSender`) exist only to feed the C++ view; `vigil_rs_engine_set_user_marks` and the view's marks encoding only carry the view's marks edits back. The P4 shadow-role functions `vigil_rs_engine_set_marks` and `vigil_rs_engine_load_history` have had no caller since P5 | They are view and compatibility infrastructure: removed. Removing ABI functions changes the ABI: **ABI 8** (RUST_PLAN §11.5) |
| **A2** | **Nothing in `Vigil.dll` uses the C++ marks store once the view goes.** The Rust interface edits the Rust engine's marks directly (P7C D4) and keeps its own standby store when no engine runs (P7C D5); the host's `pushMarks` and the Stopped-state store only ever acted on the view's marks, which nothing edits. The inventory kept `marks.*` for `setUserMarks` and for `VigilShadow`'s edits — both go with A1 | `src/detection/marks.*` is the engine model's marks store: removed with it. `epochNowMs` (the runtime's trace header) moves to `src/core/clock.*` |
| **A3** | **VigilShadow's marks events edit the view.** The user's marks actions between frames were applied to the view's store and pushed whole. The product applies each edit as one call on the Rust engine's marks (`vigil_app::state::apply_edits`) | New ABI 8 function `vigil_rs_engine_edit_marks`: one edit, applied by the interface's own `apply_edits`. The offline harness then drives the product's code. The frozen `host-sessions.txt` was recorded with each action applied directly to the engine's store, as this does |
| **A4** | **VigilParity reads more of the model than the inventory says**: the variant lines' counts (evidence, detections, alerts), the generated scenarios' `summary` lines, the sinks' `profiles` and `prior` fields, the shadow digests, the check ids and the presets of its configurations | ABI 8 function `vigil_rs_engine_parity` returns, from the engine behind the handle, the summary line and the profiles and history fields (vigil-detection `parity.rs`, the code `vigil-parity` uses); the digests through `vigil_rs_engine_digest`; the check ids and the presets from the committed `tests/fixtures/formats/checks.json` (checked against the Rust declaration by the Rust suites). VigilParity's whole output stays byte-identical to the frozen reference |
| **A5** | **Some C++ suite expectations test C++ code that stays** — the settings registry (snapping, clamping, save and load, unknown keys), the declaration's registration, the configuration documents, the settings sync and the trace format. Retiring the suites as the inventory says would drop that coverage | The three suites are retired against their records, and a new C++ suite **`host`** (`tests/host_tests.cpp`) tests the retained C++ code with the same expectations, on the Rust declaration instead of the model's |
| **A6** | **Diagnostics reports the view.** The Status page's *Engine view* row and the report's `view:` line show the view's updates, checks and repairs, carried over the host bridge. Without a view they would show "starting" forever in game | The bridge carries the runtime's query count instead; in game the row reads "direct" (the interface and the runtime read the Rust engine directly). The row keeps its label and its preview value ("in game only"), so every frozen page reference is unchanged |

The rest of the inventory holds as written: the model's state types and the C++ declaration
(`engine`, `session`, `match`, `roster`, `evidence`, `combat`, `check`, `checks/*`), `snapshot.*`,
`replay.*`, `VigilReplay`, `runtime_reference.*`, the three suites and `engine_world.h`, the host's view
machinery and fallback, `diagnostics.viewQueries`, `vigil_shadow_core`.

## 2. Decisions

| # | Decision | Why |
|---|---|---|
| **C1** | ABI 8 removes `vigil_rs_engine_view`, `_set_user_marks`, `_set_marks`, `_load_history` and adds `vigil_rs_engine_edit_marks` and `vigil_rs_engine_parity`. Every other function and struct unchanged (the layout digest is unchanged) | A1, A3, A4. The two new functions are panic-contained like every other; `parity` is a tool function, like `dump` and `digest` |
| **C2** | The C++ marks store, profile store and outcome code go; their format fixtures stay **frozen** (`tests/fixtures/formats/canon/{marks,profile,outcome}`), and the Rust suites keep reading them (`vigil-formats` `canonical_forms_match_cpp`). `VigilFormats` keeps the formats C++ still writes or reads (JSON, traces, configuration documents) | A2; the C++ canonical forms are a fixed record of what C++ wrote |
| **C3** | `VigilParity --marks` keeps generating the 300 action scripts but no longer runs a C++ store; `engine_parity.py` compares `vigil-parity`'s state after every action with the frozen C++ store's (`marks-300-20261128.txt.gz`) | A2. The Rust store is the product's; the reference is the C++ store's last word |
| **C4** | The detection, records and validation suites are retired whole (`"retired": true`, as `ui_logic` at P7C-1), each test matched against its last `--counts` by its Rust twin. The retained C++ code gets the `host` suite (A5) | Their Rust twins exist and match; the C++ code they also tested is tested where it lives |
| **C5** | The host reports `queries` (reads answered from the Rust engine) instead of the view counters; Diagnostics as in A6 | A6, with no change to any frozen page reference |
| **C6** | A stopped or unavailable engine: the host does nothing with the marks (the Rust interface's standby store does, P7C D5). The VigilShadow check "an edit after a stop is saved" moves to where that behavior lives: a `vigil-app` test of the standby store | A2 |

## 3. Design

### 3.1 ABI 8

| Function | Purpose |
|---|---|
| `int32_t vigil_rs_engine_edit_marks(VigilRsEngine*, VigilRsStr edit)` | One of the user's marks edits (record: `u32` op — 1 watch, 2 confirm, 3 unconfirm, 4 exempt, 5 note, 6 reasons, 7 remove, 8 add by name — text key, text name, `u8` on, `u32` n + n texts reasons, `f32` confidence, text note, `u32` kind, text known key), applied by `vigil_app::state::apply_edits` and saved as any change. Refused for a malformed record |
| `int32_t vigil_rs_engine_parity(VigilRsEngine*, uint32_t kind, VigilRsStr arg, VigilRsBuffer* out)` | `VIGIL_RS_PARITY_SUMMARY` (1): `summary_line(engine, arg)`. `VIGIL_RS_PARITY_RECORDS` (2): the profiles captured from the records and the records' history fields as `sinks_text` builds them — `i32` captured, `i32` round-trip failures, text profiles, `i32` with history, text prior |
| Removed | `vigil_rs_engine_view`, `vigil_rs_engine_set_user_marks`, `vigil_rs_engine_set_marks`, `vigil_rs_engine_load_history`; `view.rs`, `Handle::{view, view_stats, set_user_marks, set_marks, load_history}` |

`VIGIL_RS_ABI_VERSION` 8, `BUILD_INFO` "C ABI 8"; CI checks "(Vigil Rust engine, C ABI 8)".

### 3.2 The host

`EngineHost` keeps: the Rust declaration (no fallback declaration: a library whose declaration cannot be
read starts no engine — the state is Unavailable, as before), the configuration and its digest check,
start, frame, world change, reset, the log, restart once and stop, the three queries (Rust only, cached
per revision; none without an engine), `noteExternalChange`, `afterRustCall` (fault injection),
`rust()`. Gone: `view_`, `engine()`, `syncView`, `rustDigests`, `viewMismatch`, the repair, `checkQueries`,
`queryDifference`, `setViewQueries`, `tamperView`, `tamperReference`, `pushMarks`, the stop's marks store.
`HostStatus`: state, reason, restarts, build, ABI, frames, `queries`, host cost. `configDigest` moves to
`host.cpp` (declared in `host.h`). `runtime.log` at shutdown: "the Rust engine stopped with the game (N
frames, M queries, R restarts)".

### 3.3 What stays in `src/detection`

`config.*` (the configuration and schema documents, `schemaFromJson`), `config_binding.*` (registration,
`configFromSettings`, `ConfigCache`, the schema `SettingsSync`; the `Engine` overload and the `Check`
preset helpers go), `types.h` (the frames the sampler fills), `trace.*` (the trace the runtime records).

## 4. Proof

| # | Requirement | Instrument |
|---|---|---|
| V1 | The engine through the host is unchanged | `shadow_mode` (`VigilShadow --all`): every session line (golden trace, corpus, 1 000 generated sessions with marks edits through `edit_marks`, world changes, resets, configuration changes) equal to the frozen `host-sessions.txt`; restart and host sensitivity as specified |
| V2 | The runtime's outputs are unchanged | `shadow_runtime`: 1 008 sessions' runtime outputs equal to the frozen `runtime-outputs.txt` |
| V3 | The engine is unchanged | `engine_parity`: VigilParity through the host and `vigil-parity` natively, both byte-identical to the frozen corpus (416 configurations), generated (1 000, with sinks and shadow lines) and marks (300) references; `replay-check --engine` on the golden trace |
| V4 | The declaration and the configuration are unchanged | `ui_declarations` (283 settings); `host` suite (registration, documents, sync); the host's configuration digest after every push |
| V5 | The interface is unchanged | `page_parity`, `ui_workflows`, `ui_switch`, `toolkit_parity`, `ui_fixtures` against the frozen references |
| V6 | The services are unchanged | `services_mode`, `services_parity`, `features`, `services` |
| V7 | Test parity | `test_parity`: every test of the retired suites matched by its Rust twin against its record; `features` mirrored as before |
| V8 | ABI 8 is safe | `vigil-ffi` tests: `edit_marks` and `parity` on fresh, running and poisoned engines, refused records, panics poison; `shadow_tests` (rewritten without the view: start, files, one writer, restart, stop, unavailable, configuration, declaration, queries, ABI, refusals, panic) |
| V9 | Nothing obsolete remains | A grep gate: no `detection::Engine`, `view`, `EngineAccess`, `engineDump`, `pulseDigest`, `viewQueries`, `Marks`, `ProfileSnapshot`, `ReplayOutcome` in `src`, `tools`, `tests`; no removed ABI symbol in `vigil_rs.h` or `vigil-ffi`; `Vigil.dll` imports, TLS, size and strings checked |
| V10 | Gates | A fresh copy, one configure, `/W4 /WX`, 0 warnings; full CTest; `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test --release`; `validate_repo.py` (all modes); `Vigil.exe --self-check`; the CI determinism step |
| V11 | Falsification | ≥ 12 planted faults in the remaining instruments, each caught (§4.1), after a clean control run |

### 4.1 Falsification

1. `edit_marks` applies a watch as an exempt → `shadow_mode`.
2. `edit_marks` drops the confirmation's reasons → `shadow_mode`.
3. `parity` summary counts one record fewer → `engine_parity` (generated).
4. `parity` records omits the prior detections → `engine_parity` (generated sinks).
5. The host stops pushing a changed configuration → `host`/`shadow_tests` and `shadow_mode`.
6. A query reports confirmed as watched → `shadow_runtime`.
7. The briefing ranks nicked before watched → `shadow_runtime`.
8. `registerEngineSettings` drops the warning predicate → `host` suite, `ui_declarations`.
9. `configFromSettings` skips one key → `host` suite.
10. The trace writer drops a field → `host` suite (trace round trip) and `format_round_trips`.
11. VigilParity applies the Relaxed preset for Strict → `engine_parity` (corpus).
12. The host restarts never (restart budget ignored) → `shadow_tests`, `shadow_mode --restart`.
13. The standby store does not save an edit → `vigil-app` standby test.
14. The Diagnostics row shows the view text again (hosted) → the `vigil-app` status test.

## 5. What stays in C++, and why

| Component | Why it stays | Leaves in |
|---|---|---|
| `src/platform` (DllMain, hooks, launcher, runtime guard) | Only live-verifiable; highest crash impact | P8 (launcher), P10 (hooks) |
| `src/game` (JNI adapter, sampler, chat, world render, runtime, `vigil_runtime`) | The JNI layer; the runtime's logic reads Rust data through the queries | P9 |
| `src/shadow` host, wrappers and drivers (`host`, `rust_engine`, `engine_queries`, `rust_services`, `rust_identity`, `services_*`, `rust_ui`, `ui_driver`, `ui_host`, `ui_settings`) | The C ABI's C++ side: what the runtime calls; they move with the runtime | P9 |
| `src/detection` `config`, `config_binding`, `types.h`, `trace` | The registry binding, the frame types the sampler fills, the trace writer | P9 (with the registry and the sampler) |
| `src/core` (json, log, paths, settings registry, key names, clock) | Host utilities the runtime and launcher use | P9/P10 |
| `src/identity`, `src/net`, `src/utilities` | The identity façade over the Rust service, the WinHTTP transport, the utilities' settings | P9 |
| `src/ui` (`vigil_toolkit`) | `Vigil.exe`'s window draws with it | P8 |

## 6. Work plan

1. Baseline build; record the suites' counts. ✅
2. Rust: ABI 8; `view.rs` removed; tests; the standby test; the status row. ✅
3. C++: the model, view, digests, dump, marks, snapshot, replay removed; `clock`; `config_binding`; the
   host; the wrappers; the runtime; the bridge; the preview. ✅
4. Tools: `VigilShadow`, `VigilParity`, `VigilFormats`; `VigilReplay` and `runtime_reference` removed. ✅
5. Tests: `host` suite; `shadow_tests`; `sim.h`; the retired suites; `test-parity.json`, `test_parity.py`. ✅
6. CMake, CI, `engine_parity.py`, `cross_formats.py`, `validate_repo.py`. ✅
7. V1–V9 on the working build; falsification (V11); the final gate on a fresh copy (V10).
8. Documents: docs/history/RUST_P7D_COMPLETION_REPORT.md, RUST_PLAN (P7D ✅, P7 ✅ only if every criterion
   passes), ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L29), TECH_DEBT, READMEs.

## 7. Exit

Every instrument of §4 green against its frozen reference on a fresh build; the falsification complete;
the grep gate empty; then P7D, and P7, are complete.

## 8. As implemented: refinements found during the work

Recorded here so that the plan says what was done; none changes a decision of §2 or an instrument of §4.

| # | Refinement | Why |
|---|---|---|
| R1 | **`VIGIL_RS_PARITY_ENGINE` (3)**: the dump's first line (`engine tick=… recording=…`) | VigilParity mirrors the history flushes of its generated runs from the engine's recording flag, which it read from the model. One line of the engine's own dump replaces it (the same text the full dump starts with) |
| R2 | **The host checks the configuration's digest after every call**, not only after a push | The view used to reveal a Rust engine running another configuration than it was given (P5's "configuration mismatch"); without the view the host asks the engine directly. `VigilShadow --host-sensitivity` and `shadow_tests` prove it (one fault: restart; every engine: stop) |
| R3 | **VigilReplay's other duties moved**, not dropped: the golden outcome check to `replay-check --strict --engine` (already in CI; now also CTest `golden_outcome`), the golden trace writer to `VigilFormats golden`, the declaration fixtures' writer to `VigilFormats declaration` (from the Rust declaration as the host reads it) | They are what kept `tests/traces` and `engine-schema.json`/`engine-config.default.json` reproducible |
| R4 | **`Fifo`/`Series` lose their push counters** (`vigil-detection/src/lists.rs`) | They existed only for the view's incremental updates; the wrappers keep allowing only the C++ engine's mutations |
| R5 | **`shadow_tests` compare with twin engines** where they compared with the view: the runtime's queries after every frame and the host's events (world change, reset) against a `RustEngine` given the same calls | The equivalent product-path check: the host forwards exactly and reads exactly |
| R6 | **The `host` suite** (10 tests) also covers the trace recorder (`TraceWriter`) and the declaration against the committed fixtures | Both are C++ that stays; the declaration fixtures lost their C++ generator's check (`validation_tests`) |
| R7 | **Two more falsification faults** (F15: the host stops verifying the configuration after a call; F16: `edit_marks` accepts trailing bytes) | They cover R2 and the ABI's refusal of malformed edit records |

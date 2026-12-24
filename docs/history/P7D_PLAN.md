# P7D — plan: the runtime reads the Rust engine

The final subphase of P7 ([RUST_PLAN.md](RUST_PLAN.md) §7). Written before any code of this pass, after
an audit of the repository, [RUST_PLAN.md](RUST_PLAN.md), [P7C_COMPLETION_PLAN.md](P7C_COMPLETION_PLAN.md),
[docs/history/RUST_P7C_COMPLETION_REPORT.md](RUST_P7C_COMPLETION_REPORT.md),
[ARCHITECTURE](../ARCHITECTURE.md), [VALIDATION](../VALIDATION.md) and
[TECH_DEBT](../TECH_DEBT.md). **P8, P9 and P10 are not part of this pass.**

| | |
|---|---|
| **Status** | **The switch is done** and validated offline ([docs/history/RUST_P7D_REPORT.md](RUST_P7D_REPORT.md): fresh-copy gate with CTest 21/21, falsification 15/15). Live item **L28 passed** on 1.0-dev.29 (no regressions, no runtime query differences, the hidden fallback tested; the user's report). **The completion is done** ([P7D_COMPLETION_PLAN.md](P7D_COMPLETION_PLAN.md), [docs/history/RUST_P7D_COMPLETION_REPORT.md](RUST_P7D_COMPLETION_REPORT.md)): the view and the engine model removed; **P7D and P7 are complete** |
| **Gate** | Met: P7C-1 shipped and its live item **L27 passed with no regressions** (the user's report, this pass's instruction) |
| **What P7D is** | The two remaining steps of P7, renamed and made one subphase: **the P7D switch** (was P7C-2: the runtime, the preview and the tools read the Rust engine through a narrow, versioned ABI; the C++ view stays one release as the live, checked reference and the hidden fallback read path) and **the P7D completion** (was P7C-3: the view and the engine model removed). P7 is complete when the P7D completion meets its exit. There is no P7E |
| **This pass** | The P7D switch, implemented and validated; the P7D completion prepared to the file (§7), so it is deletions and no new design |
| **Why the removal waits** | RUST_PLAN §11.4: the C++ implementation of a subsystem is never removed in the release that switches to Rust. The runtime's chat alerts, briefing and highlight change their data source here; that needs a release and a live item (L28) first |
| **Nature** | A switch of the runtime's data source, behavior-preserving. Every file format unchanged. **ABI 7** (§3). No threshold changes |
| **Baseline** | The working tree at the start of this pass (P7C-1, the state L27 validated), built in the scratchpad with the CI configuration in one configure |

---

## 1. Audit: what still reads the C++ engine model

The *view* (`src/shadow/view.*`) is a C++ `detection::Engine` that computes nothing: the engine host
writes the Rust engine's state into it after every call and proves it equal with digests. The *engine
model* is the state and declaration half of `src/detection` it is made of.

### 1.1 The runtime (`src/game`) — the switch

| Site | What it reads from the view | ABI 7 replacement |
|---|---|---|
| `Runtime::initialize` | `engine().schema()` → `registerEngineSettings` (the 100+ engine settings, their order, labels, ranges, warnings and warning predicates) | `vigil_rs_schema_document` (the declaration as the Rust engine makes it) parsed into a `ConfigSchema`; each warning predicate calls `vigil_rs_schema_warns` |
| `Runtime::initialize`, `pump`, `shutdown` | `SettingsSync::sync(engine(), registry)`: the configuration goes *through the view* to the Rust engine | The host owns the configuration (`EngineHost::setConfig`); the sync builds it against the Rust declaration |
| `Runtime::initialize` | `marks().readOnly()`, `loadNote()` (the "records:" log line) | `QUERY_STATE` |
| `dispatchAlerts` | `alerts()` after the dispatched sequence, `checks()[a.check]->name()`, `marks().confirmed/watched` | `QUERY_ALERTS` (after a sequence: the alert, its check's name, the player's marks now) |
| `announceMatch`, `buildBriefing` (`chat_language.cpp`) | `match()` (count, start, in match), `lastTimeMs()`, `session().players()` (local, scene, participant, suspicion, prior detections, peak, scenes seen), `marks()` (watched, confirmed, exempt, first reason) | `QUERY_STATE`, `QUERY_PLAYERS` |
| `ensureHooks` (the world-hook trigger) | players (present, local, suspicion, name) and `marks().confirmed` | `QUERY_PLAYERS` |
| `onRenderEntities` (the highlight) | players (entity id, present, local, suspicion, key) and `marks().exempt/confirmed` | `QUERY_PLAYERS` |
| `runCommand` (`/vigil <player>`) | players (name → key) | `QUERY_PLAYERS` |
| `pump` (reset), `followEngine` | `alertSeq()` | `QUERY_STATE` |
| `runtime.h` | `engine()` accessor, `detection/engine.h` | Removed |

### 1.2 The preview, the tools and the tests

| Reader | What it reads | This pass | P7D completion |
|---|---|---|---|
| `tools/preview` | the schema, the sync, players (faces, script `open`), the seed marks file (C++ `Marks`), the seed saved profile (`captureSnapshot` of the view) | The Rust declaration and the host's configuration; players through `QUERY_PLAYERS`; the seed marks and profile frozen as fixtures (written by this build in reference mode, proven by the frozen page and workflow references) | Nothing left to change |
| `tools/shadow` (`VigilShadow`) | the view's digests and dump for the session line; config and marks edits on the view | The session line from the **Rust** engine's digests (with a new `extras` digest kind) and dump, each checked equal to the view's; config through `EngineHost::setConfig`; the runtime proof (§4) | The view comparisons deleted; marks edits: §7 |
| `tools/parity` (`VigilParity`) | full-state dumps of the view; the registry from the view's schema | Unchanged (it is the frozen engine reference's C++ side) | §7 |
| `tools/formats` (`VigilFormats`) | its own `detection::Engine` (the declaration, the check catalog) to generate the format fixtures | Unchanged | §7 |
| `tools/replay` (`VigilReplay`) | the host and the view's outcome | Unchanged | §7 |
| `tests/detection_tests`, `records_tests`, `validation_tests` (through `engine_world.h`), `shadow_tests` | the view | `engine_world.h` and `shadow_tests` use `EngineHost::setConfig` | Retired against their records (§7) |

### 1.3 Findings

* **F1.** The runtime reads the model in 20 places, all in the five shapes of §1.1. Three queries (state,
  alerts after a sequence, players) and the declaration cover every one.
* **F2.** The configuration reaches the Rust engine *through the view* (`view.setConfig` → `pushConfig`).
  The host must own it, or the view cannot go.
* **F3.** The engine settings are declared by the C++ model (`Engine::initialize`, `checks/*.cpp`). The
  Rust engine has the same declaration (proven byte for byte at every start by `check_schema`) and the
  warning predicates (proven by the registry dump of the engine reference). The declaration must come
  from Rust, or the model cannot go.
* **F4.** When the engine has stopped, the view keeps its last state, so the runtime would keep
  highlighting players by a stopped engine's last suspicion, while the interface already shows no
  session. The queries answer "no engine" (no players, no alerts). Classified in §6 (D1).
* **F5.** The runtime's own logic (alert lines, the briefing line, the highlight style, the hook trigger,
  the player lookup) is inside JNI code and has never been tested offline. It is moved into a library
  without JNI (§3.4), so the proof can run the runtime's real code.
* **F6.** The Diagnostics page is part of the frozen interface references: a new row would break them.
  The new data path reports in `runtime.log` (§3.5), not in Diagnostics.

## 2. Scope

| In this pass (the switch) | In the P7D completion (§7) |
|---|---|
| ABI 7; the runtime on the queries; the declaration and the configuration from Rust; the view as the live checked reference with a hidden fallback (`diagnostics.viewQueries`); the preview model-free; the tools' session lines from Rust; the proof (§4); falsification; the final gate; documents | The view, its digests, the dump and their checks; the engine model's state and declaration types; the fallback switch; the model-reading tools and suites (frozen, replaced or retired) |

## 3. Design

### 3.1 ABI 7

| Function | Purpose |
|---|---|
| `int32_t vigil_rs_engine_query(VigilRsEngine*, uint32_t kind, uint64_t arg, VigilRsBuffer* out)` | The runtime's reads. `VIGIL_RS_QUERY_STATE` (1): alert sequence, match count, match start, in match, last frame time, marks read-only and load note. `VIGIL_RS_QUERY_ALERTS` (2): the alerts after sequence `arg`, each with its check's display name and the player's marks flags now. `VIGIL_RS_QUERY_PLAYERS` (3): every session record in session order with exactly the fields §1.1 names and the player's marks flags and first reason. Records: little-endian, text as `u32` length + bytes (like `take_log`). Inside the handle's guard (a panic poisons the engine) |
| `int32_t vigil_rs_schema_document(VigilRsBuffer* out)` | The declaration: the `vigil-engine-schema` document the Rust engine makes (`schemaToJson(…, 2)`'s bytes). No handle (a fixed fact of the build) |
| `int32_t vigil_rs_schema_warns(uint32_t index, double value, uint8_t* shows)` | A parameter's warning predicate at a value. No handle; refused for an index without a predicate |
| `VIGIL_RS_DIGEST_EXTRAS` (6) for `vigil_rs_engine_digest` | The match tracker, session start, marks load state and stall the other digests do not cover (`EngineAccess::extrasDigest`'s twin), so the offline harness can fold the session line from the Rust engine |

Every ABI 6 function and struct unchanged; no struct added (the layout digest is unchanged in content);
`VIGIL_RS_ABI_VERSION` 7, `BUILD_INFO` "C ABI 7". Each query is a fresh copy: nothing points into Rust.

### 3.2 The host

* `initialize()` checks the library and parses the Rust declaration (`detection::schemaFromJson`, new,
  bounded) into the host's schema; its warning predicates call `vigil_rs_schema_warns`. The view still
  declares itself (it is the reference), and `check_schema` still proves the two documents equal at
  start. `schemaToJson(parsed) == the Rust document` is checked once (the parser is exact).
* `setConfig(EngineConfig)` keeps the configuration (re-based on the host's schema) and hands it to the
  view too while the view exists. `pushConfig` pushes the host's configuration. `start()` no longer takes
  a callback on the view.
* `queryState/queryAlerts/queryPlayers` answer from the Rust engine (empty when no engine runs, F4), or
  from the view when the fallback is on. The players answer is cached per *state revision*, which every
  host call and every interface frame (which may apply marks edits) advances.
* **The checked reference.** After every successful call, while the view exists, the host compares the
  three Rust answers with the same answers built from the view (`shadow/view_reference.*`): every field,
  floats by bits. Every alert is compared once when it appears; the state and the players after every
  call. A difference is counted, logged once with what differed (`runtime.log`), the first one written to
  `shadow/queries-difference-<time>.txt` with both answers, and the comparison stops (as the P4 shadow
  did); the runtime keeps reading Rust. `HostStatus` gains `queryChecks`, `queryDifferences`.
* **The fallback.** `diagnostics.viewQueries` (hidden, read every pump): the runtime reads the view's
  answers — exactly the data path of the P7C-1 release and earlier. Removed at the completion.
* Failure: a query that fails (a caught panic poisons the engine) answers nothing for that call; the
  host's next call fails on the poisoned engine and restarts it (P5 rules); `followEngine` and the alert
  cursor handle the fresh engine as before.

### 3.3 The declaration and the configuration

`registerEngineSettings(registry, host.schema())` (the Rust declaration) and
`SettingsSync::sync(schema, registry, out)` → `host.setConfig(out)`. The configuration document the Rust
engine receives is the same bytes (same schema document, same values, `configToJson`); the host's
configuration digest check is unchanged.

### 3.4 The runtime's logic without JNI

New library `vigil_runtime` (`src/game/alerts.cpp`, `chat_language.cpp`): pure functions of the query
answers — `buildAlertJson`, `buildAlertLegacy`, `alertMarks`, `buildBriefing`, `briefingLine`,
`highlightStyle`, `highlightTrigger`, `resolvePlayer` — linked by `Vigil.dll` and `VigilShadow`.
`HighlightStyle` moves to `src/game/highlight.h` (no `jni.h`). `runtime.cpp` keeps the JNI, the order and
the timing, and calls them.

### 3.5 What the user sees

Nothing. `runtime.log` gains, at game close: `engine host: runtime queries: N checks, no differences`
(or the difference count), and one line at the first difference. Diagnostics unchanged (F6).

## 4. Proof (offline)

| # | Requirement | Instrument |
|---|---|---|
| V1 | **Every query equals the view's answer after every call** over the golden trace, the corpus and 1 000 generated sessions with live-like host events (marks edits, world changes, resets, configuration changes), and through the restart and host-sensitivity runs | The host's checked reference inside `VigilShadow --primary/--restart/--host-sensitivity` (CTest `shadow_mode`): 0 differences, with the counts printed |
| V2 | **The runtime produces the same outputs** — the chat alert lines (JSON and legacy, click on and off), the briefing chat line, the highlight style of every present player (two thresholds, confirmed on and off), the world-hook trigger, `/vigil <name>` for every name | `VigilShadow --runtime`: after every call, the runtime's new code on the queries against the **baseline runtime code** (kept verbatim in `tools/shadow/runtime_reference.*`, reading the view), string for string; and each session's outputs folded into a line frozen in `tests/fixtures/engine-reference/runtime-outputs.txt` (so the completion can keep checking without the view) |
| V3 | **The declaration is unchanged** | `ui_declarations` (283 declarations byte for byte, the engine's included, with `warnWhen` and the value at the default); a Rust test: every predicate at a value grid through `vigil_rs_schema_warns` equals the declaration's; the round trip `schemaToJson(schemaFromJson(doc)) == doc` |
| V4 | **The configuration is unchanged** | The host's configuration digest after every push (every session of V1); `engine_parity` (the registry path of `VigilParity`) |
| V5 | **ABI 7 is safe** | `vigil-ffi` tests: each query on a fresh, a running and a poisoned engine, refused kinds and null outputs, records decoded and checked against the engine; a panic inside a query poisons the handle |
| V6 | **The fallback** | `shadow_tests`: with the fallback on, the answers are the view's; a planted view difference is reported once and stops the comparison while the runtime keeps reading Rust |
| V7 | **The preview and the interface unchanged** | `page_parity`, `ui_workflows`, `ui_switch`, `toolkit_parity` against the frozen references (with the seed marks and profile now fixtures) |
| V8 | **Nothing else changes** | `engine_parity`, `services_mode`, `services_parity`, `test_parity`, `format_round_trips`, `format_fixtures`, `ui_fixtures`, the suites; `VigilParity` digest `BD8432B1…` |
| V9 | **Binary** | `Vigil.dll`: "C ABI 7", size and imports against the baseline with every change classified, static TLS and no TLS callback; `--self-check` |
| V10 | **Gates** | Full CTest on a fresh copy; `/W4 /WX` 0 warnings; `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test`; `unsafe` only in `vigil-ui::sys` and `vigil-ffi::abi`; `validate_repo` |
| V11 | **Falsification** | ≥ 10 faults (§4.1), each caught by the instrument named, after a control run |

### 4.1 Falsification

1. `QUERY_ALERTS` returns alerts at the sequence too (`>=` instead of `>`) → V1, V2.
2. `QUERY_PLAYERS` reports `watched` for `confirmed` → V1, V2 (alert lines, briefing).
3. `QUERY_PLAYERS` drops the local player → V1.
4. `QUERY_STATE` reports the match start of the previous match → V1.
5. The briefing priority of watched and nicked swapped in `buildBriefing` → V2.
6. The highlight fill uses the threshold without the clamp → V2.
7. `resolvePlayer` compares names case-sensitively → V2.
8. `schemaFromJson` drops the unit → V3 (round trip, declarations).
9. `vigil_rs_schema_warns` inverts one predicate → V3 (Rust predicate test, declarations at default).
10. The host stops pushing a changed configuration (cached digest) → V4.
11. A query does not catch panics (the guard bypassed) → V5.
12. The fallback still reads Rust → V6.
13. The extras digest omits the match count → `shadow_mode` (session lines against the frozen reference).

## 5. Live (L28)

The release with this switch runs **L28**: every L27 activity plus the runtime's live-only features —
chat alerts (hover, click to report and to open), the match briefing in chat ("Screen and chat"), the
highlight and markers (threshold, confirmed players, exempt players never), `/vigil <player>` for a
player in the game and one who is not, the hotkey and activation lines; at game close `runtime.log`
reads "runtime queries: N checks, no differences". One release without regression. The fallback
(`"diagnostics.viewQueries": true`) once, to confirm it reads the same.

## 6. Classified differences

| # | Where | Before | After | Class |
|---|---|---|---|---|
| D1 | Engine **stopped** (after two failures) | The highlight and `/vigil <player>` used the stopped engine's last state (the view keeps it) | No players: no highlight, `/vigil <name>` searches | Intended: the interface already showed no session in that state; detection had stopped. Never seen in normal play (L22–L27) |
| D2 | A marks edit in the interface | The highlight followed it at the next host call (the view's update) | From the next frame | Benign (one pump sooner) |

## 7. The P7D completion — removal inventory

To be done after L28 passes and one release has shown no regression. Each line is a deletion or a
mechanical change; no new design.

| Item | Action |
|---|---|
| `src/shadow/view.{h,cpp}`, `view_reference.{h,cpp}`, `dump.{h,cpp}`, `digest.{h,cpp}` (but `configDigest`, moved to `host.cpp`) | Delete. `vigil_shadow_core` goes |
| `EngineHost`: `view_`, `engine()`, `syncView`, `rustDigests`, `viewMismatch`, the checked reference, the fallback, `pushMarks` from the view, `stop()`'s view marks store, `viewUpdates/viewBytes/viewChecks/viewSlots/viewRepairs` | Delete; `HostStatus` keeps state, reason, restarts, build, ABI, frames, host cost, query counts |
| `diagnostics.viewQueries` | No longer registered (kept by `config.json` as an unknown key) |
| `src/detection`: `engine.*`, `session.*`, `match.*`, `roster.*`, `evidence.*`, `combat.h`, `check.*`, `checks/*.cpp` | Delete (state types and the C++ declaration) |
| `src/detection`: `config.*`, `config_binding.*`, `types.h`, `trace.*` | Keep: the configuration document and its registry binding, the frame types the sampler fills, the trace writer the runtime records with |
| `src/detection`: `marks.*`, `snapshot.*`, `replay.*` | Keep only what the kept tools need (§ tools below); otherwise delete |
| `tools/parity` (`VigilParity`) | Its host path dumps the Rust engine (`RustEngine::dump`) instead of the view; its registry dump from the host's schema |
| `tools/shadow` (`VigilShadow`) | Delete the view checks; marks edits become `vigil_rs_engine_set_user_marks` documents written by the tool |
| `tools/formats` (`VigilFormats`) | Generators that need the model are removed; their fixtures are frozen (the Rust tests read them); `check` keeps the format round trips |
| `tools/replay` (`VigilReplay`) | Outcome from the Rust engine (`replay-check --engine` is its twin) — or retired in favour of `replay-check` |
| `tests/detection_tests`, `records_tests`, `validation_tests`, `engine_world.h` | Retired against their records in `tests/test-parity.json` (their Rust twins exist) |
| `tests/shadow_tests` | Keep the host tests that do not read the view (restart, stop, files, ABI); delete the view tests |
| `runtime_reference.*` (V2's baseline copy) | Delete; V2 continues against `runtime-outputs.txt` |
| CMake, CI, `validate_repo` (`engine-globals`), docs | Follow |

The inventory is checked during this pass's implementation against the build (§8 step 6) and finalized
in the report with exact file and line counts.

## 8. Work plan

1. Baseline build.
2. Rust: ABI 7 and its tests.
3. C++: `vigil_rs.h`, the wrappers, the query records, `schemaFromJson`, the host (declaration,
   configuration, queries, checked reference, fallback), `view_reference`.
4. The runtime on the queries; `vigil_runtime`; `highlight.h`.
5. The preview; the tools' and tests' API; `VigilShadow` session lines from Rust and `--runtime`;
   `runtime_reference`; the frozen runtime outputs; CTest and CI.
6. V1–V10; falsification; the final gate on a fresh copy; the removal inventory checked against the tree.
7. Documents: docs/history/RUST_P7D_REPORT.md, RUST_PLAN, ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L28),
   TECH_DEBT, README, rust/README.

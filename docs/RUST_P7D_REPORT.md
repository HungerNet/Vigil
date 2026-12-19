# Rust migration — P7D: the runtime reads the Rust engine (the P7D switch)

P7D is the final subphase of P7 ([RUST_PLAN.md](../RUST_PLAN.md) §7). Plan: [P7D_PLAN.md](../P7D_PLAN.md).
Before it came P7C-1, the removal of the C++ interface ([RUST_P7C_COMPLETION_REPORT.md](RUST_P7C_COMPLETION_REPORT.md)),
whose live item **L27 passed with no regressions**. P7D has two steps: **the switch**, done in this pass,
and **the completion**, which removes the view and the engine model after L28 passes. §7 lists every
deletion of the completion. **P8, P9 and P10 were not started.**

| | |
|---|---|
| Outcome | **The P7D switch is implemented and validated offline. P7 is not complete yet.** The completion is the removal of the view and the engine model. By RUST_PLAN §11.4 it cannot ship in the release that switches the runtime's data source. It is prepared to the file (§7): only deletions and mechanical changes, with no new design |
| What changed | The runtime no longer reads the C++ view. It reads three ABI 7 queries through the host and registers the Rust engine's declaration. The host owns the configuration. The runtime's decisions (chat alert lines, the briefing and its clock, the highlight style and hook trigger, `/vigil` lookups) are pure functions in a library without JNI (`vigil_runtime`). The view stays for one release as the **checked reference**: after every engine call the host compares the Rust answers with the view's. It is also the hidden fallback read path (`diagnostics.viewQueries`). The preview, `VigilShadow` and `VigilParity` use the new host API, and the preview no longer needs the engine model |
| What the user sees | Nothing. `runtime.log` gains one line at game close: "engine host: runtime queries: N checks, no differences". Diagnostics is unchanged (F6). One intended difference applies in a state never seen in normal play: an engine that stopped after two failures gives the runtime no players (D1, §6) |
| Evidence | §4. Over the golden trace, the corpus and 1 000 generated sessions with live-like host events, the queries equaled the view after every call, including the restart and host-sensitivity runs. The runtime's real code on the queries equaled the pre-switch code on the view in **28.5 million outputs** over 1 008 sessions (531 338 frames), and the outputs are frozen. The declaration crosses the ABI exactly, and the preview and the interface are unchanged against their frozen references. Final gate on a fresh copy: CTest 21/21, the Rust gates and the repository checks all pass. Falsification: **15 of 15 planted faults caught** (§5) |

---

## 1. What the audit found

The plan (P7D_PLAN §1) audited every reader of the engine model. Its findings, and what this pass did:

| Finding | Done |
|---|---|
| **F1** The runtime reads the model in about 20 places, all in five shapes | Three queries and the declaration cover every one (§3.1). `runtime.h` no longer includes `detection/engine.h`, and `Runtime::engine()` is gone |
| **F2** The configuration reached the Rust engine *through the view* | The host owns it (`EngineHost::setConfig`). `start()` no longer takes a callback on the view |
| **F3** The C++ model declared the engine settings | The registry declares the Rust declaration (`vigil_rs_schema_document`, parsed by `detection::schemaFromJson`), and each warning predicate calls `vigil_rs_schema_warns`. The view still declares itself, `check_schema` proves the two equal at every start, and the parse is checked exact at start |
| **F4** A stopped engine's view keeps its last state | When no engine runs, the queries answer no players and no alerts (D1) |
| **F5** The runtime's own logic sat inside JNI code and was untested offline | Moved to `vigil_runtime` (`src/game/chat_language.*`, `alerts.*`, `highlight.h`). `VigilShadow --runtime` runs it |
| **F6** A new Diagnostics row would break the frozen interface references | The new data path reports in `runtime.log` and in a report file |

## 2. Where P7D stands

| Step | Scope | State |
|---|---|---|
| **The P7D switch** (formerly P7C-2) | ABI 7; the runtime, the preview and the tools on the Rust engine; the view kept as the checked reference and hidden fallback; the proof | ✅ **this pass** (offline); live **L28** pending |
| **The P7D completion** (formerly P7C-3) | The view, its digests, dump and checks, the checked reference and the fallback; the engine model's state and declaration types; the model-reading tools and suites | ⏳ after L28. The inventory is in §7. **P7 completes here** |

## 3. What was done

### 3.1 ABI 7 (`vigil-ffi`, `src/shadow/vigil_rs.h`)

| Function | What it answers |
|---|---|
| `vigil_rs_engine_query(engine, kind, arg, out)` | `VIGIL_RS_QUERY_STATE` (1): the alert sequence, the match count, the match start, the last frame time, in match, the marks file read-only, its load note. `VIGIL_RS_QUERY_ALERTS` (2): the alerts with a sequence after `arg`, each with its key, name, check, the check's display name ("Check" out of range), confidence, reasons, and the player's confirmed and watched flags now. `VIGIL_RS_QUERY_PLAYERS` (3): every session record in session order, with key, name, entity id, present, local, participant, in this game, suspicion, peak, scenes seen, prior detections, watched, confirmed, exempt, and the mark's first reason. Little-endian records; text as a `u32` length plus bytes. The call runs inside the handle's guard, so a panic poisons the engine |
| `vigil_rs_schema_document(out)` | The `vigil-engine-schema` document of this build (no handle; made once) |
| `vigil_rs_schema_warns(index, value, shows)` | A parameter's warning predicate at a value. Refused for an index without one |
| `VIGIL_RS_DIGEST_EXTRAS` (6) | The match tracker, the session start, the marks load state and the stall: the twin of the view's `EngineAccess::extrasDigest`, so the offline harness folds its session line from the Rust engine |

Every ABI 6 function and struct is unchanged; `VIGIL_RS_ABI_VERSION` is 7 and `BUILD_INFO` reads "C ABI 7".
`Vigil.dll` contains "(Vigil Rust engine, C ABI 7)", and CI checks it.

### 3.2 The host (`src/shadow/host.*`, `engine_queries.*`, `view_reference.*`)

* **Declaration.** `initialize()` reads the Rust document, parses it into the host's schema, and checks
  `schemaToJson(parsed, 2) == document`. If the Rust declaration cannot be read or parsed exactly, the
  host uses the view's declaration and records why (`HostStatus::declaration`). That cannot happen in a
  consistent build, and `check_schema` would refuse the engine anyway.
* **Configuration.** `setConfig(config)` keeps the configuration, re-based on the host's schema, and
  gives it to the view. `pushConfig` pushes it, and the digest check is unchanged.
* **Queries.** `queryState()`, `queryAlerts(after)` and `queryPlayers()` read the Rust engine. The state
  and the players are cached per *revision*. Every host call advances the revision, and so does every
  interface frame (`noteExternalChange()`, called by `UiDriver` after rendering, because the frame may
  apply marks edits). When no engine runs the queries answer none (D1). A failed query answers none
  for that call; the next host call meets the poisoned engine and restarts it (P5 rules).
* **The checked reference.** After every successful call, the host compares the Rust state, the
  players and the alerts that are new since the last comparison with the same answers built from the
  view (`view_reference.*`). Every field is compared, floats by bits. A difference is counted and
  logged once. The first is written to `shadow/queries-difference-<time>.txt` with both answers, and
  the comparison stops while the runtime keeps reading Rust. `HostStatus` gains `queryChecks`,
  `queryDifferences`, `firstQueryDifference`, `viewQueries` and `declaration`. At shutdown
  `runtime.log` reads "engine host: runtime queries: N checks, no differences" (or the difference).
* **The fallback.** `setViewQueries(true)` (the hidden `diagnostics.viewQueries`, read every pump)
  answers from the view. That is the data path of the P7C-1 release.

### 3.3 The runtime (`src/game`)

| Site | Before | Now |
|---|---|---|
| Settings | `registerEngineSettings(engine().schema())`; `SettingsSync::sync(engine(), …)` | `registerEngineSettings(host.schema())`; `Runtime::syncSettings()` → `host.setConfig`, plus `setViewQueries` |
| "records:" log line | `engine().marks()` | `queryState()` |
| `dispatchAlerts` | `engine().alerts()`, `checks()`, `marks()` | Returns at once unless the state's sequence moved; `queryAlerts(alertSeq_)` → `alertMarks`, `buildAlertJson`, `buildAlertLegacy` |
| `announceMatch` | `engine().match()`, `lastTimeMs()`, `buildBriefing(engine())` | `BriefingClock::due(queryState())`; `briefingLine(buildBriefing(queryPlayers(), identityNicks))` |
| `ensureHooks` | the players and `marks().confirmed` | `highlightTrigger(queryPlayers(), …)` |
| `onRenderEntities` | the players and `marks().exempt/confirmed` | One `queryPlayers()` per pass → `highlightStyle` |
| `runCommand` (`/vigil <player>`) | the players | `resolvePlayer(queryPlayers(), …)` |
| reset, `followEngine` | `engine().alertSeq()` | `queryState().alertSeq` |

`vigil_runtime` (new static library: `alerts.cpp`, `chat_language.cpp`; `highlight.h` holds
`HighlightStyle`, moved out of `world_render.h`) links `vigil_core` only and has no JNI. `Vigil.dll` and
`VigilShadow` link it. The identity tools reach `buildBriefing` through a `NickLookup` that the runtime
answers from `identity::Service`.

### 3.4 The preview, the tools, the tests, CI

* **`VigilPreview`** reads the Rust declaration and the host's configuration, and its player faces come
  from `queryPlayers()`. Its seed marks file and seed saved profile were written by the C++ model. They
  are now fixtures (`tests/fixtures/preview/`, `-text`), produced by the baseline build's own preview
  calls (marks) and its `--fixed-clock` run (the profile). The preview writes them verbatim, with the
  profile's `"vigil"` version and its file name stamped as before. In reference mode, which every
  instrument uses, the files are byte-identical to the baseline's. Outside `--fixed-clock` their dates
  now read November 2023 instead of the run's day (preview only; classified in §6).
* **`VigilShadow`** folds every session line from the **Rust** engine's digests (pulse, extras, marks,
  sweep) and dump, each checked equal to the view's twin. It applies configurations through
  `host.setConfig` and fails a run on any query difference: primary, restart and sensitivity. New:
  `--runtime` and `--runtime-reference` (§4, V2), with `tools/shadow/runtime_reference.*`, the
  pre-switch runtime code kept verbatim and reading the view.
* **`VigilParity`** applies configurations through the host (`syncHost`); its outputs are unchanged.
* **Suites.** `engine_world.h` and `validation_tests` use `host.setConfig`, with expectation counts
  unchanged. `shadow_tests` gains four tests (17 tests, 82 expectations).
* **CTest** gains `shadow_runtime`. **CI** checks "C ABI 7". `tests/fixtures/engine-reference/README.md`
  documents `runtime-outputs.txt`.

## 4. Proof

| # | Requirement | Result |
|---|---|---|
| V1 | Every query equals the view after every call | `VigilShadow --primary` (golden trace, corpus, 1 000 generated sessions with marks edits, world changes, resets, configuration changes; every sweep slot for the first 200): 532 846 query checks, **0 differences**. Every session line folded from 1 603 258 Rust digests, each equal to the view's, and every line equal to the C++ engine's frozen `host-sessions.txt`. `--restart` (100 sessions; panics, restarts, stops; 109 797 query checks) and `--host-sensitivity`: 0 query differences. `shadow_tests` `the runtime's queries equal the view` (golden trace with host events: 599 comparisons, ≥ 601 checks) |
| V2 | The runtime produces the same outputs | `VigilShadow --runtime --count 1000` (CTest `shadow_runtime`): 8 fixed and 1 000 generated sessions, 531 338 frames, **28 514 796 outputs identical** to the pre-switch runtime on the view. That covers 849 chat alerts in 3 forms each, 107 517 briefing lines (70 386 naming players; the clock fired 1 320 times), 23 998 095 highlight styles under 5 settings (1 448 003 drawn), 2 656 690 hook triggers and 687 961 `/vigil` lookups (611 634 found). Each session's fold is frozen in `runtime-outputs.txt` and checked on every build |
| V3 | The declaration is unchanged | `shadow_tests` `the declaration comes from Rust`: the documents are equal, every warning predicate equals the declaration's on a value grid (including NaN and infinities), the parser round trip is exact, and 10 malformed documents are refused (one with a unit the table does not know). `vigil-ffi` `the_declaration_crosses_the_abi_exactly`. `ui_declarations`: 283 settings declared exactly as the frozen reference |
| V4 | The configuration is unchanged | The host's configuration digest after every push (every session of V1); `shadow_tests` `configuration changes reach the Rust engine`; `validation` `engines share nothing`; `engine_parity` |
| V5 | ABI 7 is safe | `vigil-ffi` `queries_through_the_abi_read_the_engine` (golden trace; marks set halfway; every record decoded and checked against the engine; the extras digest), `queries_refuse_what_they_must` (unknown kinds, null outputs, null handles, a poisoned engine). `shadow_tests` `query fallback and failures` (a poisoned engine answers none, then restarts with generation 1) |
| V6 | The fallback and the reference | `shadow_tests`: with the fallback on, the answers are the view's. A planted difference at frame 250 is reported once (counter, log line, report file), and the comparison stops while the runtime keeps reading Rust. A stopped engine answers none while the fallback still reads the stale view |
| V7 | The preview and the interface are unchanged | `page_parity`, `ui_workflows`, `ui_switch`, `toolkit_parity`, `ui_declarations` against the frozen references, the seeds now fixtures: all pass (fresh copy: `page_parity` 1 366 s, `toolkit_parity` 124 s, `ui_workflows`, `ui_switch`, `ui_declarations` 283 settings) |
| V8 | Nothing else changes | `engine_parity`, `services_mode`, `services_parity`, `test_parity`, `format_round_trips`, `format_fixtures`, `ui_fixtures`, the suites: all pass (fresh copy: `engine_parity` 623 s, with the corpus, 1 000 generated scenarios and 300 marks scripts identical; the corpus export byte-identical to the baseline build's; `shadow` 17 tests and 82 expectations; the C++ suites with their counts unchanged) |
| V9 | Binary | `Vigil.dll` 5 398 016 bytes (baseline 5 296 640, +101 376: ABI 7, the reference comparison, `vigil_runtime`); contains "C ABI 7"; static TLS 136 bytes and no TLS callbacks (as the baseline); 257 imports from 11 DLLs (as the baseline); `Vigil.exe --self-check`: 6/6 checks pass |
| V10 | Gates | A clean CI-configuration build of a fresh copy of the tree (one configure, `/W4 /WX`), with no warnings. **CTest 21/21**. `cargo fmt --check`, `cargo clippy --all-targets -D warnings` and `cargo test --release` (163 tests in 38 binaries) are clean. `validate_repo.py` `metadata`, `links`, `golden` and `engine-globals` pass. `unsafe` appears only in `vigil-ui::sys` and `vigil-ffi::abi` (and the ABI tests). CI's CTest step is serial and gains about 95 s (`shadow_runtime`). The first local CTest ran with `-j 4`, and there `page_parity` and `engine_parity` hit their time limits. That was contention: engine_parity's output was identical up to its last step, the same export runs in 177 s alone (baseline 156 s), and both instruments pass when run without the other long tests |
| V11 | Falsification | **15 of 15 planted faults caught** (§5) |

### 4.1 Cost

The comparison costs, per engine call, one state and one players query plus the same answers built
from the view (alerts only when new). The runtime itself reads the cached Rust answers, so no read is
paid twice. Per-frame host cost: `VigilShadow --host-bench --count 100`, best of 3, run alternately with the baseline's tool on the same machine. Compute only: average **41 µs** (baseline 36), p50 30.5 µs (26.8), p99 273–354 µs (275). With the data folder: average 81 µs (75), p99 1.15 ms (1.14), dominated by the file writes the baseline pays too. Within the budget (compute: average ≤ 250 µs, p99 ≤ 1 ms). The ≈ 5 µs per frame is the checked reference, and it goes with the view at the completion.

## 5. Falsification

Every fault was planted in a separate copy of the tree. The affected target was rebuilt, the instrument
run, and the file's exact bytes restored. A failed build would have counted as an invalid fault, not a
catch; none occurred. First, the **control** run: every instrument passed on the unfaulted copy.

| # | Planted fault | File | Instrument | Result |
|---|---|---|---|---|
| 1 | `QUERY_ALERTS` also answers the alert *at* the sequence (`>=`) | `vigil-ffi/src/handle.rs` | `VigilShadow --primary` | caught |
| 2 | `QUERY_PLAYERS` reports confirmed as watched | `handle.rs` | `--primary` | caught |
| 3 | `QUERY_PLAYERS` drops the local player | `handle.rs` | `--primary` | caught |
| 4 | `QUERY_STATE` reports another match start | `handle.rs` | `--primary` | caught |
| 5 | The briefing ranks nicked players before watched ones | `src/game/chat_language.cpp` | `--runtime` | caught |
| 6 | The highlight fill drops its clamp | `chat_language.cpp` | `--runtime` | caught |
| 7 | `/vigil <player>` compares names case-sensitively | `chat_language.cpp` | `--runtime` | caught |
| 8 | `schemaFromJson` drops the unit | `src/detection/config.cpp` | `shadow_tests` | caught |
| 9 | `vigil_rs_schema_warns` inverts one predicate | `vigil-ffi/src/abi.rs` | `vigil-ffi` `tests/abi.rs` | caught |
| 10 | The host stops pushing a changed configuration | `src/shadow/host.cpp` | `shadow_tests` | caught |
| 11 | A query bypasses the guard (no poison check, no catch) | `abi.rs` | `shadow_tests` | caught |
| 12 | The fallback still reads the Rust engine (players) | `host.cpp` | `shadow_tests` | caught |
| 13 | The extras digest omits the match count | `vigil-detection/src/digest.rs` | `--primary` | caught |
| 14 | The checked reference never compares | `host.cpp` | `shadow_tests` | caught |
| 15 | A chat alert carries watched for confirmed | `src/game/alerts.cpp` | `--runtime` | caught |

**15 of 15 caught.** `--primary` ran a quick configuration (20 generated sessions, 5 in every slot)
and `--runtime` ran CTest's (`shadow_runtime`: 1 000 generated sessions). Fault 15 shows how much the
count matters. A quick `--runtime` run of 40 sessions missed it, because the first alert for a player
who is watched but not confirmed (or confirmed but not watched) comes only after session 188. That is
why `shadow_runtime` runs all 1 000.

## 6. Classified differences

| # | Where | Before | After | Class |
|---|---|---|---|---|
| D1 | Engine **stopped** (two failures in one game start) | The highlight and `/vigil <player>` used the stopped engine's last state, which the view kept | No players: no highlight; `/vigil <name>` searches | Intended. The interface already showed no session in that state, and detection had stopped. Never seen in normal play (L22–L27) |
| D2 | A marks edit in the interface | The highlight followed it at the next host call (the view's update) | It follows from the next frame | Benign: one pump sooner |
| D3 | Engine **unavailable** (could not start) | The "records:" line could be written from the view's marks store | Not written: no engine answers the state | Benign: one log line, in a state where no engine runs and the Rust interface keeps its own marks store (P7C D5) |
| D4 | `VigilPreview` without `--fixed-clock` | The seed marks and profile were stamped with the run's day | Stamped 2023-11-14 (the fixtures) | Preview only. Reference mode is byte-identical |

There are no other differences: every instrument of §4 compares exactly (tolerance 0).

## 7. The P7D completion — the removal inventory

Do it after **L28 passes with no regression**. Every line is a deletion or a mechanical change. Line
counts are from this pass's tree.

> **Done** (L28 passed on 1.0-dev.29): [P7D_COMPLETION_PLAN.md](../P7D_COMPLETION_PLAN.md) audited this
> inventory (six additions, its §1) and [RUST_P7D_COMPLETION_REPORT.md](RUST_P7D_COMPLETION_REPORT.md)
> records the removal and its proof.

### 7.1 Deleted

| Item | Lines | Notes |
|---|---|---|
| `src/shadow/view.{h,cpp}` | 53 + 558 | The view and `EngineAccess` |
| `src/shadow/view_reference.{h,cpp}` | 20 + 68 | The reference answers |
| `src/shadow/dump.{h,cpp}` | 20 + 104 | The full-state dump of the C++ model (`RustEngine::dump` stays) |
| `src/shadow/digest.{h,cpp}` | 45 + 325 | Model digests. Move `configDigest` (the host's push check) into `host.cpp` first |
| `vigil_shadow_core` (CMake) | — | Its remaining sources move to `vigil_shadow`: `engine_queries.cpp` |
| `src/detection/engine.{h,cpp}`, `session.{h,cpp}`, `match.{h,cpp}`, `roster.{h,cpp}`, `evidence.{h,cpp}`, `combat.h`, `check.{h,cpp}`, `checks/*.cpp` (10) | 157+111, 156+60, 58+16, 23+35, 117+45, 38, 127+120, 597 | The model's state types and the C++ declaration (the Rust declaration is the only one since the switch) |
| `src/detection/snapshot.{h,cpp}` | 108 + 607 | The C++ profile capture and store. Nothing in `Vigil.dll` uses it since P7C-1 (the Rust interface's `SnapshotStore`). Its readers below go too |
| `src/detection/replay.{h,cpp}` | 42 + 113 | Outcomes from the C++ model. `replay-check --engine` (Rust, already in CI) is the twin |
| `tools/replay` (`VigilReplay`) | 133 | Retired in favour of `replay-check --engine`. Its CI step "Golden trace replays to its committed outcome" is deleted, because the next step (`replay-check … --strict --engine`) proves the same |
| `tools/shadow/runtime_reference.{h,cpp}` | 42 + 254 | V2 continues against `runtime-outputs.txt` alone |
| `tests/detection_tests.cpp`, `records_tests.cpp`, `validation_tests.cpp`, `engine_world.h`, `sim.h` | 937, 360, 492, 136, 185 | Retired against their records: `tests/test-parity.json` marks the three suites `"retired": true` (as `ui_logic` at P7C-1), with their last `--counts`. Their Rust twins exist and keep matching the records. Record the counts **before** deleting |
| `EngineHost`: `view_`, `engine()`, `syncView`, `rustDigests`, `viewMismatch`, `viewMarksDigest`, the full-update repair, `checkQueries`, `queryDifference`, `setViewQueries` and `viewQueries_`, `tamperView`, `tamperReference`, `pushMarks` and `stop()`'s view marks store | in `host.{h,cpp}` | The queries read Rust only. `HostStatus` drops `viewUpdates/viewBytes/viewChecks/viewSlots/viewRepairs/lastRepair`, `queryChecks/queryDifferences/firstQueryDifference`, `viewQueries`, `declaration`. **No replacement for the marks store**: since P7C (D5) the Rust interface keeps its own marks store and writes the file when no engine runs, so nothing in the DLL edits the view's marks |
| `diagnostics.viewQueries` | `runtime.*` | No longer registered (a `config.json` that holds it keeps it, unused) |
| `SettingsSync::sync(Engine&, registry)` | `config_binding.*` | The schema overload stays |
| `shadow_tests`: `a broken view is repaired`, `the runtime's queries equal the view`, `a query difference is reported`, the fallback half of `query fallback and failures`, the view checks inside the remaining tests | `shadow_tests.cpp` | The host tests that do not read the view stay: restart, stop, unavailable, files, ABI, refusals, panic, configuration, the declaration |

### 7.2 Kept, and changed mechanically

| Item | Change |
|---|---|
| `src/detection/config.*`, `config_binding.*`, `types.h`, `trace.*` | Kept: the configuration document and `schemaFromJson`, the registry binding, the frame types the sampler fills, the trace writer |
| `src/detection/marks.{h,cpp}` (120 + 348) | Kept: the marks document that `RustEngine::setUserMarks` sends and `VigilShadow` edits, and `epochNowMs` (the runtime's `startedEpochMs`, the preview's `--fixed-clock`) |
| `src/shadow/rust_engine.h` | Include `detection/marks.h`, `config.h`, `types.h` instead of `engine.h` |
| `src/shadow/host.h` | Drops `detection/engine.h` and `view_reference.h`. The runtime's last transitive include of the model goes with it |
| `tools/shadow` (`VigilShadow`) | `SessionTrace` keeps only its Rust half (`read()` without the view argument). `finalDump` = `rust().dump()`. Marks edits use a `detection::Marks` the tool owns (loaded from the session's marks file), pushed with `rust().setUserMarks` before the next frame, as the host's `pushMarks` did. The view's marks digest becomes the Rust marks digest. `--host-sensitivity`'s view-tamper cases (repaired, stopped) go with the repair; the Rust-only fault cases and the reference stay |
| `tools/parity` (`VigilParity`) | The host path dumps `host.rust().dump()` instead of the view; the registry comes from `host.schema()`; `registerEngine(view)` and the model probe go. Its `sinks` line's `profiles` and `prior` fields read the model (C++ `captureSnapshot`): VigilParity stops writing those two fields, and `engine_parity.py` compares them from `vigil-parity`'s line (the Rust twin, which already writes the same full line) against the frozen reference. The host-observable fields (journal, history, log, marks) stay compared for both |
| `tools/formats` (`VigilFormats`, 754 lines) | The generators that need the model (catalog, schema, profiles, outcomes) and their round trips go; those fixtures are frozen and the Rust tests keep reading them. `check` keeps the trace, marks and configuration round trips (C++ code that stays). `format_round_trips` drops the profile and outcome legs |
| `tests/shadow_tests.cpp`, `tests/test-parity.json`, `tools/ci/test_parity.py` | As above. `test_parity.py` already handles retired suites (P7C-1) |
| CMake | Drop `vigil_shadow_core`, `VigilReplay`, `detection_tests`, `records_tests`, `validation_tests` and the model sources from `vigil_detection`. `tools/ci/validate_repo.py` follows (`engine-globals` named the model files) |
| Docs | ARCHITECTURE (the layer table, §1, §2, the file table), VALIDATION (§2, §4.1, §10, §12), TECH_DEBT (the P7D switch items resolved), LIVE_VALIDATION (L29: the release with the completion), RUST_PLAN (P7D ✅, P7 ✅) |

### 7.3 The exit of the completion

Every remaining instrument is green against its frozen reference: `host-sessions.txt`, `runtime-outputs.txt`,
the engine reference through `vigil-parity`, the services reference, and the interface references.
The declaration is still proven (the Rust document against the registry dump in the corpus reference,
and `ui_declarations`). The retired suites match their records. The full gate and a falsification of
the remaining instruments pass. Then **P7 is complete**.

## 8. Live validation (L28)

LIVE_VALIDATION.md §2, §3, §4 and §6.8 hold the item, its steps and its checklist lines. In short:
play as usual for the whole release, with chat alerts (hover, both click modes, the marks shapes), the
briefing in chat, the highlight (threshold, confirmed on and off, exempt never, markers),
`/vigil <name>` in and out of the game, and `/vigil reset` plus a world change with no alert repeated.
At every game close `runtime.log` must read "runtime queries: N checks, no differences". Use the
fallback once.

## 9. What remains

| Item | Why it is not done in this pass | When |
|---|---|---|
| L28 | Live-only. The user runs it on the release that carries this switch | The next release |
| The P7D completion (§7) | RUST_PLAN §11.4: the view is the switch release's checked reference and fallback | Right after L28 passes: the deletions of §7, then the gate |

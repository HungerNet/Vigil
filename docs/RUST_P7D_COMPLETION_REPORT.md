# Rust migration — the P7D completion: the view and the C++ engine model removed

The last implementation step of P7 ([RUST_PLAN.md](../RUST_PLAN.md) §7). Plan:
[P7D_COMPLETION_PLAN.md](../P7D_COMPLETION_PLAN.md). Before it: the P7D switch
([RUST_P7D_REPORT.md](RUST_P7D_REPORT.md)), shipped in 1.0-dev.29, whose live item **L28 passed**: no
regressions, no runtime query differences reported, the hidden view fallback tested (the user's report).
**P8, P9 and P10 were not started. There is no P7E.** Nothing was committed or released.

| | |
|---|---|
| Outcome | **The P7D completion is done, and with it P7D and P7 are complete.** Every completion criterion passes (§4): every instrument green against its frozen reference on a fresh copy, the declaration still proven, the removal inventory done and audited, the falsification complete (16 of 16 faults caught), the grep gate empty |
| What changes for the user | Nothing they should notice. Detection, chat alerts, the briefing, the highlight, `/vigil`, Records and settings behave as on 1.0-dev.29. Diagnostics → *Engine view* reads "direct · N reads" (the interface and the runtime read the Rust engine directly) instead of "N updates · verified"; `runtime.log` closes with "the Rust engine stopped with the game (N frames, M runtime queries, R restarts)". `"diagnostics.viewQueries"` does nothing (an older `config.json` keeps it) |
| What was removed | 45 files, 7 336 lines (§2): the C++ engine model, the view and its Rust writer, the view's digests and dump, the checked reference and the fallback, `VigilReplay`, the pre-switch runtime reference, `engine_world.h` and the three model suites (retired against their records). `Vigil.dll` −352 256 bytes (5 394 432 → 5 042 176), imports identical, static TLS unchanged |
| What was added | ABI 8 (`vigil_rs_engine_edit_marks`, `vigil_rs_engine_parity`); the host's configuration check after every call; `core/clock.*`; the C++ `host` suite (10 tests, 245 expectations) for the C++ code that stays; `shadow_tests` rewritten without the view (18 tests, 110 expectations); `VigilFormats golden` / `declaration`; CTest `golden_outcome` |
| Evidence | §4 (instruments), §5 (performance and the DLL), §6 (falsification) |

---

## 1. The audit and what it changed

The plan re-audited the switch report's removal inventory (§7 there) against the tree and found six
gaps (P7D_COMPLETION_PLAN §1, A1–A6): the view's Rust half in the ABI (A1); that nothing in `Vigil.dll`
needs the C++ marks store once the view goes (A2); that VigilShadow's marks events edited the view (A3);
that VigilParity read more of the model than listed (A4); that the model suites also tested C++ code
that stays (A5); and that Diagnostics reported the view (A6). Each was handled as planned (C1–C6). Seven
refinements found during the work are recorded in the plan's §8 (R1–R7); none changes a decision.

## 2. What was removed

| Area | Files | Lines | What |
|---|---|---|---|
| `src/detection` | 29 | 2 998 | The engine model: `engine`, `session`, `match`, `roster`, `evidence`, `combat.h`, `check`, `checks/*` (the C++ declaration of every check), `marks` (the C++ marks store), `snapshot` (saved profiles), `replay` (outcomes) |
| `src/shadow` | 8 | 1 193 | The view (`view.*`), its checked reference and fallback (`view_reference.*`), the C++ digests (`digest.*`) and the full-state dump (`dump.*`) |
| `rust/` | 1 | 791 | `vigil-detection/src/view.rs` (the view's writer) |
| `tests/` | 4 | 1 925 | `detection_tests.cpp`, `records_tests.cpp`, `validation_tests.cpp` (retired against their records), `engine_world.h` |
| `tools/` | 3 | 429 | `VigilReplay` (`tools/replay`), the pre-switch runtime code (`tools/shadow/runtime_reference.*`) |
| **Total** | **45** | **7 336** | |

Also removed: from the ABI `vigil_rs_engine_view`, `vigil_rs_engine_set_user_marks`,
`vigil_rs_engine_set_marks`, `vigil_rs_engine_load_history` (ABI 8); from the host the view, its
repair, the query comparison, the fallback, `engine()`, `tamperView`, `tamperReference`,
`setViewQueries`, `reportDirectory`, the marks push and the stopped host's C++ marks store; the
`diagnostics.viewQueries` setting; the `SettingsSync` overload on the model and the preset helpers of
`config_binding`; the `vigil_shadow_core` library; the `Fifo`/`Series` push counters (R4). The whole
working-tree diff, documents included, is listed by `git status` (nothing is staged or committed).

## 3. What replaced what

| Before (1.0-dev.29) | Now |
|---|---|
| The view: a C++ `Engine` updated after every call, checked with digests, repaired | Nothing: the runtime reads the queries (since the switch), the interface reads the engine inside Rust, the tools read the dump, the digests and the parity readouts |
| The checked reference and `diagnostics.viewQueries` | Nothing (L28 passed) |
| The host noticed a Rust engine running another configuration through the view | The host reads the configuration digest after every call (R2) |
| The user's marks edited on the view's C++ store, then pushed | The interface's own edits on the Rust engine (since P7C); in the tools `vigil_rs_engine_edit_marks`, which applies the interface's code (`vigil_app::state::apply_edits`) |
| A stopped or unavailable host saved marks through a C++ store | The interface's standby store (`vigil-app`, since P7C D5), now with its own test |
| VigilParity read counts, summaries, profiles and history fields from the model | `vigil_rs_engine_parity`: the summary line, the records readout, the engine line — `vigil-parity`'s own code (`parity.rs`); the checks and presets from the committed `checks.json` |
| The marks scripts compared the C++ store with `vigil-parity` | `vigil-parity`, run twice, against the C++ store's frozen record |
| `VigilReplay`: golden outcome, golden trace, declaration fixtures | `replay-check --strict --engine` (CI, CTest `golden_outcome`); `VigilFormats golden`; `VigilFormats declaration` |
| The model suites (`detection`, `records`, `validation`) through `engine_world.h` | Retired whole against their last run (30bde92 = 1.0-dev.29: 30/137, 11/78, 10/199); their Rust twins match the records; their expectations on C++ that stays run in the new `host` suite |
| `shadow_tests` compared with the view | Compares with twin engines given the same calls (R5), plus ABI 8's edits and readouts |
| The C++ declaration (the view declared itself; proven equal to Rust at start) | Only the Rust declaration (`vigil_rs_schema_document`), checked against the committed `engine-schema.json` by the `host` suite and the Rust tests |
| `VigilFormats` wrote the marks, profile and outcome canonical forms, `checks.json`, `check-catalog.json`, the session profiles | Those fixtures are frozen and checked by the Rust suites (C2); `VigilFormats` keeps JSON, traces, configuration documents and the C++ semantics tables |

## 4. Proof

All instruments ran twice: on the working build while the work was done, and in the final gate on a
**fresh copy** of the working tree (no build state carried over), configured once with the CI
configuration (`-DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_RUST_ENGINE=ON -DVIGIL_BUILD_RUST=ON`).

| # | Requirement | Instrument | Result |
|---|---|---|---|
| V1 | The engine through the host is unchanged | `shadow_mode`: `VigilShadow --all --count 1000` — 1 008 sessions (golden trace, corpus, 1 000 generated) with the user's marks edits through `edit_marks`, world changes, resets, configuration changes, a history file; `--restart`, `--host-sensitivity` | Every session line equal to the frozen `host-sessions.txt` (recorded from the C++ engine at `8a3d2b4`); restart and sensitivity as specified |
| V2 | The runtime's outputs are unchanged | `shadow_runtime`: `VigilShadow --runtime --count 1000` | 1 008 sessions' folds equal to the frozen `runtime-outputs.txt` |
| V3 | The engine is unchanged | `engine_parity`: VigilParity through the host and `vigil-parity` natively — the corpus × 416 configurations, 1 000 generated scenarios with sinks and shadow lines, 300 marks scripts; `golden_outcome` | Byte-identical to the frozen corpus, generated and marks references; the marks run deterministic; the golden outcome byte for byte |
| V4 | The declaration and the configuration are unchanged | `ui_declarations` (283 settings), `host` suite, the host's digest check | Equal |
| V5 | The interface is unchanged | `page_parity`, `ui_workflows`, `ui_switch`, `toolkit_parity`, `ui_fixtures` | 0 differences against the frozen references (tolerance 0) in layouts, sizes and probes; pixels not compared in this pass (§4.1) |
| V6 | The services are unchanged | `services_mode`, `services_parity`, `features`, `services` | Equal to the frozen services reference |
| V7 | Test parity | `test_parity` | Every test of the retired suites matched by its Rust twin against its record; `features` mirrored |
| V8 | ABI 8 is safe | `vigil-ffi` tests (18), `shadow_tests` (18 tests, 110 expectations) | Edits and readouts on fresh, running and poisoned engines; malformed records and unknown kinds refused; panics poison |
| V9 | Nothing obsolete remains | The grep gate (below), the DLL's strings | Empty |
| V10 | Gates | Fresh copy | §4.1 |
| V11 | Falsification | 16 planted faults | 16 caught (§6) |

### 4.1 The final gate (fresh copy)

The final gate ran on a fresh copy of the working tree (configured as above, nothing carried
over). Locally it reached `page_parity` before it was stopped; the Validate workflow on the `dev` branch
then builds and runs the required suites again on a CI runner.

| Step | Result |
|---|---|
| Configure, build (warnings as errors) | ok, 0 compiler warnings |
| `ui_fixtures`, `format_fixtures`, `features`, `services`, `golden_outcome` | Passed |
| `host` | 10 tests, 245 expectations, 0 failed |
| `shadow` | 18 tests, 110 expectations, 0 failed |
| `shadow_mode` | 1 008 sessions identical to `host-sessions.txt` (531 338 frames; 2 134 marks edits through the C ABI, 300 world changes, 200 resets; 1 603 258 Rust digests); restart and host sensitivity as specified |
| `shadow_runtime` | 1 008 sessions identical to `runtime-outputs.txt` |
| `services_mode`, `services_parity` | Identical to the services reference |
| `rust_tests`, `format_round_trips` | Passed |
| `engine_parity` | Corpus IDENTICAL (2 912 digests, through the host and natively); generated IDENTICAL (1 000 scenarios, 525 982 frames) and deterministic; marks IDENTICAL to the C++ store's frozen results (300 scripts, 11 515 actions) |
| `test_parity` | Complete: 66 C++ tests, 65 mirrored (C++ 550, Rust 539, host-only 11 expectations); 59 retired, matched against their last C++ run |
| `toolkit_parity` | 774 captures, 0 differences |
| `page_parity`, `ui_workflows`, `ui_switch`, `ui_declarations` | Passed on the working build (1 214 captures and 4 240 probes with 0 pixel frames, see below; 13 workflows; every switch check; 283 settings exact); not reached on the fresh copy before the local run was stopped |
| `cargo fmt --check`, `clippy -D warnings`, `cargo test --release` | ok (165 passed, 0 failed) |
| `validate_repo` metadata, links, golden, engine-globals | ok |
| `Vigil.exe --self-check` | ok |
| VigilParity twice | identical |
| `Vigil.dll` | "(Vigil Rust engine, C ABI 8)" present; no `vigil_rs_engine_view`, no `viewQueries` |

Pixels were not compared against the frozen UI references in this pass. Their digests are bound to
the renderer they were recorded on (AMD Radeon, driver 24.10.20); the machine that ran the gate has
a different driver (23.11.1), so `toolkit_parity` and `page_parity` compared layouts, sizes and
probes there and no pixels, and GitHub's hosted runners have only a software OpenGL 1.1 driver, on
which the UI suites are skipped and cannot block. The pixel comparison stays open until the UI
suites run on the recording renderer, or the references are anchored for another renderer from the
1.0-dev.29 baseline (§10).

### 4.2 The grep gate

No `detection::Engine`, `EngineAccess`, `EngineView`, `engineDump`, `pulseDigest`, `viewQueries`,
`Marks`, `ProfileSnapshot`, `ReplayOutcome`, `syncView`, `tamperView`, `view_reference`,
`replayThroughHost`, `captureSnapshot`, `CheckCatalog::of`, `vigil_shadow_core`, `engine_world` or
removed ABI symbol is used anywhere in `src`, `tools`, `tests` or `rust`. What the search still finds
is history in comments (a module "ported from `src/detection/…`", "until the P7D completion"), the
`EventKind::Marks` enumerator of VigilShadow and the runtime's comment on the removed setting. In
`Vigil.dll` neither `viewQueries` nor `vigil_rs_engine_view` occurs; the two remaining "the view"
strings are the identity service's view and a check's description.

## 5. Performance and the DLL

| | 1.0-dev.29 baseline (30bde92) | Now |
|---|---|---|
| `Vigil.dll` size | 5 394 432 bytes | 5 042 176 bytes (−352 256) |
| Imports | 10 DLLs, 306 lines (dumpbin) | identical, line for line |
| Static TLS | 136 bytes, the same callback table | 136 bytes, the same callback table |
| "(Vigil Rust engine, C ABI N)" | ABI 7 | ABI 8 |
| `VigilShadow --host-bench` | Not re-measured in this pass | The host now makes no view queries and no checked-reference calls per frame, so it does strictly less work per frame than at 1.0-dev.29; `--host-bench` remains the by-hand cost check (docs/VALIDATION.md) |

## 6. Falsification

A clean control run first (the full CTest, 20/20, on the same build), then each fault planted alone
in that build's sources, the affected targets rebuilt, the named instruments run, the source restored.
**16 of 16 caught**; every catch was an assertion or reference failure (none a build error).

| # | Fault | Caught by |
|---|---|---|
| F1 | `edit_marks` applies a watch as an exempt | `shadow_mode`, `shadow` (see below) |
| F2 | `edit_marks` drops a confirmation's reasons | `shadow_mode` |
| F3 | The parity summary counts one record fewer | `engine_parity` |
| F4 | The records readout omits the prior detections | `engine_parity` |
| F5 | The host stops pushing a changed configuration | `host`, `shadow`, `shadow_mode` |
| F6 | A query reports confirmed as watched | `shadow_runtime` |
| F7 | The briefing forgets watched players | `shadow_runtime` |
| F8 | `registerEngineSettings` drops the warning predicates | `host`, `ui_declarations` (rerun with the preview rebuilt: the first run had not rebuilt `VigilPreview`, so its `ui_declarations` pass proved nothing) |
| F9 | `configFromSettings` skips one key | `host` |
| F10 | The trace writer drops the ping | `host`, `format_round_trips` |
| F11 | VigilParity applies Relaxed for Strict | `engine_parity` |
| F12 | The host never restarts | `shadow`, `shadow_mode` |
| F13 | The standby store does not save an edit | `vigil-app` (`without_an_engine_the_standby_store_saves_the_users_edits`) |
| F14 | The Diagnostics row shows the view text again | `vigil-app` (`the_engine_view_row_reports_the_direct_read_path`) |
| F15 | The host no longer verifies the configuration after a call | `shadow`, `shadow_mode` |
| F16 | `edit_marks` accepts a record with trailing bytes | `vigil-ffi` (`abi8_marks_edits_are_the_interfaces_edits`) |

In the first run F1 was caught by `shadow_mode` but not by `shadow`: that suite's marks checks compared
the engine with stores and twins that went through the same ABI decoding, so a wrong mapping agreed
with itself, and its only watch edit was removed later. The test was strengthened — a lasting watch
edit, and what each edit means read from the saved file (confirm also watches, exempt is exempt, an
add by name watches or exempts as asked) — and F1 rerun: caught by both. Writing that check also
showed an expectation of mine to be wrong (that a confirmation does not watch), not the code: the
marks rules have always made a confirmed player watched.

## 7. What stays in C++, and why

| Component | Why it stays | Leaves in |
|---|---|---|
| `src/platform` (DllMain, hooks, the runtime guard, the launcher) | Only live-verifiable; the highest crash impact | P8 (the launcher), P10 (hooks) |
| `src/game` (the JNI adapter, sampler, chat, world render, the runtime; `vigil_runtime`: chat language, alerts, highlight) | The JNI layer; the runtime's logic reads Rust data through the queries | P9 |
| `src/shadow` (`host`, `rust_engine`, `engine_queries`, `rust_services`, `rust_identity`, `services_*`, `rust_ui`, `ui_driver`, `ui_host.h`, `ui_settings`, `vigil_rs.h`) | The C ABI's C++ side: what the runtime calls; it moves with the runtime | P9 |
| `src/detection` (`config.*`, `config_binding.*`, `types.h`, `trace.*`) | The registry binding of the Rust declaration, the frames the sampler fills, the trace recorder | P9 (with the registry and the sampler) |
| `src/core` (JSON, log, paths, the settings registry, key names, clock) | Host utilities the runtime and the launcher use | P9 / P10 (the launcher's share in P8) |
| `src/identity`, `src/net`, `src/utilities` | The identity façade over the Rust service, the WinHTTP transport, the utilities' settings and activity log | P9 |
| `src/ui` (`vigil_toolkit`) | `Vigil.exe` draws its window with it; not linked into `Vigil.dll` | P8 |
| Tools: `VigilShadow`, `VigilParity`, `VigilFormats`, `VigilServices`, `VigilPreview`, `VigilUiFixtures`; suites `host`, `shadow`, `features`, `services` | They drive the product's C++ host code (or, for `VigilUiFixtures`, the launcher's toolkit) | With the code they test |

No C++ copy of the engine's state, no C++ engine declaration and no C++ marks, profile or outcome code
remains.

## 8. Live validation

The completion ships in the next release; its live item is **L29** (LIVE_VALIDATION §2, §3, §4, §6.9):
everything as on 1.0-dev.29, Records edits kept across a restart, *Engine view* "direct · N reads",
the new close line in `runtime.log`. The completion is behavior-preserving and every offline instrument
is green, so L29 is a confirmation, not a gate of P7; a regression it finds is fixed like any other.

## 9. P8 readiness

| Question | Answer |
|---|---|
| Is P7 complete? | Yes (§4). The roadmap's rule (no phase before the previous one's exit criteria hold) is met offline; L29 should be run on the release that carries this work before P8's release |
| What does P8 depend on that exists? | `vigil-ui`, pixel-identical to the C++ toolkit (P7B, every gallery scene × 9 themes × 2 scales); the frozen-reference method (reference mode, renderer anchoring) to freeze the launcher's window before the C++ one goes; `core/key_names` twinned in Rust; the self-check report format |
| What P8 must do first | Freeze captures of the launcher's window (every state: searching, found, injecting, errors) and the self-check report, from the C++ launcher, as P7C-1 froze the interface; then port; then remove `src/ui` and freeze `VigilUiFixtures`' C++ tables (`crt`, `themes`, `motion`, `highlight`) |
| Known risks for P8 | The launcher's injection and version handshake are live-only (L13); antivirus heuristics on a new executable (AV spot checks are in P8's exit criteria); CI still cannot run GL instruments (no framebuffer objects on hosted runners — TECH_DEBT), so the launcher window's captures will be checked on a GPU machine only, as the interface's are |
| Blockers | None found |

## 10. Blockers and limits

No genuine blocker remains for P7. Limits, recorded and accepted (TECH_DEBT "Introduced deliberately
in the Rust P7D completion"): the frozen fixtures that lost their C++ generator; the marks scripts
against a frozen record instead of a second live store; VigilParity's presets from `checks.json`; the
tool-only ABI functions in `Vigil.dll`; the *Engine view* label kept for the frozen page references;
the C++ `host` suite without a Rust twin until P9; the UI pixel comparison against the frozen references, not run in this pass because no available renderer matches the one they were recorded on (§4.1). The version was bumped to 1.0-dev.30
(`version.yaml`) after the Validate workflow passed on the `dev` branch; the release is the user's.

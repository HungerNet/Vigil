# Rust migration — the P7A completion: the C++ services removed

The last step of subphase P7A of [RUST_PLAN.md](../RUST_PLAN.md) §7. Plan:
[P7A_COMPLETION_PLAN.md](../P7A_COMPLETION_PLAN.md). The switch: [RUST_P7A_REPORT.md](RUST_P7A_REPORT.md).
**P7B is planned ([P7B_PLAN.md](../P7B_PLAN.md)); P7C and P8 were not started.**

| | |
|---|---|
| Status | ✅ **P7A is complete** — with one recorded exception: its live criterion (L24, "no regression for one release") **was not reported**; the completion proceeded on the user's explicit instruction, and the next release runs L25, which carries L24's checks (§1.2). Every offline criterion holds |
| What changed for the user | Nothing they see, send or keep: the utilities, lookups and announcements are the Rust services' — as since 1.0-dev.23 — with the same results (proven on whole sessions against the C++ services' recorded results, §4). Status → Diagnostics *Services* reads "Rust · N events · verified" (was "Rust · N events · no differences"). A Rust failure now restarts fresh Rust services (once per game start), then stops them — there is no C++ implementation to take over. The hidden settings `diagnostics.servicesShadow` and `diagnostics.cppServices` are gone (kept in `config.json` if present, doing nothing). **One defect of the switch release is fixed**: with the standby switched off, the Party Queue Detector never ran (§5, C2) |
| What was removed | The C++ utilities (`AutoWho`, `PartyChatDetector`, `QueuePartyDetector`, the trigger/parse/mode/Quick Buy functions, the text helpers) and the C++ identity service (worker, jobs, transport calls, parsers with `std::regex`, textures and base64 decoding, the nick pool in C++, the tap, the replay mode); the standby, the take-over and the difference report; the fallback mode; the P6 shadow (`services_shadow.*`); `VigilServices --generate/--switch/--switch-bench`, CTest `services_switch` and `services_shadow`; ≈ 3 700 lines |
| What was added | The frozen reference (`tests/fixtures/services-reference`, 1.5 MB) and its recorder (`tools/ci/services_reference.py`); the utility **clients** and the script queries `aw.state`/`qp.state`; the driver with one implementation (restart, stop); `VigilServices --reference`, `--replay`; `services_tests` (14 tests); the `features` suite on the product path |
| Evidence | §4: 1 000 utility sessions (696 350 calls) and 500 quiescent identity sessions (31 367 lines) regenerated as `Vigil.dll` runs the services reproduce the C++ services' frozen results; the frozen full sessions replay byte for byte natively and through the ABI, every request included; features 7/52 unchanged; 9 faults injected, each caught; the final gate in §4.1 |

---

## 1. Audit

### 1.1 The switch, re-verified on the committed tree

A clean build of `HEAD` (`31e2d00` = 1.0-dev.23; the switch `666e37a`), one configure, CI configuration:

| Check | Result |
|---|---|
| CTest | **16/16** (1 375 s; `engine_parity` 870 s, `shadow_mode` 142 s, `services_switch` 102 s, `services_parity` 95 s, `services_mode` 91 s) |
| `VigilServices --switch --count 1000` | 500 quiescent sessions also run C++-driven: **31 367 lines identical** (the P7A report's number); 696 350 utility calls answered by Rust; 61 378 identity sections, every view checked; 757 728 results compared with the C++ standby; **0 differences**, 0 stuck workers |
| `VigilServices --generate --count 1000` | 797 635 events, 1 612 requests (888 Mojang, 724 Bordic): the C++ services and the Rust services through the ABI agree on every one |
| The DLL | 4 981 248 bytes (= the P7A report's), "C ABI 4", static TLS 136 bytes, no TLS callback, 306 imported functions |

The free-running identity sessions differ by a few sections from run to run (61 374 in the P7A
report): they race by design; the quiescent ones are deterministic and reproduced exactly.

### 1.2 The live evidence

| Item | Finding |
|---|---|
| The switch release | `666e37a` committed, `version.yaml` 1.0-dev.23 with `run: true`: **the switch shipped in 1.0-dev.23** (RUST_PLAN §11.4 holds: the removal ships in a later release) |
| L24 | **Not reported**: no checklist block, no difference report, no regression report |
| The user's instruction | "Proceed directly with P7A completion … remove the C++ services implementation, standby machinery, fallback mode, and remaining P6 shadow infrastructure" |

The live criterion is recorded as **not met by evidence; waived by the user's decision**
(LIVE_VALIDATION §2: L24 "not reported; superseded by L25"). The risk this accepts: a regression of
the switch that only live play shows would now surface in a release with no C++ implementation to
fall back to. Mitigations: every offline instrument compares with the C++ services' recorded results;
L25 carries all of L24's checks; and the one defect the audit found (C2) is fixed.

### 1.3 Findings

| # | Finding | Action |
|---|---|---|
| C1 | L24 not reported | Recorded (§1.2) |
| **C2** | **A defect of the switch release**: with the hidden standby switch off (`"diagnostics.servicesShadow": false`) the Party Queue Detector never ran — `UtilitiesRuntime::update` reads `active()` and `maxPartySize()`, which the mirrors answered from the C++ object, never called with the standby off (P7A's V6 asserted exactly that the object stays untouched). The default (standby on) was never affected | **Fixed**: the clients read the getters from the Rust state (the script queries `aw.state`, `qp.state`); regression test "the clients read the Rust state" (falsified: F94) |
| C3 | The C++ services were used by the preview, the `features` suite, the fixture writer, the generator and the UI (`uuidVersion`) | Each moved to the product path (§2); `uuidVersion`/`normalizeUuid` stay as UI helpers until P7C, checked against the frozen fixture |
| C4 | The full generated streams are 65 MB (13 MB compressed) | The reference holds a digest line per session and 100 + 50 sessions in full (§3) |
| C5 | `act.*` events carry the wall clock | Left out of the frozen digests; `Activity` (C++ until P7C) is compared with its Rust twin on every session, and the frozen full sessions replay them exactly |
| C6 | After shutting down, the driver's final `stop()` reached the harness's listener (a second `id.stop` line in every identity session) | Found by the reference on the first run (500 differences, all `id.stop`); the driver ignores sections once retired, as the P7A driver did (§6, P7AC-1) |

## 2. What was done

| Area | Change |
|---|---|
| `src/utilities` | Settings, `Activity`, `LiveState`, `kindName` and the result types only |
| `src/identity` | The **façade** only: changing calls to the driver (nothing without one), reads of the view; settings, `Config`/`currentConfig`, `lookupName`, `uuidVersion`/`normalizeUuid`. `nick_skins.inc` stays (the Rust crate includes it) |
| `src/shadow` | `services_script.*`: the **clients** (`AutoWhoClient`, `PartyChatClient`, `QueueClient`, `maxPartySizeFromMode`, `isQuickBuyMenu`) over `ServicesCaller`, the view decoder, masking. `services_driver.*`: one implementation — Running, Restarted, Stopped, Unavailable; a failure seen on an old generation is ignored; the old identity handle freed without waiting. `services_access.h`/`services_digest.cpp`: the façade's view and digests, a private façade for tests, the activity log's digest. `services_shadow.*` deleted |
| DLL | `Runtime`: the two settings no longer registered; the driver starts with the C++ transport, settings and log; Diagnostics *Services* and the report's `[Rust services]` |
| Preview | Its identity screens are driven by the Rust services (the same demo states) |
| Rust | `vigil-services`: `aw.state`, `qp.state` (`tests/queries.rs`); comments. No ABI change |
| Harness, tests | `tests/services_generator.h` on the product path; `features` through the driver (names and 52 expectations unchanged; four tests now `stand-in` in the parity matrix with the reason); `services_tests` (14 tests, 67 expectations); `VigilServices --reference`, `--replay`, `--fixtures`, `--bench`; `services_parity.py` against the frozen sessions; `services_reference.py` (`freeze`, `diff`) |
| Build, CI | `vigil_services_driver` (was `vigil_services_shadow`); `feature_tests` needs the driver (`VIGIL_RUST_ENGINE`); CTest `services`, `services_mode` with the reference, `services_parity`; the CI services steps |
| Docs | This report and the plan; RUST_PLAN (status, §6.3, §7 P7A ✅, §8, §10.9), ARCHITECTURE, VALIDATION (§1, §2, §6, §13), LIVE_VALIDATION (L24, L25, §6.4, §6.5, checklist), TECH_DEBT, README, rust/README, both fixture READMEs |

## 3. The frozen reference

Recorded from the baseline build by `services_reference.py freeze`: `sessions-1000-20261130.txt` (1 000
`u` lines: 696 350 utility lines; 500 `i` lines: 31 367 identity lines), the first 100 generated
sessions in full (events, C++ results, requests) and the first 50 quiescent identity sessions in full
— 1 459 208 bytes. Every quiescent identity line comes from the baseline's `--switch` run in which the
C++-driven and Rust-driven runs were identical line for line; every utility line from `--generate`,
in which the Rust services through the ABI equalled the C++ results on every event.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | The C++ services are gone | ✅ §4.2 |
| V2 | Frozen events replay to the C++ results | ✅ `services_parity.py`: 100 generated sessions (78 397 events, free-running interleavings included) and 50 identity sessions (3 038 events) **identical natively and through the ABI**; 161 requests identical in order and bytes (76 Mojang, 85 Bordic); the full files agree with the digest lines |
| V3 | The product path reproduces the C++ services | ✅ `VigilServices --reference --count 1000`: **696 350 utility calls** through the clients and the driver and **500 quiescent identity sessions (31 367 lines)** through the façade and the threaded service = the frozen digests; 500 free-running sessions replay to their results; **61 378 sections, 61 378 views checked**; 1 554 requests = the sections' URLs; the activity log (37 621 calls) = its Rust twin; 0 restarts, 0 differences |
| V4 | The C++ suites | ✅ `features` 7 tests / **52 expectations** (the pre-removal count), through the driver; `test_parity.py` complete |
| V5 | Clients | ✅ `services_tests`: every call answered by Rust; the queue detector and Auto Who read the Rust state with no C++ object (C2); idle answers without services |
| V6 | Failures | ✅ a panic in a utility call, a worker panic, a broken view, an unreadable result: one restart each, fresh services that answer; a second failure stops; a restart during a request: the abandoned request reaches nothing (sent once) |
| V7 | Queries | ✅ `queries.rs` 3/3 |
| V8 | A10 | ✅ the hostile line through the driver: no exception, no counter |
| V9 | Diagnostics and settings | ✅ status mapping; the two keys are no longer registered (unknown keys are kept, VALIDATION §5) |
| V10 | User experience | ✅ preview, every page, baseline vs this pass with a two-run noise mask: differences only in clock-driven regions (the rail's pulse dot, log timestamps, the arena's animated figures); the Diagnostics card's Services row reads "in game only" in the preview, as before |
| V11 | Gates | §4.1 |
| V12 | Engine untouched | §4.1 (`engine_parity`, `shadow_mode`, `shadow`, `VigilParity`, golden) |
| V13 | Falsification | §5 |

### 4.1 Build and gates

**Final run**: a fresh copy of the working tree, one configure, NMake Release, `/W4 /WX`, DLL + launcher +
preview, `-DVIGIL_BUILD_RUST=ON`.

| Check | Result |
|---|---|
| Build | ✅ no warning, no error (205 s) |
| CTest | ✅ **15/15** in 1 295 s — `engine_parity` 975 s, `shadow_mode` 154 s, `services_mode` 91 s (new: the reference), `rust_tests` 39 s, `services_parity` 2 s (now against the frozen sessions), `features`, `services` (new). Removed: `services_shadow`, `services_switch` |
| Suites | detection 30 / 137, features 7 / 52, records 11 / 78, validation 10 / 199, ui_logic 5 / 60, shadow 13 / 62 — unchanged; **services 14 / 67** (was `services_shadow` 19 / 88) |
| Cost | `VigilServices --bench` (10 000 pumps, best of 3): **15.2 µs average, 32.6 µs p99** per pump (P7A's driver with the standby: 24.3 / 55.2 µs) |
| `VigilParity` twice | byte-identical, `BD8432B1…3FDFBB` (the P3A–P7A value) |
| Golden trace | ✅ the outcome matches |
| `Vigil.exe --self-check` | ✅ `"ok": true` |
| Rust gates | ✅ `cargo fmt --check`; `clippy --all-targets -D warnings`; `cargo test --release` (CTest `rust_tests`; `queries.rs` 3/3) |
| The DLL | "(Vigil Rust engine, C ABI 4)"; 4 981 248 → **4 720 640** bytes; imports: the same modules, **five functions fewer** (`ExitThread`, `GetExitCodeThread`, `SwitchToThread`, `WakeConditionVariable`: the C++ worker; `CompareStringEx`: `std::regex`), none added; static TLS 136 bytes, **no TLS callback** |
| `validate_repo` | ✅ metadata (1.0-dev.23), golden (600 frames), engine globals (36 files); links ✅ on the tree (the gate's copy was taken before this report existed) |
| Line endings | ✅ `git diff --stat` = `git diff --ignore-cr-at-eol --stat` |

### 4.2 What is left in `src` (V1)

| Searched for | Found |
|---|---|
| `class AutoWho`, `PartyChatDetector`, `QueuePartyDetector`, `std::regex`, `std::thread` in `src/identity`, `src/utilities` | None |
| `TapEvent`, `replayLocked`, `ServicesShadow`, `services_shadow`, `cppServices`, `servicesShadow` (outside the comment recording their removal), standby, take-over | None |
| `identity::Service` | The façade (view, forwarding), as planned |

## 5. Falsification

Each fault alone in the sandbox copy, the instruments run, the file restored; afterwards the
restored sandbox passes `services_tests` 14/67, `features` 7/52, `--reference` and `services_parity.py`.

| # | Fault | Caught by | What it showed |
|---|---|---|---|
| F92 | Rust: Auto Who cooldown 3 000 → 2 999 ms | V3, V2 | `--reference`: 32 of 50 sessions, the first `u 1` (results digest); `services_parity.py`: result 937 of the generated sessions |
| F93 | Rust: Bordic URL `range=100` | V3, V2 | `--reference`: `i 4` differs; `services_parity.py`: result 1 116 (an `id.begin`) |
| F94 | Rust: `qp.state` answers `active` from the wrong field | V7, V5 | `queries.rs` ("a reset keeps it active"); `services_tests` "the clients read the Rust state" (3 expectations) |
| F95 | C++ client: the requeue flag read inverted | V4 | `features` "queue party detector" ("low ids suggest a requeue"). **Not** `--reference`: the regeneration records the raw result line, not the value a client parses from it — client parsing is the suites' job (recorded) |
| F96 | C++ driver: the view not checked | V6 | "a broken view": no restart, the façade does not hold the fresh state |
| F97 | C++ driver: no restart (a failure stops at once) | V6 | "a Rust panic in a utility call": stopped instead of restarted; nothing answers |
| F98 | The frozen digest file: one digit of session 3 | V3 | `--reference`: session 3 differs (the reference is really read) |
| F99 | A full frozen file: one result of session 0 changed (gzip) | V2 | `services_parity.py`: "REFERENCE INCONSISTENT" (the full file's digest is not the digest line) |
| F100 | `features`: the Rust services not started | V4 | every expectation that needs the services fails (the suite cannot pass vacuously) |

## 6. Findings of the implementation

| # | Finding | Action |
|---|---|---|
| P7AC-1 | The driver's own final `stop()` at shutdown reached the tap's listener: every regenerated identity session had one `id.stop` too many — caught by the reference on its first run (500 differences) | The driver ignores sections once shut down (as P7A's did with `retired_`) |
| P7AC-2 | The fixture check's line-count threshold was set above the fixture's real size (3 902 non-`uuid` lines) | Corrected (3 000) |
| P7AC-3 | `README.md` is stored with mixed line endings in the index; an edit had turned its one LF line into CRLF | Restored; `git diff --stat` = `--ignore-cr-at-eol` |

## 7. Differences and their classification (RUST_PLAN §6.3)

| Difference | Class |
|---|---|
| Every service result and request vs the C++ services' recorded results | **None** |
| Diagnostics: the *Services* row's values and tooltip; the report's `[Rust services]` lines | Expected (the instrument of one implementation) |
| A Rust failure restarts fresh Rust services (state lost) instead of a C++ take-over (state kept) | Expected implementation difference of the removal, documented (TECH_DEBT); never observed live |
| With the standby switch off, the Party Queue Detector now runs | Intended fix (C2) |
| Preview: clock-driven regions | Benign |

No regression; nothing blocks.

## 8. Exit criteria review

| Criterion | Result |
|---|---|
| L23 (gate of the switch) | ✅ 1.0-dev.22 (the user's report) |
| The switch (P7_PLAN §8) | ✅ (the P7A report), shipped in 1.0-dev.23 |
| L24: no regression for one release | ⚠️ **not reported** — waived by the user's decision; L25 carries its checks |
| The C++ services, standby, fallback and P6 shadow removed; every retained instrument green against their frozen results | ✅ V1–V3 |
| Behavior unchanged; formats and ABI unchanged; failures handled; gates; falsification; docs | ✅ V4–V13 |

**P7A is complete** (with L24 recorded as not reported). **P7B** follows ([P7B_PLAN.md](../P7B_PLAN.md)).
P7 is complete when P7B and P7C are. P8 was not started.

## 9. Notes for the user

* Version and release notes are yours to bump. The release that carries this pass should run the live
  checklist with **L25** (LIVE_VALIDATION §3, §4, §6.5): *Services* "Rust · N events · verified" in every
  session, the utilities in Bed Wars (the Party Queue Detector finding queue parties), a nicked player
  looked up, both counters with a Bordic key.
* `.gitattributes` is still untracked; check that `rust/.cargo/config.toml` stays tracked in the commit.

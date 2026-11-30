# Rust migration — P6 report: the services in Rust

Phase P6 of [RUST_PLAN.md](../RUST_PLAN.md) §7: **utilities and identity**. Plan:
[P6_PLAN.md](../P6_PLAN.md). **P7 was not started.**

| | |
|---|---|
| Status | ✅ **P6 complete**: both exit criteria of RUST_PLAN §7 hold (§7). The Rust services run beside the C++ services in `Vigil.dll` (shadow mode); their live result (LIVE_VALIDATION L23) is the gate of the services switch, which is P7's first step |
| What changed for the user | Nothing they see, send or keep: the C++ services still drive every utility, lookup and announcement. Status → Diagnostics has one more row, *Services shadow* ("N events · no differences"), and the report a `[Rust services]` section. A hidden switch, `diagnostics.servicesShadow`, turns the shadow off |
| What was added | `rust/crates/vigil-services` (utilities, identity tools, the denicker's state machine and a threaded service with an injectable fetcher and clock, the settings declaration, digests, the services script; 2 575 lines, and 548 lines of tests); ABI 3 (`vigil_rs_services_*`); `vigil_services_shadow` in the DLL (mirrors, identity tap, the shadow); `VigilServices` (harness), `services_shadow_tests`, `services_parity.py`; the fixtures `tests/fixtures/services` |
| What the C++ services gained | Instrumentation only: `friend struct ServicesAccess;`, the identity service reads its settings once per locked section (`Config`) and its clock through one function, and hands each section to a tap when one is installed. Without a tap they behave as before (V7) |
| Evidence | 1 000 generated sessions (797 639 events, 1 613 requests): every C++ result reproduced by the Rust services through the ABI and natively, every request identical in order and bytes; every text function equal on 4 100+ inputs; the 7 feature tests mirrored (52 = 52); 12 injected faults, each caught (two only after the harness was strengthened, §5); CTest 15/15 |

---

## 1. Audit of P5

Done before any change; details in [P6_PLAN.md](../P6_PLAN.md) §1. A clean build of `HEAD`
(`ced4a7d`, 1.0-dev.21): CTest 12/12 (939 s); the suites exactly the P5 completion report's;
`VigilParity` twice `BD8432B1…3FDFBB`; golden ✓; `--self-check` ✓; the DLL 4 460 032 bytes with
"C ABI 2"; `fmt`/`clippy` clean; `validate_repo` ✓; the removal grep clean; since the pass only
`rust/.cargo/config.toml` restored. **P5 is complete.** L22 (the dev.21 release validation) has not
been run (the user's note): P6 therefore changes nothing the user sees, and the next release runs L22
and L23 together.

The audit also measured, with a probe compiled against the DLL's CRT, what MSVC's `std::regex` does
for every byte value, and found **A10**: `parseBedBreak` throws `error_complexity` on a line with
about a thousand unmatched `bed #` candidates, and nothing catches it before the JNI native — a
pre-existing crash path on a hostile server (TECH_DEBT). Not fixed inside the port (§11.3).

## 2. What was done

| Area | Change |
|---|---|
| `rust/crates/vigil-services` (new) | `text` ("C"-locale classifications, `stripFormatting`, `trim`, `lower`), `utilities` (`AutoWho`, `PartyChatDetector`, `QueuePartyDetector`, `maxPartySizeFromMode`, `isQuickBuyMenu`, `Activity`, `LiveState`), `identity` (UUIDs, base64, textures, the nick pool from the same `nick_skins.inc`, the two counter parsers as matchers in MSVC's backtracking order — the bed-break one linear), `service` (`State`: every locked section of `identity::Service` as a method taking the settings and clock it reads; `Service`: the same sections on a worker thread with an injectable `Fetch`, clock and log, the 150 ms pause, C++'s stop semantics), `settings`, `digest`, `script` (the services script and its runner); binary `vigil-services`. No dependency but `vigil-formats`, no `unsafe` |
| `vigil-ffi` | ABI 3: `vigil_rs_services_new/_free/_run/_message/_selftest_panic`, each inside `catch_unwind`, a script parsed whole before it is applied (atomic refusal); `BUILD_INFO` "C ABI 3"; no struct changed (layout digest identical). Three new ABI tests |
| `src/utilities`, `src/identity` | `ServicesAccess` friends; `identity::Config` + `currentConfig()`; `TapEvent`, `Service::setTap`; the clock read through `clockLocked`; the job pause a member (150 by default); `nickPoolList()`; `onChatLine` keeps its lock-free early return unless tapped; the skin log line formatted as `log::writef` did, so the tap sees it |
| `src/shadow` | `services_access.h`, `services_digest.cpp` (twin digests), `services_script.*` (tokens, the `AutoWhoMirror`/`PartyChatMirror`/`QueueMirror`/`ActivityMirror`, `recordedMaxPartySize`/`recordedQuickBuy`, the identity event and result lines, key masking), `rust_services.*` (ABI wrapper; `checkRustLibrary` factored out of `RustEngine::create`, unchanged checks), `services_shadow.*`; `vigil_rs.h` ABI 3 |
| DLL | `UtilitiesRuntime` holds the mirrors and records the two free functions; `Runtime` registers `diagnostics.servicesShadow` (hidden, default on), starts the shadow after the settings load, flushes it at the end of every pump, stops it before the identity service in `shutdown`; `RuntimeStatus.services`; Status → Diagnostics row *Services shadow* (the card 26 px taller) and the report's `[Rust services]` section |
| Tests and tools | `tests/services_generator.h` (chat corpora, textures, the utilities and identity sessions, the scripted fetcher), `tests/services_shadow_tests.cpp` (9 tests / 32 expectations), `tools/services/services.cpp` (`VigilServices`: fixtures, generated sessions through the ABI, bench), `tools/ci/services_parity.py`; `test_parity.py` takes a crate per suite, `tests/test-parity.json` adds `features` |
| Rust tests | `features.rs` (the 7 twins), `fixtures.rs`, `robustness.rs`; `vigil-ffi/tests/abi.rs` |
| Build, CI | `vigil_services_shadow`; the cargo command's inputs include `vigil-services` and `nick_skins.inc`; CTest `services_shadow`, `services_mode`, `services_parity` (15 tests); `validate.yml`: the "C ABI 3" marker and a services parity step |
| Docs | This report and the plan; RUST_PLAN (status, §6.2, §6.3, §7, §8, §10.7), ARCHITECTURE, VALIDATION (§1, §2, §6, §13), LIVE_VALIDATION (tools, L22 note, L23, checklist, §6.3), TECH_DEBT, README, rust/README, `tests/fixtures/services/README.md` |

## 3. Design decisions

1. **Shadow, not switch.** RUST_PLAN §6.3 names the utilities as shadowed before a switch, and §11.4
   forbids removing C++ in the switching release. With L22 still to run, keeping the C++ services in
   charge also keeps the next release's behavior identical to dev.21's.
2. **One language for everything.** The services script (events with what was read, results with
   digests) is produced by the C++ side and run by the Rust side in all three places: the DLL's
   shadow, the harness through the ABI, and the native runner. A live difference can therefore be
   replayed from the report alone.
3. **Replay the threads, do not re-run them.** The identity service races its worker against the game
   and UI threads. Rather than make it deterministic, every section it runs under its mutex is
   recorded with the settings and clock values it read and the fetch result; Rust replays the exact
   interleaving that happened. Sessions run both quiescent and free-running.
4. **Settings once per section.** The only behavioral edit to C++: each locked section reads the five
   identity settings at its start instead of at the points it needs them. Same values (the section
   holds the mutex for microseconds, and the registry was never synchronized with it); recorded in
   TECH_DEBT.
5. **The regexes as matchers.** No `regex` crate (no dependencies). MSVC's classes were measured, not
   assumed, and the bed-break search precomputes each lazy step's next reachable match from the right:
   linear, so a hostile line cannot stall the game thread in the shadow (MSVC would throw).
6. **No requests from Rust.** The URL is part of every `id.begin` result, so "the same requests" is
   checked per event; the transport decision waits for the switch (P6_PLAN §3.6).
7. **The destructor leaves the tap.** In the DLL the identity service (a later function-local static)
   is destroyed before the runtime; by then ExitProcess has ended every other thread. `stop()` removes
   the tap in every orderly path.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | Feature tests ported | ✅ 7 of 7 mirrored by name; 9 + 8 + 7 + 8 + 2 + 12 + 6 = 52 Rust expectations = C++'s 52; green; `features` in the test parity matrix (`identity service` a documented stand-in) |
| V2 | Pure functions equal | ✅ `parsers.txt` (594 KB, written by C++): 3 420 chat inputs × 10 functions, 209 UUIDs, 162 base64, 254 textures, 66 pool hashes — no difference; the one documented divergence (A10) answered without panic; `VigilServices --fixtures`: the committed files are what the build writes; 30 000 hostile inputs, no panic; the bed-break matcher on 1 MB lines in well under a second |
| V3 | Utilities equal | ✅ 1 000 sessions (with time steps at every limit and edge probes): every `aw.*`, `pc.*`, `qp.*`, `fn.*`, `act.*` result identical through the ABI and natively. Reached: 1 535 Auto Who schedules, 1 680 party announcements, 2 694 queue parties, 126 requeue suggestions, all five mode values, 4 629 Quick Buy menus (first 1 000-session run) |
| V4 | Identity equal; **network behavior identical** | ✅ the real C++ service (worker thread; scripted fetcher with good, malformed, hostile, 204/302/401/403/404/429/500 and failed responses; quiescent and free-running): every section's result identical, the final full state identical, **1 613 requests (889 Mojang, 724 Bordic) identical in order and bytes** between the C++ fetcher's log and the Rust state machine's URLs; 406 skin owners resolved, 295 announcements (first run). No worker ever stuck |
| V5 | Settings declaration | ✅ `settings.json` = `settings::document()`; nick pool = the C++ set (228) |
| V6 | The Rust worker | ✅ the `identity service` twin runs the threaded Rust service with an injected fetcher: one owner lookup, the counters intersect to one account |
| V7 | The shadow in the DLL | ✅ `services_shadow_tests` 9 / 32: agreement over 20 pumps of calls and the identity scenario (3 requests compared), a difference found and reported (both results, the event named), a Rust panic / a refused chunk / a tap overflow stop the shadow and nothing else, off means off, the C++ services unchanged by the shadow, secrets masked, cost within budget |
| V8 | ABI | ✅ `vigil-ffi` tests: ABI 3, build string; a script through the ABI = the native runner, state kept across calls; 8 hostile scripts refused atomically, null handle and null output refused; a panic caught and the handle poisoned |
| V9 | Engine untouched | ✅ CTest `engine_parity`, `shadow_mode`, `test_parity` (now with `features`), `shadow` against the same frozen reference; no engine file changed |
| V10 | Cost | ✅ `VigilServices --bench` (10 000 pumps, best of 3): 11.2 µs average, 24.9 µs p99 per pump (budget 1 ms; plan target ≤ 0.1 ms); `services_shadow_tests` 13 µs |
| V11 | User experience | ✅ Preview, every page, baseline vs this pass with a two-run noise mask: records identical; players, checks, settings, utilities, status and overview differ only in clock-driven regions (the pulsing badge and Monitoring dot, the measured tick-cost sparkline); the Status Diagnostics card has the new row and is 26 px taller |
| V12 | Gates | ✅ §4.1 |
| V13 | Falsification | ✅ §5 |

### 4.1 Build and gates

| Check | Result |
|---|---|
| Build of the working tree and of a fresh copy (one configure, NMake Release, `/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON`) | ✅ no warning, no error |
| CTest | ✅ **15/15** (§8: 14/15 first, the one failure a stale ABI 2 expectation, fixed and re-run) |
| Rust gates | `cargo fmt --check`, `clippy --all-targets -D warnings` clean; `cargo test --release` all green |
| The DLL | contains "(Vigil Rust engine, C ABI 3)" |
| `Vigil.exe --self-check`, `validate_repo` | ✅ ok; ✅ metadata, links, golden, engine globals |
| Imports of the DLL | identical to the baseline's |

## 5. Falsification

Each fault alone in a sandbox copy, the instruments run, the file restored.

| # | Fault | Caught by | What it showed |
|---|---|---|---|
| F70 | Auto Who cooldown 3 000 → 2 999 ms | V3 (after the fix below) | 12 978 differing results, first an `aw.chat`. **The first run missed it**: no generated step landed in [2 999, 3 000) ms after a trigger. The generator now takes steps at every limit ± ¼ ms and runs edge probes (a decision repeated exactly at a limit) |
| F71 | `\s` / `trim` without `\v` | V2, V3 | 18 fixture differences; 6 855 results (first `fn.quickbuy`) |
| F72 | Typographic apostrophe not normalized | V1, V2, V4 | `identity helpers` "typographic apostrophe"; 908 results (first `id.chat`) |
| F73 | Bed-break `.` crosses `\n` | V2 | 3 fixture differences (the sessions have few such lines: the fixture's byte templates do) |
| F74 | Queue runs not split at the maximum party size | V1, V3 | "run of 4 in doubles = 2 parties (got 1)"; 142 568 results |
| F75 | Number candidates intersected case-sensitively | V4 (after the fix below) | 228 results (first `id.done`). **The first run missed it**: two successful Bordic lookups for one player with candidates differing only in case were too rare. The scripted fetcher now offers case variants, every Bordic response has a candidate, and sessions announce both counters of one player in a row |
| F76 | Bordic URL `range=100` | V4 | 724 results, first `id.begin` — the request itself |
| F77 | Nick pool compared case-sensitively | V2 | 1 fixture difference (sessions cannot show it: the hash is lower-cased before the lookup) |
| F78 | A failed request not counted | V4 | 7 778 results (first `id.end`) |
| F79 | Rust party digest without the batch time | V3 | 121 825 results (first `pc.poll`) |
| F80 | C++ digest without Auto Who's retries | V3 (C++ side) | 60 of 60 sessions differ at event 2 |
| F81 | The C++ tap drops the clock read | V4 (C++ side) | 52 of 60 sessions differ (the `r` count of `id.observe`/`id.done`) |

## 6. Findings

| # | Finding | Action |
|---|---|---|
| A10 | `parseBedBreak` can throw past the JNI native (pre-existing) | TECH_DEBT; fix right after P6 or with the switch. Documented divergence in the fixture |
| A5 | `QueuePartyDetector::poll` never ends for a run ending at `INT_MAX` (pre-existing, unreachable) | TECH_DEBT; the Rust range terminates (expected implementation difference) |
| P6-1 | The first harness missed two Rust faults (F70, F75) | Generator strengthened (limits ± ¼ ms, edge probes, case-variant candidates, counter pairs); both caught; all parity reruns identical |
| P6-2 | `shadow_tests` hard-coded ABI 2 in one expectation (missed by the search, caught by the clean CTest run) | Now `VIGIL_RS_ABI_VERSION` |
| P6-3 | `Runtime::shutdown` has no caller; at exit the identity service is destroyed before the runtime | The shadow's destructor never touches the service (§3.7) |
| P6-4 | The HTTPS transport cannot be validated in shadow mode | Stays C++; decided with the switch |

## 7. Differences and their classification (RUST_PLAN §6.3)

| Difference | Class |
|---|---|
| Every service result and request, against the C++ services | **None** (V2–V5) |
| `parseBedBreak` on the documented hostile line: C++ throws, Rust answers | Expected implementation difference (the C++ behavior is a crash path; TECH_DEBT) |
| `QueuePartyDetector` on a run ending at `INT_MAX`: C++ never returns, Rust does | Expected implementation difference (unreachable live) |
| Status → Diagnostics: the *Services shadow* row and `[Rust services]` | Expected (the phase's instrument, as P4's *Engine parity*) |
| Preview: the pulse, Monitoring dot and tick-cost text | Benign (wall-clock driven) |

No regression; nothing blocks.

## 8. Exit criteria review

| Criterion | Result |
|---|---|
| RUST_PLAN §7 P6: "Feature tests ported and green" | ✅ V1 |
| RUST_PLAN §7 P6: "Network behavior identical (requests logged)" | ✅ V4: 1 613 requests identical in order and bytes, both logs written and compared on every build (CI); the transport unchanged; live, every `id.begin` compares the URL |
| Shadow mode before a switch (§6.3); C++ not removed (§11.4); ABI versioned (§11.5); falsification (§11.6); docs (§11.7) | ✅ |
| Gates | CTest 15/15 on a fresh copy, one configure; `--self-check`; `validate_repo`; the DLL marker — recorded below |

**Final run** (a fresh copy of the working tree, one configure, NMake Release, `/W4 /WX`,
`-DVIGIL_BUILD_RUST=ON`): no warning; CTest 14/15 in 1 056 s — `services_mode` 82 s,
`services_parity` 87 s, `engine_parity` 668 s, `shadow_mode` 157 s, `test_parity` 7 s (with
`features`) — and one failure, `shadow`: an expectation still hard-coding ABI 2 (P6-2). Fixed, the
test rebuilt in the same tree and re-run: passed, so **15/15**. `Vigil.exe --self-check` ok; the DLL
(4 460 032 → 4 741 120 bytes) contains "(Vigil Rust engine, C ABI 3)" and imports exactly the
baseline's modules (WINHTTP, OPENGL32, GDI32, USER32, WINMM, SHELL32, ole32,
api-ms-win-core-synch-l1-2-0, bcryptprimitives, KERNEL32, ntdll); `validate_repo` metadata, links
(43 files), golden, engine globals ✓.

**P6 is complete. P7 (UI) is the next phase, beginning with the services switch once L23 holds**
(RUST_PLAN §7).

## 9. Recommendations and next steps

1. **Commit** this pass (the user's), bump the version and release notes.
2. **Release and run L22 + L23** together (LIVE_VALIDATION §2, §4): *Engine* "Rust", *Engine view*
   verified, *Services shadow* "no differences" in every session; use the utilities in Bed Wars and
   meet a nicked player (with a Bordic key, see both counters).
3. **Fix A10** as its own reviewed change (a `try` around the two parsers in `onChatLine`), unless
   the switch comes first.
4. **P7, step 1 — the services switch** (after L23): the Rust services drive through the threaded
   `Service`, the C++ services stand by for one release; decide the transport (WinHTTP in
   `vigil-ffi`'s unsafe module, or the C++ transport injected as the fetcher) and add a live item for
   it. Freeze the generated sessions' results as a reference before the C++ services go.
5. Then the UI (P7 proper).

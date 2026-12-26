# P6 — Services in Rust (plan)

Phase P6 of [RUST_PLAN.md](RUST_PLAN.md) §7: **utilities and identity**. Written before any code of
this pass, after an audit of the completed P5 work (§1), as RUST_PLAN §11.2 requires. **P7 is not
part of this pass.**

| | |
|---|---|
| **Scope (RUST_PLAN §7)** | "Utilities and identity (fetcher injectable, same tests)": `src/utilities` (Auto Who, the party detectors, Fast Buy's menu test, the activity log, the settings they declare) and `src/identity` (nick detection, textures, the nick-skin pool, counter parsing, the denicker service with its worker and an injectable fetcher, the settings it declares) as a Rust crate, proven equal to the C++ code offline and run beside it in `Vigil.dll` in shadow mode (RUST_PLAN §6.3) |
| **Exit criteria (RUST_PLAN §7)** | "Feature tests ported and green; network behavior identical (requests logged)" — made precise in §7 |
| **Constraints** | Behavior-preserving: the C++ services keep driving Vigil; nothing the user sees, sends or stores changes (§11.3). The Rust services make **no network request** in this phase (§3.6). No C++ code is removed (§11.4). Every file format unchanged; the C ABI gains functions, so it is versioned (ABI 3, §11.5). Every new Rust entry point catches panics (RUST_PLAN §5). The P5 engine path is untouched |
| **Not in scope** | The switch to the Rust services and the removal of the C++ services (§8: they follow one release of the shadow, as for the engine); the HTTPS transport (`src/net/http.cpp`, §3.6); the game-side glue (`game/utilities_runtime.*`: JNI, chat sending, clicks — RUST_PLAN P9); the UI pages that show the services (P7) |
| **Baseline** | `git archive HEAD` (`ced4a7d` = 1.0-dev.21 + `rust/.cargo/config.toml`), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`, `VIGIL_RUST_ENGINE` default ON), one configure |

---

## 1. Audit of P5

### 1.1 What P5 claimed, and what is re-checked

P5 is complete per [docs/history/RUST_P5_COMPLETION_REPORT.md](RUST_P5_COMPLETION_REPORT.md): the live
criterion (L21, the user's report) and the removal of the C++ engine. Its implementation claims are
re-run on a clean build of `HEAD`, not taken from the report.

| Claim | Re-check |
|---|---|
| The C++ engine is removed; `src/detection` is the model and the declaration | `grep` for every removed entry point (report §4.1) |
| Every instrument green against the frozen C++ reference | CTest 12/12 (`engine_parity`, `shadow_mode`, `test_parity`, `rust_tests`, `format_round_trips`, `format_fixtures`, the suites) |
| The C++ suites still say what they said | suite totals = report §4.3 |
| Determinism | `VigilParity` twice, the P3A–P5 hash |
| Gates | `cargo fmt --check`, `clippy -D warnings`; `Vigil.exe --self-check`; `validate_repo` |
| Nothing changed since the pass | `git diff c2665e6 ced4a7d` |

### 1.2 The live evidence

| Item | Finding |
|---|---|
| L21 (P5's live criterion) | ✅ on the user's report (1.0-dev.18–20) — recorded in LIVE_VALIDATION §2 |
| L22 (the release without a C++ engine, 1.0-dev.21) | **Not run yet** (the user, before this pass: "testing after P5 hasn't happened"). L22 is the release validation of 1.0-dev.21, not a P5 exit criterion: P5's criteria were L21 and the removal, both met |

**Consequence for P6.** Proceeding is consistent with RUST_PLAN §7 ("no phase starts before the
previous one's exit criteria hold": they hold). But the untested release must not be made harder to
validate. Therefore P6 changes **nothing the user sees or keeps**: the C++ services keep driving,
the Rust services only shadow them, the engine path is untouched, and a single switch
(`diagnostics.servicesShadow`) turns the shadow off. The release that carries P6 runs **L22 and the
new L23 together** (§6.4); if L22 finds a problem, it is independent of P6 by construction, and the
shadow can be switched off without a rebuild.

### 1.3 Audit findings (what this pass must respect)

| # | Finding | Consequence |
|---|---|---|
| A1 | `.gitattributes` and `rust/.gitignore` are still untracked (P4 A8, P5 C2) | Unchanged: the user's |
| A2 | The services are small and pure except two places: `identity::Service` runs a worker thread that calls the network and reads the settings registry and the wall clock from both threads; `utilities::Activity` reads the wall clock | The Rust side takes settings and time as inputs; the C++ service records what it read (§3.3), so each step can be replayed exactly |
| A3 | `parseFinalKill` and `parseBedBreak` use `std::regex` (ECMAScript, `icase`, MSVC); the workspace has no dependencies (no `regex` crate) | Hand-written matchers that reproduce the two patterns' backtracking order (§3.2), proven on a generated corpus that includes near misses, other scripts, `\r`, `\n`, `\v` and long lines (V2) |
| A4 | Several C library classifications are locale-dependent (`isspace`, `isalnum`, `isxdigit`, `tolower`; the regex's `\w`, `\s`, `\d`) | Mirrored for the `"C"` locale the DLL runs in (static CRT, Vigil never calls `setlocale`); the corpus covers all 256 byte values (V2) |
| A5 | `QueuePartyDetector::poll` loops `for (int id = minId; id <= maxId; ++id)`: a run ending at `INT_MAX` never terminates (signed overflow) | A pre-existing C++ defect, unreachable live (entity ids are small); the Rust loop terminates. Recorded as an expected implementation difference and in TECH_DEBT; the generator never produces `INT_MAX` |
| A6 | `identity::Service` is a singleton with a private constructor and a hard-coded 150 ms pause between jobs | The offline harness needs fresh services and speed: a friend accessor creates instances and sets the pause (test-only; the default is unchanged) |
| A7 | The test parity tool knows only the three engine suites, all in `vigil-detection` | Extended with a per-suite crate so `features` joins the matrix (§5.4) |
| A8 | The settings registry (`core/settings`) is C++ and stays C++ (RUST_PLAN §4: "core grows with each phase") | The Rust services declare their settings as data, proven equal to the registry's declaration by a fixture (§3.5); at run time they receive values, never the registry |
| A9 | The UI reads `Activity` and `LiveState` directly; neither has logic that depends on live input | Ported as Rust types and proven offline; not mirrored live (§3.4) |
| A10 | **Measured** with a probe against the MSVC `std::regex` the DLL uses: `.` refuses `\n` and `\r` only; `\w`, `\s`, `\d` and `icase` are ASCII (`\s` includes `\v`); lines up to 100 000 bytes are fine — but a line with ~1 000 unmatched `bed #` candidates (≈ 19 KB) makes `parseBedBreak` **throw `regex_error` (`error_complexity`)**. Nothing catches it between `Service::onChatLine` and the JNI native (`Runtime::readChat` → `pump` → `nativeClientPump`), so such a chat line would terminate the game. Hypixel never sends one; a hostile server could (with "Run outside Hypixel" on) | A **pre-existing C++ defect**, not fixed inside a port (§11.3, §9 "scope creep"): recorded in TECH_DEBT with the recommendation to fix it right after P6 (a `try` in `onChatLine`) or by the services switch, whose Rust parser cannot throw. The Rust matcher is linear and never throws; the fixture keeps one such line, marked as the documented divergence (V2) |

### 1.4 Audit results

Run on a separate copy of `HEAD` (`git archive`, `ced4a7d`), one configure, NMake Release,
`/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON`, `VIGIL_RUST_ENGINE` default.

| Check | Result |
|---|---|
| Build | no warning, no error |
| CTest | **12/12 passed** (939 s; `engine_parity` 753 s, `shadow_mode` 134 s — this machine is slower today than in the P5 pass, 508 s / 110 s; the same tests, the same results) |
| Suites | detection 30 / 137, features 7 / 52, records 11 / 78, validation 10 / 199, ui_logic 5 / 60, shadow 13 / 62 — exactly the P5 completion report's |
| `VigilParity` twice | byte-identical, SHA-256 `BD8432B1…3FDFBB` — the value P3A–P5 recorded |
| Golden trace | `VigilReplay --expect`: the outcome matches |
| `Vigil.exe --self-check` | `"ok": true` (1.0-dev.21) |
| The DLL | 4 460 032 bytes (= the report's), contains "(Vigil Rust engine, C ABI 2)" |
| Rust gates | `cargo fmt --check`, `clippy --all-targets -D warnings` clean; `cargo test` (CTest `rust_tests`) passed |
| `validate_repo` | metadata (1.0-dev.21), links (40 files), golden (600 frames), engine globals (36 files): ok |
| The removal (`git grep` over `src`) | Only the two comments the report names (`speed.cpp` naming the Rust function, `runtime.cpp` saying the keys are no longer registered) |
| Since the pass | `git diff c2665e6 ced4a7d`: `rust/.cargo/config.toml` restored (7 lines) — nothing else |

**Conclusion: P5 is complete — every implementation claim of its completion report holds on the
committed tree, and its live criterion (L21) was met before the removal. P6 may start**, under the
constraint of §1.2 (L22 still to run; P6 changes nothing the user sees).

## 2. What "services in Rust" means in this phase

| Ported to Rust (`rust/crates/vigil-services`) | Stays C++ in P6 (and why) |
|---|---|
| Text helpers (`stripFormatting`, `lower`, `trim`), `matchesWhoTrigger`, `AutoWho`, `PartyChatDetector`, `QueuePartyDetector`, `maxPartySizeFromMode`, `isQuickBuyMenu`, `Activity`, `LiveState`, `kindName` | The C++ services **drive** (RUST_PLAN §6.3: shadow for at least one release before a switch) |
| `uuidVersion`, `normalizeUuid`, `base64Decode`, `decodeTextures`, the nick-skin pool (the same `nick_skins.inc`), `parseFinalKill`, `parseBedBreak`, `lookupName` | `net/http.cpp` (WinHTTP): a transport cannot be validated in shadow mode without doubling every request (§3.6) |
| The denicker service: its state machine (observe, lookup requests, counters, game reset, announcements, statistics, job queue, request building, response handling) and a worker with an **injectable fetcher** and clock | `game/utilities_runtime.*`, `game/runtime.cpp`: JNI and the game (P9) |
| The settings both modules declare (keys, labels, defaults, ranges, help, groups) | The settings registry and the UI pages (P7) |

## 3. Design

### 3.1 The crate

`rust/crates/vigil-services` — no dependencies besides `vigil-formats` (the JSON reader that is
already byte-exact with `core/json`), `unsafe_code = "forbid"`, ported expression for expression.

| Module | C++ counterpart |
|---|---|
| `text` | `utilities::stripFormatting/lower/trim`, the `"C"`-locale classifications |
| `utilities` | `utilities.*` (everything but the registry binding) |
| `identity` | `identity.*` pure helpers, `nick_skins.inc` (included from `src/identity`, so the pool cannot drift) |
| `identity::State` | `identity::Service`'s state and every step it performs under its mutex |
| `identity::Service` | `identity::Service` with its worker thread: the same steps, an injectable `Fetch` and clock, the 150 ms pause |
| `settings` | `utilities::registerSettings`, `identity::registerSettings` as data |
| `digest` | state digests, twin of `src/shadow/services_digest.cpp` |
| `script` | the services script (§3.3): events, results, and the runner |
| bin `vigil-services` | runs a script natively (the offline twin of the shadow) |

### 3.2 The two regular expressions

`std::regex` is not reimplemented; each pattern becomes a matcher that walks the input exactly as
MSVC's backtracking engine does for that pattern:

* **Final kill** (`regex_match`, anchored): every quantifier is followed by a character its class
  excludes, so the match is unique and greedy — a sequential scan. The typographic apostrophes are
  replaced first, in the C++ order.
* **Bed break** (`regex_search`): leftmost start; `BED\s+DESTRUCTION\s*>`; then the first position
  (lazy) where `bed\s*#[\d,]+` matches, then the first position after it where
  `destroyed\s+by\s+([\w-]+)\s*!` matches; `.` stops at the characters MSVC's `.` refuses. Greedy
  digits never need to back off (no digit run contains the next literal), which the corpus confirms.

Both are checked against the C++ functions on a generated corpus (V2) rather than argued. The
bed-break search precomputes, from the right, the first position each lazy step can reach, so it is
linear in the line's length (a hostile line cannot stall the game thread in the shadow), where MSVC
backtracks and eventually throws (A10).

### 3.3 The services script — one language for the shadow, the harness and the Rust runner

Every state change of a service is an **event**; every event has a **result** (its return values and
a digest of the state it touched). Events and results are text lines (strings hex-encoded, doubles as
their bits), so a script can carry any byte and every number exactly.

| Events | Source in C++ | Result |
|---|---|---|
| `aw.*` (`enable`, `chat`, `due`, `sent`, `failed`, `reset`), `pc.*` (`chat`, `poll`, `reset`), `qp.*` (`active`, `max`, `spawn`, `poll`, `reset`), `fn.mode`, `fn.quickbuy` | Each call `UtilitiesRuntime` makes on the three objects and the two functions | Return values + digest of the object |
| `act.*` (`add`, `recent`, `count`, `clear`) | The activity log (offline only, A9) | Return values + digest |
| `id.observe`, `id.request`, `id.chat`, `id.reset`, `id.take`, `id.stop`, `id.job`, `id.begin`, `id.end`, `id.done`, `id.final` | Every section `identity::Service` runs under its mutex — game thread, UI thread or worker — recorded in the order the mutex was taken, with the settings values and the clock value that section read, and the fetch result | Return values (the job taken, the **request URL**, announcements) + digest of the globals and the profiles touched (`id.final`: everything) |

**How the C++ service records.** `identity::Service` reads the settings once per locked section into
a snapshot (instead of reading the registry several times inside it: the same values, since the
section holds the mutex for microseconds) and reads the clock through one function. When a *tap* is
installed — only by the shadow or the harness — each section ends by handing the tap the event and
the service, under the mutex; the tap computes the C++ digest at that moment. Without a tap nothing
changes. This is the only change to the C++ services besides `friend struct ServicesAccess;` (the
digests read private state, as `EngineAccess` does for the engine model).

**How Rust replays.** `identity::State` exposes the same steps (`observe`, `request_skin_lookup`,
`on_chat_line`, `reset_game`, `take_announcements`, `stop`, `take_job`, `request_url` +
`request_begin`, `request_end`, `complete`). A replayed step receives the recorded settings and
clock values; the threaded `identity::Service` performs the same steps with live values. So the
replay proves the state machine for every interleaving that actually happened, and the worker loop
is the C++ loop step for step.

### 3.4 The shadow in `Vigil.dll`

| Piece | Design |
|---|---|
| Library | `vigil_services_shadow` (`src/shadow/services_*.cpp`): links `vigil_services` and `vigil_shadow` (for `vigil_rs.lib` and the ABI checks) |
| ABI 3 | `vigil_rs_services_new`, `_free`, `_run(script) → results` (the whole chunk parsed before anything is applied: a refused chunk changes nothing), `_message`, `_selftest_panic`. ABI 2's functions and structs unchanged; layout digest unchanged; `BUILD_INFO` "(Vigil Rust engine, C ABI 3)" |
| Utilities | `UtilitiesRuntime`'s three members become mirrors with the same methods: each call runs the C++ object, then records the event and the C++ result. The two free functions are recorded at their call sites |
| Identity | The shadow installs the tap at start and removes it before it is destroyed |
| Per pump | One `vigil_rs_services_run` with the pump's events (utilities and identity, each stream in its own order; they share no state); the Rust results must equal the C++ results line for line |
| A difference | Comparison stops (the states no longer agree); `shadow/services-difference-<time>.txt` gets the chunk and both results (contains chat lines and names — private); one `runtime.log` line without names |
| Failure | A caught panic, a refusal, a tap overflow (4 096 events) or a cost above budget (1 ms per pump averaged over 200 pumps) stops the shadow with its reason; the C++ services are unaffected |
| Switch | `diagnostics.servicesShadow` (hidden, default on, read at start) |
| Diagnostics | A row *Services shadow*: "N events · no differences", "difference found", "stopped" (reason), "off"; report section `[Rust services]` with events, requests compared, cost |

**Not mirrored live:** `Activity` and `LiveState` (A9), the settings declaration (proven by
fixture), Fast Buy's click queue and the JNI glue (C++, P9).

### 3.5 Fixtures

`tests/fixtures/services/` — written by `VigilServices --fixtures`, checked by the same tool on every
build (it must equal what this build writes), read by `cargo test`:

* `parsers.txt` — the C++ results of every text function over a corpus: hand-written cases, all 256
  bytes in every position class, real Hypixel lines and mutations of them;
* `settings.json` — the utilities and identity settings as the registry declares them;
* `nick-pool.txt` — the pool as the C++ set holds it (count and every hash).

### 3.6 Network behavior

* **Transport:** unchanged and single — `net/http.cpp` (WinHTTP, HTTPS only, no cookies, generic
  user agent, 8 s timeout, 1 MB cap). In P6 the Rust services make no request: the shadow's
  `id.begin` events carry the URL the C++ service requested, and the Rust state must compute the same
  URL from its own state.
* **Requests:** what is requested, when, how often and with which parameters is decided by the state
  machine; every request of every generated session is logged on both sides (`requests.txt`, the
  Bordic key masked) and must be identical in order and bytes (V4).
* **Why the transport waits:** a shadow can never send a request (a nicked player would be looked up
  twice, and Bordic keys are rate-limited), so a Rust transport could only be validated live after a
  switch. It is decided with the switch (§8): WinHTTP through the `windows` API by hand in
  `vigil-ffi`'s unsafe module, or the C++ transport injected as the fetcher.

## 4. Validation

| # | Requirement | Instrument |
|---|---|---|
| V1 | Feature tests ported: every `features` test has a Rust twin of the same name, the same expectation count, green | `rust/crates/vigil-services/tests/features.rs`; `test_parity.py` with `features` |
| V2 | Pure functions equal on every input | `parsers.txt` (C++-written) checked by `cargo test`; `VigilServices` regenerates and compares on every build; mutation tests (no panic on random bytes) |
| V3 | Utilities state machines equal | ≥ 1 000 generated sessions: C++ results = Rust through the ABI (`VigilServices --all`) = Rust natively (`services_parity.py`) |
| V4 | Identity service equal; **network behavior identical** | The same sessions drive the real C++ service (worker thread, scripted fetcher with good, malformed, hostile, 204/401/403/404/500 and failed responses; quiescent and free-running), every locked section recorded and replayed: per-event results equal, final full state equal, the request logs equal in order and bytes |
| V5 | Settings declaration equal | `settings.json` = the Rust declaration |
| V6 | The Rust worker (threaded `Service`, injectable fetcher) | The `identity service` twin (V1) + Rust tests of the loop order, stop, failure and pause |
| V7 | The shadow in the DLL | `services_shadow_tests`: recording, agreement, a difference found and reported, a panic caught, a refused chunk, tap overflow, off = no events and no tap, the C++ results identical with and without the shadow |
| V8 | ABI | `vigil-ffi` tests: hostile scripts refused, never a panic; a panic caught and the handle poisoned; ABI 3 version and layout |
| V9 | Engine untouched | CTest `engine_parity`, `shadow_mode`, `test_parity` (engine suites), `VigilParity` hash unchanged |
| V10 | Cost | `VigilServices --bench`: per-pump shadow cost on generated sessions (budget ≤ 0.1 ms average) |
| V11 | User experience | Preview screenshots: every page unchanged except the Status Diagnostics card (one row) |
| V12 | Gates | Full CTest; `fmt`, `clippy -D warnings`; `/W4 /WX`; `--self-check`; the DLL contains "C ABI 3"; `validate_repo` |
| V13 | Falsification | ≥ 8 faults on the Rust side, each caught (§5.5) |

## 5. Work plan

### 5.1 Rust
1. `vigil-services` (§3.1); workspace member; CMake `DEPENDS` (+ `nick_skins.inc`).
2. `vigil-ffi`: ABI 3 functions, tests.

### 5.2 C++
1. `ServicesAccess` friends; `identity::Service` settings snapshot, clock function, tap, test accessor (§3.3, A6).
2. `src/shadow/services_{access,digest,script,shadow}.*`, `rust_services.*`; `vigil_rs.h` ABI 3.
3. `UtilitiesRuntime` mirrors; `Runtime` start/flush/stop; `RuntimeStatus` + Diagnostics row and report.
4. `tools/services/services.cpp` (`VigilServices`: `--fixtures`, `--generate`, `--all`, `--bench`), `tests/services_generator.h`, `tests/services_shadow_tests.cpp`.

### 5.3 CI and CTest
`services_shadow`, `services_mode` (`VigilServices --all`), `services_parity` (Python, with
`VIGIL_BUILD_RUST`); `validate.yml`: ABI 3 marker, the services parity step.

### 5.4 Test parity
`tests/test-parity.json` gains `features` (`crate: vigil-services`); `identity service` is a
*stand-in* (the C++ test sets two values through the registry; the twin passes them as settings).

### 5.5 Falsification (planned)
Rust-side faults, each alone: Auto Who cooldown 3 000 → 2 999 ms; `trim` without `\v`; final-kill
apostrophe normalization dropped; bed-break `.` crossing `\n`; queue chunks not split at the
maximum party size; number candidates intersected case-sensitively; Bordic URL `range=100`; nick
pool hash compared case-sensitively; a skipped `id.end` failure count; a C++-side digest field
omitted (the twin catches it).

## 6. Documentation

| Document | Change |
|---|---|
| `docs/history/RUST_P6_REPORT.md` | New: the implementation report |
| RUST_PLAN | Status, §6.2 (status after P6), §6.3 (services shadow), §7 (P6 ✅, P7 next with the services switch first), §8 (verified in P6), §10.7 |
| ARCHITECTURE | Layers (vigil-services, `vigil_services_shadow`), data flow, threads (the tap), modules |
| VALIDATION | Layers, suites, a §13 for the services |
| LIVE_VALIDATION | L23 (services shadow), checklist line; L22 still open |
| TECH_DEBT | A5; the transport decision; the services' wall clock |
| README, rust/README | Crate and tools |

### 6.4 Live (after the pass): L23

In the release that carries P6, every session of the checklist (with L22): *Services shadow* reads
"N events · no differences" with N growing; use Auto Who, the party detectors and Fast Buy in Bed
Wars lobbies, meet a nicked player with the skin denicker on, and (with a Bordic key) see a final
kill and a bed break. A difference report is sent privately and classified (RUST_PLAN §6.3).

## 7. Exit criteria

| Criterion (RUST_PLAN §7 P6) | Made precise |
|---|---|
| Feature tests ported and green | V1: 7 of 7 `features` tests mirrored, 52 expectations each side (minus documented host-only ones), green; in the test parity matrix in CI |
| Network behavior identical (requests logged) | V4: on every generated session the Rust state machine requests exactly the C++ URLs in the same order, the logs written and compared; the transport is the C++ one, unchanged; live, every `id.begin` compares the URL |
| Working agreements | Shadow mode in the DLL (§11 / §6.3) with diagnostics; C++ not removed (§11.4); ABI versioned (§11.5); falsification recorded (§11.6); docs updated (§11.7) |

When they hold, P6 is marked ✅ and **P7 becomes the next phase**. RUST_PLAN §7 then records that
P7 begins with the services switch once L23 holds (§8).

## 8. After P6

1. **Release** with L22 + L23 (§6.4).
2. **Services switch** (first step of P7, gated by L23): the Rust services drive, the C++ services
   stand by for one release, then go (§11.4). The transport decision (§3.6) is made then.
3. **P7 — UI.**

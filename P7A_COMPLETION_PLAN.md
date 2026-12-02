# P7A completion — removing the C++ services (plan)

The last step of subphase P7A of [RUST_PLAN.md](RUST_PLAN.md) §7 ("the C++ services remain as standby
for one release and are then removed"; [P7_PLAN.md](P7_PLAN.md) §7 item 2). Written before any code
of this pass, after an audit of the committed switch (§1), as RUST_PLAN §11.2 requires. **P7B is
planned separately ([P7B_PLAN.md](P7B_PLAN.md)) and implemented only after this completion; P7C is
not part of this pass.**

| | |
|---|---|
| **Scope (P7_PLAN §7.2)** | Freeze the generated sessions' results (the quiescent identity sessions and the utility sessions, from the C++ services) as a reference; remove the C++ utilities and identity logic, the standby, the fallback mode and the P6 shadow; the identity façade keeps only the view (until P7C) |
| **Exit criteria (RUST_PLAN §7, P7_PLAN §8)** | "No regression for one release" (L24), then "the C++ services removed": every instrument green against their frozen results |
| **Constraints** | Behavior-preserving (§11.3): what the user sees, sends and keeps is what the Rust services decide today, unchanged. No threshold, wording or layout change except the Diagnostics row that described the standby. Every file format unchanged; the C ABI unchanged (ABI 4). Not in the release that switched (§11.4: the switch shipped in 1.0-dev.23). A Rust failure must not crash or stall the game |
| **Baseline** | `git archive HEAD` (`31e2d00` = 1.0-dev.23: the switch `666e37a` plus release commits), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`), one configure |

---

## 1. Audit

### 1.1 The switch, re-verified on the committed tree

| Claim (P7A report) | Re-run on the baseline | Result |
|---|---|---|
| V1, V2: Rust-driven sessions equal the C++-driven ones; the standby agrees | `VigilServices --switch --count 1000` | 500 quiescent sessions also run C++-driven: **31 367 lines identical**; 696 350 utility calls answered by Rust; 61 378 identity sections, every view checked; 757 728 results compared with the C++ standby; 1 554 requests; **0 differences**, 0 stuck workers (free-running sessions vary by a few sections run to run: the P7A report had 61 374) |
| P6: the C++ services and the Rust services through the ABI agree | `VigilServices --generate --count 1000` | 797 635 events, 1 612 requests (888 Mojang, 724 Bordic), **0 differences** |
| Gates | CTest, suites | §1.4 |

### 1.2 The live evidence

| Item | Finding |
|---|---|
| The switch release | `666e37a` ("Services switch to Rust driving") committed; `version.yaml` 1.0-dev.23 with `run: true` — **the switch shipped in 1.0-dev.23** |
| L24 (no regression for one release) | **Not reported.** LIVE_VALIDATION §2 lists L24 as 🆕; no checklist block, no difference report, no regression report |
| The user's instruction (2026-12-01) | "Proceed directly with P7A completion … remove the C++ services implementation, standby machinery, fallback mode, and remaining P6 shadow infrastructure" |

**Conclusion.** RUST_PLAN §11.4 holds (the switch shipped in 1.0-dev.23; the removal ships in a later
release). The live half of P7A's exit criterion — L24 — **was not reported before this pass**; the
completion proceeds on the user's explicit decision, which this plan records rather than treats as met.
Consequence: the release that carries this pass is the first in which the Rust services run without a
C++ partner *and* the first whose live run is reported; its live item (**L25**) therefore includes
everything L24 asked for, and a regression found there is fixed in Rust (there is nothing to fall back
to). LIVE_VALIDATION records L24 as "not reported; superseded by L25".

### 1.3 Findings

| # | Finding | Consequence for this pass |
|---|---|---|
| C1 | L24 was not reported (§1.2) | Recorded; L25 carries L24's checks |
| C2 | **A defect of the switch**: with the standby off (`"diagnostics.servicesShadow": false`, hidden, default on) the **Party Queue Detector never runs**. `UtilitiesRuntime::update` reads `queue_.active()` and `queue_.maxPartySize()`; the mirrors answer those getters from the C++ object, which with the standby off is never called (P7A V6 asserted exactly that) — so `active()` stays false. Default settings were never affected (the standby is on), so the live checklist could not see it | Fixed by the completion: without C++ objects the clients must read the getters from the Rust state. The services script gains two queries (`aw.state`, `qp.state`; §3.2); a test drives the queue detector with no C++ object at all (V5) |
| C3 | The C++ services are used beyond the DLL: the **preview** seeds its identity screens through the C++ service and a fake fetcher; the **features** suite (7 tests) tests the C++ objects; `VigilServices` writes `parsers.txt` from the C++ text functions; the **generator** drives the C++ objects; `services_shadow_tests`; the UI calls `identity::uuidVersion` (Players → Identity, a player the service has not seen) | Each moves to the product path — the Rust services through the DLL's driver (§3.5) — as the engine suites moved to the engine host at the P5 completion. `uuidVersion` / `normalizeUuid` stay as UI helpers (pure, 20 lines; their C++ results stay checked against the frozen `parsers.txt`) until P7C |
| C4 | What the UI reads: `identity::Service::instance()` (`find`, `findByName`, `nicked`, `stats`, `requestSkinLookup`), `identity::settings()`, `lookupName`, `uuidVersion`; `utilities::settings()`, `Activity`, `liveState()` | The façade keeps exactly this API, over the view; settings registration, `Activity`, `LiveState` stay (B5 of P7_PLAN) |
| C5 | Without C++ services there is no take-over partner | A Rust failure **restarts fresh Rust services once per game start**; a second failure stops them for that game start (P5 completion's engine rule, §3.4) |
| C6 | The generated sessions' full streams are 65 MB (13 MB compressed) — too large to commit | The reference holds **one digest line per session** (all 1 000 utility sessions, all 500 quiescent identity sessions) and the **first 100 generated and 50 identity sessions in full** (1.5 MB compressed; §3.3) |
| C7 | The activity log's events (`act.*`) carry the wall-clock time the C++ `Activity` read | They are left out of the frozen digests; `Activity` stays C++ (UI data), so the harness keeps comparing it with its Rust twin **live**; the full frozen sessions still replay them exactly |
| C8 | `parsers.txt` and `nick-pool.txt` were written by C++ text functions that go; `settings.json` is written by the settings registration that stays | The first two become frozen fixtures (read by the Rust tests; the `uuid` lines also by the C++ UI helpers); `settings.json` is still checked against the C++ registration |
| C9 | The ABI needs no change: utilities through `vigil_rs_services_run`, identity through ABI 4 | **ABI 4 unchanged**. Dropping unused functions (the engine's shadow-role pair) would change the ABI for no behavioral gain (as decided at the P5 completion) |
| C10 | `.gitattributes` is still untracked (P4 A8) | Unchanged: repository policy is the user's |

### 1.4 Audit results

Filled in from the baseline run (§1.1): see the report, §1.

## 2. What "the C++ services removed" means

| Removed | Kept (and why) |
|---|---|
| `utilities::AutoWho`, `PartyChatDetector`, `QueuePartyDetector`, `matchesWhoTrigger`, `maxPartySizeFromMode`, `isQuickBuyMenu`, `stripFormatting`/`lower`/`trim` | Settings registration; `Activity`, `LiveState`, `kindName` (UI data, until P7C); the result types `PartyAnnouncement`, `QueueParty`, `QueueResult` (what the clients return) |
| The C++ identity service: worker, jobs, fetch, `observeLocked`, `chatLocked`, completion, the replay mode, the tap and `TapEvent`, the parsers (`std::regex`), `base64Decode`, `decodeTextures`, the nick pool in C++ | The **façade** `identity::Service::instance()`: its changing calls go to the driver, its reads read the **view**; settings, `Config`/`currentConfig`, `Profile`, `ServiceStats`, `lookupName`, `uuidVersion`/`normalizeUuid` (UI helpers); `nick_skins.inc` (the Rust crate includes it) |
| The standby, the take-over, the difference report (`ServicesDriver`'s C++ side); the mirrors' C++ objects | The **driver** (`services_driver.*`) with one implementation: Running / Restarted / Stopped / Unavailable; the clients (were the mirrors) |
| The P6 shadow (`services_shadow.*`), `diagnostics.cppServices` and `diagnostics.servicesShadow` | `rust_services.*`, `rust_identity.*`, the script tokens, `decodeView`, `parseIdentityEvent` (the harness reads tapped streams), `maskSecrets` (harness outputs) |
| The C++ utilities' digests, `ServicesAccess::makeService`/`setClock`/`takeOver`/`copyState`/`makeStandby`/`replay` | The identity digests over the façade (the view check), `applyView`, `setDriver`, a private façade for tests, the `Activity` digest (live comparison) |
| `VigilServices --generate`, `--switch`, `--switch-bench`, `--bench` (P6), `services_parity.py`'s C++ run; CTest `services_switch` | `VigilServices --reference` (the product path against the frozen results), `--replay` (frozen scripts through the ABI), `--bench` (the driver), `--fixtures`; `services_parity.py` (frozen scripts natively and through the ABI); every Rust test |

## 3. Design

### 3.1 The identity façade

`identity::Service` keeps its name and its public reads, so the 12 UI call sites do not change. It holds
the view — profiles, name index, queue, announcements, statistics, the job in flight — and nothing
else; `observe`, `requestSkinLookup`, `onChatLine`, `resetGame`, `takeAnnouncements` and `stop` go to
the driver (without one, or with the services stopped, they do nothing: no request is made, nothing
changes). The view is applied in the Rust tap and checked against each section's digest, as since
the switch.

### 3.2 The utilities: clients

The mirrors become **clients**: each call is written as its services-script event (the same bytes
as before), answered by the Rust services through the driver, and the value read from the result
line. A call the services do not answer (stopped, unavailable) returns what an idle service returns
(nothing due, no party, size 0); a result the client cannot read is a Rust failure. The getters the
runtime reads — `AutoWho::enabled`/`pending`, `QueuePartyDetector::active`/`maxPartySize` — become
two script queries, `aw.state` and `qp.state`, which read the Rust state and change nothing (C2).

### 3.3 The frozen reference (`tests/fixtures/services-reference/`)

Recorded from the baseline (the C++ services of 1.0-dev.23) by `tools/ci/services_reference.py
freeze`, committed, never regenerated silently (as `engine-reference`).

| File | What the C++ services produced | Compared by |
|---|---|---|
| `sessions-1000-20261130.txt` | One line per session: `u` — the utility calls of `VigilServices --generate --seed 20261130` session *n* (`act.*` left out, C7): line count and FNV-1a digests of the events and of the C++ results; `i` — each quiescent identity session of `--switch` (one counting clock; C++-driven = Rust-driven in that run) | `VigilServices --reference` (CTest `services_mode`): every session regenerated through the DLL's clients, driver and threaded Rust service must give the same events and results |
| `generated-100-20261130.{script,expected,requests}.txt.gz` | The first 100 generated sessions in full: events (free-running identity interleavings included), the C++ results, the requests | `services_parity.py`: natively (`vigil-services run`) and through the ABI (`VigilServices --replay`): byte-identical results and requests; the digests of the full files equal the digest lines |
| `identity-50-20261130.{script,expected}.txt.gz` | The first 50 quiescent identity sessions in full | The same; and the line-level diagnosis of a `--reference` difference |

### 3.4 The driver with one implementation

| State | When | Utilities | Identity | The façade |
|---|---|---|---|---|
| **Running** | The Rust services started | Rust answers every call | The threaded Rust service with the C++ transport (P7_PLAN §3.5) | The view, checked on every section |
| **Restarted** | The Rust services failed (a caught panic or refusal in a call, a panic on the Rust worker, a view that does not match, a result a client cannot read) and fresh ones started — at most once per game start | Fresh state (as after a world change) | A fresh service; the old handle freed without waiting (a request in flight completes against it and is dropped) | Replaced by the fresh service's full view: players are observed again as the game sees them |
| **Stopped** | A second failure, or the restart failed | Idle answers | Calls ignored, no request | Keeps what it shows (cleared if the failure was a broken view) |
| **Unavailable** | The Rust services could not start | Idle answers | Calls ignored | Empty |

Lock order unchanged: the Rust service's lock → the façade's lock; a restart takes the driver's lock
exclusively and never holds the façade's while freeing a handle (the Rust side's `free` waits for a
section in progress and then calls no tap). Nothing at process exit touches a Rust handle (P7_PLAN B7).

### 3.5 Tools and tests on the product path

| Was | Becomes |
|---|---|
| `tests/services_generator.h`: C++ objects record (event, C++ result) | The same actions through the clients and the driver, recorded as (event, Rust result); the identity sessions with the Rust service driving the façade (one counting clock when quiescent); `Activity` beside its Rust twin, compared live |
| `features` (7 tests on the C++ objects) | The same 7 tests, names and expectation counts, **driving the Rust services through the driver** (the façade's view for identity); `uuidVersion`/`normalizeUuid` on the UI helpers |
| `services_shadow_tests` (19) | `services_tests`: clients answered by Rust; the C2 regression; the view; restart, stop, unavailable; the hostile chat line (A10); masking; cost |
| `VigilServices --all` (C++ vs Rust), `--switch` | `--all` = `--fixtures` + `--reference` |
| `services_parity.py` (C++ run vs native Rust) | The frozen full sessions natively and through the ABI |
| The preview seeds the C++ service | The preview starts the driver with its fake transport (the same demo states) |

### 3.6 Diagnostics

The card keeps the row **Services** (same position, same height): "Rust · N events · verified", "Rust ·
restarted", "stopped", "unavailable" (preview: "in game only"); the tooltip says what runs and the view
check, with the counts. The report's `[Rust services]`: state and reason, restarts, utility calls,
identity sections, views checked, requests, cost per pump, library and ABI.

### 3.7 Settings

`diagnostics.servicesShadow` and `diagnostics.cppServices` are no longer registered; a `config.json`
that holds them keeps them (unknown keys are written back), and they do nothing.

### 3.8 Build

`vigil_services` = the C++ side that stays (transport, façade, settings, `Activity`/`LiveState`);
`vigil_services_driver` (was `vigil_services_shadow`) = clients, digests, the Rust wrappers and the
driver over `vigil_rs.lib`. `feature_tests` needs the driver, so it builds with `VIGIL_RUST_ENGINE`.

### 3.9 The Rust side and the ABI

`vigil-services`: the two queries (`aw.state`, `qp.state`) and their tests; comments that mention the
standby or the take-over. ABI 4, its layout digest and "(Vigil Rust engine, C ABI 4)" unchanged.

## 4. Inventory

| # | Work | Where | Verified by |
|---|---|---|---|
| W1 | Freeze the reference from the baseline | `tests/fixtures/services-reference/`, `tools/ci/services_reference.py` | V2, V3 |
| W2 | Queries in the services script | `vigil-services` `script.rs`, `tests/queries.rs` | V7 |
| W3 | Remove the C++ utilities and identity logic; the façade over the view | `src/utilities/*`, `src/identity/*` | V1, V4 |
| W4 | Clients; the driver with one implementation; delete the P6 shadow | `src/shadow/services_*`, `rust_*` | V3–V6 |
| W5 | DLL: settings, start, flush, status | `src/game/runtime.*`, `utilities_runtime.*` | V8, V9 |
| W6 | Diagnostics row and report | `src/ui/app.h`, `page_status.cpp` | V9, V10 |
| W7 | Generator, features, services tests, VigilServices, preview | `tests/*`, `tools/*` | V2–V6, V10 |
| W8 | `services_parity.py`, test parity matrix, CMake, CI | `tools/ci/*`, `tests/test-parity.json`, `CMakeLists.txt`, `validate.yml` | V11 |
| W9 | Docs: this plan, the completion report, RUST_PLAN (P7A ✅), ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L24, L25), TECH_DEBT, README, rust/README, fixtures READMEs | — | `validate_repo links` |

## 5. Validation

| # | Requirement | Method | Pass |
|---|---|---|---|
| V1 | The C++ services are gone | No `AutoWho`/`PartyChatDetector`/`QueuePartyDetector` class, no `std::regex`, no worker, no `replay`, no `TapEvent`, no standby/take-over/`cppServices`/`servicesShadow`/`ServicesShadow` in `src`; grep table in the report | None left |
| V2 | The Rust services still reproduce the C++ services on frozen events | `services_parity.py`: 100 generated sessions (≈ 80 000 events, free-running interleavings included) and 50 identity sessions, natively and through the ABI; requests; digests of the full files = the digest lines | Byte-identical |
| V3 | The product path reproduces the C++ services on whole sessions | `VigilServices --reference --count 1000`: 1 000 utility sessions through the clients and the driver, 500 quiescent identity sessions through the driver and the threaded service — events and results = the frozen digests; 500 free-running sessions: the tap replays to its results, every view checked, the transport's requests = the sections' URLs; `Activity` = its Rust twin | Identical; 0 restarts |
| V4 | The C++ suites still say what they said | `features`: 7 tests, the same names and counts, through the driver; `test_parity.py` complete | Green, counts identical |
| V5 | Clients | `services_tests`: every call answered by Rust; the queue detector and Auto Who with no C++ object (C2); idle answers when stopped or unavailable | Green |
| V6 | Failures | `services_tests`: a panic in a utility call, a worker panic, a broken view, an unreadable result: one restart, fresh services that answer, the façade = the fresh view; a second failure stops; the in-flight request of an abandoned worker changes nothing | Green |
| V7 | The queries | `queries.rs`: they parse, print, answer the getters and change nothing | Green |
| V8 | A10 | The hostile chat line through the driver: no exception, no counter | Green |
| V9 | Diagnostics and settings | The status mapping; preview Status page; an old `config.json` with both removed keys loads and keeps them | Only the intended text differs; keys kept |
| V10 | User experience | Preview screenshots of every page, baseline vs this pass, two baseline runs for the noise mask | No difference outside clock-driven regions and the Services row |
| V11 | Build, binary, gates | CI-equivalent clean build; full CTest; `--self-check`; DLL marker, imports, TLS (no callback); `cargo fmt --check`, `clippy -D warnings`; `/W4 /WX`; `validate_repo`; `VigilParity` hash | Green; differences recorded |
| V12 | Engine untouched | `engine_parity`, `shadow_mode`, `shadow`, `VigilParity` twice = `BD8432B1…3FDFBB`, golden replay | Unchanged |
| V13 | Falsification | §6 | Each fault caught |

## 6. Falsification plan

Each fault alone in a sandbox copy, rebuilt, the instrument run, the file restored.

| # | Fault | Expected to be caught by |
|---|---|---|
| F92 | Rust: Auto Who cooldown 3 000 → 2 999 ms | V3 (`u` digests), V2 (frozen replay) |
| F93 | Rust: Bordic URL `range=100` | V3 (`i` digests), V2 |
| F94 | Rust: `qp.state` answers `active` from the wrong field | V5 (C2 regression test), V7 |
| F95 | C++ client: `qp.poll` reads the requeue flag from the wrong token | V3, V5 |
| F96 | C++ driver: the view not checked | V6 (broken view: no restart) |
| F97 | C++ driver: no restart (a failure stops at once) | V6 |
| F98 | The frozen digest file: one digit of one session | V3 — the reference is really read |
| F99 | A full frozen file: one byte of one result | V2 — the reference is really compared, and the digest cross-check |
| F100 | The features suite: the driver not started (the façade answers nothing) | V4 |

## 7. Criteria

| Criterion | Evidence |
|---|---|
| L24 | **Not reported**; the completion proceeds on the user's instruction (§1.2); L25 carries its checks |
| The C++ services, the standby, the fallback mode and the P6 shadow are removed | V1 |
| What the user sees, sends and keeps is unchanged; formats and ABI unchanged | V2–V4, V9, V10, V12 |
| Every retained instrument green against the frozen C++ results | V2, V3 |
| Failures handled without the C++ services | V6, V8 |
| Gates green; falsification recorded; docs updated | V11, V13, W9 |

When all hold (with L24 recorded as above), RUST_PLAN marks **P7A complete** and **P7B** becomes the
next subphase ([P7B_PLAN.md](P7B_PLAN.md)).

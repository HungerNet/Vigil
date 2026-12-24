# P7 — Services switch and UI (plan)

Phase P7 of [RUST_PLAN.md](RUST_PLAN.md) §7: **the services switch, then the UI**. Written before any
code of this pass, after an audit of the completed P6 work (§1) and of the UI's scope (§2), as RUST_PLAN
§11.2 requires. **P8 is not part of this pass.**

| | |
|---|---|
| **Scope (RUST_PLAN §7)** | "First the services switch: the Rust services may now be promoted to driving status. The C++ services remain as standby for one release and are then removed. After the switch, port widgets, pages, HUD, theme, fonts, and the preview harness to Rust" |
| **Exit criteria (RUST_PLAN §7)** | Services: "no differences in the shadow release (L23), then no regression for one release". UI: "preview screenshot diffs within tolerance on every page × 3 themes × 2 scales; keyboard and a11y tests ported" (minor visual differences that change no function, accessibility, workflow or visual identity are acceptable) |
| **Decision of this plan** | P7 is **split into three subphases** (§2.3): **P7A** services switch (and, one release later, the removal of the C++ services), **P7B** UI toolkit and the Rust preview harness, **P7C** pages, HUD, app shell and the UI switch |
| **This pass** | **P7A, the switch step** (§3–§7): the Rust services drive Vigil, the C++ services stand by. P7A's removal step, P7B and P7C are later passes |
| **Constraints** | Behavior-preserving (§11.3): what the user sees, sends and keeps is what the C++ services produced — the switch changes which implementation decides, nothing else. No C++ service code is removed (§11.4). Every file format unchanged; the C ABI gains functions and a struct, so it is versioned (ABI 4, §11.5). Every new Rust entry point catches panics, and so does the Rust worker thread (RUST_PLAN §5). The engine path is untouched |
| **Baseline** | `git archive HEAD` (`e2f4534` = P6 `612920b` + `rust/.cargo/config.toml` restored + the RUST_PLAN P7 row and `version.yaml` 1.0-dev.22), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`), one configure |

---

## 1. Audit of P6

### 1.1 What P6 claimed, and what is re-checked

P6 is complete per [docs/history/RUST_P6_REPORT.md](RUST_P6_REPORT.md). Its claims are re-run on a clean
build of `HEAD`, not taken from the report.

| Claim | Re-check |
|---|---|
| `vigil-services` equals the C++ services (text functions, 1 000 generated sessions, every request) | CTest `services_mode`, `services_parity` |
| The shadow in the DLL records, compares, stops safely | CTest `services_shadow` (9 / 32) |
| Feature tests mirrored (7 / 52) and in the test parity matrix | CTest `test_parity`, `features` |
| Engine untouched | CTest `engine_parity`, `shadow_mode`, `shadow`; `VigilParity` twice = `BD8432B1…3FDFBB`; golden replay |
| ABI 3 in the shipped DLL; imports unchanged | the "C ABI 3" marker; size; TLS directory |
| Gates | CTest 15/15; `/W4 /WX` clean; `cargo fmt --check`, `clippy -D warnings`; `--self-check`; `validate_repo` |
| Nothing changed since the pass | `git diff 612920b HEAD` (line endings ignored) |

### 1.2 The live evidence (the gate of the switch)

| Item | Finding |
|---|---|
| L22 (the Rust engine alone, the release after the P5 completion) | ✅ on the user's report, run in the release that carries P6 (1.0-dev.22): no regressions |
| L23 (the Rust services beside the C++ services) | ✅ on the user's report (1.0-dev.22): *Services shadow* without a difference, no regression. Per-session event counts were not reported; no difference report exists, so nothing needs classifying (RUST_PLAN §6.3) |
| The user's conclusion | "Rust services ready for promotion" |

**Consequence.** RUST_PLAN §7 P7's first criterion — "no differences in the shadow release (L23)" — is
met, so the switch may proceed. Its second — "then no regression for one release" — can only be met
by the release that carries this pass (the new live item **L24**, §6.4); the removal of the C++
services waits for it (§11.4).

### 1.3 Audit findings

| # | Finding | Consequence |
|---|---|---|
| B1 | The P6 commit (`612920b`) deleted `rust/.cargo/config.toml` again; `6f0e684` restored it. A checkout of `612920b` alone fails CMake's guard (P5_PLAN A2). `HEAD` is correct | Recorded. The guard did its job; the report recommends committing with `git add -A` checks for that file |
| B2 | The P6 commit shows whole-file diffs of `host.cpp`, `view.cpp`, `rust_engine.cpp`, `engine_world.h` and the engine reference: line endings only (`--ignore-cr-at-eol`), except the documented `checkRustLibrary` factor-out in `rust_engine.cpp` | No engine behavior changed (confirmed by the parity runs, §1.4) |
| B3 | A10 (TECH_DEBT): `parseBedBreak` can throw `regex_error` past the JNI native. TECH_DEBT scheduled the fix "right after P6 … or by the services switch" | The switch makes the Rust matcher (linear, cannot throw) decide. But the C++ standby replays every chat line, and the fallback and take-over paths run the C++ service live: **`Service::onChatLine` catches the parser's `regex_error` and treats the line as no counter line** — what the Rust matcher answers on it. A one-line, separately tested change (§3.8) |
| B4 | The UI reads `identity::Service::instance()` directly in 12 places (`find` per visible player per frame, `stats`, `nicked`, `requestSkinLookup`) and `utilities::Activity` / `liveState()` | The identity service keeps its C++ API for the UI; behind it, the UI reads a **view** of the Rust state (§3.4), as it does for the engine since P5 |
| B5 | `Activity` and `LiveState` have no logic a decision depends on (P6 A9); they are UI data written by the runtime | They stay C++ and move with the UI (P7C); the Rust twins stay proven offline (`act.*` events) |
| B6 | The P6 Rust `Service` spawns its worker with `std::thread`; the DLL has no TLS callback today (120 bytes of static TLS) | Measured after the build (§4 V12): the switch must not add a TLS callback. If Rust's thread spawn adds one, the host creates the worker thread and runs the Rust worker loop on it |
| B7 | `Runtime::shutdown` has no caller (P6-3); at exit the function-local statics are destroyed after `ExitProcess` ended every other thread | Nothing that is destroyed at exit may take a Rust lock (a killed worker could hold it): the driver leaks its Rust handles at exit (§3.7) |

### 1.4 Audit results

Run on a separate copy of `HEAD` (`git archive`, `e2f4534`), one configure, NMake Release, `/W4 /WX`,
DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON`.

| Check | Result |
|---|---|
| Build | no warning, no error |
| CTest | **15/15 passed** (1 150 s; `engine_parity` 804 s, `shadow_mode` 150 s, `services_mode` 54 s, `services_parity` 70 s) |
| Suites | detection 30 / 137, features 7 / 52, records 11 / 78, validation 10 / 199, ui_logic 5 / 60, shadow 13 / 62, services_shadow 9 / 32 — exactly the P6 report's |
| Services | `VigilServices --all --count 1000`: fixtures identical; 1 000 sessions, 797 639 events, 1 613 requests (889 Mojang, 724 Bordic), 0 differences, 0 stuck workers — exactly the P6 report's numbers |
| `VigilParity` twice | byte-identical, SHA-256 `BD8432B1…3FDFBB` — the value P3A–P6 recorded |
| Golden trace | `VigilReplay --expect`: the outcome matches |
| `Vigil.exe --self-check` | `"ok": true` (1.0-dev.22) |
| The DLL | 4 741 120 bytes (= the P6 report's), contains "(Vigil Rust engine, C ABI 3)"; TLS directory 120 bytes, **no TLS callbacks** |
| Rust gates | `cargo fmt --check`, `clippy --all-targets -D warnings` clean; `cargo test` (CTest `rust_tests`) passed |
| `validate_repo` | metadata (1.0-dev.22), links (43 files), golden (600 frames), engine globals (36 files): ok |
| Since the pass | `git diff --ignore-cr-at-eol 612920b HEAD`: `rust/.cargo/config.toml` restored, the RUST_PLAN P7 row reworded, `version.yaml` 1.0-dev.22 — nothing else |

**Conclusion: P6 is complete** — every claim of its report holds on the committed tree — **and its live
gate is met** (L23, with L22, on the user's report). The services switch may start.

## 2. The UI: scope audit and the split of P7

### 2.1 What "the UI" is

| Part | Files | Lines | Nature | Platform surface |
|---|---|---|---|---|
| Render backend | `gfx.*`, `font.*` | 1 254 | Immediate-mode drawing over OpenGL 1.x in the game's context; GDI glyph rasterization into an atlas | 169 `gl*` calls (state saved and restored around every frame), 13 GDI font calls |
| Toolkit | `widgets.*`, `theme.*`, `icons.*`, `anim.h`, `motion.h`, `sound.*` | 2 691 | Controls, keyboard focus, numeric entry, scrolling; 3 themes and the theme editor; vector icons; motion; synthesized sounds | `PlaySound` (14), clipboard (9) |
| Pages and shell | `app.*`, `pages.h`, `page_*.cpp` (9), `onboarding.cpp` | 5 252 | The rail, top bar, keyboard routing, every page | Clipboard, shell (through `Host`) |
| HUD | `hud.*` | 411 | Notifications, briefing, notices drawn over the game | — |
| UI services | `records.*`, `search.cpp`, `suspicion.*` | 1 029 | Save/export/import, global search, the suspicion language | Clipboard (`CF_HDROP`) |
| **Total** | 35 files | **10 637** | | |
| Harness and tests | `tools/preview` (733), `ui_logic_tests` (5 tests / 60 expectations), CI UI smoke (informational) | | Renders every page offscreen with a simulated host | |

What the UI reads and edits today: the engine model (the view of the Rust engine) and the engine
declaration; the settings registry (`core/settings`, bound into widgets); the marks store and the saved
profiles (`detection/snapshot`); the identity service and the utilities' activity log and live state;
the runtime through `Host` (status, traces, faces, folders, reports). Live-only behavior: GL state in
the game's context, input through the game's window procedure (L14), `PlaySound` (L15), clipboard
import (L16).

### 2.2 Options

| Option | Assessment |
|---|---|
| One phase (switch + whole UI) | The switch needs its own standby release and the UI cannot ride along: the services would be removed at the earliest one release after the switch, while a 10.6 k-line port is in progress. One pass of 10.6 k lines + a harness + a switch is more than twice the engine port, which itself had to be split (P3A/P3B) |
| Two (services / UI) | Separates the live-gated switch from the UI. But the UI phase would still mix two kinds of proof: pixel parity of drawing primitives, fonts and themes (a toolkit difference shows on every page) and the parity of pages, workflows and the data boundary — a page difference could not be told from a toolkit difference |
| **Three (services / toolkit / pages + switch)** | Each subphase has one kind of proof and its own exit criteria; the toolkit is proven before any page is drawn with it, so a page difference is a page difference |
| Four or more (e.g. pages split by group) | The pages are homogeneous — one file per page on the same toolkit and data boundary; splitting them gains no validation clarity, only passes |

### 2.3 Decision: P7A, P7B, P7C

| Subphase | Scope | Exit criteria | Why separate |
|---|---|---|---|
| **P7A — Services switch** (this pass: the switch) | The Rust services drive (utilities, identity with its worker); the C++ services stand by for one release (compared on every event; the take-over partner); **then** (P7A completion) the C++ services are removed and their generated-session results frozen as a reference, as the engine's were | Switch: §8 of this plan (offline proof, falsification, gates). Live: no regression for one release (**L24**). Completion: C++ services removed, every instrument green against their frozen results | Its own live gate and release cadence (switch release, removal release). Scope: utilities, identity, the C ABI, the harness |
| **P7B — UI toolkit and the Rust preview harness** | The render backend (GL 1.x, the GDI glyph atlas), themes, icons, motion, sounds, widgets with focus and numeric entry; the Rust preview harness rendering a toolkit gallery and the preview's fixed scenes; `ui_logic` tests ported | Gallery and primitive screenshots × 3 themes × 2 scales within tolerance of the C++ toolkit's; `ui_logic` mirrored by name (test parity matrix); no switch (nothing in the DLL changes) | Pixel-level proof of what every page is built from; offline only |
| **P7C — Pages, HUD, shell; the UI switch** | Every page, the HUD, onboarding, the app shell, records/search/suspicion; the data boundary (the Rust UI reads the Rust engine and services directly; the settings registry, the marks store and the saved profiles reached as P7C's audit decides); in the DLL: the Rust UI drives, the C++ UI stays as a hidden fallback for one release, then is removed with the engine model and the views | RUST_PLAN §7's UI criteria on every page × 3 themes × 2 scales; keyboard and a11y tests; live checklist (L14–L16, a new UI item); then no regression for one release and removal | A UI cannot run in shadow mode (two UIs cannot draw one frame): its switch is a fallback switch, and its proof is per page |

**Rationale (recorded in RUST_PLAN §7):** scope (10.6 k lines, twice the engine port), validation
clarity (one kind of proof per subphase), risk (the live-gated services switch is isolated from an
offline port; the toolkit is proven before the pages that depend on it), and release cadence (the
services need a standby release that a UI port cannot share). Three is the fewest subphases that
satisfy all four.

## 3. P7A — the services switch (this pass)

### 3.1 Modes

| Mode | When | Drives | Beside it |
|---|---|---|---|
| **Rust** (default) | `diagnostics.cppServices` off | The Rust services: the utilities through `vigil_rs_services_run` (synchronously, per call), the identity service as the Rust threaded `Service` (its own worker) | The **C++ standby** (`diagnostics.servicesShadow` on): the C++ utility objects receive every call, a C++ identity service replays every section the Rust one ran; every result compared |
| **C++** (fallback, hidden) | `diagnostics.cppServices` on | The C++ services, exactly as in 1.0-dev.22 | The P6 shadow (the Rust services compared) |
| **Took over** | A Rust failure in Rust mode | The C++ services, from the Rust services' last state | — |

Both settings are hidden (no group), read at start, kept in `config.json`, documented by the live
checklist. `diagnostics.servicesShadow` keeps its key: off means no second implementation in either
mode (the P5 precedent for `diagnostics.engineShadow`).

### 3.2 Utilities

`UtilitiesRuntime`'s three objects stay behind their mirrors (`shadow/services_script.h`), which gain a
driving path: a call is written as its services-script event, run through the Rust services (one ABI
call), and the **return value is read from the Rust result line**. With the standby on, the C++ object
runs the same call first and its result line must equal Rust's (results include the state digest).
`fn.mode` and `fn.quickbuy` are driven the same way at their call sites. `Activity` and `LiveState`
stay C++ (B5).

### 3.3 Identity: the Rust service drives

* **The Rust threaded `Service`** (P6, unchanged in behavior) runs in the DLL behind a new ABI handle
  with **host callbacks**: the settings (`identity::currentConfig()`, read from the registry when a
  section reads them, as C++ does), the **transport** (§3.5), the "identity" log channel, a clock (the
  system clock; tests inject one), the 150 ms pause, and a **tap**.
* **The tap.** Every section the Rust service runs under its mutex hands the host its services-script
  event (with the settings and clock value it read and the fetch result), its result (with the state
  digest) and the **view lines** of what it touched — the same events as the C++ tap of P6, now
  produced by Rust. The Rust tap and `Services::apply` share one formatter, so a tapped stream replays
  through the native runner to the same results (V3).
* **The view (§3.4)** is applied in the tap, under the façade's lock, before the section ends.
* **The standby** replays the tapped events, in order, once per pump, on a private C++ identity service
  in *replay mode* (no worker, no registry, no clock, no log: the recorded values), and compares each
  C++ result line with the Rust one (B3: a chat line MSVC's regex gives up on cannot throw here).

### 3.4 The view: the UI reads the Rust state through the C++ API

`identity::Service::instance()` becomes a façade with a *driver*: its calls that change state
(`observe`, `requestSkinLookup`, `onChatLine`, `resetGame`, `takeAnnouncements`, `stop`) go to the Rust
service; its reads (`find`, `findByName`, `nicked`, `stats`) read a copy of the Rust state, updated from
the view lines of every section: the globals (statistics, the queue, announcements, the job in flight),
every touched profile in full, the name index entry. After every update the façade's digest over the
same scope must equal the digest in the Rust result line — **the view is checked on every section**,
as the engine view is after every call. A view that does not match is a Rust failure (§3.6).

### 3.5 Transport: decided — the C++ transport, injected

The Rust service's fetcher is the C++ `net::get` (WinHTTP: HTTPS only, no cookies, generic agent, 8 s
timeout, 1 MB cap), passed as a host callback. Reasons: the switch then changes exactly one thing —
which implementation decides what to request — while every byte on the wire comes from the code L5/L23
ran live; a Rust WinHTTP port would add unsafe Win32 FFI to the DLL with no offline oracle (a shadow
cannot send); and the transport is platform code, which moves with the platform (P10) or when
`vigil-ffi` gains Windows bindings for the launcher (P8). Recorded in TECH_DEBT.

### 3.6 Failures, differences, take-over

| Event | What happens |
|---|---|
| A **difference** between the Rust result and the C++ standby's | Report `shadow/services-difference-<time>.txt` (driving: Rust; the key masked), the standby stops comparing; **the Rust services keep driving** (RUST_PLAN §6.3, the P5 rule: the standby is the oracle, not the driver) |
| A **Rust failure**: a caught panic or refusal in a call, a panic of the Rust worker (caught on its thread and reported), a view that does not match | **Take-over**: the C++ services drive from the Rust services' last state — the identity façade continues from the view (the job the Rust worker had in flight is queued again) and starts its own worker; the C++ utility objects continue from their standby state. Once per game start; Diagnostics says so; `runtime.log` names the reason |
| The standby's tap queue overflows (4 096 events between pumps), or the standby costs more than 1 ms per pump on average (200 pumps) | The standby stops; Rust keeps driving |
| The Rust services cannot start | The C++ services drive (Diagnostics: "C++ · Rust could not start") |

### 3.7 Threads and teardown

The Rust worker is the only new thread (the C++ worker no longer starts in Rust mode). Lock order is
always *the Rust service's lock → the façade's lock → the standby queue's lock*; nothing that holds the
façade's lock calls Rust. The tap and the callbacks are C++ functions that catch every exception. A
take-over frees the Rust identity handle without joining its worker (a request may be in flight for up
to 8 s): the worker finishes, finds the stop flag and exits; its later tap and log calls are ignored.
At process exit the driver never touches its Rust handles (B7).

### 3.8 A10, fixed (B3)

`identity::Service::onChatLine` (the C++ live path and the replay) catches the parsers' `regex_error`
and treats the line as no counter line — what the Rust matcher answers on that input. `parseBedBreak`
itself is unchanged (the fixture keeps its documented divergence). Test: the hostile line through the
C++ service, the Rust driver and the standby, with no exception and equal results; falsified.

### 3.9 The C ABI: version 4

| Addition | Purpose |
|---|---|
| `VigilRsIdentityHost` (context, `config`, `fetch`, `log`, `tap`, `clock` callbacks, `pause_ms`) | The host side of the Rust identity service; in the layout digest |
| `vigil_rs_identity_new / _free / _observe / _request / _chat / _reset / _take / _stop / _view / _status / _message / _selftest_panic` | The handle (thread-safe: the game, UI and worker threads use it; `_free` never waits) |
| `vigil_rs_identity_config_put`, `vigil_rs_fetch_put` | The callbacks' outputs, copied into Rust (nothing freed across the boundary) |

Every ABI 3 function and struct is unchanged. `BUILD_INFO` "C ABI 4".

### 3.10 Diagnostics

The row *Services shadow* becomes **Services** (same position, same card height): "Rust · N events ·
no differences", "Rust · difference found", "Rust · standby stopped", "Rust · standby off", "C++ · took
over from Rust", "C++ · Rust could not start", and in the fallback mode the P6 values prefixed "C++ ·".
The tooltip and the report's `[Rust services]` section add the view checks and requests compared.

## 4. Validation

| # | Requirement | Instrument |
|---|---|---|
| V1 | The switch is invisible: on the same session the Rust-driven services produce **the same event stream, results and requests** as the C++-driven services | `VigilServices --switch`: every quiescent identity session run twice with a deterministic clock (C++ driving as in 1.0-dev.22; Rust driving through ABI 4 with the transport callback) — the two streams identical line for line, the two request logs identical in order and bytes |
| V2 | The standby agrees with the driver on every event | `--switch` over ≥ 1 000 generated sessions (utilities driven per call; identity quiescent and free-running): zero differences; every `id.begin` URL equal; the Rust tap's requests = the transport callback's log |
| V3 | The tap is complete | The Rust-driven stream re-run through the script runner (ABI) and the native runner reproduces every result |
| V4 | The view equals the Rust state | Checked on every section (digest) in `--switch` and the tests; the final full digest of the view = the Rust service's |
| V5 | Take-over | `services_shadow_tests`: a Rust panic in a utility call, in an identity call and on the Rust worker, and a broken view: the C++ services continue from the Rust state (a scheduled `/who` still due; resolved profiles kept; the in-flight lookup completed by the C++ worker); a difference does **not** take over |
| V6 | Modes | The fallback mode is P6's shadow (its tests unchanged); standby off means no C++ call and no replay |
| V7 | A10 | The hostile line through all three paths: no exception, equal results (B3) |
| V8 | ABI 4 | `vigil-ffi` tests: the identity handle with callbacks; hostile inputs refused; a panic in a call poisons the handle; a worker panic is reported by `_status`; layout digest |
| V9 | Engine untouched | `engine_parity`, `shadow_mode`, `test_parity`, `VigilParity` hash |
| V10 | P6 instruments unchanged | `services_mode`, `services_parity`, fixtures |
| V11 | Cost | The driver per pump (utilities per call + standby) on generated pumps; the standby within its budget |
| V12 | Binary | "C ABI 4" marker; DLL imports and TLS directory compared with the baseline (no TLS callback) |
| V13 | User experience | Preview screenshots: every page unchanged except the Diagnostics row's text |
| V14 | Gates | Full CTest; `fmt`, `clippy -D warnings`; `/W4 /WX`; `--self-check`; `validate_repo` |
| V15 | Falsification | ≥ 8 faults, each caught (§5.5) |

## 5. Work plan

1. **Rust** — `vigil-services`: `view` (view lines), `script` (event formatter shared with the tap,
   result formatters shared with `apply`), `service` (tap, job in flight, worker panic caught, test
   hooks); tests. `vigil-ffi`: ABI 4; tests.
2. **C++ services** — `identity::Driver`, the façade (forwarding, view, take-over), replay mode,
   `requestUrl` and the completion steps factored (same order, same locks), the A10 catch, a test clock.
3. **C++ shadow** — `rust_identity.*` (ABI 4 wrapper), `services_driver.*` (the driver: utilities per
   call, identity callbacks, view check, standby replay and comparison, take-over, report, status),
   mirrors' driving path, the event parser and the view decoder in `services_script.*`; `vigil_rs.h`.
4. **DLL** — `Runtime`: `diagnostics.cppServices`, start/flush/status; Diagnostics row and report.
5. **Harness and tests** — `VigilServices --switch`; the generator's identity actions shared by both
   drivers; `services_shadow_tests` for V5–V7; CTest `services_switch`; CI.
6. **Falsification (§5.5)** — Rust side: a tap event without the clock read; a view line without the
   candidates; a wrong in-flight job on take-over; the URL `range=100` (driving: caught by V1 and V2);
   Auto Who cooldown 2 999 ms (caught by the standby); the driver returns the C++ value instead of
   Rust's (caught by a driver test: Rust must decide); the A10 catch removed (V7); the façade's digest
   check skipped (the corrupted-view test must fail).

## 6. Documentation

| Document | Change |
|---|---|
| `docs/history/RUST_P7A_REPORT.md` | New: the implementation report of this pass |
| RUST_PLAN | Status; §6.2, §6.3 (the switch); §7 (P7 split into P7A/P7B/P7C with the rationale; P7A switch done, live pending); §8 (verified in P7A); §10.8 |
| ARCHITECTURE | Layers, data flow, threads, persistence (report), modules, boundaries |
| VALIDATION | Layers, suites, §13 (the switch) |
| LIVE_VALIDATION | L23 ✅, L22 ✅ (the user's report); new **L24**; checklist; §6.4 |
| TECH_DEBT | A10 fixed; the transport decision; the standby; the façade/view |
| README, rust/README | Tools and modes |

### 6.4 Live (after the pass): L24

In the release that carries the switch, every session of the checklist: Diagnostics *Services* reads
"Rust · N events · no differences" with N growing; Auto Who, the party detectors and Fast Buy in Bed
Wars; a nicked player met with the skin denicker on (the owner resolved: a request through the Rust
service and the C++ transport); with a Bordic key both counters seen; announcements as before; *Tick
cost* and fps as before. Once, the fallback (`"diagnostics.cppServices": true`) reads "C++ · …".

## 7. After this pass

1. Release with **L24** (and the usual checklist).
2. **P7A completion** (one release later, no regression reports): freeze the generated sessions'
   results (quiescent identity sessions and the utility sessions, from the C++ services) as a
   reference; remove the C++ utilities and identity logic, the standby, the fallback mode and the P6
   shadow; the identity façade keeps only the view (until P7C).
3. **P7B**, then **P7C** (§2.3), each with its own plan.

*Since this plan:* the switch shipped in 1.0-dev.23; L24 was not reported and the P7A completion
proceeded on the user's decision ([P7A_COMPLETION_PLAN.md](P7A_COMPLETION_PLAN.md),
[docs/history/RUST_P7A_COMPLETION_REPORT.md](RUST_P7A_COMPLETION_REPORT.md)); P7B is complete
([P7B_PLAN.md](P7B_PLAN.md), [docs/history/RUST_P7B_REPORT.md](RUST_P7B_REPORT.md)); P7C is next.

## 8. Exit criteria

| Criterion | Made precise |
|---|---|
| P7A switch (this pass) | V1–V15 hold: the Rust services drive in the DLL with the C++ standby; offline, the Rust-driven sessions equal the C++-driven ones event for event and request for request, the standby agrees on ≥ 1 000 sessions, the view is verified on every section, take-over proven, falsification recorded, docs updated |
| P7A live (next release) | L24: no regression for one release (RUST_PLAN §7) |
| P7A complete | Live met and the C++ services removed (§7.2) |
| P7 complete | P7A, P7B and P7C complete |

**This pass can complete only the switch step.** P7A stays open until L24 and the removal; P7 until
P7C. P8 does not begin.

# Rust migration — P7A report: the services switch

Phase P7 of [RUST_PLAN.md](../RUST_PLAN.md) §7, first subphase. Plan: [P7_PLAN.md](../P7_PLAN.md).
**P7B, P7C and P8 were not started.**

| | |
|---|---|
| Status | ✅ **The switch step of P7A is complete**: its exit criteria (P7_PLAN §8) hold. ⏳ **P7A is not complete**: its live criterion — no regression for one release (LIVE_VALIDATION **L24**) — and the removal of the C++ services follow. P7 is complete when P7A, P7B and P7C are |
| The P7 split | The UI scope audit split P7 into **P7A** (services switch, then removal), **P7B** (UI toolkit and the Rust preview harness), **P7C** (pages, HUD, shell and the UI switch) — P7_PLAN §2: scope (10.6 k lines of UI, twice the engine port), one kind of proof per subphase, and release cadence |
| What changed for the user | Nothing they see, send or keep: the utilities, lookups and announcements are decided by the Rust services now, through the same HTTPS transport, with the same results (proven on whole sessions, §4). Status → Diagnostics' row *Services shadow* is now *Services* ("Rust · N events · no differences"). A chat line that could crash the game on a hostile server no longer can (A10, §3.8 of the plan). Two hidden settings: `diagnostics.servicesShadow` (the standby) and `diagnostics.cppServices` (the fallback: the C++ services drive) |
| What was added | ABI 4 (the Rust identity service behind its handle, with the host's callbacks); `vigil-services` `view` and the threaded service's tap; `shadow/services_driver.*` (the driver), `shadow/rust_identity.*` (ABI 4 wrapper); the identity façade (driver, view, take-over) and replay mode; the mirrors' driving path; `VigilServices --switch` and `--switch-bench`; 10 C++ tests, 3 Rust tap tests, 3 ABI tests; CTest `services_switch`; the CI switch step |
| Evidence | §4: every quiescent identity session driven by Rust is identical, line for line and request for request, to the same session driven by C++; on 1 000 generated sessions the standby agrees with every Rust answer and section and every view is checked; take-over proven; 10 faults injected, each caught; CTest 16/16 on a fresh copy |

---

## 1. Audit of P6

Done before any change; details in [P7_PLAN.md](../P7_PLAN.md) §1. A clean build of `HEAD` (`e2f4534`,
1.0-dev.22): CTest 15/15 (1 150 s); the suites exactly the P6 report's; `VigilServices --all`: 1 000
sessions, 797 639 events, 1 613 requests (889 Mojang, 724 Bordic), 0 differences — the P6 report's
numbers; `VigilParity` twice `BD8432B1…3FDFBB`; golden ✓; `--self-check` ✓; the DLL 4 741 120 bytes with
"C ABI 3" and no TLS callback; `fmt`/`clippy` clean; `validate_repo` ✓; since the pass only
`rust/.cargo/config.toml` restored and two metadata lines. **P6 is complete.** Live: **L22 ✅ and L23 ✅**
in 1.0-dev.22 (the user's report: no service differences, no regressions, "Rust services ready for
promotion") — the gate of the switch is met.

Findings: B1 the P6 commit deleted `rust/.cargo/config.toml` again (restored in `6f0e684`; CMake's guard
would have stopped a build of `612920b` alone); B2 the P6 commit's whole-file diffs of engine-host files
are line endings only; B3 A10 is fixed with the switch (below); B4–B7 shaped the design (the UI reads
the identity service directly; `Activity`/`LiveState` are UI data; the Rust worker thread and TLS;
teardown).

## 2. The UI scope audit and the split of P7

The UI is 35 files and 10 637 lines: a render backend (GL 1.x in the game's context, a GDI glyph atlas;
1 254 lines), a toolkit (widgets, themes, icons, motion, sounds; 2 691), pages and shell (5 252), the
HUD (411) and UI services (1 029), plus the preview harness (733) and `ui_logic` (5 tests). It reads the
engine model and declaration, the settings registry, the marks and profile stores, the identity
service and the utilities' data, and the runtime through `Host`. One phase would be more than twice the
engine port and would have to ride the services' standby release; two phases would still mix pixel
parity of the toolkit with the parity of pages and workflows; more than three would split homogeneous
pages for no gain in clarity. **Decision: P7A, P7B, P7C** (P7_PLAN §2.3; RUST_PLAN §7 updated).

## 3. What was done (P7A, the switch)

| Area | Change |
|---|---|
| `vigil-services` | `view` (new): the view lines of a section — the globals, the job in flight, each touched profile in full, the name entry; a full view; and their reader (tests). `script`: `event_line` (the inverse of `parse_event`) and the identity result formatters, shared by the runner and the tap. `service`: the threaded service gets a **tap** (every section as its event with what it read, its result, its view), the job in flight, a worker panic caught on its thread and reported (`failure`), `view_full`, `digest_full`, a test hook (`inject_worker_panic`). Still no dependency, no `unsafe` |
| `vigil-ffi` (ABI 4) | `VigilRsIdentityHost` (context; `config`, `fetch`, `log`, `tap`, `clock` callbacks; `pause_ms`) in the layout digest; `vigil_rs_identity_new/free/observe/request/chat/reset/stop/take/view/digest/status/message/selftest_panic`, `vigil_rs_identity_config_put`, `vigil_rs_fetch_put`. The handle is shared by threads (an atomic poison flag); `free` never waits for the worker; `BUILD_INFO` "C ABI 4" |
| `src/identity` | `identity::Driver`; the singleton as a **façade** (its changing calls forwarded to the driver; its reads read the view); the job in flight; **replay mode** for the standby (`replayLocked`); `requestUrl`, `chatLocked`, `resetLocked`, `completeSkinLocked`, `completeNumberLocked` factored out of the live paths with their locks and order unchanged; a harness clock; **the A10 catch** in `onChatLine` |
| `src/shadow` | `services_driver.*` (utilities per call, identity forwarding, the view applied and checked in the tap, the standby's replay and comparison, differences, take-over, report, status), `rust_identity.*` (the ABI 4 wrapper: every callback catches every exception; `abandon`, `leak`, `destroy`), `services_script.*` (the mirrors' driving path; `parseIdentityEvent`, `decodeView`, `resultDigest`), `services_access.h` / `services_digest.cpp` (`setDriver`, `applyView`, `takeOver`, `copyState`, `makeStandby`, `replay`, `setClock`), `vigil_rs.h` (ABI 4), `rust_engine.cpp` (the layout digest) |
| DLL | `Runtime`: `diagnostics.cppServices` (hidden); starts the driver with the C++ transport, settings and log as hooks — or, in the fallback mode or if Rust cannot start, the C++ services with P6's shadow; flushes both each pump; `shutdown` joins the Rust worker. Diagnostics row *Services* and the report's `[Rust services]` |
| Harness, tests | `VigilServices --switch` (§4) and `--switch-bench`; the generator's identity session runs either way (`SessionOptions`); `services_shadow_tests` +10 tests; `vigil-services/tests/tap.rs`; three ABI tests |
| Build, CI | `vigil_services_shadow` + 2 sources; CTest `services_switch`; `validate.yml`: the "C ABI 4" marker and the switch step |
| Docs | This report and the plan; RUST_PLAN (status, §6.2, §6.3, §7 split, §8, §10.8), ARCHITECTURE, VALIDATION (§1, §2, §6, §13.1), LIVE_VALIDATION (L22 ✅, L23 ✅, L24, checklist, §6.4), TECH_DEBT, README, rust/README |

## 4. Design decisions

1. **The P5 rule, roles exchanged.** The Rust services drive; the C++ services are the standby — the
   live oracle and the take-over partner — for one release (§11.4). A difference stops the standby and
   Rust keeps driving (the user sees what Rust decides); a Rust failure hands over to C++.
2. **The UI reads a checked view.** The C++ UI calls `identity::Service::instance()` everywhere; behind
   that API it now reads a copy of the Rust state, applied in the Rust tap and checked against each
   section's digest — the engine view's discipline (P5). When the C++ services go, the view stays.
3. **The transport is the C++ one, injected** (P7_PLAN §3.5): the switch changes only who decides.
4. **One language in both directions.** The tap writes the services script P6 introduced; the C++ side
   now reads it (events to replay, views to apply). A tapped stream replays to its own results.
5. **The whole run is compared, not only steps.** The C++-driven/Rust-driven pairing with one counting
   clock proves the switch invisible over entire sessions, threads included (V1).
6. **No thread of our own.** The Rust worker is the only new thread and it adds **no TLS callback** to
   the DLL (B6 measured: static TLS 120 → 136 bytes, callbacks 0).
7. **A take-over never blocks the game.** The Rust handle is freed without joining; the job in flight is
   queued again on the C++ side; the hooks stay alive for the abandoned worker.

## 5. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | The switch is invisible | ✅ `VigilServices --switch --count 1000`: each of the **500 quiescent identity sessions** run twice with one counting clock — driven by the C++ service as in 1.0-dev.22, and by the Rust service through ABI 4 — gives **identical streams (31 367 event/result lines) and identical request logs** |
| V2 | The standby agrees | ✅ the same run: **696 350 utility calls** answered by Rust and **61 374 identity sections** (quiescent and free-running) — **757 724 results compared with the C++ standby, 0 differences**; **1 553 requests** (789 Mojang, 764 Bordic), each URL compared; 0 stuck workers |
| V3 | The tap is complete | ✅ `tap.rs` (quiescent and 5 free-running runs: the tapped events replay through `Services::run` to the tapped results); `--switch`: every session's Rust stream through the script runner (ABI) = its results; the transport's requests = the sections' URLs |
| V4 | The view equals the Rust state | ✅ checked on every section (61 374 of 61 374 in the 1 000-session run); at the end of every session the façade's full digest = the Rust service's; `tap.rs`: a copy rebuilt from the views has every section's digest |
| V5 | Take-over | ✅ `services_shadow_tests`: a panic in a utility call (the scheduled `/who` still due from the C++ object), a panic on the Rust worker (the C++ worker finishes the lookup), a take-over during a request (the job in flight finished by C++), a broken view (the façade continues from the standby's state); a difference does **not** take over |
| V6 | Modes | ✅ the fallback is P6's shadow, its 9 tests unchanged and green; standby off: no C++ call (the C++ objects untouched), no replay |
| V7 | A10 | ✅ the hostile line: `parseBedBreak` still throws (the documented divergence); the C++ service, the Rust driver and the standby take it as no counter line and agree |
| V8 | ABI 4 | ✅ `vigil-ffi` tests 13/13: the identity handle calls the host, its views are exact (digest per section, full at the end), hostile input refused, a panic in a call poisons, a worker panic reported then poisoned, `free` returns at once with a request in flight and nothing reaches the tap afterwards; layout (`VigilRsIdentityHost` 56 bytes) |
| V9 | Engine untouched | ✅ CTest `engine_parity`, `shadow_mode`, `test_parity`, `shadow` against the same frozen reference; `VigilParity` twice byte-identical, `BD8432B1…3FDFBB` (the P3A–P6 value) |
| V10 | P6 instruments | ✅ `services_mode`, `services_parity` (the fixtures unchanged) |
| V11 | Cost | ✅ `VigilServices --switch-bench` (10 000 pumps of the DLL's calls, best of 3): **24.3 µs average, 55.2 µs p99 per pump** for the whole driver — about seven utility calls answered by Rust, the C++ standby, identity sections and their replay. For scale: P6's shadow cost 8.3 µs per pump (its Rust side only), the standby's budget is 1 ms, the engine host's 0.25 ms per frame. `services_shadow_tests`: 14.9 µs. The standby never approached its budget |
| V12 | Binary | ✅ "C ABI 4"; the DLL 4 741 120 → 4 981 248 bytes; **the same import modules**, 8 more `kernel32` functions (`AcquireSRWLockShared`, `ReleaseSRWLockShared`: the driver's lock; `CreateWaitableTimerExW`, `SetWaitableTimer`, `GetCurrentThread`, `GetExitCodeThread`, `SetThreadStackGuarantee`, `SwitchToThread`: Rust's thread and sleep); static TLS 120 → 136 bytes; **no TLS callbacks** (B6) |
| V13 | User experience | ✅ preview, every page, baseline vs this pass with a two-run noise mask: identical outside clock-driven regions (the rail's pulse, timestamps, the preview arena's animation) and the build ID; the Status Diagnostics card: the row label *Services shadow* → *Services* (preview value "in game only" as before) |
| V14 | Gates | §5.1 |
| V15 | Falsification | §6 |

### 5.1 Build and gates

**Final run**: a fresh copy of the working tree, one configure, NMake Release, `/W4 /WX`, DLL + launcher +
preview, `-DVIGIL_BUILD_RUST=ON`.

| Check | Result |
|---|---|
| Build | ✅ no warning, no error (220 s) |
| CTest | ✅ **16/16** in 1 204 s — `engine_parity` 736 s, `shadow_mode` 142 s, `services_mode` 88 s, `services_switch` 84 s (new), `services_parity` 80 s, `rust_tests` 41 s, `test_parity` 9 s. (The first CTest of the working tree: 15/16, `shadow` failing on a hard-coded "C ABI 3" — P7A-1, fixed) |
| Suites | detection 30 / 137, features 7 / 52, records 11 / 78, validation 10 / 199, ui_logic 5 / 60, shadow 13 / 62 — unchanged; **services_shadow 19 / 88** (+10 tests, +56 expectations) |
| `VigilParity` twice | byte-identical, `BD8432B1…3FDFBB` |
| Golden trace | ✅ the outcome matches |
| `Vigil.exe --self-check` | ✅ `"ok": true` |
| Rust gates | ✅ `cargo fmt --check`; `clippy --all-targets -D warnings`; `cargo test --release` (all crates; `tap.rs` 3/3, `vigil-ffi` 13/13) |
| The DLL | ✅ "(Vigil Rust engine, C ABI 4)"; V12 |
| `validate_repo` | ✅ metadata (1.0-dev.22), links (45 files), golden (600 frames), engine globals (36 files) |
| Line endings | ✅ `git diff --stat` = `git diff --ignore-cr-at-eol --stat` |

## 6. Falsification

Each fault alone in a sandbox copy, the instruments run, the file restored (after the last one, the
restored sandbox passes `services_shadow_tests` 19/88 and `--switch` again).

| # | Fault | Caught by | What it showed |
|---|---|---|---|
| F82 | Rust tap: the observe event without the clock value it read | V3 (`tap.rs`), V2 (`--switch`) | `tap.rs`: the replayed results are not the tapped ones (quiescent and free-running); `--switch`: the standby's first difference at event 11 of session 0 (`id.observe`) |
| F83 | Rust view: a profile written without its candidates | V4 (`tap.rs`, `--switch`) | `tap.rs`: the rebuilt copy's digest is not the section's; `--switch`: "the view of `id.done` is not the Rust state" — the C++ services took over in session 3 and later ones |
| F84 | C++ take-over: the job in flight not queued again | V5 | "a take-over during a request": the lookup stays "Looking up" |
| F85 | Rust: Bordic URL `range=100` | V2 | The standby's `id.begin` differs (session 3) — the request itself |
| F86 | Rust: Auto Who cooldown 3 000 → 2 999 ms | V2 | `aw.chat` differs (session 1, event 267) — P6's edge steps reach it through the driving path too |
| F87 | C++ mirror: the C++ value used, Rust's ignored | V5 | "the Rust services decide": the C++ object was called though the standby is off |
| F88 | C++: the A10 catch removed | V7 | The C++ service throws on the hostile line |
| F89 | C++ driver: the view not checked | V5 | "a broken view": no take-over, the façade keeps a state that is not Rust's |
| F90 | Rust tap: no `id.end` after a successful request | **V1 only** | The C++-driven and Rust-driven runs part at line 40 of session 4. The standby cannot see it — a missing section that changes nothing replays as nothing — which is why the whole-run comparison exists |
| F91 | Rust view: the job in flight left out | `tap.rs`, V5 | `tap.rs`: the worker-panic test finds no job in flight in the view; "a take-over during a request": the job is lost |

## 7. Findings

| # | Finding | Action |
|---|---|---|
| P7A-1 | The engine host suite hard-coded "C ABI 3" in two expectations (as P6-2 did with ABI 2) | Both derive the marker from `VIGIL_RS_ABI_VERSION` now |
| P7A-2 | The harness's quiescent mode had two races, invisible in P6 (which replayed whatever happened) but fatal to a whole-run comparison: the Rust listener counted a job after the view showed the queue empty; and the "both counters in a row" action fed two lines without letting the worker finish the first lookup | The listener counts first; quiescent sessions settle between the two lines (free-running sessions keep the race). Neither was a services difference: the standby agreed throughout |
| P7A-3 | A test that reused one driver across fresh C++ mirrors compared new C++ objects with old Rust ones | One session per driver (the harness already did so) |
| B1 | The P6 commit deleted `rust/.cargo/config.toml` (restored by `6f0e684`) | Recorded; check the file is in every commit that touches `rust/` |
| — | rustfmt rewrote two CRLF files with LF (whole-file diffs) | Normalized to the index's line endings; no line-ending churn in this pass |

## 8. Differences and their classification (RUST_PLAN §6.3)

| Difference | Class |
|---|---|
| Every service result, section and request, Rust driving vs C++ (standby, and whole C++-driven runs) | **None** |
| A chat line MSVC's `std::regex` gives up on: before, the C++ service threw past the JNI native; now every path takes it as no counter line | Intended fix (A10), reviewed and tested; the Rust matcher's answer |
| Diagnostics: the *Services* row's label and values; the report's `[Rust services]` | Expected (the switch's instrument) |
| After a take-over: the abandoned Rust worker's request in flight completes (a repeated request; one more log line) | Expected (a take-over never blocks the game) |
| Preview: clock-driven regions, the build ID | Benign |

No regression; nothing blocks.

## 9. Exit criteria review

| Criterion | Result |
|---|---|
| P7_PLAN §8, the switch: V1–V15 | ✅ §5, §6 |
| RUST_PLAN §7 P7A: "no differences in the shadow release (L23)" | ✅ 1.0-dev.22 (the user's report) |
| RUST_PLAN §7 P7A: "then no regression for one release" | ⏳ L24, in the release that carries this pass |
| RUST_PLAN §7 P7A: the C++ services removed | ⏳ P7A completion (after L24) |
| Working agreements: plan first (§11.2), behavior-preserving (§11.3), C++ not removed in the switching release (§11.4), ABI versioned (§11.5), falsification (§11.6), docs (§11.7) | ✅ |

**The switch step of P7A is complete. P7A is not complete** (L24 and the removal follow); **P7 is not
complete** (P7B, P7C). P8 was not started.

## 10. Recommendations and next steps

1. **Commit** this pass (the user's); bump the version and the release notes. Check that
   `rust/.cargo/config.toml` is still tracked in the commit (B1).
2. **Release and run L24** (LIVE_VALIDATION §3, §4, §6.4): *Services* "Rust · N events · no
   differences" in every session; the utilities in Bed Wars; a nicked player looked up; both counters
   with a Bordic key; the fallback once.
3. **P7A completion** (one release later, no regression reports): record the C++ services' results on
   the quiescent and utility sessions as a frozen reference (as the engine's), remove the C++ utilities
   and identity logic, the standby, the fallback mode and the P6 shadow (ABI 5 can drop the engine's
   shadow-role functions and the services shadow handle); the identity façade keeps only the view.
4. Then **P7B** with its own plan (toolkit and preview harness), then **P7C**.

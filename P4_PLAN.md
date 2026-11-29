# P4 — The Rust engine in the DLL, in shadow mode (plan)

Phase P4 of [RUST_PLAN.md](RUST_PLAN.md) §7. Written before any P4 code, after an audit of the
completed P3 work (§1), as RUST_PLAN §11.2 requires. **P5 is not part of this pass**: the C++ engine
keeps driving the product; the Rust engine only runs beside it and is compared.

| | |
|---|---|
| **Scope (RUST_PLAN §7)** | Link `vigil_rs.lib` into `Vigil.dll`; a C ABI; run the Rust engine in shadow mode; a parity counter in Status → Diagnostics |
| **Exit criterion (RUST_PLAN §7)** | One release with no meaningful live differences across the live checklist sessions. All observed differences reviewed and classified (RUST_PLAN §6.3). No unresolved regressions |
| **Constraints** | No user-visible change except the new Diagnostics row and report section (RUST_PLAN §8 "no visible change unless intended"); no C++ engine change (`src/detection` untouched); no format change; the shadow never writes the user's files, never changes what the C++ engine sees, and can never crash or stall the game (RUST_PLAN §5 panic policy, §9) |
| **Baseline** | `git archive HEAD` (da34d26 = P3B, committed by the user), built in the scratchpad with the CI configuration (`/W4 /WX`, DLL, launcher, preview, `-DVIGIL_BUILD_RUST=ON`), one configure |

**What this pass can and cannot finish.** Everything up to the release is offline work and is done
here: the staticlib, the ABI, the shadow host in the DLL, the Diagnostics counter, and an offline
harness that runs the *same* shadow code, through the *same* ABI, over the scenario corpus and
generated sessions. The exit criterion itself is live: it needs a released build and the live
checklist sessions, which only the user can run in Lunar Client. This plan therefore has two sets of
criteria (§6): the **implementation criteria** this pass must meet, and the **live exit criterion**
that closes P4 afterwards. RUST_PLAN §7 marks P4 "implemented, awaiting live validation" until then.

---

## 1. Audit of P3

### 1.1 Exit criteria, re-verified on the baseline build

Every P3A and P3B exit criterion re-run on a clean build of HEAD, not taken from the reports.

| Criterion | Re-run | Result |
|---|---|---|
| P3A — full state byte-identical, corpus × 416 configurations, ≥ 1 000 generated scenarios; golden outcome; deterministic | `engine_parity.py --count 1000 --marks-count 300`; `replay-check --strict --engine` | see §1.3 |
| P3B — test parity matrix complete and green | `test_parity.py` (CTest `test_parity`) | see §1.3 |
| P3B — sinks write the C++ bytes; marks scripts identical | `engine_parity.py` (sinks lines, 300 scripts) | see §1.3 |
| P3B — properties hold | `cargo test --release` (`properties.rs`) | see §1.3 |
| No C++ behavior change since P1/P2 | `git diff d7e1614 HEAD -- src` | see §1.3 |
| Gates | `cargo fmt --check`, `clippy --all-targets -D warnings`, `/W4 /WX`, `--self-check`, `validate_repo` | see §1.3 |

### 1.2 Findings of the code audit (what P4 must respect)

| # | Finding | Consequence for P4 |
|---|---|---|
| A1 | Rust `set_config` checks only the number of values (P3B audit A1) | The ABI takes configuration **documents** (`configToJson`), never value arrays; the shadow also checks at start that the Rust schema document equals the C++ one, and after every configuration change that the Rust snapshot equals the C++ snapshot bit for bit |
| A2 | The host feeds the engine through exactly five calls: `setConfig` (via `SettingsSync`, top of the pump), `onWorldChanged`, `onFrame`, `resetSession(nowMs)`, `flushHistory`; plus the marks, which **the UI mutates** between pumps (`page_players.cpp`: watch, confirm, unconfirm, exempt, remove) and the engine mutates during a frame (`bindName`, `rememberName`) | The shadow mirrors the five calls at the same points and mirrors the marks by revision (§3.3). Marks are pushed *before* the C++ frame runs, so a binding the engine performs during the frame is performed by both engines and compared, not copied |
| A3 | `Session::loadHistory` reads `history/players.json` once (at `setHistoryPath`) and `saveHistory` never changes the loaded history | The shadow receives the same bytes once, right after the C++ engine read them; it never writes history |
| A4 | The engine writes four kinds of files (marks on every change, history every 60 s, the journal, the "detections" log) | The shadow has **no path and no sink**: Rust `Marks::load` (no path, never saves), no history path, no journal directory, no log sink. A second writer of the user's files is impossible by construction |
| A5 | The trace format writes a non-finite number as 0 (`VigilParity --generate` refuses such frames as a generator bug) | Frames cannot cross the ABI as trace text: a NaN from the game would reach the two engines as different values. Frames cross as flat `#[repr(C)]` mirrors (RUST_PLAN §6.1), bit for bit |
| A6 | The full `VigilParity` dump of a long session is megabytes (confidence histories up to 720 points per check, 600 evidence items per player, 400 records) | It cannot be formatted every frame inside the game. The per-frame comparison uses binary digests (§3.4); the full text dump is written only when a difference is found |
| A7 | The wall clock reaches the engine state in four places (journal name, history `lastSeen`, mark times, profile `savedAt`), none in a decision; `EngineStats::avgTickMicros/peakTickMicros` are wall-clock statistics | None of them is compared (they are not in the parity dump either, except mark times, which the marks digest excludes) |
| A8 | `.gitattributes` still untracked; `rust/.gitignore` untracked; CRLF in the index (P3B report §9) | Unchanged (repository policy is the user's); new files are written with the repository's conventions |

### 1.3 Audit results

Run on a separate copy of HEAD (`git archive`, so nothing written for P4 could influence it), one
configure, NMake Release, `/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON`. CTest 10/10
(817 s; `engine_parity` 766 s).

| Check | Result |
|---|---|
| C++ suites | detection 32 / 152, features 7 / 52, records 11 / 78, validation 11 / 208, ui_logic 5 / 60 — 66 tests, 550 expectations, 0 failed |
| Golden trace | `VigilReplay --expect` matches; `replay-check --strict --engine`: the Rust engine reproduces the committed outcome |
| `VigilParity` twice | byte-identical, SHA-256 `BD8432B1…FDFBB` — the value the P3A audit and the P3B report recorded |
| `engine_parity.py --count 1000 --marks-count 300` | corpus IDENTICAL (2 912 digests, declaration, default dumps); generated IDENTICAL (1 000 `variant`, `summary` and `sinks` lines); marks IDENTICAL (300 scripts) |
| `test_parity.py` | 54 C++ tests, 53 mirrored; expectations C++ 438 = Rust 427 + host-only 11; complete |
| `cargo test --release`, fmt, clippy | green (CTest `rust_tests`, the build's own gates) |
| No C++ behavior change since P1/P2 | `git diff d7e1614 HEAD -- src`: only `src/platform/launcher.cpp` (the user's taskbar-title fix); `src/detection` untouched |
| `Vigil.exe --self-check` | ok; `validate_repo metadata`: version 1.0-dev.15 (the user's P3B release) |
| Baseline DLL | 3 701 248 bytes; imports SHELL32, ole32, WINHTTP, OPENGL32, GDI32, USER32, WINMM, KERNEL32; already has a TLS directory (MSVC CRT). Kept for V8 |

**Conclusion: every P3A and P3B exit criterion holds on the committed tree. P4 may start.** The
baseline's generated `expected.txt` and corpus output are kept to prove V1/V2 (the P3 lines must not
move).

## 2. Inventory

| # | Work | Where | Verified by |
|---|---|---|---|
| W1 | `vigil-ffi` crate (`[lib] name = "vigil_rs"`, `staticlib` + `rlib`): the C ABI over `vigil-detection` | `rust/crates/vigil-ffi` | ABI tests (V6), harness (V3) |
| W2 | Digests in Rust: pulse, sweep slots, marks, configuration | `vigil-detection/src/digest.rs` | Twin proof (V2) |
| W3 | Digests in C++ (twin of W2) and the parity dump moved out of `tools/parity` so the DLL can write it | `src/shadow/digest.*`, `src/shadow/dump.*` (library `vigil_shadow_core`, std + `vigil_detection` only) | V1 (default `VigilParity` output byte-identical), V2 |
| W4 | C ABI header (hand-written, versioned; layout digest checked at start) | `src/shadow/vigil_rs.h` | V6 |
| W5 | The shadow host: frame marshalling, configuration / marks / history mirroring, comparison, difference report, cost budget, status | `src/shadow/shadow.*` (library `vigil_shadow`) | V3, V4, V5 |
| W6 | DLL integration: `Runtime` drives the shadow at the five host calls; a hidden kill switch | `src/game/runtime.*` | V3 (same class), code review, live L20 |
| W7 | Diagnostics: an "Engine parity" row and a report section; difference files in `shadow/` | `src/ui/page_status.cpp`, `src/ui/app.h` (`RuntimeStatus`) | Preview screenshot, V9 |
| W8 | Build: CMake option `VIGIL_RUST_ENGINE`, cargo invocation, static CRT, the libraries Rust's `std` needs; CI builds the shipped DLL with it | `CMakeLists.txt`, `rust/.cargo/config.toml`, `validate.yml` | V8 |
| W9 | `VigilShadow`: offline harness running `vigil_shadow` + `vigil_rs.lib` over the golden trace, the corpus and generated sessions with live-like host events; sensitivity self-tests; benchmark | `tools/shadow/shadow.cpp` | V3, V4, V7 |
| W10 | Parity harness extension: one `shadow` line per generated scenario (per-frame pulse and marks digests, sweep at the end) from both tools | `tools/parity/parity.cpp`, `vigil-parity`, `engine_parity.py` | V2 |
| W11 | C++ shadow tests (`shadow_tests`, CTest) and Rust ABI tests | `tests/shadow_tests.cpp`, `vigil-ffi/tests` | V5, V6 |
| W12 | Docs: this plan, the report, RUST_PLAN (§6.2, §7, §10.4), ARCHITECTURE, VALIDATION, LIVE_VALIDATION (L20 + the classification procedure), TECH_DEBT, rust/README | — | `validate_repo links` |

## 3. Design

### 3.1 Boundary decisions

| Input | Crosses as | Why |
|---|---|---|
| Frames | `VigilRsFrame` / `VigilRsPlayerFrame`: `#[repr(C)]` mirrors of `WorldFrame` / `PlayerFrame`; strings `{ptr, len}` into the C++ frame (no copy on the C++ side); booleans as `uint8_t`; the context as `uint8_t` validated by Rust | Lossless for every value including NaN and −0 (A5); no formatting cost; the design RUST_PLAN §6.1 specifies. The C++ side builds the mirror from the same `WorldFrame` the C++ engine just ran on |
| Configuration | `configToJson(engine.config(), -1)` (the `vigil-engine-config` document) | A1; exact numbers; proven in both languages since P1/P2 |
| Schema | `schemaToJson(engine.schema(), -1)` once at start; Rust compares it with its own | A mismatched build refuses to start instead of comparing two different engines |
| Marks | The C++ marks as a format-2 marks document (the bytes `Marks::save` would write), whenever `Marks::revision()` changed | The marks file format is the round trip the product itself relies on at every restart; read-only stores (newer format) are covered because the document is built from memory, not read from disk |
| History | The bytes of `history/players.json` as the C++ engine read them (or "absent") | A3 |
| Session reset, world change | Calls with the C++ host's own arguments (`nowMs` captured once, passed to both) | Same inputs, same points in the frame sequence |
| Wall clock, local time | Not passed: the shadow writes no file, and no compared value depends on them (A7) | P5, when Rust writes the files, passes the host's clock and local-time conversion (RUST_PLAN §10.3) |

Outputs never cross as pointers: the Rust engine answers with digests (`uint64_t`) and, only after
a difference, with its full dump in a Rust-owned buffer that Rust frees (RUST_PLAN §9: never free
across the boundary).

### 3.2 The C ABI (`vigil_rs.h`, ABI version 1)

| Function | Purpose |
|---|---|
| `vigil_rs_abi_version()` · `vigil_rs_layout_digest()` · `vigil_rs_build_info()` · `vigil_rs_panic_unwinds()` | Checked at start: the ABI version, a digest of every boundary struct's size and field offsets (C++ computes the same from `offsetof`), the crate version, and that the library was built with `panic = "unwind"`. Any mismatch: the shadow does not start |
| `vigil_rs_engine_new(out)` · `vigil_rs_engine_free(e)` | Create / destroy one Rust engine (Rust heap) |
| `vigil_rs_engine_check_schema(e, doc)` | A1 |
| `vigil_rs_engine_set_config(e, doc)` · `…_set_marks(e, doc)` · `…_load_history(e, bytes, present)` | Inputs (§3.1) |
| `vigil_rs_engine_reset_session(e, now)` · `…_world_changed(e)` · `…_frame(e, &frame)` | The engine calls |
| `vigil_rs_engine_digest(e, kind, slot, &out)` | Pulse, sweep slot count, sweep slot, marks, configuration (§3.4) |
| `vigil_rs_engine_dump(e, &buf)` · `vigil_rs_buffer_free(buf)` | The full `VigilParity` dump, for a difference report |
| `vigil_rs_engine_message(e, buf, cap)` | The last refusal or panic message, copied into the caller's buffer |

* **Status codes:** `0` ok · `1` refused (null pointer, bad document, bad frame — the engine is
  unchanged) · `2` a panic was caught (the engine is *poisoned*: every later call returns `3`
  without touching it) · `3` poisoned.
* **Panic policy (RUST_PLAN §5):** every entry point runs its body inside `catch_unwind`; the crate
  is built with `panic = "unwind"` (checked at start, A-row above); a process-wide panic hook records
  the message instead of printing it. A caught panic stops the shadow for the rest of the run and is
  shown in Diagnostics; the C++ engine is unaffected.
* **Unsafe code** exists only in `vigil-ffi/src/abi.rs`: raw-pointer reads of the boundary structs
  and `no_mangle` exports. The crate denies `unsafe_code` and allows it in that one module; every
  `unsafe` block carries a `SAFETY:` comment (`clippy::undocumented_unsafe_blocks`, enforced by
  `-D warnings`). `vigil-detection` and `vigil-formats` stay `forbid(unsafe_code)`.
* **Validation of every input:** null pointers with a non-zero length, lengths above fixed bounds
  (4 096 players, 4 096 chat lines, 1 MiB per string, 64 MiB per document), an out-of-range context
  value: refused with status 1, never undefined behavior.
* **Threading:** one engine per handle, used by one thread (the Minecraft client thread). No global
  mutable state besides the panic-message slot.

### 3.3 The host (`vigil::shadow::Shadow`) and its place in the DLL

```
Runtime::initialize      engine_.setHistoryPath(…) → setMarksPath(…) → setJournalDirectory(…)
                         shadow_.start(engine_, historyBytes)        ABI checks, schema, config, marks, history
                         t = nowMs(); engine_.resetSession(t); shadow_.resetSession(engine_, t)
Runtime::pump            settingsSync_.sync(engine_, …)
                         worldChanged → engine_.onWorldChanged(); shadow_.worldChanged(engine_)
                         sampled      → shadow_.beforeFrame(engine_)  config (if the snapshot changed), marks (if the revision changed)
                                        engine_.onFrame(frame)
                                        shadow_.afterFrame(engine_, frame)   Rust frame, digests, compare
                         new session  → engine_.resetSession(now); shadow_.resetSession(engine_, now)
Runtime::shutdown        shadow_.stop()
```

* Every shadow call is after the C++ call it mirrors, on the same thread, with the same arguments;
  nothing the shadow does can reach the C++ engine (it holds a `const Engine&`).
* The hidden setting `diagnostics.engineShadow` (default on, no group: not shown in Settings, as
  `ui.onboarded`) switches the shadow off from the next start — the emergency switch the live
  checklist documents.
* **Cost budget.** The shadow measures its own time per frame (Rust frame + marshalling + both
  digests). If the average over 200 frames exceeds 2 ms (40 × the C++ engine's measured cost), it
  suspends itself for the rest of the run and says so. The game can never be slowed by more than a
  bounded amount, for a bounded time.

### 3.4 What is compared, and when

Three binary digests, implemented twice (C++ `src/shadow/digest.cpp`, Rust `digest.rs`) over the
same field list in the same order: FNV-1a over 64-bit words (integers as `int64`, floating point as
the bits of the value as a `double`, `float` promoted exactly), strings as length + bytes. Each step
is a bijection of the hash state, so **a difference in any single field always changes the digest**;
several cancelling differences collide with probability 2⁻⁶⁴.

| Digest | When | Fields |
|---|---|---|
| **Pulse** | After every frame | Everything in the parity dump that is not an unbounded list: the `engine`, `stats`, `match`, `session` lines; alert sequence and queue size; debug, combat and filtered list sizes and the last combat id; per record: identity, the `player`, `state`, `stats` lines, list sizes, every check's `check` line, the count and last id of evidence and detections, the timeline size |
| **Sweep** | After every frame, a few slots (all slots at least every 100 frames) | Slot 0: the filtered entities, combat events, alerts and debug lines in full. Slot *i*: record *i − 1* in full — recent speeds and reaches, the confidence histories, every evidence item with its values and envelope, detections, the timeline, and the four history fields (`prior*`), which the parity dump does not print |
| **Marks** | After every frame | Every mark in key order: key, name, UUID, watch, confirmed, exempt, reasons, note, confidence at confirmation, origin. Times are not compared (A7) |
| **Configuration** | After every configuration push | The bits of all 248 values (C++ snapshot vs the snapshot Rust parsed) |

Together the pulse and the sweep cover every field of the `VigilParity` dump — the instrument that
proved P3 — plus the history fields; a difference in a record's lists shows within 100 frames, and
in its counts, confidences or identity on the frame it happens.

**A difference** is any digest that differs (or a status other than ok from a call that should
succeed). On the first one the shadow:

1. stops comparing for the rest of the run — the two engines no longer hold the same state, and every
   later frame would report the same difference again;
2. writes `%LOCALAPPDATA%\Vigil\shadow\difference-<local time>.txt`: versions, build, ABI, the frame
   index, tick and time, which digest and slot, the first differing line of the two full dumps with
   context, both full dumps (`VigilParity` format), the configuration and marks documents, and the
   last 200 frames as trace lines. It contains player names (as traces do) and is never part of the
   Diagnostics report;
3. logs one `runtime` line and shows the difference in Status → Diagnostics.

Classification (RUST_PLAN §6.3) is done from that file: reproduce offline (a trace recorded during the
session replays the whole session through both engines), then classify as an expected
implementation difference, benign, or a regression. The procedure is written into LIVE_VALIDATION.

### 3.5 Diagnostics

* Status → Diagnostics gains one row, **Engine parity**: `off` / `not in this build` / `starting` /
  `N frames · no differences` / `difference at frame N` / `stopped: <reason>` (panic, budget,
  refused input, ABI mismatch).
* The report gains a section `[Rust engine (shadow)]`: build info, ABI, state, frames compared,
  differences, shadow cost (average / peak per frame), the file name of a difference report. No
  player names.

### 3.6 Build

* `VIGIL_RUST_ENGINE` (CMake option, default OFF so a build without cargo still works; **CI turns it
  on, so every released DLL contains the shadow**): cargo builds `vigil-ffi` (`--release`, its own
  target directory), the DLL and the C++ shadow tests link `vigil_rs.lib`. Without it the shadow
  compiles to a stub that reports "not in this build".
* `rust/.cargo/config.toml`: `+crt-static` for `x86_64-pc-windows-msvc`, so Rust links the same
  static CRT as the C++ code (`/MT`, RUST_PLAN §6.2). This applies to every Rust build, so the math,
  printf, sort and hash-order fixtures and the whole parity suite re-prove P3 under the CRT the DLL
  uses.
* The libraries Rust's `std` needs are taken from `--print native-static-libs` and listed in CMake.
* CI checks that the shipped DLL contains the Rust engine (its build-info string), and runs the
  `VigilShadow` job (V3, V4) and `shadow_tests`.
* The DLL's import table, sections and TLS callbacks are compared with the baseline DLL and the
  differences recorded (antivirus heuristics, RUST_PLAN §9; loader-lock behavior of anything Rust adds
  to thread attach).

## 4. Validation

| # | Requirement | Method | Pass |
|---|---|---|---|
| V1 | C++ engine and existing outputs unchanged | `git diff -- src/detection` empty; 5 suites (66 tests / 550 expectations); golden; `format_fixtures`; default `VigilParity` output byte-identical to the baseline after the dump moved | Identical |
| V2 | P3 parity still holds; digests are twins | `engine_parity.py` (corpus 2 912 runs + 1 000 generated + 300 marks scripts) with the static CRT; the P3 lines byte-identical to the baseline's; the new `shadow` lines (per-frame pulse and marks digests, every sweep slot at the end) identical | Identical |
| V3 | The shadow as built into the DLL agrees | `VigilShadow` (the DLL's `vigil_shadow` + `vigil_rs.lib`, through the ABI): the golden trace, the corpus, ≥ 1 000 generated scenarios with their configuration changes, marks, history, and live-like host events (UI marks actions between frames, world changes, session resets) | 0 differences, 0 refusals, 0 panics |
| V4 | The shadow can see a difference | `VigilShadow --sensitivity`: the harness feeds the Rust engine a frame, configuration or marks change the C++ engine did not get (one ulp of a position, a flipped flag, one evidence-producing frame, a toggled setting, an exemption) | Every fault reported at the frame it takes effect, with a difference file |
| V5 | Host behavior | `shadow_tests`: start checks, refusal paths, poisoning after a panic (test-only entry), kill switch, budget suspension, difference report contents, no file written outside `shadow/` | Green |
| V6 | ABI safety | `vigil-ffi` tests: layout digest; hostile inputs (nulls, oversized lengths, bad context, bad UTF-8, broken documents) refused; seeded random frames never panic; a panic inside an entry point is caught and poisons; `catch_unwind` audit (every `extern` function) | Green; audit table in the report |
| V7 | Performance | `VigilShadow --bench`: C++ engine alone vs engine + shadow, best of alternating runs | Average shadow overhead ≤ 0.25 ms per frame and 99th percentile ≤ 1 ms on the generated scenarios (the pump runs every 50 ms) |
| V8 | Build and binary | CI-equivalent clean build with `-DVIGIL_RUST_ENGINE=ON`; `--self-check`; DLL contains the build-info string; size, imports, sections and TLS callbacks compared with the baseline | Green; differences recorded |
| V9 | Diagnostics | Preview screenshots of Status (all themes) before/after; the report section | Only the new row and section differ |
| V10 | Gates | `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test --release`, `/W4 /WX`, CTest, `validate_repo` | Green |
| V11 | Falsification | §5 | Each fault caught |

## 5. Falsification plan

Each fault applied alone to a sandbox copy, rebuilt, the instrument run, the file restored.

| # | Fault | Expected to be caught by |
|---|---|---|
| F31 | Rust pulse digest skips one field (a record's `scenesSeen`) | V2 (`shadow` lines), V3 |
| F32 | C++ sweep digest hashes evidence `weight` as `severity` | V2, V3 |
| F33 | Marshalling drops `potionParticles` (always false) | V3 (and not V2: the parity tools do not use the ABI) |
| F34 | Marshalling swaps `yaw` and `pitch` | V3 |
| F35 | The host pushes marks *after* the C++ frame instead of before | V3 (a binding performed by C++ is copied, not performed, by Rust) — or recorded as not caught |
| F36 | The host never pushes configuration changes | V3 (generated scenarios change settings mid-session) |
| F37 | Rust engine fault: carry-over at 0.75 instead of 0.5 (X3 of P3B) | V2, V3 |
| F38 | An entry point without `catch_unwind` (test-only panic) | V6: the test aborts — proves the guard is what keeps the process alive |
| F39 | History bytes not passed | V3 (sweep: `prior*` fields) |

## 6. Criteria

### 6.1 Implementation criteria (this pass)

| Criterion | Evidence |
|---|---|
| `vigil_rs.lib` linked into `Vigil.dll`; C ABI versioned and layout-checked; every entry point under `catch_unwind` | V6, V8 |
| The DLL runs the Rust engine in shadow mode and shows the parity counter in Status → Diagnostics | W6, W7, V9 |
| The shadow, as built into the DLL, reports no difference offline and reports every injected one | V3, V4 |
| No C++ engine change; P3 parity still holds; gates green; falsification recorded; docs updated | V1, V2, V10, V11, W12 |

### 6.2 Live exit criterion (after the release; RUST_PLAN §7)

One release with no meaningful live differences across the live checklist sessions (new item L20);
every observed difference reviewed and classified; no unresolved regression. Until then RUST_PLAN
marks P4 as implemented and awaiting live validation, and P5 does not start.

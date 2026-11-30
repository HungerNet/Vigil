# Rust migration — P5 implementation report

Phase P5 of [RUST_PLAN.md](../RUST_PLAN.md) §7: the engine switch. Plan: [P5_PLAN.md](../P5_PLAN.md).
**P6 was not started. No C++ engine code was removed.**

| | |
|---|---|
| Status | ✅ implementation criteria met (P5_PLAN §7.1) · ✅ live exit criterion met: 1.0-dev.18–20 with the Rust engine driving, no regression reports (LIVE_VALIDATION L21, the user's report) · ✅ the C++ engine removed: **P5 complete** ([P5_COMPLETION_PLAN.md](../P5_COMPLETION_PLAN.md), [RUST_P5_COMPLETION_REPORT.md](RUST_P5_COMPLETION_REPORT.md)) |
| What changed for the user | **The Rust engine drives Vigil.** Everything shown and kept — players, evidence, confidence, detections, alerts, highlights, the briefing, the tick cost, the marks, the history, the journal, the detections log — comes from it. Visible change: Status → Diagnostics gains an **Engine** row (the card is 26 px taller) and the report section is now `[Engines]`; the Engine parity row now describes the C++ engine beside the Rust one. Nothing else: no threshold, wording, layout or format changed |
| The C++ engine | Kept, in two roles: the **standby** beside the Rust engine (same inputs, compared after every frame, takes over if the Rust engine fails), and the **fallback** that drives when `"diagnostics.cppEngine": true` is set, when the build has no Rust engine, or when the Rust engine cannot start (exactly 1.0-dev.17's code path, P4's shadow included) |
| Evidence | The DLL's engine host in Rust mode over the golden trace, the corpus and 1 000 generated sessions with live-like host events: the view equals the Rust engine after all 533 252 calls (every sweep slot for the first 200 sessions), its full state equals the Rust engine's own at the end of every session, the standby agreed on every frame, no repair, no failover. The Rust engine writes byte-identical files to the C++ engine's on 208 sessions, with one writer. A Rust panic at a random frame of 100 sessions hands over without changing a single later frame. 13 injected faults, each caught |

---

## 1. Audit of P4

Done before any P5 code; details in [P5_PLAN.md](../P5_PLAN.md) §1. Summary:

| Item | Result |
|---|---|
| P4 implementation criteria, re-run on a clean build of `HEAD` (`2204a97`) | ✅ CTest 12/12 (576 s); suites 75 / 602; `VigilShadow --all --count 1000` no differences, all 8 sensitivity faults reported; `VigilParity` twice `BD8432B1…` (unchanged since P3A); golden ✓; self-check ✓; `src/detection` unchanged since P3B |
| Live exit criterion (L20) | ✅ on the user's report: L20 sessions on 1.0-dev.16/17, "no differences" in each (no counts recorded, no difference report, nothing to classify). Not verifiable from here: no live data on this machine, `gh` not authenticated |
| A1 — the P4 report was committed with §4–§9 empty | Completed in this pass ([RUST_P4_REPORT.md](RUST_P4_REPORT.md)) from the re-run, the P4 session's surviving logs and the live report; P4's own falsification results were not kept and are said to be missing |
| A2 — `rust/.cargo/config.toml` was never committed | A clean checkout fails with NMake (reproduced); CI (Visual Studio generator) built `vigil_rs.lib` on the dynamic CRT. The released DLL's import table is identical (reproduced: the final link resolves the CRT statically), but CI's `cargo test` proved the CRT fixtures against `ucrtbase.dll`. Fixed in CMake (refuses to configure without it); **the file must be committed** |
| A4–A10 | Design constraints: the UI's engine access (read-only but for marks), bounded lists without ids, one writer per file, ANSI paths, the clock, the UI's engine pointer, the panic policy with Rust driving — P5_PLAN §1.3 |

## 2. What was built

| Area | Contents |
|---|---|
| `vigil-detection` | `lists.rs` (new): `Fifo<T>` (push-counted deque: `push_back`, `pop_front`, `clear` only) and `Series<T>` (push-counted vector with a replacement generation); the timeline, debug lines, recent speeds and reaches and confidence histories use them. `view.rs` (new): `ViewSender` (the incremental, exact update of the engine's state for the C++ view; record signatures; id- and count-based list deltas; roster by the session's membership epoch), `decode_marks`/`encode_marks`. `Session::membership` (bumped by `reset` and `prune`), `MatchTracker::state`, `Engine::stall_until`, `Marks::replace_from_user` |
| `vigil-ffi` | ABI 2: `VigilRsWStr`; `set_paths`, `set_user_marks`, `flush_history`, `view`, `take_log`; `handle.rs` (was `shadow.rs`) — the engine behind a handle in either role, with a bounded log queue. Tests: 7 (3 new) |
| `src/detection` | Five `friend struct EngineAccess;` declarations (engine, session, match tracker, marks, confidence model). No other change |
| `src/core/log` | `log::DivertScope`: one channel's lines on this thread go to a buffer instead of the log |
| `src/shadow` | `view.{h,cpp}` (new, `vigil_shadow_core`): `EngineAccess` — the view reader, the marks encoding, marks copy, failover file paths, the comparison of what digests do not cover. `rust_engine.{h,cpp}` (new): one Rust engine behind the C ABI, shared by the shadow and the host (start checks, marshalling, documents, digests, view, log). `host.{h,cpp}` (new): `EngineHost` — modes, the view and its checks, the standby and its comparison, failover, the Rust engine's files and log lines, status. `shadow.{h,cpp}`: rebuilt on `RustEngine` (same behavior and messages); the difference report is a shared function that says which engine drove. `vigil_rs.h`: ABI 2 |
| DLL | `runtime.*`: the host replaces the engine and the shadow; `diagnostics.cppEngine` (hidden); the UI is given its engine after the settings load and re-pointed after a failover (`App::setEngine`; the alert sequence follows) |
| UI | `ShadowInfo` carries the driving engine, the view counters and the host cost; Diagnostics row **Engine**; the parity tooltip names the engine beside the driving one; report section `[Engines]` |
| Tools, tests | `VigilShadow`: `--primary`, `--sinks`, `--failover`, `--host-sensitivity`, `--host-bench` (the first four in `--all`, CTest `shadow_mode`). `shadow_tests`: 5 host tests (14 tests, 81 expectations) |
| Build, CI | CMake: new sources; the `config.toml` guard. CI: the DLL must say "C ABI 2" |
| Docs | P5_PLAN, this report, the completed P4 report; RUST_PLAN (status, §6.1–§6.3, §7, §8, §10.5), ARCHITECTURE, VALIDATION (§1, §2, §6, §11, §12 new), LIVE_VALIDATION (L20 ✅, L21, §6.1), TECH_DEBT, README, rust/README |

## 3. Design decisions

1. **The view, not an interface.** The UI (C++ until P7) reads `detection::Engine` everywhere and
   edits its marks. Rather than rewriting ~150 UI call sites against an abstraction, the UI keeps
   reading an `Engine` — one that never computes and holds the Rust engine's state, written by the
   host through `EngineAccess` (RUST_PLAN §6.1's "C++ record mirror"). The UI code is unchanged
   except one pointer setter.
2. **Incremental and exact by construction.** A long session's state is megabytes; only changes
   cross. Where list items carry increasing ids (evidence, detections, alerts) the ids say what is
   new; where they do not, the lists became `Fifo`/`Series`, which count pushes and allow no other
   mutation (F43: a mutation that bypasses them does not compile). Records are sent when a
   signature of every field and every counter changed; the roster follows the session's
   membership epoch. Average update: 3.2 KB per frame on the generated sessions.
3. **Checked anyway, every call.** The P4 digests (pulse, marks, one sweep slot per frame) compare
   the view with the Rust engine after every call in the game. A mismatch gets a full update,
   verified in every slot; a second one means the Rust engine cannot be shown, and the C++ engine
   takes over. In practice: 0 repairs in 533 252 calls.
4. **UI edits are inputs.** Settings already reach the engine as a snapshot; the marks now do the
   same — the UI edits the view's store, the host pushes it (every field, binary) to the Rust
   engine before the next call, and the Rust engine saves the file as any change does. Marks the
   engine changes (name binding) come back with the next update. One subtle trap was found and
   designed out before code: the view starts with empty marks, which must not be mistaken for an
   edit and pushed over the file the Rust engine loads (`hostKeepsTheUsersFiles` proves it).
5. **One writer per file.** The Rust engine gets the paths (as UTF-16, exactly what C++ opens) and
   writes marks, history and journal; its "detections" messages are queued and the host writes
   them with `core/log` — the same function `log::writef` ends in, so the same prefix and rotation.
   The standby has no path; its log lines are diverted (`log::DivertScope`) and written only if it
   takes over before the Rust engine's lines of that call were written (no loss, no duplicate).
6. **No clock across the ABI.** RUST_PLAN anticipated passing the host's clock and local time; not
   needed: both engines read the same OS clock, and the only local time the engine's files need is
   the log prefix, which the host adds.
7. **Failover.** With Rust driving, a caught panic would otherwise stop detection for the session.
   The standby holds the identical state (compared every frame), has already run the call, and
   takes over within the same pump: it receives the file paths without reloading (reloading the
   history would count this session twice), the session's journal stamp, and any marks edit the
   Rust engine never received. Without a standby in agreement, a new C++ engine starts a new
   session.
8. **The fallback is P4, unchanged.** `diagnostics.cppEngine` (and every start failure) runs the
   1.0-dev.17 code path inside the host; `VigilShadow --all` still proves it.

## 4. Validation results

| # | Requirement | Result |
|---|---|---|
| V1 | C++ engine and its outputs unchanged | ✅ `git diff -- src/detection`: the five `friend` declarations only (30 lines of declarations and comments); suites 66 / 550 unchanged (+ shadow 14 / 81); golden matches; default `VigilParity` SHA-256 `BD8432B1…3FDFBB` = baseline |
| V2 | P3/P4 parity after the Rust refactor | ✅ CTest `engine_parity` (618 s: corpus 2 912 runs, 1 000 generated with `variant`/`summary`/`sinks`/`shadow` lines, 300 marks scripts — identical) and `test_parity` pass; since the C++ outputs are byte-identical to the baseline (V1), the Rust outputs are too; `cargo test` green (incl. the `Fifo` replay property test over 200 random push/pop/clear walks) |
| V3 | Fallback mode = P4 | ✅ `VigilShadow --all` P4 part on the P5 build: golden, corpus, 1 000 generated — no differences; all 8 sensitivity faults reported exactly as on the baseline (7 at +0, the one-ulp position at +9) |
| V4 | Rust drives exactly | ✅ `--primary`: 7 fixed + 1 000 generated sessions, 530 738 frames, 2 134 UI marks actions, 300 world changes, 200 resets; 533 252 view updates (1.68 GB in all, 3.2 KB average), 533 252 checks, 1 422 751 sweep slots verified, 1 422 544 standby slots compared; extras (view vs standby) equal on every frame of the strict sessions; full state = the Rust engine's dump at the end of every session; 0 repairs, 0 failovers, 0 standby differences (99 s) |
| V5 | Rust writes the C++ bytes, alone | ✅ `--sinks`: golden + corpus + 200 generated, each in C++ mode and in Rust mode with the standby: marks, history, journal and detections log identical (wall clock masked), one journal file each |
| V6 | The checks see what they must | ✅ `--host-sensitivity`: a corrupted byte, a corrupted value (parses, only a digest can tell) and a truncated update are each repaired once; permanently corrupted updates and a Rust-only configuration change hand over to the C++ engine; a Rust-only world change, session reset and marks change are each a standby difference at the frame they happened, with a complete report ("driving engine: Rust"), the view staying exact |
| V7 | Failover | ✅ `--failover`: 100 sessions, a Rust panic at a different frame in each — the C++ engine drives from that frame on, every later frame's pulse, the final state and the files equal the C++ engine alone's; without a standby a new C++ engine took over in all 100 |
| V8 | Host behavior | ✅ `shadow_tests` 14 tests / 81 expectations: mode selection (default, switch, standby off; the same session in the full state either way), the user's marks file untouched at start and an edit saved by Rust, = the C++ engine's file, each detection logged once, one journal, failover (= C++ alone, no log line lost or doubled; fresh engine without a standby), a broken view repaired once or handed over |
| V9 | ABI 2 safety | ✅ `vigil-ffi` 7 tests; audit table §4.1 |
| V10 | Performance | ✅ `--host-bench --count 100`, best of 3 alternating rounds, per frame. Compute only: C++ alone 10.7 µs (p99 81); C++ + Rust shadow (P4) 33.5 µs (p99 268); Rust alone 38.8 µs (p99 318); **Rust + C++ standby 57.5 µs (p99 428)** — +28 µs and +24 µs over the matching P4 configuration, p99 +160 µs: within (≤ +250 µs, ≤ +1 ms). With the data folder (disk-bound): C++ alone 123 µs (p99 3.4 ms), P4 153 µs, Rust alone 80 µs (p99 1.2 ms), Rust + standby 101 µs (p99 1.3 ms) — the Rust engine's file writes are cheaper than the C++ engine's |
| V11 | Build and binary | see §4.2 |
| V12 | Diagnostics | ✅ the row and report section (code, `runtimeStatus` mapping); the preview is not hosted, so it shows "in game only" in both rows. No live screenshot can be taken here |
| V13 | Gates | ✅ `cargo fmt --check`, `clippy --all-targets -D warnings` (workspace), `cargo test --release`, `/W4 /WX`, CTest **12/12** (895 s), `validate_repo` (§4.2) |
| V14 | Falsification | ✅ §5 |

### 4.1 `catch_unwind` audit (ABI 2)

| Export | Guard |
|---|---|
| `vigil_rs_abi_version`, `vigil_rs_build_info`, `vigil_rs_panic_unwinds` | Constants; cannot panic |
| `vigil_rs_layout_digest` | `catch_unwind` (0 on panic) |
| `vigil_rs_engine_new`, `vigil_rs_engine_free`, `vigil_rs_buffer_free` | `catch_unwind` |
| `check_schema`, `set_config`, `set_marks`, `load_history`, `reset_session`, `world_changed`, `frame`, `digest`, `selftest_panic` | `call()` (`catch_unwind`, poisoning) |
| `dump`, **`view`**, **`take_log`** | `buffer_call()` → `call()`; a null buffer unless the call succeeded |
| **`set_paths`**, **`set_user_marks`**, **`flush_history`** | `call()`; paths: null-with-length, NUL inside, > 32 767 units refused; marks bytes bounds-checked, trailing bytes and booleans other than 0/1 refused |
| `vigil_rs_engine_message` | A bounded copy; no panic path |

### 4.2 Build and binary (V11)

| Check | Result |
|---|---|
| CI-equivalent clean build of a fresh copy of the tree (one configure, NMake Release, `/W4 /WX`, DLL + launcher + preview, `-DVIGIL_BUILD_RUST=ON -DVIGIL_RUST_ENGINE=ON`) | ✅ no warning, no error |
| The same tree without `rust/.cargo/config.toml` | ✅ refused at configure: "rust/.cargo/config.toml is missing: VIGIL_RUST_ENGINE needs it (static CRT, …)" |
| `Vigil.exe --self-check` | ✅ ok |
| The DLL | 4 705 280 bytes (baseline 4 534 272: +171 KB — the host, the view and ABI 2); contains "(Vigil Rust engine, C ABI 2)"; imports **identical** to the baseline (WINHTTP, OPENGL32, GDI32, USER32, WINMM, SHELL32, ole32, api-ms-win-core-synch-l1-2-0, bcryptprimitives, KERNEL32, ntdll) |
| `validate_repo` | ✅ metadata (1.0-dev.17 — not bumped, the user's), links (37 Markdown files), golden, engine globals (39 files) |
| `VigilShadow --primary` on the clean build | ✅ golden + corpus: the view = the Rust engine = the C++ standby on every call |

## 5. Falsification

Each fault alone in a sandbox copy of the tree, rebuilt (tools build with the Rust engine), the
instrument run, the file restored (P5_PLAN §6). Every fault was caught:

| # | Fault | Caught by | What it showed |
|---|---|---|---|
| F40 | View writer: `scenes_seen` + 1 for players seen in two or more scenes | V4 | The view check failed, the full update could not repair it (the writer is wrong), the C++ engine took over (`corpus-phases-and-roles`, generated) |
| F41 | `Fifo` delta one item too few | V4 | "a list holds 57 items, the engine's 58" — 125 repairs on the golden trace |
| F42 | View reader never trims a list's front | V4 | "a list holds 121 items, the engine's 120" at the 120-item cap |
| F43 | A timeline mutation that bypasses `Fifo` (`back_mut()`) | Compiler | `E0596: cannot borrow data in dereference of Fifo<TimelineEvent> as mutable` — exactness by construction |
| F44 | `Fifo::push_back` does not count | V4 | 125 repairs on the golden trace (and the `lists` property test) |
| F45 | View reader drops `matchStartedMs` (not a digest field) | V4 extras | "view and standby differ in match started: −1 vs 50050" on frame 1 |
| F46 | The host never pushes a UI marks edit | V4 | "the view differs from the Rust engine in the marks" — an edit would otherwise be overwritten silently |
| F47 | The host never pushes configuration changes | V4 | Generated sessions that change settings mid-session: the view cannot equal Rust, C++ took over |
| F48 | `set_user_marks` does not save | V5 | The marks file differs from the C++ engine's |
| F49 | The host drops the Rust engine's log lines | V5 | The detections log differs |
| F50 | No history flush at shutdown | V5 | The history file differs |
| F51 | Failover runs the failed frame on the standby a second time | V7 | "frame N differs from the C++ engine alone" from the panic frame on |
| F52 | Rust engine fault while driving: carry-over 0.75 instead of 0.5 | V4 (standby), V2 | A standby difference at the first carried-over game, with a report |

## 6. Findings

| # | Finding | Action |
|---|---|---|
| P5-1 | `rust/.cargo/config.toml` untracked since P4 (A2) | CMake guard; to be committed |
| P5-2 | The P4 report was incomplete (A1) | Completed |
| P5-3 | Starting the Rust engine must not treat the view's initially empty marks as an edit (it would replace the user's marks file with an empty one) | Designed out (the host records the view's initial revision first); test `host keeps the user's files` |
| P5-4 | A failover after a Rust failure in the middle of a call would lose that call's log lines (the Rust engine's never written, the standby's muted) | `log::DivertScope`: the standby's lines are kept aside and written exactly when the Rust engine's were not; proven by `failover keeps the session` (same count of detection lines as the C++ engine alone) |
| P5-5 | A failover partner reloading its files would count the session twice in the history and open a second journal | `EngineAccess::setFiles`: paths without loading, the Rust session's journal stamp |
| P5-6 | A Rust engine running another configuration than the UI's cannot be shown through the view | Treated as a Rust failure (the C++ engine takes over) — the host pushes and verifies every configuration change, so only a fault can cause it (V6) |
| P5-7 | The Rust engine's file writes are cheaper than the C++ engine's (p99 per frame 1.2 ms vs 3.4 ms with the data folder) | Recorded (V10) |
| P5-8 | A Rust panic in the middle of a frame may leave that frame's journal lines incomplete | Accepted, TECH_DEBT |

## 7. Differences and their classification (RUST_PLAN §6.3)

Offline, between the Rust engine and the C++ engine: **none** (V2, V4, V5, V7 — byte-identical
state and files). Between the view and the Rust engine: none (0 repairs). Intended user-visible
differences: the Diagnostics **Engine** row, the 26 px taller Diagnostics card, the `[Engines]`
report section and the mode-dependent Engine parity tooltip — *expected implementation
differences*, documented here and in LIVE_VALIDATION. Live: none yet (the release has not run).

## 8. Criteria

| Criterion (P5_PLAN §7.1) | Result |
|---|---|
| The Rust engine drives `Vigil.dll`; everything the user sees comes from it through a view proven equal after every call; it is the only writer of the engine's files | ✅ V4, V5, V8 |
| The C++ engine remains as a hidden fallback (setting, start failure, failover) and is validated in every role | ✅ V3, V7, V8 |
| Parity and diagnostic infrastructure retained | ✅ the P4 shadow (fallback), the C++ standby (Rust mode) with the same digests, reports and Diagnostics; `engine_parity.py`, `test_parity.py`, `replay-check`, corpus, generator, golden all unchanged and green |
| No C++ engine code removed or changed in behavior; gates green; falsification recorded; docs updated | ✅ V1, V13, §5, §2 |
| **Live exit criterion** (§7.2): one release with Rust driving, no regression reports, every difference classified (L21) | 🟡 open — only a released build in Lunar Client can meet it |
| **Completion** (§7.3): the C++ engine removed | ⏳ a later pass, after §7.2 |

## 9. State of the migration and next steps

1. **Commit `rust/.cargo/config.toml`** together with this pass (CMake now refuses to build the DLL
   without it). Bump the version and release notes (yours to do).
2. Release, and run the live checklist with L21 (*Engine* "Rust", *Engine parity* "N frames · no
   differences", the fallback switch once). Send any difference or "took over" report.
3. After one release without regression reports: the pass that completes P5 — remove the C++
   engine (`src/detection` engine code, the standby, the fallback setting, the C++ engine suites;
   the view and the UI-side marks store stay until P7), with the Rust suites already mirroring every
   C++ engine test.
4. Then P6 (services).

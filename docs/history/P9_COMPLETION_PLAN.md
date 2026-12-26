# P9 completion — plan (Stage 3)

The last stage of P9 ([P9_PLAN.md](P9_PLAN.md) §5, Stage 3): remove the C++ game runtime, everything that
only served it, and the two switches between the runtimes. Release **1.0-dev.35**.

**Status: done. Released as 1.0-dev.35 on 2026-12-22; L32 passed the same day, and with it P9 is complete.** §4.1 (the preparation) and §4.2 (the removal) are done;
the results of §6 and §7 are in the [report](RUST_P9_COMPLETION_REPORT.md), and so is what turned out differently from
this plan. Before it, Stage 2 was released (1.0-dev.34, Rust drives, 2026-12-22), and **L31** passed on it (on one Lunar
Client build, by the user's decision: P9_PLAN §8). P10 ([P10_PLAN.md](P10_PLAN.md)) is not in scope.

P9_PLAN §12 is the first inventory. This plan checks it against the tree at commit `5675331` (1.0-dev.33) and
corrects it.

---

## 1. Audit

### 1.1 What is left in C++

| What | Files | Lines | After Stage 3 |
|---|---|---|---|
| The game runtime | `src/game` (and `bytecode/`) | 6 896 | Removed; the shims' `.class` files move to `java/classes` |
| The bridges to Rust | `src/shadow` | 4 892 | Removed; `vigil_tape.h` moves to `src/platform` |
| Host code | `src/core`, `src/detection`, `src/identity`, `src/utilities`, `src/net` | 3 312 | Removed; `version.h.in` stays, `nick_skins.inc` moves to `vigil-services` |
| Harnesses | `tools/{shadow,services,preview,parity,formats}` | 4 799 | Removed |
| Suites and generators | `tests/*.cpp`, `tests/*.h`, `tests/runtime` | 4 545 | Removed; the generators are ported first (§1.2, C1) |
| The platform | `src/platform` | 929 | Stays until P10; loses its JNI half (about 200 lines) |
| Test hosts | `tests/launcher`, `tests/jni`, `tests/probe-game/host` | 1 287 | Stay |

About 24 400 of the repository's 26 750 lines of C++ leave.

### 1.2 Findings

| # | Finding | Consequence |
|---|---|---|
| C1 | **The tools to be removed are the only source of the test sessions.** `VigilShadow --plans` writes the 1 008 engine-host sessions, `VigilServices --plans` the 1 500 services sessions, and `VigilParity --export`, `--generate` and `--marks` the plans `vigil-parity` replays. Without them the frozen references have nothing to be compared with. P9_PLAN §12 does not mention it | Port the generators to Rust before removing anything (§4.1, A1). Freezing the plans instead is not practical: 40 sessions are 30 MB, 1.6 MB packed, so 1 000 would add about 40 MB to the repository |
| C2 | **The Rust build reads three C++ files**: `src/game/bytecode/*.h` (`vigil-runtime`, `include_str!`), `src/identity/nick_skins.inc` (`vigil-services`) and `tests/jni/jni_slots.inc` (a test; stays) | Move the first two with a test that the bytes are unchanged (A2) |
| C3 | **`vigil-ffi` cannot leave with its C names.** The Rust runtime calls the engine, the services and the interface through its functions (`vigil-runtime/src/sys/{engine,services,ui}.rs`). They hold the panic boundaries and record the tape's component channel | The crate stays as an internal boundary. ABI 10 removes the exported names, `vigil_rs.h` and the functions nothing calls. Calling the components directly would change what a tape records and break the frozen tapes; it is not part of P9 |
| C4 | **On this machine nothing frozen covers the interface's pixels.** `pages.json` and `gallery.json` hold digests for graphics driver 24.10.20; another one is installed now. Today `runtime_page_parity` compares with `VigilPreview`, which leaves | Record this renderer's digests with `--anchor` while `VigilPreview` is there and equal (A3) |
| C5 | `runtime_perf` compares with the live C++ runtime | Freeze the C++ frame and world-pass cost per machine, as P8 did in `perf.json` (A4). Elsewhere the cost is reported, not judged |
| C6 | The probe's expected events and CheckJNI warnings come from the C++ runtime, and `--update-events` accepts only that runtime | They become frozen. An intended change is made with the Rust runtime and reviewed line by line, as for every other reference |
| C7 | 51 C++ tests leave (`host` 12, `shadow` 18, `services` 14, `features` 7), and so do the two comparisons with the C++ writers, `runtime_log` and `runtime_text`. Many Rust tests cover several of them under other names | A line per test in `tests/test-parity.json`: its Rust twin, or the instrument that proves the same, or why it has nothing left to test (A5). A test with none of these is written |
| C8 | `runtime_transport` compares two transports; one leaves | Its 14 offline answers become a fixture (`tests/fixtures/runtime/transport.txt`) |
| C9 | CI names what leaves in five steps (determinism, format round trips, engine parity, test parity, services parity) and draws the smoke pages with `VigilPreview` | §5 |
| C10 | `validate_repo.py engine-globals` reads `src/detection`, which leaves. It would pass while checking nothing | Point it at `rust/crates/vigil-detection/src`: no `static` that can change (`unsafe` and so `static mut` is already forbidden there; atomics, locks and cells are not) |
| C11 | The tape's platform records (claim, window search, hooks) are written by `dllmain.cpp` through `vigil_tape.h` | The header moves to `src/platform` and stays until P10. New tapes keep the same format as the frozen ones |
| C12 | `VigilLauncherProbe` links `vigil_core` only for its include folders | It gets the folders directly |
| C13 | The component library's version (`vigil_rs_abi_version`, 8) is on every tape: the engine's start asks for it. Raising it to 10 would break the replay of the frozen tapes | It stays 8. The platform's interface gets a number of its own, `vigil_rs_runtime_abi` (10) |
| C14 | The C++ runtime took over when the Rust one could not start or initialize. After Stage 3 nothing does | The start fails like the other startup failures: a log line, the launcher's *Failed* event and the user's message. No hook is installed and the DLL stays loaded, because the runtime's threads may run |

### 1.3 What proves the runtime afterwards

Each instrument that has a C++ side today, and what it is compared with once that side is gone:

| Property | Today | After |
|---|---|---|
| Behaviour call for call (V5) | 74 C++ tapes recorded in each run | The frozen C++ tapes (`tests/fixtures/runtime-reference`), and every live tape kept locally |
| What reaches the game (V3) | The C++ run's events | `tests/probe-game/expected` |
| Replay completeness (V4) | Rust tapes replayed | Unchanged |
| Engine host and decisions (V10) | C++ sessions, frozen lines | The same sessions from the Rust generator, the same frozen lines |
| Services (V11) | As above | As above |
| Interface (V11) | `VigilPreview` and frozen probes | Frozen probes, and frozen digests on anchored renderers (C4) |
| Text, registry, log (V10, V12) | The C++ recorder and the fixtures | The fixtures |
| World-pass OpenGL (V13) | The C++ run and the fixture | The fixture, on the renderer it names |
| Failure policy (V14) | Rust only | Unchanged, without the shadow's two cases |
| Cost (V15) | The live C++ runtime | The frozen cost (C5) |
| Live reads (V7) | The shadow | Nothing. Its purpose ends with the C++ runtime |

## 2. Scope

### 2.1 Removed

* `src/game`, `src/shadow`, `src/core`, `src/detection`, `src/identity`, `src/utilities`, `src/net` (with the
  moves of §1.1).
* The JNI half of `dllmain.cpp`: attaching, class search, pump class, scheduling, the RenderGlobal natives, the
  tape header, the switches. `runtime_switch.h`, and the C++ branch in every hook.
* Libraries `vigil_core`, `vigil_detection`, `vigil_services`, `vigil_runtime`, `vigil_shadow`,
  `vigil_services_driver`, `vigil_ui_driver`.
* Tools `VigilShadow`, `VigilServices`, `VigilPreview`, `VigilParity`, `VigilFormats`, `runtime_text`.
* Suites `host`, `shadow`, `services`, `features`, `runtime_log`; CTests `format_fixtures`, `format_round_trips`,
  `shadow_mode`, `shadow_runtime`, `services_mode`, `runtime_probe`, `runtime_probe_plain`,
  `runtime_probe_shadow`. `tools/ci/cross_formats.py`.
* In Rust: the live shadow (`vigil-runtime/src/jshadow.rs`, `sys/jshadow.rs`, `vigil-jni/src/shadow.rs`), its
  Diagnostics row and host query 19, the declarations of the two switches, and the exports §3 does not list.
* The settings `diagnostics.runtime` and `diagnostics.jniShadow`. A `config.json` that holds them keeps them as
  unknown keys. `diagnostics.recordTape` stays.
* The two exports `Java_Vigil…`. `Vigil.dll` then exports nothing.

### 2.2 Kept

`src/platform`, `tests/launcher`, `tests/jni`, the probe game and its host, `java/`, every frozen reference, the
tape recorder and `vigil-runtime-harness`.

### 2.3 Added

* `rust/crates/vigil-testgen`: the session generators (C1). A crate for tests and harnesses only; nothing in
  `Vigil.dll` or `Vigil.exe` depends on it, and a check on the dependency tree proves it.
* The fixtures `perf.json` and `transport.txt` under `tests/fixtures/runtime`, the renderer anchors, the parity
  matrix lines.
* `java/classes/*.class`, written by `build_java.py`.

## 3. C ABI 10

What the C++ platform still calls. Everything else loses its exported name.

| Function | Role | Replaces |
|---|---|---|
| `vigil_rs_runtime_abi` | This interface's version, checked before anything else (C13). The engine's start still checks the components' (`vigil_rs_abi_version`, `_panic_unwinds`), inside Rust | — |
| `vigil_rs_runtime_start(dll_path, platform)` | Data folder, log, switch, tape header and recording. Everything `mainThread` does before the claim | `log_init`, `data_directory`, `tape_start`, `runtime_install`, and the C++ JSON reader |
| `vigil_rs_log_write` | The platform's own lines | — |
| `vigil_rs_runtime_attach` | The JNI bootstrap, with its failure codes | — |
| `vigil_rs_runtime_detach` | The bootstrap thread, when the start ends after the attach | `detachThread` |
| `vigil_rs_runtime_initialize(hwnd)` | The runtime over the found window | — |
| `vigil_rs_runtime_schedule_pump` | From the bootstrap loop | — |
| `vigil_rs_runtime_swap(hdc)` | Pump and interface frame in one entry | `runtime_pump` + `runtime_swap_buffers` + `runtime_globals`: the hook stops touching JNI |
| `vigil_rs_runtime_window_message` | From the window procedure | — |
| `vigil_rs_tape_active`, `_begin`, `_end` | The platform's own records (C11) | — |
| `vigil_rs_jni_slot_count`, `_slot_index`, `_wrap_always`, `_unwrap`, `vigil_rs_tape_start`, `_stop` | Only for `tests/jni` (V1, V2). Behind the cargo feature `jni-tests`, so the product does not export them | — |

The platform callbacks shrink to three: signal the launcher, hook slots, window hook active. The RenderGlobal
natives are Rust functions, in the same tape entries.

**The order of JNI calls in the swap must not change.** `vigil_rs_runtime_swap` makes the same calls the C++ hook
makes today (`getMinecraft`, pump, release), inside the same tape entry. The frozen tapes prove it.

## 4. Order of work

### 4.1 Preparation: adds and freezes, removes nothing

Each step is its own commit on `dev`, with every existing check green. **Done: A1 to A6**
(2026-12-22; A3 already with the Stage 2 preparation, `a854937`: 1,214 pages and 774 toolkit scenes for the present
driver, 0 differences).

| Step | Work | Proof |
|---|---|---|
| A1 | `vigil-testgen`. The simulator, scenarios and random numbers already exist in Rust (`vigil-detection/tests/common`, proven by `random.txt`) and move there. New: `mt19937_64` and its distributions as MSVC draws them, `corpus.h`, `generator.h`, the host events of `VigilShadow`, the marks scripts and `services_generator.h` (about 2 000 lines of C++) | The Rust generator's whole output is **byte-identical** to the C++ tools', for the full counts: 1 008 host sessions, the 7 corpus scenarios × 416 configurations, 1 000 generated scenarios, 300 marks scripts, 1 000 + 500 services sessions |
| A2 | `java/classes`, `nick_skins.inc` | A test compares every byte with the C++ files while both exist |
| A3 | Renderer anchors (`page_parity.py --anchor`, `toolkit_parity.py --anchor`) | Every probe equal, and the Rust preview equal to `VigilPreview` on the same renderer |
| A4 | `perf.json` from the C++ runtime, best of 5, keyed by renderer and processor; `transport.txt` | The Rust runtime within 1.10 × of the frozen cost; 14 of 14 answers |
| A5 | The parity lines of the 51 tests; the missing Rust tests written | `test_parity.py` accepts the matrix with the C++ suites still running |
| A6 | `vigil_rs_runtime_start` and `vigil_rs_runtime_swap`, used by the C++ platform when Rust drives | The Rust probe matrix; strict replay of the frozen tapes |

### 4.2 The removal

1. On the last commit with both runtimes, run the **full gate once more**, including the C++ matrix. This is the
   final proof with both sides, and its commit is named in every reference's README.
2. Remove, in an order that keeps each commit building: harnesses and suites, then the C++ branch in
   `src/platform`, then `src/game` and `src/shadow`, then the libraries below them, then the shadow in Rust, then
   the exports (ABI 10).
3. `CMakeLists.txt`: `Vigil.dll` is `src/platform` and `vigil_runtime.lib`. The three options
   `VIGIL_RUST_ENGINE`, `VIGIL_BUILD_RUST` and `VIGIL_BUILD_PREVIEW` lose their meaning. `VIGIL_BUILD_RUST`
   becomes the only one, on by default in CI (§5).
4. Correct the comments that name removed files (77 Rust files mention one): say where the code was, not where it is.
5. Validate (§6), falsify (§7), documents, release.

## 5. Continuous integration

CI runs only `runtime_log`, `jni_layout` and `jni_forwarding`. It configures without `VIGIL_BUILD_RUST`, so it has
never run the other `runtime_*` tests. After the removal they are the
only proof of the runtime, so the ones that need neither a window nor a graphics driver must run there.

| Step today | After |
|---|---|
| Engine determinism (`VigilParity` twice) | `vigil-parity` twice on the same plans |
| Format round trips (`VigilFormats`) | Removed; `cargo test -p vigil-formats` checks the frozen fixtures |
| Engine parity | The same script, plans from `vigil-testgen` |
| Test parity | Against the records alone |
| Services parity | The frozen sessions through the native runner; the ABI replay leaves with `VigilServices` |
| — | **New**: strict replay of the frozen C++ tapes |
| — | **New**: `host_parity.py` (engine host, decisions, services), the text, registry, log and transport fixtures |
| — | **New, informational first**: the probe game with the Rust runtime (CI has a JDK; the window is not known to work there) |
| UI smoke and UI references with `VigilPreview` | `vigil-app-preview` |
| Detection engine owns no globals | The same check on the Rust engine (C10) |

## 6. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| X1 | The generator writes what the C++ tools wrote | A1's byte comparison, on the last commit with both | 0 differing bytes |
| X2 | Behaviour call for call | Strict replay of the frozen C++ tapes and of every live tape of L30 and L31 | All equal, with the manifest's entry and call counts |
| X3 | The game sees the same | The Rust probe matrix: 6 scripts, 10 variants, 14 fault runs | Expected events; no new CheckJNI warning |
| X4 | Engine host, decisions, services | `host_parity.py` | Every frozen line met |
| X5 | Interface | `page_parity`, `ui_workflows`, `ui_switch`, `ui_declarations`, `toolkit_parity` with `vigil-app-preview` | Probes equal; digests equal on anchored renderers |
| X6 | Text, registry, log, transport, world-pass OpenGL | The runtime fixtures | Equal |
| X7 | Failure policy | `runtime_parity.py failure` | One restart, then a stop, for each entry |
| X8 | Cost | `perf` against `perf.json` | At most 1.10 × |
| X9 | A 1.0-dev.34 `config.json` with the old switches | A registry script | Loaded, ignored, written back unchanged |
| X10 | The DLL | Size, imports, exports recorded | No new system library; no exports |
| X11 | Nothing names what left | `git grep` outside plans and reports | Only history |
| X12 | Gates | Fresh copy, CI configuration, every remaining instrument; then CI itself | All pass |

## 7. Falsification

Planted after the removal, so that each must be caught by the frozen side alone:

* The 22 faults of P9_PLAN §7, minus those of the shadow (server X read as Y, a shadow that writes), which leave
  with it. The first moves to X2.
* The swap entry releases the Minecraft reference before the pump (X2); `getMinecraft` called twice (X2).
* A generator draw in another order (X1), and a session missing from its output (X4: every frozen line must be met).
* A frozen tape with one byte changed, one with its manifest line changed too, one missing, one extra (X2).
* An old switch honoured again (X9).
* A busy loop in the pump, on the machine `perf.json` names (X8).
* One shim's bytes changed (A2's test before the move; X3 after it).

## 8. Live validation: L32

One session, on 1.0-dev.35:

* Everything as on 1.0-dev.34: the checklist of L31 once through.
* `diagnostics.runtime: 1` in `config.json` changes nothing.
* `runtime.log` and `vigil.log` hold no line about a shadow or a second runtime.
* *Tick cost* and frames per second as on 1.0-dev.34.

**P9 is complete when L32 passes.**

## 9. Rollback

* **For users**: run 1.0-dev.34. It has both runtimes, and no file format changes in Stage 3.
* **In the code**: preparation, removal and ABI 10 are separate commit series. The removal is one merge that
  reverts cleanly, because the preparation leaves the C++ side working.
* **After Stage 3 there is no second runtime in the DLL.** A fault that needs the C++ runtime for comparison is
  studied with 1.0-dev.34 and its tapes. This is the reason for L31 before this stage and for the last full gate
  in §4.2.

## 10. Risks

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| A generator port that differs only in rare sessions | Medium | High: a reference silently covers less | X1 compares the whole output for the full counts, not samples |
| Something was proven only by a C++ test nobody listed | Medium | Medium | A5 maps all 51 tests before any is removed |
| The swap entry changes the order of JNI calls | Low | High | X2 on the frozen tapes, before and after ABI 10 |
| A reference can no longer be recorded again from C++ | Certain | Medium | A build of the last commit with both sides is kept; its hash is in each README. Intended changes are reviewed line by line |
| A graphics driver update makes the pixel digests unusable again | High | Low | Probes are always compared. `--anchor` records a new renderer when the previous release's preview gives the same pixels on it |
| The frozen tapes do not contain a path that live play reaches | Medium | Medium | The live tapes of L30 and L31 stay on the user's machine as a private second reference (X2) |

## 11. Exit criteria

1. L31 passed before the first removal commit.
2. X1–X12 pass; the faults of §7 are caught; the results are in `docs/history/RUST_P9_COMPLETION_REPORT.md`.
3. The inventory of §2.1 is gone, and CI runs the steps of §5.
4. 1.0-dev.35 is released, and L32 passes.
5. Documents: RUST_PLAN §7 (P9 ✅), ARCHITECTURE, VALIDATION, LIVE_VALIDATION, TECH_DEBT (the C++ entries closed),
   the READMEs.

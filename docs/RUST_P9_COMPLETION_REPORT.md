# Rust migration — the P9 completion: the C++ game runtime removed

The last stage of P9 ([RUST_PLAN.md](../RUST_PLAN.md) §7). Plan: [P9_COMPLETION_PLAN.md](../P9_COMPLETION_PLAN.md).
Before it: Stages 1 and 2 ([RUST_P9_REPORT.md](RUST_P9_REPORT.md), [P9_PLAN.md](../P9_PLAN.md)), shipped as 1.0-dev.33 and
1.0-dev.34. **L31 passed** on 1.0-dev.34: the Rust runtime drove in Lunar Client and nothing was different.

**Released as 1.0-dev.35 on 2026-12-22** (`d525242`, the download checked). **Open: its live item L32**
([LIVE_VALIDATION.md](LIVE_VALIDATION.md) §6.13). P9 is complete when L32 passes.

| | |
|---|---|
| Outcome | The C++ runtime, everything that only served it and the switches between the runtimes are removed. `Vigil.dll` is the C++ platform (`src/platform`, about 700 lines, P10's) over one Rust library |
| What changes for the user | Nothing they should notice. The Rust runtime is the one that has driven since 1.0-dev.34. If it cannot start, no other runtime takes over: Vigil says so and stays off, and the game goes on |
| What was removed | 112 C++ files, 24 464 of 26 630 lines (§1). In Rust the live shadow (3 files, 966 lines) |
| What was added | C ABI 10, the platform's interface; an interactive window for `vigil-app-preview`; the probe game as a CI job; before the removal, `vigil-testgen` and the last frozen references (§2) |
| Evidence | §4 (validation X1–X12), §5 (falsification) |

The last commit with both runtimes is **`227451b`**. Every reference recorded from C++ names it, or the older build it came
from.

---

## 1. What was removed

| Area | Files | Lines | What |
|---|---|---|---|
| `src/game` | 30 | 6 896 | The Minecraft adapter and the runtime; the Java shims as C++ headers (their `.class` files are in `java/classes`) |
| `src/shadow` | 32 | 4 898 | The engine host, the drivers of the services and the interface, the C side of ABI 1–9, the host bridge, the tape's taps |
| `src/core`, `src/detection`, `src/identity`, `src/utilities`, `src/net` | 30 | 3 303 | JSON, log, settings, paths; configuration documents and traces; the identity façade; the utilities' state; the HTTPS transport |
| `src/platform` | 1 | 19 | `runtime_switch.h`; `dllmain.cpp` also lost its JNI half, and both hooks their C++ branch |
| `tools` | 7 | 4 799 | `VigilShadow`, `VigilServices`, `VigilPreview`, `VigilParity`, `VigilFormats` |
| `tests` | 12 | 4 549 | The suites `host`, `shadow`, `services`, `features`; `runtime_log`, `runtime_text`; the C++ simulator and generators |

With them left seven C++ libraries, the options `VIGIL_RUST_ENGINE` and `VIGIL_BUILD_PREVIEW`, the scripts `cross_formats.py`
and `testgen_parity.py`, every `--freeze` and C++ mode of the runtime's, services' and interface's instruments, and the exports of
`Vigil.dll`. In Rust: the live JNI shadow, its Diagnostics row, and the settings `diagnostics.runtime` and
`diagnostics.jniShadow`. A `config.json` that holds them keeps them, and they do nothing. `diagnostics.recordTape` stays.

**C++ that is left**: 17 files, 1 971 lines. The product's share is `src/platform` (733 lines) and `assets/resources.h`. The rest is test
code: `tests/jni`, `tests/launcher` and the probe game's host.

## 2. What replaced it

| Before | Now |
|---|---|
| The C++ tools wrote the test sessions | `vigil-testgen` writes the same bytes for the same seeds. It was compared with the C++ tools' whole output while they existed (X1) |
| The C++ runtime ran beside the Rust one in the probe game | Its events are frozen (`tests/probe-game/expected`), and so are 38 of its tapes (`tests/fixtures/runtime-reference`) |
| Text, registry, log and HTTPS answers came from C++ programs | Frozen in `tests/fixtures/runtime` |
| Cost against the live C++ runtime | Against its cost frozen per machine (`tests/fixtures/runtime/perf.json`). On another machine the cost is only reported |
| The interface against `VigilPreview` | Against the frozen references alone. `--anchor` records another graphics driver from a build that matches on a known one |
| 51 C++ tests and 2 comparisons | A line for each in [`tests/test-parity.json`](../tests/test-parity.json): 50 name Rust tests that expect the same, 3 an instrument |
| `VigilPreview`'s window | `vigil-app-preview` without `--shot` |
| CI ran the C++ suites, and of the runtime's tests only three | CI configures with `VIGIL_BUILD_RUST` and runs every CTest except the probe game's five; the probe game itself is a job of its own, informational for now |

**C ABI 10** (`src/platform/vigil_runtime_abi.h`, `vigil_tape.h`) is all that crosses between C++ and Rust: seven entries (start,
attach, detach, initialize, schedule the pump, swap, window message), the version, the log line and four functions of the
tape. The runtime calls back three. The hooks no longer touch JNI: the swap entry makes the calls that the hook made, in the
same order.

## 3. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | `vigil-ffi` stays, as an internal boundary without exported names, at version 8 | The frozen tapes hold every call across it and its version (plan, C3 and C13) |
| 2 | Nothing takes over when the runtime cannot start | There is nothing to take over. It is reported like the other startup failures, no hook is installed, and the DLL stays loaded because threads of the runtime may run (C14) |
| 3 | `tests/jni` has a library of its own, `vigil_jni.lib`, with the functions only it calls (feature `cpp-tests`) | The plan had them behind a feature of the product's library. This way `Vigil.dll`'s library is never built with them |
| 4 | `VIGIL_BUILD_RUST` stays off by default; CI and the local gate set it | A plain build makes the product and the launcher's and JNI tests only |
| 5 | A tape of 1.0-dev.34 or before is replayed with the two removed switches declared (`vigil-runtime/src/replay.rs`) | They are in what those tapes hold: the count of loaded settings, the saved `config.json`, what the interface was told. Without them no frozen tape gets past its first entry. Vigil itself never declares them (X9) |
| 6 | `validate_repo.py engine-globals` reads the Rust engine: no static that can change, no dependency but the format crate | The folder it read is gone; it would have passed while checking nothing (C10) |

## 4. Validation (P9_COMPLETION_PLAN §6)

| # | Requirement | Check | Result |
|---|---|---|---|
| X1 | The generator writes what the C++ tools wrote | `tools/ci/testgen_parity.py` on `227451b`, the full counts, byte for byte. Since then: the frozen references, which need the same sessions (X4) | Pass. Equal, byte for byte: the corpus (2 912 runs), 1 008 engine-host sessions (580 MB), 1 000 generated scenarios (545 MB), 300 marks scripts and 1 500 services sessions. The other 500 identity sessions race their worker, so no two runs of either tool agree; their actions are equal, in order |
| X2 | Behaviour call for call | `runtime_reference` (38 frozen C++ tapes, with the manifest's entry and call counts); `runtime_parity.py live` on the tapes of L30, kept on the user's machine | Pass. 38 of 38 frozen tapes: 6 842 402 calls equal. Both tapes of the real game: 15 202 340 calls equal, the Rust runtime's replayed twice with the same outcome; the C++ and the Rust tape found the same 175 members of the game |
| X3 | The game sees the same | `runtime_probe`, `runtime_probe_jni`: every script, variant and fault; the expected events, no new CheckJNI warning, and each run's own tape replays | Pass. 74 runs, all under CheckJNI: 6 scripts in 10 variants, and 14 with a fault in the game's answers. The expected events, no new warning, and every run's own tape replays equal. 24 more runs with failures planted in the calls into Java (6 scripts, 4 seeds): their tapes replay equal |
| X4 | Engine, engine host, decisions, services | `engine_parity`, `services_parity`, `runtime_host_parity`, `runtime_services_parity`: every frozen line met | Pass. The engine: 2 912 corpus runs, 1 000 generated scenarios (525 982 frames) and 300 marks scripts, whole state. The engine host and the runtime's decisions: 1 008 of 1 008 frozen sessions each. The services: 1 500 of 1 500 sessions through the driver; every event and request of 150 more by themselves |
| X5 | Interface | `runtime_page_parity`, `runtime_ui_workflows`, `runtime_ui_switch`, `runtime_ui_declarations`, `toolkit_parity` | Pass, 0 differences: 1 214 page captures with 4 240 probes, 774 toolkit captures, 13 workflows, the restart and stop of a failed interface, 283 setting declarations |
| X6 | Text, registry, log, transport, world-pass OpenGL | `runtime_fixtures`, `runtime_transport`, `runtime_probe_gl` | Pass. Equal: 2 758 text outputs, 10 registry scripts, 622 log lines, 14 transport cases without a network, the world pass's pixels and the OpenGL state it leaves |
| X7 | Failure policy | `runtime_failure`: one restart, then a stop, for each entry; a failing start is refused | Pass, 9 planted failures. The 5 entries that run every frame: one restart, then a stop. The 2 that run once: one restart. The 2 steps of the start: refused. The game ran to its end each time |
| X8 | Cost | `runtime_perf` against `perf.json`: at most 1.10 × | Pass. A frame costs 0.850 ms, the C++ runtime's 0.891 ms (0.95 ×); the world pass 0.092 ms against 0.099 ms (0.93 ×) |
| X9 | A 1.0-dev.34 `config.json` with the old switches | `cargo test -p vigil-runtime` (`the_old_runtime_switches_are_kept_and_ignored`, `a_start_without_a_platform_fails_and_the_old_switch_is_ignored`); the probe's `idle` script starts with both switches set | Pass. Both switches are read, ignored and written back as they were; the `idle` script draws its interface with both set |
| X10 | The DLL | `runtime_perf` lists the size, the imports and the exports. No new system library, no exports | Pass. 5 308 928 bytes (6 167 552 at `227451b`, with both runtimes); the same 11 system libraries; no exports (there were 2) |
| X11 | Nothing names what left | `git grep` outside plans, reports, frozen files and notes of origin; `validate_repo.py links` | Pass. No code, build file, workflow or script refers to a removed file or program. What still names one: comments that say where a module was ported from (the crates' `lib.rs` point to `227451b`), headings inside the frozen formats, old live-validation steps marked as such, and two compiled Python caches committed in P7D (`tools/ci/__pycache__`). Links: 68 files, none broken |
| X12 | Gates | A fresh copy in CI's configuration with every instrument, the probe also at 150 ms a frame; then CI itself | Local: pass. A fresh copy with warnings as errors: 23 of 23 CTests, format, lints, `validate_repo.py` and the self-check; the probe at 150 ms a frame: 74 of 74. CI: the first run failed on a slow runner, runs 2 and 3 (the same product code) passed, run 3 with the probe game job. Two faults in one test file, both a use after free in the test itself, not in the product: `vigil-ffi`'s `abi.rs` read a frame from a trace already dropped, and dropped the identity host's context while an abandoned worker could still call it. On processors kept busy it crashed in 25 of 293 runs; fixed, in 0 of 230. The compiler now refuses both mistakes, and the time limits of the other service and launcher tests can only be reached by a hang |

## 5. Falsification (P9_COMPLETION_PLAN §7)

Each fault is planted after the removal and must be caught by the frozen side alone. "A shadow that writes chat" of
P9_PLAN §7 left with the shadow.

| # | Fault | To be caught by | Result |
|---|---|---|---|
| 1 | A JNI slot shifted | `jni_layout` | Caught: both slots named |
| 2 | A `va_list` float read as a 32-bit value | `jni_forwarding` | Caught: 3 calls differ |
| 3 | The recorder skips the clock channel | `runtime_probe` (the run's own tape) | Caught |
| 4 | `posX`'s obfuscated fallback misspelled | `runtime_reference` | Caught by 3 of the 38 tapes: the two with obfuscated names, and one where the member is not found |
| 5 | One exception left pending | `runtime_probe` (the tape's JNI rules) | Caught; also by 12 tapes |
| 6 | A local reference leaked in the sampler loop | `runtime_reference` | Caught by 34 tapes |
| 7 | Server Y read from server Z | `runtime_reference` (it was the shadow's to catch) | Caught by 34 tapes |
| 8 | The block cache key's sign wrong | `runtime_reference` | Caught by 34 tapes |
| 9 | The chat reader keeps `[Vigil]` lines | `runtime_reference` | Caught by 15 tapes |
| 10 | The team colour's white rule inverted | `runtime_reference` | Caught by 14 tapes |
| 11 | A binding note's arrow changed | `runtime_reference` | Caught by 2 tapes |
| 12 | The highlight's interpolation uses `posX` for `lastX` | `runtime_probe_gl` | Caught; also by 23 tapes |
| 13 | An alert's click action reversed | `runtime_host_parity` | Caught; also by 7 tapes |
| 14 | `/vigil search` drops its first character | `runtime_reference` | Caught by 5 tapes. The 60 host sessions tried did not see it |
| 15 | The menu-close path skips `displayGuiScreen(null)` | `runtime_reference` | Caught by 25 tapes, and by the probe |
| 16 | The registry clamp uses `>` | `runtime_fixtures` | Caught |
| 17 | The log's timestamp format | `runtime_fixtures` | Caught |
| 18 | A services event reordered | `runtime_reference` | Caught by 20 tapes |
| 19 | An identity answer from a stale view | `runtime_reference`, `runtime_services_parity` | Caught by 32 tapes. If it begins with the first identity request: by the services sessions, by no tape |
| 20 | The restart count | `runtime_failure` | Caught: 2 restarts, no stop |
| 21 | A busy loop in the pump | `runtime_perf`, on the machine `perf.json` names | Caught: 2 ms more in the pump make a frame 3.03 × the C++ runtime's |
| 22 | The swap entry releases Minecraft before the pump | `runtime_reference` | Caught by all 38 tapes, and by the probe |
| 23 | `getMinecraft` called twice in the swap | `runtime_reference` | Caught by all 38 tapes |
| 24 | A generator draw in another order | `runtime_host_parity` | Caught; also by the engine's and the services' references |
| 25 | A session missing from the generator's output | `runtime_host_parity` | Caught: 1 007 of 1 008 sessions; also by the services', 1 498 of 1 500 |
| 26 | A frozen tape with one byte changed | `runtime_reference` | Caught: refused by its SHA-256 |
| 27 | The same, with its manifest line changed too | `runtime_reference` | Caught: the replay differs at that place |
| 28 | A frozen tape missing; one too many | `runtime_reference` | Caught, both |
| 29 | An old switch honoured again | `cargo test -p vigil-runtime` | Caught; also by the probe, whose start fails |
| 30 | One shim's bytes changed | `runtime_probe`, `runtime_reference` | Caught: a changed name by the probe, the world pass's drawing and 25 tapes; a changed version number, which the game cannot notice, by 25 tapes |

**Two results led to a change.**

* **Fault 30:** the probe did not see that the world hook could not be installed; only the tapes did. The game itself
  notices nothing: only the outlines are missing. The probe now demands the hook in the runtime's log wherever the runtime
  needed it.
* **Fault 19:** as first planted, it began with the first identity request. No frozen tape holds one, because the identity
  tools are off by default. It is now planted in both forms, and the services sessions cover the requests.

Seven more faults were caught: a digit changed in each of the other frozen references, an old switch declared again, a host
event reordered, a queue party's two ids swapped, a uuid handed over as the name, Ctrl and Shift swapped on the way to the
interface, plain HTTP accepted. Of 16 single bytes changed anywhere in one tape, with its manifest line changed to match, the
replay noticed 14. Without the forged line the SHA-256 refuses each of them.

`engine-globals` was tried on a copy: a `static mut`, an atomic, a `thread_local`, a `Mutex` static and a dependency on another crate
are refused; a comment and a parameter that names one are not.

## 6. What stays open

* **L32**, on the released 1.0-dev.35.
* **The platform is C++** until [P10](../P10_PLAN.md), which also owns what happens when the game closes.
* **After a failed start, a second start of `Vigil.exe` in the same game says "already running".** The first start reports the
  failure correctly. Older than P9 for most failures; P10 owns the handshake (F15).
* **No reference can be recorded from C++ again.** An intended change replaces the lines it affects, reviewed, and the
  reference's README says from when they are the Rust side's.
* **CI does not draw.** Hosted runners have no framebuffer objects, so the pixels, the workflows and the world pass are
  checked by the local gate before a release, and the cost only on a machine that `perf.json` names.
* **The defects the port kept on purpose** ("matches" counts too many, calls into Java before an exception is cleared) and the shapes
  that only C++ needed can be changed now, each by itself: [TECH_DEBT.md](TECH_DEBT.md).

## 7. Rollback

* **For users**: 1.0-dev.34. It has both runtimes and reads the same files; no format changed in this stage.
* **In the code**: the removal reverts to `227451b`, whose C++ side works.
* **To compare with C++**: 1.0-dev.34 with `"diagnostics.runtime": 1` in the game, or a build of `227451b` offline.

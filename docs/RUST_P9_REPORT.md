# RUST_PLAN P9 — the game runtime in Rust: Stage 1 report (in progress)

Plan: [P9_PLAN.md](../P9_PLAN.md). Stage 1 builds the Rust runtime and its instruments while the C++ runtime
keeps driving (release 1.0-dev.33). **This report is a progress record: Stage 1 is not complete, nothing is
released, and live item L30 is not ready.** Version is unchanged (1.0-dev.32).

## 1. Done

**Step 2 of Stage 1 (§5): `vigil-jni` and its instruments (§4.1).**

* `rust/crates/vigil-jni`:
  * `sys/slots.rs`: the 235 slots of `JNINativeInterface_` (JDK 21). The indices the code calls are derived at
    compile time from the one name table.
  * `jni.rs`: the 43 JNI functions Vigil uses, as the `Jni` trait.
  * `sys/mod.rs`: `RawJni` and the invoke interface.
  * `sys/proxy.rs`: the recording proxy. It forwards every call unchanged and records it, decoding `va_list`
    arguments by the method signature learned from `GetMethodID`.
    It copies only the 234 slots before `IsVirtualThread`, which JDK 19 added: Java 8–18 JVMs, including
    Lunar's Java 17, have no such slot. The V1 test builds against JDK 9–21 headers and checks 234 or 235 slots.
  * `tape.rs`, `record.rs`: the tape format (`vigil-tape` 1) and the process recorder, with the 10 min /
    256 MB cap.
  * `replay.rs`, `shadow.rs`: the replay `Jni` and the live shadow's read-only `Jni`, which refuses writes.
  * `sys/exports.rs`: the C ABI of the proxy and the tape, declared in `src/shadow/vigil_tape.h`.
* **The replay session** (`vigil-jni/src/session.rs`): strict replay of a tape, one thread at a time.
  * Every outward call of the runtime is compared with the tape and answered from it.
  * A re-entry (a native entered during a JNI call, a host callback) is fed back into the runtime.
  * Work the environment did on its own (a component's log line) is skipped.
  * The first difference stops the replay, with the last 200 records of both sides. A tape cut at its cap
    stops without a difference.
* **The component ABI on the tape.** Every `vigil_rs_*` export of `vigil-ffi` is now a thin wrapper around
  its unchanged body.
  * While a recording runs, the wrapper records the arguments (the runtime's outputs) and the result and
    out-values (its inputs) on the `abi` channel. Both runtimes call these exports, so they record them
    identically.
  * The four memory and answer helpers are not recorded.
  * The host callbacks (interface query and action; identity config, clock, log, fetch and tap) are recorded
    on the `callback` channel.
  * The Bordic key is masked, in the settings answer and in request URLs (D15).
  * Operation codes are in `vigil-jni/src/taps.rs`.
* **`vigil-runtime-harness`**: `dump` and `check` (every call closed on every thread) for tapes; `replay`
  comes with the runtime (step 3).
* **One Rust library.** `rust/crates/vigil-runtime` builds `vigil_runtime.lib`, the only Rust static library
  that every C++ binary links. It carries `vigil-ffi`'s C ABI 1–8, unchanged, plus `vigil-jni`'s.
  * `vigil-ffi` is now an rlib.
  * The CMake target keeps the name `vigil_rs`.
  * The runtime's port lands in this crate (step 3).
* **One log writer (D10) and the data-folder override (G8)**, the first of the C++ seams (step 1):
  * `vigil-runtime/src/log.rs` is the Rust log, with `core/log`'s file and in-memory line formats and its
    4 MB rotation. Each line is also recorded on the tape (`log.write`).
  * `Vigil.dll` installs it as `core/log`'s sink at load (`src/shadow/rust_log.cpp`), so every C++ log line
    goes through it. Binaries without the sink (`VigilLauncherProbe`, the instruments) keep the C++ writer.
  * `VIGIL_DATA_DIR`, when set and not empty, is the data folder for both `paths::dataDirectory` and the
    Rust `paths::data_directory`.
  * ABI 9 so far: `vigil_rs_log_init`, `_write`, `_recent` and `vigil_rs_data_directory`
    (`src/shadow/vigil_runtime_abi.h`).
* **The hidden switches (D12)**: `diagnostics.runtime` (0 default, 1 C++, 2 Rust), `diagnostics.jniShadow`
  (on) and `diagnostics.recordTape` (off), in `src/core/diagnostics.cpp`.
  * They are read from `config.json` when the DLL loads, before the registry exists, with the registry's
    rules. They are also registered with no group, so Settings does not show them and `config.json`
    keeps them. The preview does not register them, so its frozen references are unchanged.
  * Until the Rust runtime is complete, `diagnostics.runtime: 2` logs that the C++ runtime drives.
* **The recorder in the C++ runtime (§4.2):**
  * With `diagnostics.recordTape` on, the DLL records from load, before its first JNI call (G11), to
    `<data>\tapes\<time>-cpp.vtape`, capped at 10 minutes or 256 MB. The header has the version, build,
    runtime, OS build and the command line with the user's folder and name replaced.
  * Entries (`src/shadow/vigil_tape.h` `tape::Entry`): the bootstrap thread (thread 0), the three natives,
    the window procedure and the `SwapBuffers` hook (thread 1). Each wraps its `JNIEnv` with the proxy,
    and `currentEnv()` does too, so every JNI call of the C++ runtime is recorded.
  * The VM calls (`JNI_GetCreatedJavaVMs`, `AttachCurrentThread`, `GetEnv`, `DetachCurrentThread`) and the
    pump-in-flight flag the bootstrap reads are recorded as inputs.
  * The recorder now flushes at least once a second, since the game ends without stopping it (G4). A
    stopped recording ends with a `stopped` mark; a tape without a closing mark ended with the process and
    is read as truncated.
  * With no recording running, each tap is one call that reads an atomic flag, and the proxy is not used.
  * Every clock read of the runtime goes through `src/shadow/clock_taps.h` and is recorded as an input:
    the performance counter and its frequency (`nowMs`), `GetTickCount64` (five sites), the wall clock and
    local time of a trace's name and start, and the drivers' `steady_clock` cost measurements. The
    platform layer's own timers (hook retries, the chain probe) are P10's and stay untapped.
  * The runtime's window and platform calls go through `src/game/win_taps.h`: `WindowFromDC`,
    `GetClientRect`, `MapVirtualKey`, `GetKeyState`, key names, `SetCursor`, `ShellExecute` (opening a
    folder), the launcher signal, and the hook health shown in Status.
  * Files the runtime writes (`config.json`, detection traces) are reported to `core/file_events.h`, whose
    observer in `Vigil.dll` (`src/shadow/file_taps.cpp`) records each write's path, size and FNV-1a 64
    digest. The log, the engine's files and the interface's are already recorded through the log and
    the component ABI.

## 2. Validation so far

| # | Instrument | Result |
|---|---|---|
| V1 | `tests/jni/jni_layout.cpp` (CTest `jni_layout`): `offsetof` of every slot in the JDK's `jni.h` against `vigil-jni`'s table; `vigil-jni` test `slots_match_include` | 235 slots, 0 failures |
| V2 | `tests/jni/jni_forwarding.cpp` (CTest `jni_forwarding`): one script of calls on a checking fake JNI, run directly and then through the proxy while a tape records. It uses the C++ wrappers (`va_list`) and the `…A` functions, with every argument type from `jboolean` to `jdouble`, objects, nulls and the exception state. The tape is then read back | 72 calls and 44 results identical; decoded values exact |
| Replay (unit) | `vigil-jni` session tests: a matching runtime; a wrong argument; a missing call; a re-entry with environment work skipped; a wrong answer to a re-entry; a truncated tape; a runtime panic | All behave as specified |
| ABI recording | `vigil-ffi` test `tape`: a session of exports with and without a recording | Same results; 10 calls recorded with their exact values; tape structure valid; `buffer_free` not recorded |
| D10, G8 | `tests/runtime/runtime_log.cpp` (CTest `runtime_log`): the same lines (bytes outside UTF-8, an empty message, a null channel, 205 more lines) through the C++ writer and then through the Rust sink; the data folder with, with an empty, and without `VIGIL_DATA_DIR`. `vigil-runtime` unit tests for stamps, rotation, the in-memory cap and every data-folder branch | Files identical apart from time stamps; both rotate above 4 MB; the same 200 newest lines; the same folder in every case |
| D12 | `host_tests` "diagnostics switches at load": ten `config.json` texts (missing keys, numbers to round and clamp, booleans, strings, nulls, a bad document, no file) read by the early reader and loaded by the registry | The same switches in every case |
| File channel | `host_tests` "files written are reported": a settings save and a five-frame trace with a test observer | One replace for `config.json` and its exact bytes; the trace's header and one append per frame, which rebuild the file |
| Taps off | Every CTest and Rust test, with the taps and proxy wrapping compiled in and no recording running | Unchanged results. The taps with a recording running need a JVM: the probe game (step 4) |
| V16 (partial) | Full CMake build `/W4 /WX`; CTest (all but `launcher_parity`, which this change does not touch); `cargo fmt`, `clippy -D warnings`, `cargo test -p vigil-jni`; `validate_repo` (metadata, links, golden, engine-globals) | All pass |

## 3. Falsification runs (§7)

Each fault was planted, run, and reverted. Afterwards the instruments were re-run and passed.

| Fault | Planted as | Caught by | Result |
|---|---|---|---|
| A JNI slot shifted | `DefineClass` and `FindClass` swapped in `SLOT_NAMES` | V1 | 2 failures: `DefineClass: jni.h 5, include 5, vigil-jni 6`, `FindClass: jni.h 6, include 6, vigil-jni 5`. V2 also fails (the test process crashes when calls reach the wrong functions) |
| A `va_list` float read as a 32-bit value | `decode_arg` reads `F` from a `va_list` as `Float(raw as u32)` | V2 | 3 failures: the tape lacks the exact `CallObjectMethod`, `CallFloatMethod` and `CallDoubleMethod` arguments |
| The Rust log's file line format | One space instead of two after the time stamp (`log.rs`) | `runtime_log` | 4 failures: every channel's file differs from the C++ writer's |
| A trace frame not reported | `files::appended` skipped for the third frame (`trace.cpp`) | `host_tests` | 2 failures: 5 events instead of 6; the reported bytes no longer rebuild the file |
| The early reader rounds differently from the registry | `std::trunc` instead of `std::round` for `diagnostics.runtime` | `host_tests` | 1 failure: `runtime 1 vs 2` for the value 1.6 |

## 4. Remaining for Stage 1

These steps follow P9_PLAN.md §5.

* **Step 1, the C++ seams:**
  * the shadow's step calls;
  * the `diagnostics.runtime` dispatch to the Rust entries (they come with step 3);
  * the rest of ABI 9.
* **Step 2, the rest:** `vigil-runtime-harness replay`, which needs the runtime (step 3).
* **Step 3:** the whole Rust runtime (`vigil-runtime`).
* **Step 4:**
  * the probe game;
  * `tools/ci/runtime_parity.py`;
  * the ported harnesses;
  * the new fixtures.
* **Step 5:**
  * V3–V5, V7 in the probe, V9–V17;
  * the remaining 21 falsification faults;
  * the fresh-copy gate;
  * version 1.0-dev.33;
  * readiness for L30.

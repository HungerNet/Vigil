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

## 2. Validation so far

| # | Instrument | Result |
|---|---|---|
| V1 | `tests/jni/jni_layout.cpp` (CTest `jni_layout`): `offsetof` of every slot in the JDK's `jni.h` against `vigil-jni`'s table; `vigil-jni` test `slots_match_include` | 235 slots, 0 failures |
| V2 | `tests/jni/jni_forwarding.cpp` (CTest `jni_forwarding`): one script of calls on a checking fake JNI, run directly and then through the proxy while a tape records. It uses the C++ wrappers (`va_list`) and the `…A` functions, with every argument type from `jboolean` to `jdouble`, objects, nulls and the exception state. The tape is then read back | 72 calls and 44 results identical; decoded values exact |
| Replay (unit) | `vigil-jni` session tests: a matching runtime; a wrong argument; a missing call; a re-entry with environment work skipped; a wrong answer to a re-entry; a truncated tape; a runtime panic | All behave as specified |
| ABI recording | `vigil-ffi` test `tape`: a session of exports with and without a recording | Same results; 10 calls recorded with their exact values; tape structure valid; `buffer_free` not recorded |
| V16 (partial) | Full CMake build `/W4 /WX`; CTest (all but `launcher_parity`, which this change does not touch); `cargo fmt`, `clippy -D warnings`, `cargo test -p vigil-jni`; `validate_repo` (metadata, links, golden, engine-globals) | All pass |

## 3. Falsification runs (§7)

Each fault was planted, run, and reverted. Afterwards the instruments were re-run and passed.

| Fault | Planted as | Caught by | Result |
|---|---|---|---|
| A JNI slot shifted | `DefineClass` and `FindClass` swapped in `SLOT_NAMES` | V1 | 2 failures: `DefineClass: jni.h 5, include 5, vigil-jni 6`, `FindClass: jni.h 6, include 6, vigil-jni 5`. V2 also fails (the test process crashes when calls reach the wrong functions) |
| A `va_list` float read as a 32-bit value | `decode_arg` reads `F` from a `va_list` as `Float(raw as u32)` | V2 | 3 failures: the tape lacks the exact `CallObjectMethod`, `CallFloatMethod` and `CallDoubleMethod` arguments |

## 4. Remaining for Stage 1

These steps follow P9_PLAN.md §5.

* **Step 1, the C++ seams:**
  * the recorder's taps;
  * the shadow's step calls;
  * `VIGIL_DATA_DIR`;
  * the `diagnostics.runtime` dispatch;
  * `core/log` forwarding;
  * ABI 9.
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

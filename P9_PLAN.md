# P9 — The game runtime in Rust (RUST_PLAN.md §7, P9)

Plan written before any implementation code, as RUST_PLAN §11.2 requires. Read with
[RUST_PLAN.md](RUST_PLAN.md) §5–§11, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/VALIDATION.md](docs/VALIDATION.md), [docs/LIVE_VALIDATION.md](docs/LIVE_VALIDATION.md),
[docs/TECH_DEBT.md](docs/TECH_DEBT.md) and [docs/RUST_P8_COMPLETION_REPORT.md](docs/RUST_P8_COMPLETION_REPORT.md).

**Starting point.** P8 is complete (commit 2d49b60, 1.0-dev.32). Everything Vigil draws and every byte of
`Vigil.exe` is Rust; the engine, the services and the interface run in `Vigil.dll` as Rust behind C ABI 8.
What is still C++ is the **runtime** — the JNI adapter, its orchestration and everything that exists only to
serve or bridge it — and the **platform** (DllMain, the two hooks, the runtime guard), which is P10's.

**What P9 delivers.** After P9, `Vigil.dll` is C++ `src/platform` (≈ 600 lines of pure Win32: the
bootstrap thread, the window search, the SwapBuffers IAT hook, the WndProc subclass, the runtime guard)
over one Rust library. Every JNI call, every decision the runtime makes, the settings registry, the log
and the HTTPS transport are Rust. Behaviour, performance and Lunar compatibility are unchanged, which
is proven offline against a real JVM and live on two Lunar Client builds.

---

## 1. Audit

### 1.1 What remains in C++

| Area | Files | Lines | What it is | P9 |
|---|---|---|---|---|
| `src/game` | 25 (+4 bytecode headers, 143) | 6 476 | The JNI adapter (class finder, sampler, context, chat reader, Minecraft helpers, world highlight, Fast Buy), the runtime (`runtime.cpp`: pump, commands, menu lifecycle, alerts, briefing, input, status), `vigil_runtime` (`alerts`, `chat_language`, `highlight.h`) | **Ported** |
| `src/platform/dllmain.cpp` (JNI half) | 1 | ≈ 150 of 233 | JVM attach, the Minecraft class and loader, `VigilClientPump` definition and native, pump scheduling | **Ported** (finding G5) |
| `src/core` | 13 | 964 | JSON, log, settings registry, paths, clock, key names | **Ported or replaced** by existing Rust (`vigil-formats` JSON, `vigil-ui` key names, `vigil-detection` clock) |
| `src/detection` | 7 | 1 222 | Configuration schema/snapshot and documents, the registry binding, `WorldFrame`, the trace recorder | Replaced (`vigil-formats` config and trace, `vigil-detection` types); the binding is ported |
| `src/identity`, `src/utilities`, `src/net` | 6 | 687 | Identity façade (a view of the Rust service), the utilities' settings, activity log and live state, the WinHTTP transport | Façade replaced by the service's own view; the rest is ported. `nick_skins.inc` is *moved* (vigil-services' build reads it) |
| `src/shadow` | 24 | 4 364 | Engine host, services driver, interface driver, the C ABI wrappers, host bridge (`rust_ui.cpp`), the services script's C++ clients, digests, `vigil_rs.h` | The three drivers' **logic** is ported; the ABI glue (≈ 3 000 lines) disappears, because Rust calls the crates directly |
| C++ tools that link the layers above | 5 | 4 705 | `VigilShadow`, `VigilServices`, `VigilPreview`, `VigilParity`, `VigilFormats` | Ported to Rust against existing frozen references, or retired (§12) |
| C++ suites that link them | 4 | 1 938 | `host`, `shadow`, `services`, `features` | Ported or retired against their records (test parity matrix) |
| **Stays for P10** | 5 | ≈ 500 | `dllmain.cpp` (thread, claim, window wait, loop), `hooks.*`, `runtime_guard.*`; `tests/launcher` | Unchanged except where it calls the runtime |

### 1.2 The JNI surface

* **1 249 call sites** across 11 files: `world_render` 449, `minecraft_util` 257, `sampler` 176, `mc` 115,
  `class_finder` 85, `dllmain` 50, `context` 42, `chat` 30, `utilities_runtime` 26, `runtime` 15, `jvm` 3.
* **43 distinct JNI functions**. Reference management and exception handling dominate:
  `DeleteLocalRef` 332, `ExceptionCheck` 206 and `ExceptionClear` 176. The rest is lookups (`GetMethodID`,
  `GetFieldID`, `FindClass`, `GetStaticMethodID`), reads (`Get*Field`, `Call*Method`), allocation
  (`NewObject`, `NewStringUTF`, global and weak references, one local frame) and the few writes
  (`DefineClass` ×3, `RegisterNatives` ×3, `SetObjectField` ×1, the `Call*Method`s listed in §1.3).
* **Entries from Java**: `VigilClientPump.nativeClientPump` (the scheduled pump),
  `VigilRenderGlobal.nativeAfterRenderEntities` (the world pass) and
  `VigilHitboxInstaller.nativeInstallRenderGlobal` (the hook swap). All three are bound with
  `RegisterNatives`; two of them are also exported by name (`JNIEXPORT`), which nothing looks up.
* **Entries from Win32**: the SwapBuffers hook (`pump`, then `onSwapBuffers`) and the window procedure
  (`onWindowMessage`, which reads the current screen through JNI). Both run on Minecraft's client thread.
* **Threads**: the bootstrap thread (attach, class lookup, `schedulePump` every 50 ms) and the client
  thread (everything else).
* **Process-wide state**: `g_jvm`, `g_mcClassGlobal`, `g_midGetMinecraftStatic`,
  `g_injectClassLoaderGlobal`, the class cache, about 30 `static` IDs that are resolved lazily inside
  helpers, and the sampler's binding report.

### 1.3 Integration points

| Point | Today | Must be preserved |
|---|---|---|
| Class resolution | `LunarFindClass`: Lunar's loader, found through the thread named `Client thread`/`Render thread`/`*Client*` (`getContextClassLoader`), else Minecraft's own loader; a global class cache; one log line per miss | Order of attempts, cache, log lines |
| Member names | MCP names first, then a *confirmed* obfuscated fallback (`posX → s`), sometimes flexible signatures; the sampler's **binding report** (total, missing, obfuscated, notes) shown in Status | Every name, fallback and order; the report byte for byte |
| Bytecode shims | `VigilClientPump`, `VigilMenuScreen`, `VigilRenderGlobal`, `VigilHitboxInstaller` (Java 8, compiled from `java/` by `tools/build_java.py`), defined into Lunar's loader with a `loadClass` fallback if they are already defined | Identical bytes |
| Writes into the game | `printChatMessage` (legacy and JSON), `sendChatMessage` (`/wdr`, `/who`), sent history, `playSound`, `displayGuiScreen` (menu host screen, null), `windowClick` (Fast Buy), `addScheduledTask` (pump, installer), `renderGlobal` swap and the field copy, the Java outline call | The same calls, arguments and order |
| World pass GL | `world_render.cpp`: the line width, a tinted slab, over-head markers in immediate-mode GL 1.x inside the game's world pass, with the GL state saved and restored | Pixels and the state left behind |
| The interface | `vigil-app` through `vigil_rs_ui_*`; the host bridge answers its queries and actions with `wire` records (`rust_ui.cpp`) | Every answer byte for byte |
| Engine / services | Rust behind ABI 2–8, wrapped by the C++ drivers (restart once, then stop) | The failure semantics at the same boundaries |
| Launcher handshake | `runtime_guard` (claim, info block, failure reason, `Ready`/`Failed` events) | Unchanged in P9 (P10) |
| Files | `%LOCALAPPDATA%\Vigil`: `config.json` (registry), logs (4 MB rotation), traces, history and marks (written by the engine), profiles (interface) | Every byte the runtime writes |
| Network | `net::get` (WinHTTP, HTTPS only, 8 s, 1 MB, generic agent), injected into the identity service | The same requests and limits |

### 1.4 Existing infrastructure this plan reuses

The golden trace and engine references (`engine-reference`: `host-sessions.txt`, `runtime-outputs.txt`);
the services references (`services-reference`); the interface references (`ui-reference`) with
`page_parity`, `ui_workflows`, `ui_switch` and `ui_declarations`; the frozen declarations and
`engine-schema.json`; the test parity matrix (`test_parity.py`, `tests/test-parity.json`); the
launcher's probe-game pattern and the test runtimes (`tests/launcher`); the CRT, `printf`, hash-order
and sort-order fixtures; `docs/reference/mcp-obfuscation-map.json`; and the P4 shadow's rules
(compare exactly, stop at the first difference, report, suspend above a cost budget, never write).

### 1.5 Findings that shape the plan

| # | Finding | Consequence |
|---|---|---|
| G1 | JNI is the one layer with **no offline oracle**. Every earlier port had one: traces, scripts or pixels | P9 builds three: a **runtime tape** (recorded real traffic, replayed), a **probe game** (a real JVM offline) and a **live JNI shadow** (§4) |
| G2 | The adapter's reads have no side effects and happen on the client thread while Minecraft is not ticking (packets are handled on the same thread) | A second adapter can read the same state in the same pump and must get bit-identical values. The live shadow can be *exact* (tolerance 0) |
| G3 | A pump interleaves reads and writes. Chat is read and then alerts are printed; screens are read, then shown or closed; Fast Buy reads and then clicks | The shadow compares **step by step at the C++ read points**, never at the end of the pump |
| G4 | **`Runtime::shutdown()` has no caller.** The engine host's game-close line ("the Rust engine stopped with the game …"), the history flush and the final settings save at exit never run. L28/L29 listed that line as expected | Preserved as-is in P9, so tapes compare like with like. Exit handling (DLL detach or a JVM shutdown hook) is P10's. Recorded in TECH_DEBT, with a note added to LIVE_VALIDATION |
| G5 | The bootstrap's JNI (attach, Minecraft class and loader, pump class and native, scheduling) shares globals and the class finder with `src/game` | It moves in P9. One Rust JNI layer owns every reference, and P10 ports pure Win32 code |
| G6 | Below the runtime, all remaining C++ only serves the runtime or bridges C++ to Rust | It moves or disappears with the runtime. Glue is deleted, not ported |
| G7 | `vigil-app`'s host is a Rust trait over `wire` records (`host.rs`) | The Rust runtime implements that trait. **`vigil-app` is unchanged**, so every interface reference stays valid |
| G8 | The DLL's data folder is the known folder `%LOCALAPPDATA%\Vigil`, with no override. The user's real data is on the development machine | Every offline run of the product DLL needs a data-folder override. `VIGIL_DATA_DIR` is honoured by the runtime, and every instrument that loads the DLL sets it to a temporary folder and refuses to start without it |
| G9 | JDK 21 is installed here, and the shims are Java 8 bytecode | A real JVM can host the product DLL offline, with `-Xcheck:jni` (§4.4) |
| G10 | About 30 member IDs are resolved lazily inside helpers (`minecraft_util`, `world_render`, `context`) | Resolution cannot be tested in isolation. Binding variants run whole sessions |
| G11 | C++ JNI convenience calls go through the `…V` (`va_list`) functions | A recording proxy decodes the `va_list` by the method's signature, so it must see every `GetMethodID`. Recording therefore starts at DLL load |
| G12 | JNI strings are *modified* UTF-8, and the C++ code passes them on as raw bytes | The port keeps bytes until the point where C++ interprets them (a semantic trap, like `printf`) |
| G13 | Some semantic call orders follow MSVC `unordered_map` iteration (the sampler's identities, block cache, faces) | Where order reaches a semantic call, the port uses `hashorder`. Reference-management order is compared as a set (§4.2) |
| G14 | RUST_PLAN §7 asked for more live coverage of L3–L12 before porting | L30 runs L3–L12 on the C++ runtime, with the shadow checking each one |
| G15 | The ABI boundaries are also the **panic boundaries** of the engine, services and interface (restart once, then stop) | When Rust calls the crates directly, `catch_unwind` stays at exactly those boundaries, so a component's failure keeps its own semantics |

## 2. Decisions

| # | Decision | Why |
|---|---|---|
| D1 | **Scope**: everything in `Vigil.dll` except P10's platform (§1.1) | One JNI owner (G5); no C++ left to bridge (G6) |
| D2 | Two new crates. **`vigil-jni`**: hand-written JNI bindings, a safe `Env`, and the tape's recorder and replay environment. **`vigil-runtime`**: adapter, runtime, registry, log, paths, drivers, transport, highlight, the `vigil-app` host and harnesses. No third-party crates (the `jni` crate is not needed: 43 functions) | Workspace policy; the surface is small and fixed |
| D3 | **Port expression for expression, in JNI call order**. `Env` methods return what the C++ code checks (`value, failed`), not a uniform `?`. RAII reference guards are allowed if, at every semantic call, the live references equal C++'s (§4.2) | Preserves the partial results of failure paths, and makes the tape comparison exact |
| D4 | Natives are bound with `RegisterNatives` to Rust functions. The two named exports leave with the C++ runtime (Stage 3) and the change is recorded | Nothing resolves them by name |
| D5 | Bytecode: `build_java.py` also writes the `.class` files, which Rust includes. A test proves they are the bytes of the C++ headers until those go | Same shims, one source |
| D6 | The **settings registry** moves to Rust, with a byte-identical `config.json` writer, unknown keys kept, the same clamping, snapping, warnings, revisions, debounced save and legacy import | It must move with the runtime (RUST_PLAN §7), and rollback stays lossless (§9) |
| D7 | `vigil-app` is unchanged. The runtime answers its `Host` queries and actions with the same `wire` records `rust_ui.cpp` produced | G7 |
| D8 | Services: the runtime calls `vigil-services` in process **through the same dispatch the services script runs**, so `services-reference` still proves the product path. The identity façade is replaced by a Rust copy built from the tap's view lines (`vigil-services::view`), checked as before | Preserves the restart-race protection (B2) and every answer |
| D9 | The **HTTPS transport** moves to Rust (WinHTTP, the same calls, flags, limits and agent) | It is not platform-hook code; keeping it would need a C++ callback that only lives until P10 |
| D10 | **One log writer**: the Rust log, with the same line format and rotation. From Stage 1, C++ `core/log` forwards to it | Two writers in one process would race on rotation |
| D11 | Runtime **failure policy**: a caught panic in any runtime entry restarts the runtime once per game start (adapter caches and bindings dropped and re-resolved; engine, services, interface and registry kept). A second failure **stops** it: entries return at once, the window procedure passes every message to the game, natives return, and the menu host screen is released once. The C++ runtime had no containment, so a C++ exception ended the game | The rule every Rust subsystem already follows |
| D12 | **Mode switch**: the hidden setting `diagnostics.runtime` (0 = this release's default, 1 = C++, 2 = Rust), read from `config.json` at DLL load. Default C++ in Stage 1, Rust in Stage 2. No longer registered in Stage 3 (kept as an unknown key, and does nothing) | The P5/P7C pattern |
| D13 | **Exit behaviour preserved** (G4). The fix belongs to P10 | Behaviour is ported, not improved (§11.3) |
| D14 | **Three stages, three releases, one phase**: build and shadow (1.0-dev.33), switch (1.0-dev.34), completion (1.0-dev.35). These are stages of one plan with one set of exit criteria, not subphases (P8 had the same structure) | §11.4 forbids removing C++ in the switching release. Real-Lunar tapes must exist before the switch (§5) |
| D15 | **Live tapes stay private** (names, chat). Committed references come from the probe game (synthetic). Tapes mask the Bordic key as the services script does | Public repository |

## 3. Architecture after P9

```
 Lunar Client (javaw.exe)
 ┌──────────────────────────────────────────────────────────────────────────────┐
 │ Vigil.dll                                                                    │
 │  C++ src/platform (P10)        C ABI 10              Rust vigil_rs.lib       │
 │  DllMain → bootstrap thread ─▶ vigil_rs_runtime_attach / _initialize /      │
 │     claim (runtime_guard)        _schedule_pump                              │
 │     window search            ─▶ vigil-runtime ── adapter (vigil-jni Env)     │
 │  SwapBuffers IAT hook        ─▶   _swap(hdc): pump + interface frame         │
 │  WndProc subclass            ─▶   _window_message                            │
 │  logs                        ─▶   vigil_rs_log_*         registry, log, http │
 │  ◀── platform callbacks: hook health, launcher signal    engine host ─ vigil-detection
 │                                                          services ── vigil-services
 │  JVM natives (RegisterNatives) ─────────────────────────▶ interface ─ vigil-app (Host impl)
 └──────────────────────────────────────────────────────────────────────────────┘
```

* **`vigil-jni`** (`unsafe` only in `sys.rs`): the `JNINativeInterface_`/`JNIInvokeInterface_` layout
  for the slots used (others are typed placeholders); `Env` with the C++ exception semantics; local
  frames; global and weak references; modified-UTF-8 strings as bytes; the tape proxy (a function
  table that forwards to the real JVM and records, decoding `va_list` on x64 by signature) and the
  replay environment.
* **`vigil-runtime`** (`unsafe` only in `sys.rs`: WinHTTP, `ShellExecute`, cursor, key state,
  `QueryPerformanceCounter`, window rectangle, module resources). Modules mirror the C++ files
  (`class_finder`, `sampler`, `context`, `chat`, `mc`, `minecraft_util`, `world_render`,
  `utilities_runtime`, `runtime`, `alerts`, `chat_language`, `bootstrap`), plus `registry`, `log`,
  `paths` (shared with `vigil-launcher`, moved to `vigil-formats`), `http`, the drivers
  (`engine_host`, `services_driver`, `ui_driver`) and `host` (the `vigil-app` host). The runtime is
  written over one boundary, `RuntimeEnv`: JVM, clock, window and platform, engine host, services,
  interface and files. Production implements it with the real things; the tape replays it.
* GL for the world pass is called through `vigil-ui`'s GL bindings, which gain the few entry points
  the highlight needs (one GL binding module in the DLL; TECH_DEBT P7B).
* **Panics**: every `extern` entry (C ABI, JNI natives, proxy functions) runs under `catch_unwind`
  and clears any pending Java exception before returning to the JVM. Component boundaries keep their
  own `catch_unwind` (G15). `panic = "unwind"` as before.
* **C ABI**. ABI 9 (Stage 1) adds the runtime entries, the shadow (`vigil_rs_jshadow_*`), the tape
  (`vigil_rs_tape_*`), `vigil_rs_log_*` and `vigil_rs_data_directory`, and changes nothing in ABI
  1–8. ABI 10 (Stage 3) removes every function that only the C++ host used (engine, services,
  identity, interface, the tool functions `edit_marks` and `parity`). It keeps version, layout, build
  and panic checks, the runtime, the log and the data directory.

## 4. Instruments

### 4.1 JNI layout and forwarding

* **Layout**: a generated C++ test takes `offsetof` of every function slot in the JDK's `jni.h` and
  compares it with `vigil-jni`'s table (a layout digest, as for the C ABI). A wrong slot cannot reach
  a JVM.
* **Forwarding**: a C++ test calls every JNI function that Vigil uses, through the proxy, with the C++
  convenience wrappers (so through `va_list`), into a checking fake. Arguments, results and the
  exception state must arrive unchanged, for every argument type: `jboolean` to `jdouble`, objects
  and nulls.

### 4.2 The runtime tape (`vigil-tape` format 1)

A complete log of the runtime's boundary, recorded from DLL load (G11) by the runtime that drives:

| Channel | Inputs (replayed) | Outputs (compared) |
|---|---|---|
| `jni` | Every JNI result and exception state; the native entries from Java | Every JNI call with its arguments |
| `clock` | `nowMs`, tick count, epoch, local time | — |
| `win` | Window messages, key state, `MapVirtualKey`, swap window size | Consumed or not and `LRESULT`, cursor, shell open |
| `engine` | The host's answers (state, players, alerts, status, generation) | Frames (bytes as at the ABI), world change, reset, configuration |
| `services` | Results of the services-script events; the identity view's answers and announcements | The events (script text), observations, chat lines given to identity |
| `interface` | The driver's answers (`isOpen`, `closeFinished`, cursor, text input, colours); the host queries and actions **the interface made** during its frames | Calls into the driver; **the runtime's answers** to the interface's queries (`wire` bytes) |
| `files`, `log`, `platform` | Initial `config.json` (header); hook health | Files written (path and digest), log lines, launcher signals |

The header records the Vigil version and build, the recording runtime, the JVM and Lunar identifiers
(from the process command line, with user paths removed) and the OS build. Recording is opt-in:
`diagnostics.recordTape` takes effect at the next game start, and is capped at 10 min or 256 MB
(the game continues). Tapes are written to `%LOCALAPPDATA%\Vigil\tapes\`. The recorder makes **no JNI
call of its own**.

**Strict replay** (`vigil-runtime-harness replay <tape>`) runs the Rust runtime over `RuntimeEnv`
answered from the tape. It passes only if:

* **semantic** JNI calls happen in the same order with equal arguments (handles by tape identity);
* at every semantic call, the set of live references equals the tape's (so reference management may
  be ordered differently but never leaks, double-frees or uses a deleted reference);
* no call is made with an exception pending, and every exception is cleared before the next semantic
  call;
* every output channel is equal, in order.

The first difference is reported with its context: the last 200 calls of both sides.

### 4.3 The live JNI shadow (Stage 1 release)

While the C++ runtime drives, the **Rust adapter** reads the real JVM at each C++ read point (G3),
with the same `now`, and compares its readout with the C++ one. Tolerance is 0.

| Step | After C++ … | Compared |
|---|---|---|
| S1 server | the whitelist and host read | host string, Hypixel flag |
| S2 context | `context_.poll` | context, detail, mode |
| S3 chat | `readChat` | new lines, availability, count |
| S4 sample | `sampler_.sample` | sampled and world-changed flags; the **frame** (every sampler-filled field, bit for bit); spawns; identity observations; faces; signals; the **binding report** |
| S5 screen | `handleMenu`'s and `onWindowMessage`'s screen reads | screen present, chat screen, chat input text, menu screen current |
| S6 Fast Buy | `resolveShop`, `quickBuyVisible` (before any click) | resolved, visible |
| S7 world pass | the highlight's reads | viewer, partial ticks; per entity: id, interpolated position, yaw, bounding box, view angles |

The shadow **never writes**. Its effects go to a recording sink, and its `Env` refuses every
write-class function (`Set*Field`, `DefineClass`, `RegisterNatives`, and any method marked as an
effect when it is bound). A refusal is a failure.

* **On the first difference**: comparing stops (the states no longer match) and the shadow writes
  `shadow/jni-difference-<time>.txt` (the step, both readouts, the last 50 pumps' readouts; contains
  names).
* **Stops on**: a caught panic, a refusal, or a cost above 2 ms per pump (it suspends).
* **Switch**: `diagnostics.jniShadow` (on by default).
* **Report**: a Diagnostics row *JNI shadow* "N pumps · S steps · no differences · Rust/C++ cost x",
  shown only when a shadow runs, so the preview's frozen page references are unchanged. Plus a
  `runtime.log` line every 5 minutes.
* **Classification** of differences: RUST_PLAN §6.3.

### 4.4 The probe game (a real JVM, offline)

`tests/probe-game/` is the launcher probe's idea applied to the JVM:

* **Java stand-ins** for every Minecraft, authlib and Guava type Vigil binds (MCP names and
  signatures), with a scripted world: players and their fields per tick, chat lines, scoreboard and
  teams, server data, screens, Quick Buy, potions, blocks, skins, tab list.
* A main loop on a thread named `Client thread`: script tick, scheduled tasks, `renderEntities`, then
  swap.
* A small native host (`VigilProbeHost.dll`, test code): a window of class `LWJGL` with a GL 1.x
  context, `SwapBuffers` (so the product's IAT hook finds it), message pumping and scripted keys and
  mouse.
* The **product `Vigil.dll`** is loaded with `System.load`, under `-Xcheck:jni`, with `VIGIL_DATA_DIR`
  set to a temporary folder. The runner refuses to start without it (G8).

The probe records what reached the game: chat, sent messages, sounds, screens, clicks, scheduled
tasks and the render-hook swap. Every script runs under these variants:

* **MCP**: the real names.
* **Obfuscated**: members renamed with `mcp-obfuscation-map.json`, so every confirmed fallback is
  taken.
* **Missing** (one per member class): signals and the binding report degrade as on an incomplete
  client.
* **Faults**: scripted Java exceptions and nulls at chosen reads and writes.

The C++ runtime in the probe produces **oracle tapes**, and the Rust runtime must replay them
strictly. Without a JDK, or without a GL window, the probe instruments exit 77 (skipped), like every
GL instrument.

### 4.5 Ported and reused instruments

| Today (C++) | After P9 | Checked against |
|---|---|---|
| `VigilShadow --primary/--restart/--host-*` (engine host) | `vigil-runtime-harness host …` | `host-sessions.txt` |
| `VigilShadow --runtime` | `vigil-runtime-harness runtime` | `runtime-outputs.txt` |
| `VigilServices --all` | `vigil-runtime-harness services` | `services-reference` |
| `VigilPreview` (`--ui`, scripts, probes, faults, `--declarations`) | `vigil-app-preview` (same CLI), through the runtime's host | `ui-reference` (`page_parity`, `ui_workflows`, `ui_switch`, `ui_declarations` unchanged) |
| `host` suite | Rust tests of the same names (`registry`, configuration, traces) | test parity matrix |
| `shadow`, `services`, `features` suites | Ported where they test logic that moves; otherwise retired with records | test parity matrix |
| `VigilParity`, `VigilFormats`, `format_round_trips` | Retired; their twins `vigil-parity` and `vigil-fmt` already check the frozen references | records |

New frozen fixtures, recorded from C++ in Stage 1:

* `tests/fixtures/runtime/text.txt`: every pure helper of `minecraft_util` and `chat` over a corpus
  covering all byte values and colour codes, plus `ContextDetector::classify` and the command
  parser.
* `log.txt`: log lines and rotation, from an injected clock.
* `config-scripts`: registry operation scripts, with the resulting `config.json` bytes.
* `highlight-gl`: the world pass's GL drawing (pixels and the GL state after it) for fixed inputs.

## 5. Stages

### Stage 1 — build and shadow · release **1.0-dev.33** (C++ drives)

1. **C++ seams, behaviour-neutral**:
   * the recorder's taps (C++ entries wrap the `JNIEnv`; one call per boundary of §4.2);
   * the shadow's seven step calls;
   * `VIGIL_DATA_DIR`;
   * `diagnostics.runtime` dispatch in `dllmain.cpp` and `hooks.cpp`;
   * `core/log` forwarding to the Rust log (D10).

   Proof: with recording off, every instrument is unchanged, and in the probe the C++ runtime's
   outputs are equal with the taps on and off.
2. `vigil-jni` with its instruments (§4.1), and the tape format with its recorder and replay.
3. **The whole Rust runtime**, `vigil-runtime` (D2–D11). The full port lands in this stage, so the
   probe proves the recorder complete *before* any live tape is recorded, and L30 can preview the
   Rust runtime.
4. The probe game, `tools/ci/runtime_parity.py` (`probe`, `replay`, `shadow`, `checkjni`), the ported
   harnesses (§4.5) and the new fixtures.
5. Gate (§6: V1–V5, V7 in the probe, V9–V17; V6 and V8 need live tapes and are Stage 2's): every
   probe script × variant passes strict replay; the shadow shows 0
   differences in the probe and catches every planted difference; CheckJNI shows no new warning kind
   compared with the C++ baseline; every earlier instrument is green on a fresh copy.
6. **Ships 1.0-dev.33**: the C++ runtime drives exactly as in 1.0-dev.32. The Rust adapter runs as
   the JNI shadow. The tape recorder is available (opt-in). The Rust runtime drives only when
   `diagnostics.runtime` is 2. Live item **L30** (§8).

### Stage 2 — the switch · release **1.0-dev.34** (Rust drives)

1. Every L30 tape passes strict replay against the Rust runtime (locally,
   kept private). A difference is fixed and re-proven on every tape and probe script. If a fix
   changes the Rust runtime's JNI call stream for a live path, the L30 preview session is repeated
   before the switch ships.
2. The probe's C++ oracle tapes are frozen in `tests/fixtures/runtime-reference/`, with the commit
   and build they came from.
3. The default flips to Rust (D12). The C++ runtime stays as the hidden fallback
   (`diagnostics.runtime: 1`), which is exactly the 1.0-dev.33 configuration, shadow included.
4. Gate: Stage 1's instruments; strict replay of every live tape; the Rust-recorded L30 preview tapes
   replay deterministically (twice, identically).
5. **Ships 1.0-dev.34**. Live item **L31**.

### Stage 3 — the completion · release **1.0-dev.35**

The detailed plan is [P9_COMPLETION_PLAN.md](P9_COMPLETION_PLAN.md). It was checked against the tree after Stage 1
and corrects §12.

1. Remove the inventory (§12). ABI 10.
2. Gate: every instrument green against the frozen references alone, on a fresh copy; the planted
   faults of §7 caught; `Vigil.dll` imports recorded (no new DLL); `git grep` finds the removed names
   only in history documents.
3. **Ships 1.0-dev.35**. Live item **L32**. **P9 is complete when L32 passes.**

Stage 2's preparation does not depend on the user's L30 sessions, and is done (2026-12-22, on `dev`; C++ still drives):

| Prepared | Where |
|---|---|
| Step 2: the C++ tapes frozen, replayed by CTest and CI; the log fixture | `tests/fixtures/runtime-reference`, `tests/fixtures/runtime/log.txt` |
| Step 1's instrument: every live tape checked, both builds compared, what no tape reached | `runtime_parity.py live` |
| The runtime's error handling, which no normal run reaches | Planted JNI failures: `runtime_probe_jni` |
| The interface's pixels compared again, on this machine's present graphics driver | `tests/fixtures/ui-reference` |

**The switch is made** (2026-12-22, on `dev`, 1.0-dev.34): L30 passed (docs/LIVE_VALIDATION.md §6.11), both of its tapes
replay strictly, nothing had to be fixed, and the default is Rust. Results: [report](docs/RUST_P9_REPORT.md) §6.
**1.0-dev.34 was released the same day, and L31 passed on it** (docs/LIVE_VALIDATION.md §6.12).

**Stage 3's removal is made** ([P9_COMPLETION_PLAN.md](P9_COMPLETION_PLAN.md), [report](docs/RUST_P9_COMPLETION_REPORT.md)). It
was released as 1.0-dev.35 on 2026-12-22, and L32 passed the same day: **P9 is complete.** §12 below was the first inventory; the report says what was removed.

## 6. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| V1 | JNI table layout | §4.1 layout test | Every slot equal to `jni.h` |
| V2 | Proxy forwarding | §4.1 forwarding test | Every function and argument type exact |
| V3 | Recorder transparency | Probe: C++ runtime with recording on and off | Outputs identical; the recorder makes no JNI call |
| V4 | Recorder completeness | Probe: strict replay of C++ tapes through the Rust runtime, *and* of Rust tapes through itself | Every channel replays; nothing is missing |
| V5 | Behaviour parity | Probe: every script × the four variants, C++ oracle tape → Rust strict replay | Equal (§4.2) |
| V6 | Real Lunar parity | Strict replay of every L30 tape (2 builds) | Equal |
| V7 | Live read parity | JNI shadow in L30 (and in the probe) | 0 differences; the binding report identical |
| V8 | Binding report | V5 (variants), V7 (live) | Identical in every variant and on both Lunar builds |
| V9 | JNI hygiene | Probe under `-Xcheck:jni`; §4.2 reference and exception invariants | No new CheckJNI warning kind compared with C++; invariants hold on every tape |
| V10 | Runtime decisions | `runtime` harness against `runtime-outputs.txt`; text, command and context fixtures | Identical |
| V11 | Host, services, interface | Ported harnesses against `host-sessions.txt`, `services-reference`, `ui-reference` | Identical (tolerance 0) |
| V12 | Registry and files | Operation scripts → `config.json` bytes; declarations; log fixture; the trace writer (existing round trips) | Byte-identical |
| V13 | World-pass GL | `highlight-gl` fixture (FBO, else 77) | Pixels and GL state identical |
| V14 | Failure policy | Probe: a panic planted at each runtime entry; a refusal in shadow mode | Restart once, then stop; the game keeps running; messages pass; the shadow stops alone |
| V15 | Performance | Live shadow cost (same pumps, real JVM); probe pump and world-pass cost (best of 5); `Vigil.dll` size and imports | Rust ≤ 1.10 × C++ per session (shadow) and per script (probe); reported per stage |
| V16 | Gates | Fresh copy, CI configuration: build `/W4 /WX`, CTest, `cargo fmt/clippy/test`, `validate_repo`, every earlier instrument | All pass |
| V17 | Transport | Local run with a network: both transports fetch the same URL set (profiles, 404, non-HTTPS refusal, a body over 1 MB) | Same status, body and error (not in CI) |

## 7. Falsification

Each fault is planted in the Rust side and must be caught by the named instrument (each run
recorded in the stage's report):

| Fault | Caught by |
|---|---|
| A JNI slot shifted | V1 |
| A `va_list` float read as a 32-bit value | V2 |
| The recorder skips the clock channel | V4 |
| `posX`'s obfuscated fallback misspelled | V5 obfuscated, V8 |
| One exception left pending | V9 |
| A local reference leaked in the sampler loop | §4.2 invariant |
| Server Y read from server Z | V7, V5 |
| The block cache key's sign wrong | V5 |
| The chat reader keeps `[Vigil]` lines | V7 |
| The team colour's white rule inverted | V5, V7 |
| A binding note's arrow changed | V8 |
| The highlight's interpolation uses `posX` for `lastX` | V7 S7, V13 |
| An alert's click action reversed | V10 |
| `/vigil search` drops its first character | V5, V10 |
| The menu-close path skips `displayGuiScreen(null)` | V5 |
| The registry clamp uses `>` | V12 |
| The log's timestamp format | V12 |
| A services event reordered | V11, V5 |
| An identity answer from a stale view | V5 |
| The restart count | V14 |
| A shadow that writes chat | refusal, V14 |
| A busy loop in the pump | V15 |
| A frozen reference or a tape tampered with | refused by its digest |

## 8. Live validation — two Lunar Client builds

**Changed on 2026-12-22 by the user's decision: one Lunar Client build is enough**, for L30 (done), L31 and L32. Where
this section, §6 and §11 say two builds, read one. What this gives up: a difference between Lunar builds would show in
use, not before the release. L30 did run on two (the shadow on one, the tapes on the other). There is also no
*Runtime* row in Status → Diagnostics: which runtime drives, and whether it restarted, is in `vigil.log` and
`runtime.log`, so the pages stay as they are.

**Two Lunar versions** means two distinct Lunar Client game builds for Minecraft 1.8.9, identified in
each tape's header. In practice: the build current at the start of L30, and the build after Lunar's
next update (or another 1.8.9 build Lunar offers). Both are named in the report. L30 and L31 each
need two builds; they may be the same pair or newer ones.

* **L30 (1.0-dev.33)**. Each build, C++ default, with `diagnostics.recordTape` on:
  * L3–L12 (G14);
  * the runtime's surfaces: alerts (hover, click both ways), the chat briefing, the highlight and
    markers, the menu key, open and close (Escape, another screen replacing it), `/vigil` with
    `help`, every page, `search`, a player and `reset`;
  * Enter in chat, utility hotkeys, F11/F2 pass-through;
  * Auto Who, both party detectors, Fast Buy, a nicked player;
  * a world change, a server other than Hypixel (with "Run outside Hypixel" off, then on).

  Status → Diagnostics shows *JNI shadow* "no differences" and the binding report. Then one
  **preview session per build with `diagnostics.runtime: 2`**: the same list, briefly; set it back
  afterwards. Tapes are sent privately.

  *Clarified at the end of Stage 1:* the shadow does not run while a tape records (both would wrap the
  runtime's `JNIEnv`), so the shadow result comes from separate sessions with `diagnostics.recordTape`
  off, and a tape covers the first 10 minutes after a game start. The sessions are laid out in
  docs/LIVE_VALIDATION.md §6.11.

  *Pass*: 0 shadow differences; the binding report identical between the C++ runtime and the shadow
  on each build; the preview behaves as C++ does, with no crash or stutter; L3–L12 statuses recorded.
* **L31 (1.0-dev.34)**. Each build, Rust default: the L29 checklist plus the surfaces above.
  *Runtime* "Rust" throughout, never restarted. One session with `diagnostics.runtime: 1` (the
  fallback: C++ with its shadow). Pump cost and fps as on 1.0-dev.33.
* **L32 (1.0-dev.35)**. One session per build: everything as on 1.0-dev.34; `diagnostics.runtime`
  does nothing.

`-Xcheck:jni` in Lunar's JVM arguments is optional in L30. If Lunar shows the JVM's output, one
session per runtime is compared with the probe's baseline.

## 9. Rollback

* **Any stage**: an earlier release can always be run. Its `Vigil.exe` extracts its own runtime, and
  the handshake asks for a Lunar restart. No format changes in P9: the registry writes `config.json`
  byte-identically, `diagnostics.*` keys are kept as unknown keys by older registries, and the engine
  files are unchanged. Rollback loses nothing.
* **1.0-dev.33**: the shadow is off with `diagnostics.jniShadow: false`; the recorder is off by
  default; the C++ runtime is unchanged.
* **1.0-dev.34**: `diagnostics.runtime: 1` restores the 1.0-dev.33 configuration at the next game
  start. In-session failures are contained (D11).
* **1.0-dev.35**: return to 1.0-dev.34.
* **Code**: each stage is its own commit series. Stage 3 is removal plus harness ports and reverts
  cleanly.
* **Triggers**: any unclassified shadow difference, any tape divergence, a Rust-only crash or
  stutter, or a failed L-item. The stage stops, the cause is fixed and proven on the tapes and probe,
  and the stage's gate is re-run (including its live item, if the fix changes a live JNI path).

## 10. Risks

| Risk | L | I | Mitigation |
|---|---|---|---|
| A JNI binding error crashes the game | M | H | V1/V2 before any JVM; the probe under CheckJNI; the shadow is read-only and contained; the Rust runtime drives live only after V5/V6 |
| Tapes miss an input, so live tapes cannot be replayed | M | H | V4 in the probe before 1.0-dev.33 ships |
| A Lunar build differs from the probe | M | M | Two real builds, the shadow on every session, strict replay of their tapes |
| The shadow's cost or allocation affects the game | L | M | 2 ms budget (suspends), reads only, per-step cost shown |
| Failure-path behaviour drifts (partial results) | M | M | D3; the probe's fault variant with C++ oracle tapes |
| Timing makes runs non-comparable | H | L | Comparisons are always tape-based (clock replayed), never run against run |
| Private data in fixtures | M | H | D15: only probe tapes are committed; live tapes stay local; the key is masked |
| A test touches the user's real data | M | H | G8: `VIGIL_DATA_DIR` required by every instrument that loads the DLL; never run `Vigil.exe` |
| Scope size | H | M | The whole port lands in Stage 1, where the probe is a fast offline loop; Stages 2–3 are mostly mechanical |
| CI lacks a JDK or GL window | M | L | Exit 77; the local gate runs everything (VALIDATION §6) |

## 11. Exit criteria

* **Stage 1**: V1–V5, V7 (probe), V9–V17 pass on a fresh copy; falsification recorded; 1.0-dev.33
  built with the C++ runtime driving unchanged.
* **Stage 2**: L30 passed on two builds; V6 (every live tape) and V8; the oracle tapes frozen;
  1.0-dev.34 with Rust driving.
* **P9 complete** (RUST_PLAN §7: *the live checklist fully green on two Lunar versions; binding
  report identical*): L31 passed on two builds; Stage 3 removed the inventory, with every instrument
  green against the frozen references; L32 passed; documents updated (RUST_PLAN §7 ✅, ARCHITECTURE,
  VALIDATION §17, LIVE_VALIDATION, TECH_DEBT, READMEs).

## 12. Removal inventory (Stage 3)

**Deleted**:

* `src/game` (all 25 files and `bytecode/`);
* the JNI half of `src/platform/dllmain.cpp` (it calls the ABI 10 entries instead);
* `src/core` (`json`, `log`, `settings`, `paths`, `clock`, `key_names`; the template `version.h.in`
  stays for `dllmain.cpp`, and the platform logs through `vigil_rs_log_*`);
* `src/detection`, `src/identity` (`nick_skins.inc` **moved** to `rust/crates/vigil-services/data/`),
  `src/utilities`, `src/net`, `src/shadow` (including `vigil_rs.h`, replaced by the ABI 10 header in
  `src/platform`);
* libraries `vigil_core`, `vigil_detection`, `vigil_services`, `vigil_runtime`, `vigil_shadow`,
  `vigil_services_driver`, `vigil_ui_driver`;
* tools `VigilShadow`, `VigilServices`, `VigilPreview`, `VigilParity`, `VigilFormats`;
* suites `host`, `shadow`, `services`, `features` (with records); CTests `format_fixtures`,
  `format_round_trips`, `shadow`, `shadow_mode`, `shadow_runtime`, `services_mode` (replaced by the
  ported harnesses' CTests);
* the C++ `alerts`/`chat_language` and their headers; the C++ bytecode headers;
  `diagnostics.runtime` and `diagnostics.jniShadow` (no longer registered).

**Kept**:

* `src/platform` (P10) and `tests/launcher`;
* `java/` and `tools/build_java.py` (now writing `.class` files only);
* every frozen reference;
* the probe game (P10 reuses it for the bootstrap and the hooks);
* the tape recorder (Rust; still opt-in, for future diagnosis).

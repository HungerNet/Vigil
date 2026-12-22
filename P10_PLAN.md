# P10 — The platform in Rust: plan

The last phase of the migration ([RUST_PLAN.md](RUST_PLAN.md) §7). It moves what is still C++ in `Vigil.dll`
after P9: the entry point, the bootstrap thread, the claim, the window search and the two hooks. `Vigil.dll`
becomes a Rust library. The phase ends with the one behaviour P9 kept back on purpose: what Vigil does when the
game closes.

**Status: planned.** Nothing here has started. It needs P9 complete: the C++ runtime is removed
([report](docs/RUST_P9_COMPLETION_REPORT.md)), its release (1.0-dev.35) and **L32** are open. Stage 0 (§5) can be done
earlier: it only adds instruments.

The facts in §1 were checked against the tree at commit `3aa617c` (1.0-dev.33) and, where marked *measured*, by
experiment on Windows 11 build 26300 with Rust 1.98.1. What P9's last stage changed since is noted where it matters.

---

## 1. Audit

### 1.1 What is left in C++ after P9

| What | File | Role |
|---|---|---|
| Entry point | `src/platform/dllmain.cpp` | `DllMain` turns thread notifications off and starts the bootstrap thread. Nothing else runs under the loader lock |
| Bootstrap thread | `dllmain.cpp` | Claim; attach (Rust since P9); window search (450 × 100 ms); initialize (Rust); install hooks; then every 50 ms: check the hooks, schedule the pump. On a failure: tell the launcher or show a message box, then `FreeLibraryAndExitThread` |
| Claim and handshake | `runtime_guard.*` | One runtime per game: `Local\Vigil.<kind>.<pid>`, a mutex, a 256-byte information block, a 512-byte failure reason, two events |
| Window search | `hooks.cpp` | The best visible window of this process of class `LWJGL` or `GLFW*`, scored by title and size |
| Present hook | `hooks.cpp` | Patches the `SwapBuffers` import of every loaded module except known overlays |
| Input hook | `hooks.cpp` | Replaces the window procedure. A probe message tells whether Vigil is still in the chain when another tool replaces it later |

About 700 lines. The launcher's half of the handshake is Rust since P8 (`vigil-launcher/src/guard.rs`). The JNI
steps of the bootstrap are Rust since P9.

Test code in C++ that stays or moves: `tests/launcher` (the fake game and four test runtimes, 172 lines) links
`runtime_guard.cpp` and must move with it. `tests/jni` (696 lines) and the probe game's host (331 lines) are C++
on purpose: they check Rust against the real `jni.h` and against a window and an import table that Rust did not
make.

### 1.2 Findings

| # | Finding | Consequence |
|---|---|---|
| F1 | **Two hooks cannot run side by side.** Until now each phase ran the new code beside the old one, live. A second window procedure or import patch would change what is being compared | No live shadow. The proof is offline: one scenario set run through both implementations (§4), then a switch with a fallback for one release |
| F2 | **A Rust DLL exports every `no_mangle` name of the crates it links** (*measured*). `vigil-ffi`, `vigil-jni` and `vigil-runtime` held about 90 before P9's last stage; ABI 10 leaves 13, and 8 more only with `vigil-jni`'s feature `cpp-tests` | In the product build none of them is `no_mangle`. What `tests/jni` needs stays behind the feature `cpp-tests`. `Vigil.dll` exports `DllMain` and nothing else (V10) |
| F3 | **Thread-locals are safe** (*measured*). The Rust standard library uses fiber-local storage in a DLL: no TLS callback, as in today's `Vigil.dll`. Destructors run on the game's threads with thread notifications off, and 20 of 20 loads that unload themselves were clean. A thread that still holds a value when the DLL unloads leaks it and does not crash | RUST_P7C_COMPLETION_REPORT's open question is answered. V10 checks it in every gate, because a new Rust version could change it |
| F4 | **The refusal and failure paths unload the DLL**, and nothing tests that. *Measured* once with 1.0-dev.33: the claim already held (10 of 10 clean on both runtimes) and no Java runtime (clean, about 45 s) | Permanent tests before the port (Stage 0). Rule: the DLL may unload only while no hook is installed and no native method of Vigil can be called |
| F5 | **A window message can be lost while the input hook is installed.** The hook is set first and the original procedure stored after it. A message in between goes to `DefWindowProc` instead of the game | Store before setting (D6) |
| F6 | **When the game makes a new window, the old one loses its procedure.** `ensureWindowHook` clears the stored procedure while the old window still points to Vigil | Keep the original per window (D6) |
| F7 | **An import table without names would crash the game.** Where a module has no `OriginalFirstThunk`, the walker reads the address table as if it held names. After loading it holds addresses | The Rust walker never follows it, and checks every offset against the module's size (D7) |
| F8 | A module can unload while the walker reads it | Hold a reference to it (`GetModuleHandleExW`) during the patch |
| F9 | The hook state (`g_origWndProc`, `g_origSwap`, `g_inSwap`) is written by one thread and read by another without synchronization | Atomics. This is also the only form Rust accepts without `static mut` |
| F10 | `removeWindowHook` and `removePresentHook` have no callers | Not ported. An installed hook stays until the process ends |
| F11 | The hooks use the ANSI window functions. On a Unicode window Windows then converts typed characters, and those outside the system's code page are lost for the game too | Keep in the port. Log `IsWindowUnicode` with the hook's target. Decide after the evidence (O1) |
| F12 | **Nothing runs when the game closes.** `Runtime::shutdown` has no caller. Lost: settings changed in the last second, up to 60 s of player history, the end of a recording trace, the closing log lines | §3 |
| F13 | The bootstrap thread attaches to Java as an ordinary thread, not as a daemon. If a client ended by returning from `main`, Java would wait for it forever | Measure in the probe game (Stage 0), change with the game-close work (§3) |
| F14 | `Sleep(50)` takes 50 to 63 ms, depending on the system timer. Rust's `thread::sleep` uses a high-resolution timer and would raise the pump's rate | The loop calls Win32 `Sleep` |
| F15 | **A failed start looks like a running Vigil to the next `Vigil.exe`.** The claim's block outlives an unloaded DLL, and a DLL that stayed is found by its name: "Vigil is already running" | Decide with `vigil-handshake` (Stage 1): a failed runtime says so in its block, in a way older launchers can still read, and the launcher answers "Restart Lunar Client". A flow scenario for each failure |

### 1.3 What must not change

* Who is hooked, in which order, and when: claim, attach, window, initialize, input hook, present hook, `Ready`.
* A runtime of another version refuses to start, with the same words. The names and sizes of the shared objects do
  not change: an older launcher must understand a newer runtime, and the reverse.
* Foreign overlays keep their own imports. The list of names is the same.
* The input hook never calls itself: if another tool sits on top of Vigil, Vigil stays where it is.
* The swap always reaches the driver and a message always reaches the game, whatever happens in Vigil.

## 2. Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | **Three stages, three releases** (§5): the port with a fallback, the removal, the game close | A fault can be assigned to one change. The game close is new behaviour, so it comes last and is not mixed with the port's week of use |
| D2 | **Crates.** `vigil-handshake`: the shared names, sizes and both halves of the claim, used by the launcher and the DLL. `vigil-platform`: window search, import walker, input-hook logic, bootstrap. `vigil-dll`: `DllMain`, resources, nothing else | The launcher must not link hook code. The logic can be tested without a DLL |
| D3 | **`unsafe` in one module per crate**: `sys.rs` in `vigil-handshake` and `vigil-platform`, and `vigil-dll/src/lib.rs`. Every block has a `SAFETY` comment | The rule since P7B. The three places are added to the written rule |
| D4 | **Decisions are pure functions.** The score of a window, the slots of an import table and the next step of the input hook take plain values and return a value. `sys.rs` reads and writes | They run in tests over thousands of cases, and both implementations can be compared line by line |
| D5 | **`DllMain`** calls `DisableThreadLibraryCalls` and `CreateThread` and returns 1. No standard library, no allocation, no lock, no log line, no possible panic | Loader lock |
| D6 | **Input hook**: the original procedure is read and stored per window before Vigil's is set. A window that is gone leaves the table | F5, F6 |
| D7 | **Import walker**: bounds-checked against the module's size. A slot is recognised by its name. Where there are no names, it is recognised by the address of `gdi32!SwapBuffers` | F7. A module without names is covered instead of skipped |
| D8 | **A panic never leaves a hook.** Each entry catches it, runs the original function and reports it to the runtime's failure policy (one restart, then a stop) | A panic that leaves an `extern "system"` function ends the game |
| D9 | **`Vigil.dll` is built by cargo** under its own profile (`dll`, from `release`), with the version, build ID and `assets/vigil.rc` passed by CMake as for `Vigil.exe`. CMake stays the entry point of the build | P8's pattern. A plain `cargo build` cannot overwrite the product |
| D10 | **Symbols of each release are kept** as a build artifact, not published with the release | Java's crash log names a module and an offset. With the symbols the offset becomes a function (§6) |

## 3. When the game closes

### 3.1 What must be saved, and when

| Way the game ends | Reaches Vigil today | After P10 |
|---|---|---|
| *Quit Game*, window closed, crash screen: Java's `System.exit` | Nothing | Final shutdown |
| `Runtime.halt`, or the client ends its own process | Nothing | What the last flush saved |
| Task Manager, power loss | Nothing | What the last periodic save wrote, as today |

### 3.2 Design

1. **Final shutdown in a Java shutdown hook.** A new class `VigilShutdown` (a `Thread` with a native `run`,
   defined like the other shims) is given to `Runtime.addShutdownHook` during initialization. It runs
   `Runtime::shutdown` once.
   * Java waits for its shutdown hooks, so **Vigil may delay the exit by at most 2 s**: a bounded wait for the
     runtime's lock, then a bounded shutdown. If time runs out, it writes one log line and returns.
   * After the shutdown the pump, the swap and the window procedure do nothing and call the originals.
2. **A flush when the window closes.** On `WM_CLOSE` and `WM_DESTROY` the input hook asks the runtime to write
   what is unsaved: settings, history, trace. It stops nothing and can be repeated. LWJGL 2 also destroys the
   window when the player toggles fullscreen, so the window's end is not the game's end.
3. **Not in `DLL_PROCESS_DETACH`.** At that point the other threads are already gone, perhaps holding a lock, and
   the loader lock is held.
4. The bootstrap thread attaches as a daemon (F13).

The design rests on evidence that does not exist yet: which of these events each client really sends, and in which
order. Two sources, both before the work starts: the **L30 tape sessions**, which record every window message (two
of them must end the game before the tape is full, LIVE_VALIDATION §6.11), and the **probe game**, which gets a
switch for the way it ends (Stage 0). If the tapes show that a client never reaches the shutdown hook, the flush of
point 2 carries the data and the closing log line is not promised.

## 4. Instruments

| # | Instrument | Compares |
|---|---|---|
| I1 | **Hook scenarios** (`vigil-platform-harness`, new). A window and a set of actions: another tool replaces the procedure and forwards; replaces it and does not forward; leaves in the wrong order; the window is destroyed, recreated, or joined by a second one | Every decision and every message received, C++ against Rust; then the frozen C++ lines |
| I2 | **Import corpus**. Every DLL in `System32` that imports `SwapBuffers`, and crafted modules: no names, by ordinal, several descriptors, cut short, offsets out of range | The slots found. For the crafted modules the C++ side would crash on, a written expectation |
| I3 | **Window corpus**. Lines of class, title and size, as `tests/launcher/score_corpus.txt` | The score |
| I4 | **A test overlay** (`VigilTestOverlay.dll`, C++). It hooks as real overlays do: by rewriting the first bytes of `gdi32!SwapBuffers`, by import, and by window procedure, each loaded before and after Vigil, and leaving again | The game's frames, input and Vigil's events, in the probe game |
| I5 | **Unload tests**. Claim held, no Java runtime, no window, each in a throwaway process: the DLL is gone, `Failed` was signalled, the process lives, threads and handles are back where they were | A fixed expectation |
| I6 | **Handshake flows**. The launcher's flow scenarios, with the fake game and test runtimes on `vigil-handshake`. In Stage 1 also crossed: C++ runtime with Rust launcher and the reverse | The frozen launcher reference |
| I7 | **The ways a game ends**. The probe game ends by `System.exit`, by returning from `main`, by `halt`, by a closed window and by being killed, with unsaved settings, history and an open trace | The files on disk, and how long the exit took |
| I8 | **Endurance**. The probe game for two hours: memory, handles, threads, frame cost | Flat after the first ten minutes |
| I9 | The instruments of P9: the probe matrix, strict replay, failure policy, world-pass OpenGL, cost | Their frozen references |

I4 cannot replace real overlays. It covers the orders of loading that a live session meets only by luck.

## 5. Stages

### Stage 0 — Instruments (no release, may start before P9 is complete)

1. I5 from the scripts used for F4. They need nothing from P9.
2. I1, I2 and I3 over the C++ hooks: the C++ side writes the reference. This needs `hooks.cpp` to accept its window
   and module list from a test. The change is mechanical and proven by the probe matrix.
3. I4 and I7 with the C++ platform. I7 records what is lost today.
4. The questions of §8.

Exit: every instrument passes with the C++ platform, and each has caught one planted fault.

### Stage 1 — The port (1.0-dev.36)

1. `vigil-handshake`; the launcher, the fake game and the test runtimes use it. The runtimes become small Rust
   DLLs with the same version resources.
2. `vigil-platform`: search, walker, input hook, bootstrap, and the platform's tape records.
3. `DllMain` stays C++ in this stage. The bootstrap thread reads `diagnostics.platform`: **Rust by default**, 1 is
   the C++ platform. The choice is made before the claim and never changes while the game runs.
4. Validation (§6), falsification (§7), release, **L33**.

### Stage 2 — The removal (1.0-dev.37)

Starts when L33 has passed.

1. `vigil-dll`: `Vigil.dll` is linked by cargo. `src/platform` leaves, and with it the switch and its fallback.
2. The C names of ABI 10 leave the product (F2). `tests/jni` keeps its own library, `vigil_jni.lib` with the feature
   `cpp-tests`, as since P9's last stage.
3. CMake: the target `Vigil` is replaced by a cargo build and a copy, as `VigilApp`. (The product needs no JDK to
   build since P9's last stage; `tests/jni` and the probe game do.)
4. CI: the DLL checks of V10, I5, and the parts of I1 to I3 that need no graphics driver.
5. Release, **L34**.

### Stage 3 — The game close (1.0-dev.38)

1. §3, in the form the evidence supports.
2. `diagnostics.shutdownHook` (on by default) switches the Java shutdown hook off, because it is the one part that
   can delay the game's exit.
3. Release, **L35**. The migration is complete.

## 6. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| V1 | The same decisions as C++ | I1, I2, I3 | Equal. The three intended differences (F5, F6, F7) are listed cases with their own expectation |
| V2 | The game sees the same | The probe matrix with the Rust platform | The frozen events. No new CheckJNI warning |
| V3 | Behaviour call for call | Strict replay of the frozen tapes; the platform's records of a Rust tape have the same kinds and order as a C++ tape's | Equal |
| V4 | Handshake | I6, crossed in Stage 1 | The frozen reference |
| V5 | Refusal and failure unload cleanly | I5, 10 runs each | 10 of 10 |
| V6 | Other tools in the chain | I4, every order | No recursion, no lost frame or message, Vigil's events unchanged |
| V7 | A panic stays inside | A panic planted in each entry: bootstrap, pump, swap, window procedure, world pass, shutdown | The game goes on; the original function was called; one restart, then a stop |
| V8 | OpenGL state around the swap | The probe host reads the state before and after | Unchanged |
| V9 | Cost of a message and of a swap | `perf`, best of 5 | At most 1.10 × the frozen C++ cost |
| V10 | The DLL's shape | A script over the file: exports `DllMain` only; no TLS callback; no system library that 1.0-dev.35 did not import; four fonts; version and build readable by the launcher; size recorded | All |
| V11 | Endurance | I8 | Flat |
| V12 | Game close (Stage 3) | I7 | Nothing unsaved is lost on `System.exit` or a closed window. The exit takes at most 2 s longer, and with the runtime's lock held on purpose it still ends |
| V13 | Gates | Fresh copy, CI configuration, every remaining instrument; then CI itself | All pass |

## 7. Falsification

One planted fault per kind of comparison. Each must be caught by the instrument named:

* The original procedure stored after the hook is set (I1). The probe's answer ignored (I1). Re-hooking while still
  in the chain: recursion (I1, I4).
* The original not called after a panic (V7). A panic allowed to leave the window procedure (V7).
* A walker that follows a missing name table, and one that skips the last descriptor (I2).
* One title's score changed (I3).
* A known overlay's import patched (I4).
* The information block one byte longer; the `Failed` event not signalled (I6, I5).
* A handle left open in the refusal path (I5).
* An extra export; a TLS callback added by a crafted section (V10).
* `thread::sleep` instead of `Sleep` in the loop (V3, on the number of scheduled pumps per second).
* The shutdown hook waits without a limit; the flush skipped on a closed window; the shutdown run twice (I7).

## 8. Open questions

| # | Question | Answered by |
|---|---|---|
| O1 | Is the game's window a Unicode window in the supported clients (F11)? If it is, does typing characters outside the code page fail today? | One log line in 1.0-dev.36, and one typed test in L33 |
| O2 | Which messages and which end of the process does each client produce when it closes? | The L30 tapes and I7 |
| O3 | Does fullscreen toggling create a new window in each client? | The L30 tapes (window messages and the *game window selected* line) |
| O4 | Do antivirus programs judge a DLL linked by Rust differently? | A local Defender scan of each stage's build, and L33/L34 on the user's machine |

## 9. Live validation

| Item | Release | What |
|---|---|---|
| **L33** | 1.0-dev.36 | **One week of normal use**: at least 7 days and 10 sessions, over two Lunar Client builds. In it, once each: Discord's overlay, OBS game capture and one more overlay (Steam, NVIDIA or Medal), each started before and after the game (this is **L12**); fullscreen on and off ten times; Alt+Tab; a move to a second monitor with another scale; the menu opened and closed 10 times with an overlay active; one session with `diagnostics.platform: 1` |
| **L34** | 1.0-dev.37 | One session on each build: start, the L12 steps with one overlay, close |
| **L35** | 1.0-dev.38 | Change a setting and quit within a second, by *Quit Game* and by closing the window: the setting is kept. The game closes as fast as before. `vigil.log` ends with *Vigil stopped* |

Pass for L33: no freeze, no lost input, no crash. A crash counts against Vigil when Java's crash log
(`hs_err_pid*.log` in the game folder) names `Vigil.dll`, or when the same steps do not crash without Vigil. The
user sends that file, `runtime.log` and `vigil.log`.

## 10. Rollback

* Stage 1: `diagnostics.platform: 1` in `config.json`, with the game closed. If the game does not start at all, run
  1.0-dev.35.
* Stage 2: run 1.0-dev.36. No file format changes in P10.
* Stage 3: `diagnostics.shutdownHook: false`, or 1.0-dev.37.
* In the code each stage is one merge that reverts cleanly.

## 11. Risks

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| An overlay behaves in a way no scenario has | Medium | High: a crash or a freeze | I4 for the orders of loading, L33 with three real overlays, the fallback for one release |
| A deadlock at start under the loader lock | Low | High | D5, V5, and 20 loads in a row in the gate |
| The shutdown hook delays or blocks the game's exit | Medium | High: the game seems to hang | The 2 s limit, tested with the lock held (V12); its own switch; last in the order |
| A fix (F5 to F7) changes something another tool relied on | Low | Medium | Each is a listed case in I1 or I2, and can be reverted alone |
| A Rust DLL looks suspicious to an antivirus | Low | High: Vigil cannot start | O4. The launcher's message for a blocked DLL exists since P8 |
| A new Rust version changes how thread-locals work in a DLL | Low | High | The version is pinned; V10 checks the file; V5 loads and unloads it |
| The C++ side is gone when a question comes up | Certain | Low | The frozen lines of I1 to I3, and 1.0-dev.36 with both platforms |

## 12. Exit criteria

1. V1 to V13 pass in the stages they belong to, every fault of §7 is caught, and the results are in
   `docs/RUST_P10_REPORT.md`.
2. **No C++ in the product.** What stays is test code: `tests/jni`, the probe game's host and the test overlay.
3. L33, L34 and L35 pass. L12 is closed.
4. F12 is closed in TECH_DEBT, and so are the entries about the C++ platform.
5. Documents: RUST_PLAN §5 and §7 (P10 ✅, the migration complete), ARCHITECTURE, VALIDATION, LIVE_VALIDATION,
   RELEASE_PROCESS, the READMEs.

## 13. Not in P10

Support for other Minecraft versions, a different way to hook or inject, new features, and calling the engine, the
services and the interface without `vigil-ffi` (P9_COMPLETION_PLAN C3). The last one becomes possible once no tape
of the C++ runtime has to replay any more. It is a separate decision.

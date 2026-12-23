# P10 — The platform in Rust: plan

The last phase of the migration ([RUST_PLAN.md](RUST_PLAN.md) §7). It moves what is still C++ in `Vigil.dll`
after P9: the entry point, the bootstrap thread, the claim, the window search and the two hooks. `Vigil.dll`
becomes a Rust library. The phase ends with the one behaviour P9 kept back on purpose: what Vigil does when the
game closes.

**Status: Stage 1 is done and on `dev`** ([report](docs/RUST_P10_REPORT.md)): `Vigil.dll` is Rust and the C++ platform is removed.
P9 is complete (L32 passed on 2026-12-22). 1.0-dev.36 is released (2026-12-22, `f054a0e`), and with
the fixes 1.0-dev.37 (2026-12-23, `0a266f1`). Open: **L33**, two of five sessions done, and **L34**. The code of
Stage 2 is 1.0-dev.38, released on the user's word before L33 was through; the sessions left count on it as well.

The facts in §1 were checked against the tree at commit `725c616`, after P9's last stage. *Measured* marks what an experiment
showed on Windows 11 build 26300 with Rust 1.98.1. What the logs of the user's own sessions show is marked *logs* (20 sessions,
November 25 to December 22, 2026).

---

## 1. Audit

### 1.1 What is left in C++ after P9

| What | File | Role |
|---|---|---|
| Entry point | `src/platform/dllmain.cpp` | `DllMain` turns thread notifications off and starts the bootstrap thread. Nothing else runs under the loader lock |
| Bootstrap thread | `dllmain.cpp` | Start the runtime (data folder, log, tape; Rust); claim; attach (Rust); window search (450 × 100 ms); initialize (Rust); install hooks; then every 50 ms: check the hooks, schedule the pump. On a failure: tell the launcher or show a message box, then `FreeLibraryAndExitThread` |
| Claim and handshake | `runtime_guard.*` | One runtime per game: `Local\Vigil.<kind>.<pid>`, a mutex, a 256-byte information block, a 512-byte failure reason, two events |
| Window search | `hooks.cpp` | The best visible window of this process of class `LWJGL` or `GLFW*`, scored by title and size |
| Present hook | `hooks.cpp` | Patches the `SwapBuffers` import of every loaded module except known overlays |
| Input hook | `hooks.cpp` | Replaces the window procedure. A probe message tells whether Vigil is still in the chain when another tool replaces it later |

733 lines in 9 files. The launcher's half of the handshake is Rust since P8 (`vigil-launcher/src/guard.rs`), and so is a
port of the window's score (`flow.rs`, `score_game_window`). The hooks make no JNI call since P9.

Test code in C++ that stays or moves: `tests/launcher` (the fake game and four test runtimes, 172 lines of C++) links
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
| F5 | **A window message could be lost while the input hook was installed.** The hook was set first and the original procedure stored after it. A message in between went to `DefWindowProc` instead of the game | Store before setting (D6). **Fixed in C++ together with F16** |
| F6 | **When the game made a new window, the old one lost its procedure.** `ensureWindowHook` cleared the stored procedure while the old window still pointed to Vigil; back on the old window, the game got no input. *Logs*: a new window in 8 of 20 sessions, up to four times in one | Keep the original per window (D6). **Fixed in C++ together with F16**: it is a property of the window |
| F7 | **An import table without names would crash the game.** Where a module has no `OriginalFirstThunk`, the walker reads the address table as if it held names. After loading it holds addresses | The Rust walker never follows it, and checks every offset against the module's size (D7) |
| F8 | A module can unload while the walker reads it | Hold a reference to it (`GetModuleHandleExW`) during the patch |
| F9 | The hook state (`g_origWndProc`, `g_origSwap`, `g_inSwap`) is written by one thread and read by another without synchronization | Atomics. This is also the only form Rust accepts without `static mut` |
| F10 | `removeWindowHook` and `removePresentHook` have no callers | Not ported. An installed hook stays until the process ends |
| F11 | **While Vigil is hooked, characters outside the system's code page reach the game as "?"** (*measured*). The game's window is a Unicode window: `lwjgl64.dll` imports only the W functions for it. Vigil subclasses it with the A functions, so Windows converts every typed character to the code page and back. On code page 1252 `é` and `€` survive; Cyrillic, Chinese and emoji do not. Vigil's own text fields get the code page's byte (`€` arrives as 0x80) | The W functions (D11). A listed difference, with its own cases in I1 |
| F12 | **Nothing runs when the game closes.** `Runtime::shutdown` has no caller. Lost: settings changed in the last second, up to 60 s of player history, the end of a recording trace, the closing log lines. *Logs*: in 6 of 20 sessions the bootstrap loop still ran after the window was gone, in four of them for about two seconds or longer | §3 |
| F13 | **Vigil can keep a finished game alive** (*measured* in the probe game). The bootstrap thread attaches to Java as an ordinary thread, not as a daemon. When `main` returns, Java waits for it: the process was still there after two minutes and no shutdown hook had run. With `System.exit` it ends at once, with `halt` too | Attach as a daemon (D12). It needs nothing from §3 |
| F14 | `Sleep(50)` takes 50 to 63 ms, depending on the system timer. Rust's `thread::sleep` uses a high-resolution timer and would raise the pump's rate | The loop calls Win32 `Sleep` |
| F15 | **A failed start looks like a running Vigil to the next `Vigil.exe`.** The claim's block outlives an unloaded DLL, and a DLL that stayed is found by its name: "Vigil is already running" | Decide with `vigil-handshake` (Stage 1): a failed runtime says so in its block, in a way older launchers can still read, and the launcher answers "Restart Lunar Client". A flow scenario for each failure |
| F16 | **Vigil could hook on top of a tool that already forwards to it: endless recursion, and with it the end of the game.** *Measured* on real windows with 1.0-dev.35's code (`tests/platform/hook_scenarios.cpp`), always with another tool on top of Vigil, in three ways: the game makes a new window while the old one's probe is unanswered; the game takes no posted message for 2 s but still answers sent ones; the game goes back to a window it had before. A game that is frozen completely is safe: the search for the window waits for it. *Logs*: one session has the first way's lines in this order within a second; it went on | **Fixed in C++ after 1.0-dev.35** (§14, Q1): the probe is sent, not posted, and only a window that handled it without Vigil seeing it counts as left. One case stays: a tool that forwards the game's messages but not an unknown one. The port covers it by construction (D6) |
| F17 | At the game's end the log said "probe unanswered, Vigil left the chain; re-hooking" and "re-hook failed: error 1400" (*logs*: 9 and 15 times, also between two windows). Vigil probed and hooked a window that no longer existed | Ask `IsWindow` first. **Fixed in C++ together with F16** |

### 1.3 What must not change

* Who is hooked, in which order, and when: claim, attach, window, initialize, input hook, present hook, `Ready`.
* A runtime of another version refuses to start, with the same words. The names and sizes of the shared objects do
  not change: an older launcher must understand a newer runtime, and the reverse.
* Foreign overlays keep their own imports. The list of names is the same.
* The input hook never calls itself: if another tool sits on top of Vigil, Vigil stays where it is. (F16 is where the C++ code breaks this rule.)
* The swap always reaches the driver and a message always reaches the game, whatever happens in Vigil.

## 2. Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | **Two releases** (§5): the port together with the removal, then the game close. *(Changed: the first version of this plan had three, with a switch between a C++ and a Rust platform for one release.)* | The switch would cost a second loader path inside the DLL, a release and a live item, and protects from nothing that 1.0-dev.35 does not: to go back, start the older file. Both implementations are compared offline before the C++ one leaves (Stage 1). The game close is new behaviour and stays apart |
| D2 | **Crates.** `vigil-handshake`: the names, sizes and both halves of the claim, and the window's score; used by the launcher and the DLL. `vigil-platform`: window search, import walker, input-hook logic, bootstrap; it knows the runtime only through a trait of seven functions. `vigil-dll`: `DllMain`, resources, and the join of the two | The launcher must not link hook code. The logic can be tested without a DLL or a runtime. The score exists twice today |
| D3 | **`unsafe` in one module per crate**: `sys.rs` in `vigil-handshake` and `vigil-platform`, and `vigil-dll/src/lib.rs`. Every block has a `SAFETY` comment | The rule since P7B. The three places are added to the written rule |
| D4 | **Decisions are pure functions.** The score of a window, the slots of an import table and the next step of the input hook take plain values and return a value. `sys.rs` reads and writes | They run in tests over thousands of cases, and both implementations can be compared line by line |
| D5 | **`DllMain`** calls `DisableThreadLibraryCalls` and `CreateThread` and returns 1. No standard library, no allocation, no lock, no log line, no possible panic | Loader lock |
| D6 | **Input hook**: one procedure per hook, not one for all. Each time Vigil hooks, it uses a procedure of its own (a slot) with the original it was put in front of, stored before the hook is set. Only the newest slot of a window tells the runtime; an older one that is still in the chain passes the message on. So a chain that holds Vigil twice cannot go round in circles, whatever the other tool forwards. A slot is free again when its window is gone and no message is in it | F5, F6, F16, F17. *(Changed: the first version had a table by window and trusted the probe alone)* |
| D7 | **Import walker**: bounds-checked against the module's size. A slot is recognised by its name. Where there are no names, it is recognised by the address of `gdi32!SwapBuffers` | F7. A module without names is covered instead of skipped |
| D8 | **A panic never leaves a hook.** Each entry catches it and runs the original function. The runtime's own failure policy (one restart, then a stop) is inside its entries, so the platform's catch is the second one | A panic that leaves an `extern "system"` function ends the game |
| D9 | **`Vigil.dll` is built by cargo** under its own profile (`dll`, from `release`), with the version, build ID and `assets/vigil.rc` passed by CMake as for `Vigil.exe`. CMake stays the entry point of the build | P8's pattern. A plain `cargo build` cannot overwrite the product |
| D10 | **Symbols of each release are kept** as a build artifact, not published with the release | Java's crash log names a module and an offset. With the symbols the offset becomes a function (§6) |
| D11 | **The W functions everywhere**: `SetWindowLongPtrW`, `CallWindowProcW`, `DefWindowProcW`, `GetClassNameW`, `GetWindowTextW`. *(Changed: the interface does not join the two halves of a character above U+FFFF. Its text fields take only the characters 32 to 126, and the game gets both halves unchanged)* | F11. Windows itself converts for a tool that uses the A functions |
| D12 | **The bootstrap thread attaches with `AttachCurrentThreadAsDaemon`** | F13. The frozen tapes hold "attached", not which of the two functions was called: the tape's record stays the same |
| D13 | **ABI 10 ends.** The runtime's entries become Rust functions, `vigil-dll` implements the platform's trait `Runtime` with them, and writes the platform's tape records through `vigil_jni::record`. The kinds, order and values of the records stay | The tapes of 1.0-dev.33 to 35 must replay on |

## 3. When the game closes

### 3.1 What must be saved, and when

| Way the game ends | Reaches Vigil in 1.0-dev.35 | After P10 |
|---|---|---|
| *Quit Game*, window closed, crash screen: Java's `System.exit` | Nothing | Final shutdown |
| `Runtime.halt`, or the client ends its own process | Nothing | What the last flush saved |
| Task Manager, power loss | Nothing | What the last periodic save wrote, as today |

*Measured* with I7: up to Stage 1 a setting changed in the last second and the players of the last minute are lost in every one of
these ways ([report](docs/RUST_P10_REPORT.md) §6).

### 3.2 Design

1. **Final shutdown in a Java shutdown hook.** A new class `VigilShutdown` (a `Thread` with a native `run`,
   defined like the other shims) is given to `Runtime.addShutdownHook` during initialization. It runs
   `Runtime::shutdown` once.
   * *Measured*: with `System.exit` the hook ran 6 ms later, with Vigil's threads still working. With `halt` it does not run.
   * Java waits for its shutdown hooks, so **Vigil may delay the exit by at most 2 s**: a bounded wait for the
     runtime's lock, then a bounded shutdown. If time runs out, it writes one log line and returns.
   * After the shutdown the pump, the swap and the window procedure do nothing and call the originals.
2. **A flush when the window closes.** On `WM_CLOSE` and `WM_DESTROY` the input hook asks the runtime to write
   what is unsaved: settings and history (a trace is written as it goes). It stops nothing and can be repeated. LWJGL 2 also destroys the
   window when the player toggles fullscreen, so the window's end is not the game's end.
3. **Not in `DLL_PROCESS_DETACH`.** At that point the other threads are already gone, perhaps holding a lock, and
   the loader lock is held.
4. The bootstrap thread attaches as a daemon (F13, D12; already in Stage 1).

**What is known and what is not.** The tapes of L30 do not hold a game's end: both were full after four to six minutes. The logs
show that Vigil often still runs after the window is gone (F12), which gives the flush of point 2 time to finish. Still open is how
the client ends its process (O2). A watcher that only looks from outside answers it during **L32**, without anything
to do for the user: it notes when the window goes, when the process ends, and with which exit code. If a client turns
out never to reach the shutdown hook, the flush of point 2 carries the data and the closing log line is not promised.

## 4. Instruments

| # | Instrument | Compares |
|---|---|---|
| I1 | **Hook scenarios** (`vigil-platform/tests/hook_scenarios.rs`; the C++ twin is in `2d150be`). A window and a set of actions: another tool replaces the procedure and forwards; replaces it and does not forward; leaves in the wrong order; the window is destroyed, recreated, or joined by a second one, with a probe answered or still open (F16); characters inside and outside the code page (F11) | Every decision and every message received, C++ against Rust; then the frozen C++ lines |
| I2 | **Import corpus**. Every DLL in `System32` that imports `SwapBuffers`, and crafted modules: no names, by ordinal, several descriptors, cut short, offsets out of range | The slots found. For the crafted modules the C++ side would crash on, a written expectation |
| I3 | **Window corpus**. Lines of class, title and size, as `tests/launcher/score_corpus.txt` | The score |
| I4 | **A test overlay** (`VigilTestOverlay.dll`, C++; `tests/probe-game/overlay`). It hooks as real overlays do: by rewriting the first bytes of `gdi32!SwapBuffers`, by import, and by window procedure, each loaded before and after Vigil, and leaving again | The game's frames, input and Vigil's events, in the probe game |
| I5 | **Unload tests**. Claim held, no Java runtime, no window, each in a throwaway process: the DLL is gone, `Failed` was signalled, the process lives, threads and handles are back where they were | A fixed expectation |
| I6 | **Handshake flows**. The launcher's flow scenarios, with the fake game and test runtimes on `vigil-handshake`. In Stage 1 also crossed: 1.0-dev.35's DLL with the new launcher and the reverse | The frozen launcher reference |
| I7 | **The ways a game ends**. A first form exists (F13 was measured with it). The probe game ends by `System.exit`, by returning from `main`, by `halt`, by a closed window and by being killed, with unsaved settings, history and an open trace | The files on disk, and how long the exit took |
| I8 | **Endurance**. The probe game for two hours: memory, handles, threads, frame cost | Flat after the first ten minutes |
| I9 | The instruments of P9: the probe matrix, strict replay, failure policy, world-pass OpenGL, cost | Their frozen references |

I4 cannot replace real overlays. It covers the orders of loading that a live session meets only by luck.

## 5. Stages

### Stage 0 — Instruments (no release, may start before P9 is complete)

| # | Work | Needs | Done when |
|---|---|---|---|
| 0.1 | I5, the unload tests | — | 10 of 10 on 1.0-dev.35's DLL |
| 0.2 | `hooks.cpp` takes its window, module list and clock from a test (mechanical) | — | The probe matrix is unchanged |
| 0.3 | I1, I2, I3: the C++ side writes the reference | 0.2 | Frozen files; the cases of F5, F6, F7, F11, F16 and F17 marked, each with the answer wanted instead |
| 0.4 | I4, the test overlay | — | Every order of loading runs with the C++ platform. F16 is reproduced with the real DLL |
| 0.5 | I7, the ways a game ends | — | What is lost today is a table |
| 0.6 | V10's script over the DLL file | — | Passes on 1.0-dev.35, catches a planted export |

0.1, 0.2, 0.4, 0.5 and 0.6 do not touch each other's files and can be written at the same time.

Exit: every instrument passes with the C++ platform, and each has caught one planted fault.

### Stage 1 — The port and the removal (1.0-dev.36)

| # | Work | Needs | Done when |
|---|---|---|---|
| 1.1 | `vigil-handshake`: `guard.rs` and `runtime_guard.cpp` become one crate, with the score. The fake game and the four test runtimes move to Rust with it. F15's failed state in the block | — | I6 and `launcher_parity` equal; F15 has a scenario for each failure |
| 1.2 | `vigil-platform`, pure part: the table of D6 and its next step, the walker over a byte slice, the choice of a window | 0.3 | I1 to I3 equal, except the marked cases |
| 1.3 | `vigil-platform/sys.rs` and the bootstrap over the trait | 1.1, 1.2 | I1 on real windows |
| 1.4 | `vigil-dll`, linked by cargo with the profile `dll`; CMake copies it (as `VigilApp`) | 1.3 | V10; the launcher reads its version and build |
| 1.5 | *Dropped: not needed (D11)* | — | — |
| 1.6 | **Comparison with both DLLs present**: the C++ one and the Rust one run the probe matrix, I1 to I6 and the cost | 1.4 | V1 to V11 |
| 1.7 | Removal: `src/platform`, both headers, the C names of ABI 10; `tests/jni` keeps its own library (`cpp-tests`) | 1.6 | V13 |
| 1.8 | Documents, report, falsification | 1.7 | §7 |

1.1, 1.2 and 1.5 can be written at the same time. Each of 1.1 to 1.7 is a commit on `dev` that builds and passes its own tests; the
last commit with both platforms is noted in the report. Then the release and **L33**.

### Stage 2 — The game close (1.0-dev.38)

1. §3, in the form the evidence supports: the flush first, then the shutdown hook.
2. `diagnostics.shutdownHook` (on by default) switches the Java shutdown hook off, because it is the one part that
   can delay the game's exit.
3. Release, **L34**. The migration is complete.

## 6. Validation

| # | Requirement | Instrument | Pass |
|---|---|---|---|
| V1 | The same decisions as C++ | I1, I2, I3 | Equal. The intended differences (F5, F6, F7, F11, F16, F17) are listed cases with their own expectation |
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
| V12 | Game close (Stage 2) | I7 | Nothing unsaved is lost on `System.exit` or a closed window. A game whose `main` returns ends (F13, already in Stage 1). The exit takes at most 2 s longer, and with the runtime's lock held on purpose it still ends |
| V13 | Gates | Fresh copy, CI configuration, every remaining instrument; then CI itself | All pass |

## 7. Falsification

One planted fault per kind of comparison. Each must be caught by the instrument named:

* The probe's state shared between windows: F16's recursion (I1, I4). The A functions (I1).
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
* The shutdown hook waits without a limit; the flush skipped on a closed window; the runtime goes on after its stop (I7).

## 8. Open questions

| # | Question | State |
|---|---|---|
| O1 | Is the game's window a Unicode window (F11)? | **Answered: yes**, and characters are lost. Read from the game's `lwjgl64.dll` and measured on a window of the same kind. The watcher of O2 saw it on the real window during L32: Unicode until Vigil 1.0-dev.35 hooked it, and not after |
| O2 | How does the client end its process? | **Seen from outside during L32**: the window goes, and the process ends 2.4 s later with exit code 0, as after `System.exit`. The window's end reaches Vigil in any case. Whether the shutdown hook runs shows with 1.0-dev.38 (L34) |
| O3 | Does the game make a new window? | **Answered: yes**, in 8 of 20 sessions. I1 has the case either way, so the cause does not matter |
| O4 | Do antivirus programs judge a DLL linked by Rust differently? | Not by Windows Defender: a scan of both stages' builds found nothing (2026-12-22). L33 on the user's machine |

## 9. Live validation

One Lunar Client build is enough (the user's decision of 2026-12-22). Vigil's own logs are read on the user's machine, so nothing has to
be sent.

| Item | Release | What |
|---|---|---|
| **L33** | 1.0-dev.36 to 1.0-dev.38 | **Normal use for a few days**, at least five sessions. In them, once each: fullscreen on and off five times; the menu opened and closed with the overlay that the user normally runs (this is **L12**); one character outside the code page typed into the chat field and deleted again; a second start of `Vigil.exe` in the same game. Other overlays are I4's work, not the user's |
| **L34** | 1.0-dev.38 | Change a setting and quit within a second, once by *Quit Game* and once by closing the window: the setting is kept. The game closes as fast as before. `vigil.log` ends with *Vigil stopped* |

Pass for L33: no freeze, no lost input, no crash. A crash counts against Vigil when Java's crash log
(`hs_err_pid*.log` in the game folder) names `Vigil.dll`, or when the same steps do not crash without Vigil.

## 10. Rollback

* Stage 1: run 1.0-dev.35. No file format changes in P10.
* Stage 2: `diagnostics.shutdownHook: false`, or 1.0-dev.36.
* In the code each stage is one merge that reverts cleanly.

## 11. Risks

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| An overlay behaves in a way no scenario has | Medium | High: a crash or a freeze | I4 for the orders of loading, L33 with the user's overlay, 1.0-dev.35 to go back to |
| A deadlock at start under the loader lock | Low | High | D5, V5, and 20 loads in a row in the gate |
| The shutdown hook delays or blocks the game's exit | Medium | High: the game seems to hang | The 2 s limit, tested with the lock held (V12); its own switch; last in the order |
| A fix (F5 to F7, F11, F16) changes something another tool relied on | Low | Medium | Each is a listed case in I1 or I2, and can be reverted alone |
| A Rust DLL looks suspicious to an antivirus | Low | High: Vigil cannot start | O4. The launcher's message for a blocked DLL exists since P8 |
| A new Rust version changes how thread-locals work in a DLL | Low | High | The version is pinned; V10 checks the file; V5 loads and unloads it |
| The C++ side is gone when a question comes up | Certain | Low | The frozen lines of I1 to I3, and the last commit with both platforms |

## 12. Exit criteria

1. V1 to V13 pass in the stages they belong to, every fault of §7 is caught, and the results are in
   `docs/RUST_P10_REPORT.md`.
2. **No C++ in the product.** What stays is test code: `tests/jni`, the probe game's host and the test overlay.
3. L33 and L34 pass. L12 is closed.
4. F12 is closed in TECH_DEBT, and so are the entries about the C++ platform.
5. Documents: RUST_PLAN §5 and §7 (P10 ✅, the migration complete), ARCHITECTURE, VALIDATION, LIVE_VALIDATION,
   RELEASE_PROCESS, the READMEs.

## 13. Not in P10

Support for other Minecraft versions, a different way to hook or inject, new features, and calling the engine, the
services and the interface without `vigil-ffi` (P9_COMPLETION_PLAN C3). The last one becomes possible once no tape
of the C++ runtime has to replay any more. It is a separate decision.

## 14. For the user to decide

| # | Question | Recommendation |
|---|---|---|
| Q1 | Fix F16 (the possible crash) in the C++ code now, or with P10? | **Answered 2026-12-22: now.** Fixed on `dev` right after 1.0-dev.35. The test showed two more ways to the same crash, so the fix is larger than the one line planned |
| Q2 | Two releases instead of three (D1)? | Two |
| Q3 | L33 without a list of overlays to install? | Yes: the test overlay covers what is not normally used |

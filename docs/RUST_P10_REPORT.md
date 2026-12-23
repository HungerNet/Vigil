# Rust migration — P10: the platform in Rust

The last phase of the migration ([RUST_PLAN.md](../RUST_PLAN.md) §7). Plan: [P10_PLAN.md](../P10_PLAN.md).

**Stage 1, the port and the removal: the code is done, on the branch `p10`. It is not released.** It merges when P9's live item
L32 has passed. Open after that: its own live item **L33**.

**Stage 2, the game close: the code is done, on the branch `p10-close`. It is not released.** It merges after L33; §6.

| | |
|---|---|
| Outcome | `Vigil.dll` is a Rust library that cargo links. No C++ is left in the product |
| What changes for the user | Characters outside the system's code page reach the game's chat (they became "?"). A game whose `main` returns ends (Vigil kept it alive). After a start that failed, starting `Vigil.exe` again in the same game says so, instead of "Vigil is already running" |
| What was removed | `src/platform` (738 lines of C++, two C headers among them) and C ABI 10; `tests/platform` and `tests/launcher/launcher_probe.cpp` (491 lines) |
| What was added | `vigil-handshake`, `vigil-platform`, `vigil-dll`; for tests `vigil-testgame`, `tools/ci/platform_checks.py` and the probe game's test overlay |
| Evidence | §3 (validation), §4 (falsification), §5 (what is not proven yet) |

The last commit with the C++ platform is **`2d150be`**. Its hooks already have the fixes of F5, F6, F16 and F17 (P10_PLAN §1.2).

---

## 1. What replaced what

| C++ | Rust |
|---|---|
| `dllmain.cpp`: the entry | `vigil-dll/src/lib.rs`. `DllMain` makes two system calls and allocates nothing |
| `dllmain.cpp`: the bootstrap thread, the window search | `vigil-platform/src/bootstrap.rs`, `window.rs` |
| `hooks.cpp`: the window procedure | `vigil-platform/src/input.rs` |
| `hooks.cpp`: the `SwapBuffers` import slots | `vigil-platform/src/present.rs`, `imports.rs` |
| `runtime_guard.*`, and the launcher's half in `vigil-launcher` | `vigil-handshake`, one crate for both sides |
| `vigil_runtime_abi.h` (C ABI 10) | The trait `Runtime` of `vigil-platform`; the runtime's entries are Rust functions |
| `vigil_tape.h` | `vigil-dll/src/join.rs`. Kinds, order and values of the records are unchanged: the tapes of 1.0-dev.33 to 35 replay on |
| `vigil_runtime.lib`, linked by CMake | `cargo build --profile dll -p vigil-dll`; CMake compiles the resources, as for `Vigil.exe` |
| `launcher_probe.cpp` | `vigil-testgame` |

## 2. Intended differences

| # | C++ (1.0-dev.35) | Rust |
|---|---|---|
| F7 | Reads an import table without names as if it held names: a crash | Recognises `SwapBuffers` by its address; every read is bounds-checked |
| F8 | Reads a module that another thread may unload | Holds a reference to it meanwhile |
| F11 | Characters outside the code page reach the game as "?" | The W functions: unchanged |
| F13 | The bootstrap thread attaches to Java as an ordinary thread, and Java waits for it at the end | As a daemon |
| F15 | A failed start looks like a running Vigil to the next `Vigil.exe` | The information block gets a third line, "failed". Older launchers read the first two and are not disturbed. The launcher answers "Restart Lunar Client" |
| D6 | One window procedure for every hook; fixed after 1.0-dev.35 to hook again only on a clear "no" | The same rule, and one procedure per hook: a chain that holds Vigil twice cannot go round in circles, even if another tool answers wrongly |
| D8 | — | A panic in a hook is caught there, and the game's own function is called |

Dropped from the plan: joining the two halves of a character above U+FFFF for the interface (D11, 1.5). Its text fields take
only the characters 32 to 126, and the game gets both halves unchanged.

## 3. Validation (P10_PLAN §6)

| # | Requirement | Check | Result |
|---|---|---|---|
| V1 | The same decisions as C++ | The hook scenarios on real windows with both implementations; the import slots of real libraries with both; the window score | Pass. The nine scenarios that both sides have give the same lines; four more are Rust's (a tool that swallows unknown messages, characters, a panic, 200 windows). The slots are equal in all 71 libraries of the development machine that name `SwapBuffers`, 31 of them with one (Windows, graphics drivers, Lunar Client's `lwjgl64.dll`, Steam, browsers). The score is equal on the corpus |
| V2 | The game sees the same | `runtime_probe`, `runtime_probe_jni` | Pass. 74 runs with the expected events and no new CheckJNI warning; 24 more with failures planted in the calls into Java |
| V3 | Behaviour call for call | `runtime_reference`; the probe's own tapes | Pass. 38 of 38 frozen tapes of the C++ runtime, and every probe run's own tape |
| V4 | Handshake | `launcher_parity`; crossed: the new launcher with the C++ runtime half, and the reverse by the bytes of the block | Pass. 46 flows, 245 frames, self-check, score and strings equal to the frozen reference. The same launcher with the C++ runtime half: all equal. The block's bytes are the C++ ones, and a test holds them |
| V5 | Refusal and failure unload cleanly | `platform_checks.py unload --runs 10` | Pass. 10 of 10 each: refused, no Java, a runtime that cannot start. The first two unload the DLL with no thread and no handle left. In a Java game without a window, and in a Java program that is not Minecraft (`runtime_failure`), the launcher is told, the DLL is unloaded, and the program ends by itself |
| V6 | Other tools in the chain | `runtime_probe_overlay`: another overlay in the probe game (`tests/probe-game/overlay`), hooking by rewriting `gdi32!SwapBuffers`, by import, by window procedure, or by all three; before or after Vigil; staying or leaving halfway | Pass, 20 runs. The overlay sees every frame and every message exactly once, no hook is nested in itself, the game's events are the expected ones, and every tape replays |
| V7 | A panic stays inside | `runtime_failure`; the scenario "panic"; `unload`'s "panic" | Pass. Nine planted panics in the runtime: one restart, then a stop, or a refused start. In the window hook the game still gets its message |
| V8 | OpenGL state around the swap | `runtime_probe_gl` | Pass. The world pass's pixels and the OpenGL state it leaves equal the frozen ones |
| V9 | Cost of a frame | `runtime_perf` | Pass, within the budget of 1.10 × the frozen C++ cost |
| V10 | The DLL's shape | `platform_checks.py shape` | Pass. Exports `DllMain` alone; no TLS callback; the same 11 system libraries; four fonts; 5 277 184 bytes (5 308 928 with the C++ platform) |
| V11 | Endurance | `runtime_parity.py endure`: the match script again and again for 30 minutes | Pass. From the second quarter to the last: memory 452 to 452 MB, handles 1 039 to 1 040, threads 29, GDI objects 12, USER objects 10. The runtime never failed. Java's own threads and memory are fixed at the start, so what grows is not Java's. P10_PLAN asks for two hours: §5 |
| V12 | Game close | `runtime_ends` | Pass, §6 |
| V13 | Gates | A fresh copy in CI's configuration; CI itself | Pass: every CTest, format and lints; GitHub's Validate on `7074c1f`, with the probe game |

## 4. Falsification (P10_PLAN §7)

Each fault was planted in the code, and the check named it.

| Kind | Planted | Caught by |
|---|---|---|
| Input hook | One procedure for every hook; silence taken for "no"; the older hook also tells the runtime; the original stored after the hook is set; the probe's answer ignored; a slot never free again; no message to the game after a panic | Hook scenarios, 7 of 7 |
| Import tables | A missing name table read as names; the last library skipped; the library's name compared with its case; a longer name taken; an overlay's import patched | Unit tests, 5 of 5 |
| Handshake, score | A title worth one point less; a wrong window class accepted; the block one byte longer; a failed start not published; the claim given back | Unit tests, 5 of 5 |
| The finished DLL | A second export; a new system library; a path of the builder's computer; a handle left per refused start; the launcher not told; the DLL stays after a refusal; a thread of it left; a failed start that looks like a running one | `platform_checks.py`, 8 of 8 |

Found by the falsification: the scenarios first missed "silence taken for no", and now count how often Vigil hooks again.
`platform_checks.py` first counted every thread of the process, which failed on a busy machine because Windows' loader has
workers of its own; it now looks for threads that began in `Vigil.dll`.

Not planted: `thread::sleep` for `Sleep` in the loop. The two differ by less than the timer's own spread, so no run would show it.

## 5. What is not proven yet

* **V11 over two hours.** 30 minutes are proven.
* **L33**, the live item: a few days of normal use with the user's own overlay.

## 6. Stage 2: the game close

`config.json` is written a second after a change, and the player history once a minute. Up to Stage 1 nothing wrote what was newer
when the game ended.

| What | Where |
|---|---|
| The game's window closes (`WM_CLOSE`, `WM_DESTROY`): settings and history are saved, nothing stops. A change to full screen destroys the window too | `Runtime::on_window_message` |
| Java ends (`System.exit`, or the last thread returns): its shutdown hook calls Vigil, which saves, closes a trace and a tape, and does nothing more. It makes no call into Java | `java/src/VigilShutdown.java`; `close` in `sys/entries.rs`; `Runtime::shutdown` |
| The hook waits at most 2 s, because a thread that hangs may hold the runtime. The work runs on a thread of its own | `close` |
| `"diagnostics.shutdownHook": false` in `config.json` switches the hook off. It is shown nowhere, and `config.json` keeps it like any unknown key | `Runtime::wants_shutdown_hook` |
| The services are not stopped: they hold nothing to save, and stopping them would wait for a request on its way | `Runtime::shutdown` |

**V12**, `runtime_ends`: the probe game ends in nine ways right after a setting changed, less than a minute after its players were
seen. Measured on the development machine, from the end's beginning to the process's end:

| The game ends by | 1.0-dev.35's platform | Stage 1 | Stage 2 |
|---|---|---|---|
| The window closed, then `System.exit` (Minecraft's own way) | Setting and players lost | Lost | Kept; 0.44 s, and 0.46 s with the hook off |
| `System.exit` alone | Lost | Lost | Kept |
| `System.exit` in another thread, while the game draws on | Not run | Not run | Kept; Vigil does nothing after its stop |
| Every thread returns | The process never ends (F13) | Lost | Kept; ends each time, 18 of 18 |
| The window closed, then `Runtime.halt` | Lost | Lost | Kept, by the window's message |
| Killed from outside | The files stay whole | The files stay whole | The files stay whole |
| `System.exit` inside a call of Vigil's, which holds the runtime | Ends | Ends | Ends after 2.2 s; `vigil.log` says that not everything was saved |
| `System.exit`, and the stop itself crashes (planted) | Not run | Not run | Ends; `vigil.log` says so |

A close with the hook takes as long as one without it, up to the measurement's own spread. Each run's tape passes the check and
replays, and there is no new CheckJNI warning. The frozen tapes of the C++ runtime replay as before (38 of 38): a tape whose header does
not say `savesAtClose` is replayed without the saves at the window's end.

**Falsification**, nine faults, each caught by `runtime_ends`: the hook waits without a limit; nothing is saved when the window
closes; no history then; Java is not asked; the stop does not save the settings; the runtime goes on after the stop; the stop's crash
reaches Java; the tape is not closed; Java waits for Vigil's thread. Two of them were missed at first. The game now draws on
for two seconds after Vigil's stop, with a key that would change the setting back, and the tape's closing mark is looked for.

**Not proven**: how Lunar Client ends its process (O2), which **L32** shows from outside, and **L34**.

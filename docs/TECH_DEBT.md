# Technical debt report

Last reviewed at the P9 completion (1.0-dev.35: the C++ game runtime, engine host, drivers and their test programs
removed). Long-term direction: [RUST_PLAN.md](../RUST_PLAN.md). Entries that the removals of P1–P9 settled are in
this file's git history (the last version with all of them is at `227451b`) and in the phase reports.

## Known defects

| Item | Why it stays for now | When to revisit |
|---|---|---|
| **The name of a new taskbar pin is proven with Windows' own functions, not on a real pin.** Windows names a new pin after the program's description, without the spaces at its end and then without what follows the last dot: "Vigil 1.0-dev" up to 1.0-dev.34, until a later start corrected the shortcut. The description now ends with ".exe", which is what Windows removes; Task Manager may show it | No instrument may pin anything on the machine that runs it | L32: pin the new file before its first start, and read the name |
| **"matches" in the diagnostics report counts too many.** Leaving a game counts one more match for every world change that follows within 500 ms: the change resets the match, but the context, read from the sidebar only every 500 ms, still says "in game" (`matchtracker`, `game/context`). On L30's C++ tape two SkyWars games count as 5; a lobby change made three world changes in 0.1 s | The C++ runtime counted the same, and the frozen tapes hold it. Only the number is wrong: the briefing waits 3 s and then asks again whether a match is running | A change of its own: forget the context when the world changes, with a test of its own |
| **`Runtime::shutdown()` has no caller** (`vigil-runtime/src/game/runtime.rs` ports it; the platform has no such moment). At game close a recording trace is not stopped with its reason, the engine host does not flush the cross-session history or log "the Rust engine stopped with the game …", the registry gets no final save (its debounced save covers changes older than 1 s), and the services driver is not shut down (its destructor runs at process exit). L28/L29 listed that log line as expected (note added to LIVE_VALIDATION §2) | An orderly close needs DLL-detach or JVM-shutdown-hook handling, which is platform code | **P10**, Stage 2 ([P10_PLAN.md](../P10_PLAN.md) §3: what is lost is measured first; then a Java shutdown hook and a flush when the window closes) |
| **After some failed calls into Java the runtime makes another one before it clears the exception** (found by the planted JNI failures, VALIDATION §17). For example `getPotionID` then `getAmplifier`, `List.get` then the next `List.get`, a block position's `NewObject` then the next, `getItem` then `getActivePotionEffects`. JNI does not allow it; CheckJNI warns, and the JVM in the probe went on every time | The C++ runtime did it, and the frozen tapes hold it. It needs a game method to throw, which no session has shown | A change of its own: the tapes that reach it are recorded again (VALIDATION §17) |
| **A new game window can end in endless recursion and crash the game** (`src/platform/hooks.cpp`, `ensureWindowHook`; found and reproduced on test windows while planning P10). It takes three things at once: another tool subclasses the window after Vigil, a chain probe is unanswered, and the game makes a new window (fullscreen) that the tool subclasses too. Vigil then takes the old window's silence for the new one's and hooks again on top of the tool | In Vigil for a long time; no crash of this kind is known. One session's log shows the same steps without one | P10 F16. The user decides whether it is fixed before P10 (P10_PLAN §14) |
| **Characters outside the system's code page reach the game as "?" while Vigil is hooked** (measured on a window like the game's). The hook uses the ANSI window functions on a Unicode window, and Windows converts | The hook has done so since it was written (`9a2cda9`, unchanged from the runtime before it); `é` and `€` survive on a Western system | P10 F11: the W functions |
| **After a failed start, starting `Vigil.exe` again in the same game says "Vigil is already running"** (found by reading at the P9 completion). The first start reports the failure correctly. The second finds the claim's information block, which lives as long as the game, or the loaded DLL (`guard::find_running_runtime`), and neither says that the start failed | Older than P9 for the failures after the claim (no Java runtime, no Minecraft, no game window). New in 1.0-dev.35 for a runtime that cannot start or initialize, where the C++ runtime took over before. The way out is the same: restart Lunar Client | **P10**, with the handshake (F15): the block says that the start failed, and the launcher answers "Restart Lunar Client", with a flow scenario |
| `reset` on a setting snaps to the step, but registration keeps the unsnapped default. Indicator weights are declared as `float` (`0.8f` = 0.80000001192…), so "Reset check" stores 0.8 and the row still counts as modified | The C++ registry's behavior, ported (`vigil-runtime/src/registry.rs`); detection is unaffected beyond a 1e-8 weight difference | Declare weights as exact doubles, or compare after snapping; a deliberate change with its own golden review |
| A hand-edited `config.json` can put out-of-range or non-finite values in the registry: loading assigns a JSON boolean to any setting type without clamping, and the number parser accepts `nan` and `inf` | The same | Type-check booleans and refuse non-finite numbers on load |
| `summarize` keys an outcome's players by name: of two records with one name, the later one wins | Outcome files of sessions with name collisions show one of the two players | Key by record key, with a `vigil-outcome` format bump |
| The launcher writes "could not inspect pinned taskbar shortcuts (error 2)" when there is no pinned-taskbar folder | The C++ launcher's line; harmless, and the flows reference contains it | Drop the line for a missing folder (a reviewed change of the reference) |

## C++ that is left

| Item | Why | When to revisit |
|---|---|---|
| `src/platform`: the DLL's entry, the claim, the window search, the two hooks (about 700 lines) | Two hooks cannot run side by side, so it moves in a phase of its own | **P10** ([P10_PLAN.md](../P10_PLAN.md)) |
| `tests/jni`, `tests/launcher`, `tests/probe-game/host` | Test code: it checks Rust against the JDK's own `jni.h`, and against a window and an import table Rust did not make | `tests/launcher` moves with P10; the others stay C++ on purpose |
| The C ABI headers are written by hand (no `cbindgen`: no third-party crates) | Two small files; the ABI version is checked at every start | P10 removes them |

## Shapes kept from the C++ code

Behavior was ported first (RUST_PLAN §11.3). With no second implementation left these can be simplified, each as
a deliberate, reviewed change measured against the frozen references.

| Item | Why it is there |
|---|---|
| **The component boundary (`vigil-ffi`)**: the runtime reaches the engine, services and interface through C-shaped functions, records and handles, all inside one Rust library | The frozen tapes hold every call across it (P9_COMPLETION_PLAN C3). Removing it means recording them again |
| `identity::Service`'s façade, its views and digests, and the services script as the utilities' calling convention | The same; the tapes hold the script's events |
| The engine reproduces MSVC's `std::unordered_map` order (`hashorder`) and `std::sort` (`msvcsort`), and UCRT's `printf` | The order decides record order, ids, alert order and ties; the texts are compared byte for byte |
| Expression-for-expression shapes in the ported crates (C++-style `max`/`min`/`clamp`, explicit promotions, index loops; a few clippy lints allowed for them) | They are what the parity proofs compare |
| The suspicion language exists twice: the chat's (`vigil-runtime/src/game/chat_language.rs`) and the interface's (`vigil-app/src/suspicion.rs`) | Ported from two C++ places; guarded by the labels probe and the runtime's frozen outputs |
| A registry stand-in in the engine's tests (`vigil-testgen/src/registry.rs`) | Three mirrored tests go through a settings registry; the real one is in `vigil-runtime`, which the engine's crate cannot depend on |
| A hand-written JSON layer instead of `serde` | Byte-identical output needs the C++ number rule and byte strings; zero dependencies |

## Failure handling

| Item | Why | When to revisit |
|---|---|---|
| The engine, the services, the interface and the runtime's own adapter each restart **once** per game start, then stop | One restart bounds a deterministic failure that would otherwise loop on every frame. A stopped part never stops the others | If a restart is ever seen live |
| A services restart loses the identity state (resolved owners, counters) and the utilities' state (a scheduled `/who`, a party batch); a failed engine's queued log and journal lines are lost | They belong to the part that failed | The same |
| `UiDriver` logs and counts calls from another thread instead of refusing them | Refusing could leave the menu stuck on a host with an unexpected threading model | — |

## Validation

| Item | Why | When to revisit |
|---|---|---|
| **Every reference recorded from C++ is frozen**: nothing can record it again from C++. An intended change replaces the affected lines with the Rust side's, reviewed, and the reference says so | The C++ code is gone; `227451b` is the last commit that has it, and tag 1.0-dev.34 the last release | — |
| **CI cannot run the instruments that draw**: hosted runners have only GDI's software OpenGL 1.1 (no framebuffer objects), so `toolkit_parity`, the page, workflow and switch references and the launcher's frames report skipped | The local gate before a release runs them on a GPU (VALIDATION §7) | A no-FBO path in the renderer, or a GPU runner |
| The probe game and the UI smoke renders are informational in CI | The probe follows real-time timers and needs a window; the runner's OpenGL is software | Required after a stable streak |
| Frame digests are **renderer-bound** (one AMD GPU and driver), and the two cost budgets **machine-bound** (`perf.json`) | Drivers rasterize the same calls differently. Probes, workflows and declarations are compared everywhere | `--anchor` for another renderer, from a build that matches on a known one |
| A cost budget of 1.10 × catches a regression beyond it, but one near it only usually (P8's falsification K16: 3 of 4 runs) | Timing noise of a few per cent | — |
| Strict replay does not compare the wall-clock stamps and addresses inside the Status page's log lines | Neither is on the tape, and the lines themselves are compared where they are written | — |
| The probe game never presses *Copy report* or *Open folder*, nor switches the trace on; clipboard imports are proven by review | They would replace the clipboard and open Explorer on the machine that runs the tests | A clipboard seam in `vigil-ui::sys` |
| Injection into the real game, real monitors, the taskbar and antivirus products are proven only live (LIVE_VALIDATION) | A real Lunar Client cannot run in the instruments | — |
| The "Windows denied access to the game process" branch of the launcher is proven by review only | It needs another integrity level or account | L13's optional item |
| A trace (`*.vtrace`) cannot carry non-finite numbers and does not record settings or marks changed mid-session | A format limit. The runtime tape has neither | A trace format 2, if a live difference ever needs it |

## Smaller items

| Item | Why it remains | Suggested next step |
|---|---|---|
| `diagnostics.runtime`, `jniShadow`, `cppUi`, `cppEngine`, `engineShadow`, `viewQueries`, `servicesShadow` and `cppServices` may stay in users' `config.json` | Unknown keys are kept and written back (format rule); they do nothing | — |
| Diagnostics keeps the row label *Engine view* ("direct · N reads") | The label is in every frozen page capture | The next deliberate refresh of the page references |
| `--self-check` passes a runtime with this build's version and build but other bytes | CI compares the hash with the DLL it built, and the extraction verifies the hash at run time | — |
| Rust's `std` adds imports to `Vigil.dll` (`bcryptprimitives.dll`, `api-ms-win-core-synch-l1-2-0.dll`, a few of `ntdll`) | What any Rust code in a DLL brings; recorded by `runtime_perf` | — |
| Files are stored with mixed line endings | Every reader strips `\r` | `* text=auto` and one renormalizing commit |
| Immediate-mode layout uses hand-tuned constants per page; focus order follows drawing order | Matches reading order on every page today | Row/column helpers if pages keep growing |
| Fonts embedded as four static faces (~1.6 MB) | GDI renders static faces reliably | Subset to Latin (~70 % smaller) |
| No code signing | No certificate | Sign releases when one is available; SHA256SUMS meanwhile |

# Technical debt report

Last reviewed at P10's port (after 1.0-dev.35: the platform is Rust, no C++ is left in the product). Long-term direction: [RUST_PLAN.md](history/RUST_PLAN.md). Entries that the removals of P1–P9 settled are in
this file's git history (the last version with all of them is at `227451b`) and in the phase reports.

## Known defects

None that is known of today.

## C++ that is left

None in the product. The rest is test code, C++ on purpose: `tests/jni` checks Rust against the JDK's own `jni.h`, the probe game's
host has a window and an import table that Rust did not make, and `tests/launcher/test_runtime.cpp` is an empty DLL whose
version resources the launcher reads.

## Shapes kept from the C++ code

Behavior was ported first (RUST_PLAN §11.3). With no second implementation left these can be simplified, each as
a deliberate, reviewed change measured against the frozen references.

| Item | Why it is there |
|---|---|
| The tape's records of the calls into the engine, the services and the interface keep the form of the C interface that is gone (`parts/`): packed records, an interface version of 8, a layout's number | The frozen tapes hold them. They can change only with new tapes, which the C++ runtime can no longer record |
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
| `UiDriver` logs and counts calls from another thread instead of refusing them | Refusing could leave the menu stuck on a host with an unexpected threading model. In the newer versions it is normal with the mod Ixeris, which gives the window a thread of its own (`turns.rs`) | — |

## Validation

| Item | Why | When to revisit |
|---|---|---|
| **Every reference recorded from C++ is frozen**: nothing can record it again from C++. An intended change replaces the affected lines with the Rust side's, reviewed, and the reference says so | The C++ code is gone; `227451b` is the last commit that has it, and tag 1.0-dev.34 the last release | — |
| The probe game is informational in CI | It follows real-time timers and needs a window | Required after a stable streak |
| The two cost budgets are **machine-bound** (`perf.json`), and only a machine with a graphics card compares its frames with the ones drawn in memory | Hosted runners have no usable OpenGL | The development machine's gate |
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
| Fonts embedded as four static faces (~1.6 MB) | GDI renders static faces reliably. Tried on 2026-12-24: files without what Vigil never reads save 0.6 MB, but GDI then draws text a little differently (295 of 300 captures), and the frozen tapes hold the files' sizes | — |
| No code signing | No certificate | Sign releases when one is available; SHA256SUMS meanwhile |

# Technical debt report

Last reviewed in the Rust P7C pass (the UI switch: the Rust interface drives `Vigil.dll`, the C++ interface is the hidden fallback). Long-term direction: [RUST_PLAN.md](../RUST_PLAN.md).

## Introduced deliberately in Rust P7C — the switch (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **Two interfaces exist in `Vigil.dll`** — the Rust interface (`vigil-app`, drives) and the C++ interface (`src/ui`, the hidden fallback `diagnostics.cppUi` and the take-over partner) | RUST_PLAN §11.4: one release with a fallback before anything is removed. Until then an interface change must be made on both sides — page parity fails otherwise | **The P7C completion**, after L26: the C++ interface, `diagnostics.cppUi`, the take-over, the engine model and the views go |
| **The settings registry stays C++** behind the host bridge (declarations, values, revisions; writes through `Setting::set`) | ≈ 230 declarations owned by C++ code (engine binding, runtime, utilities, identity, UI) and the `config.json` file; moving it is not a UI change (P7C_PLAN D7) | With the runtime (P9), or earlier as its own step |
| Identity, the activity log, the live state, the runtime status and faces reach the Rust interface **through the host bridge** (`wire` records over C callbacks), not from their Rust owners | The identity façade is the services driver's checked copy (B2: reading the Rust handle from the UI would race a restart); the rest is C++ runtime data | The P7C completion (identity directly from the services driver's Rust side), P9 (the runtime data) |
| The C++ App is initialized beside the Rust interface and **follows** it every frame (settings, theme for the nametag colors, alert cursor) without drawing | The take-over partner must be ready at any frame; `runtime.cpp` reads the C++ theme for the nametags (B3) | The P7C completion |
| The preview harness gives both interfaces one wall clock per frame (`setEpochOverride`, command 15), clears the world in compare mode, and keeps a data folder per job | Without them the instruments compare the harness, not the interfaces (P7C report §3.2) | — (harness only; never set in the game) |
| The Rust interface's `ellipsize` is linear and its glyph tables use a multiplicative hash; the C++ toolkit's stay quadratic / `std::hash` | The cost criterion (≤ C++); the results are bit-identical (page parity) | With the C++ toolkit's removal |
| The interface instruments need OpenGL framebuffer objects (CI reports them skipped) | As `toolkit_parity` | As `toolkit_parity` |
| The clipboard paths (import of a copied file, a path, JSON text; Copy actions) are proven by review and L26, not by an instrument | The harness must not read or replace the user's clipboard | A clipboard seam in `vigil-ui::sys` if they ever change |
| After a take-over the C++ interface opens on Overview (its own navigation state) | A failure path; the menu stays open | The P7C completion (no take-over) |
| The C ABI is version 5 (`vigil_rs_ui_*`, `VigilRsUiHost`, `VigilRsUiState`, which join the layout digest) | Adding functions and structs is an ABI change (§11.5); ABI 4 unchanged | — |

## Introduced deliberately in Rust P7B (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **Two UI toolkits exist** — `src/ui` (C++) and `vigil-ui` (Rust; since P7C it draws the interface in `Vigil.dll`) | P7B proves the toolkit before anything depends on it (P7_PLAN §2.3). A toolkit change must be made on both sides — the gallery scenes fail otherwise | The P7C completion: the C++ toolkit is removed as the engine and services were |
| **`unsafe` in `vigil-ui/src/sys.rs`**: hand-written `extern "system"` bindings to Win32, WGL, OpenGL 1.x, GDI and winmm | The first Rust code that draws needs the platform; no dependency (P7B_PLAN D2). `unsafe` is denied in the rest of the crate, every block carries a `SAFETY:` note (`clippy::undocumented_unsafe_blocks`), GL entry points are `safe fn` only where they take values, never pointers | With the platform phases (P9/P10), which may consolidate the bindings |
| Four clippy lints allowed in `vigil-ui` (`approx_constant`, `excessive_precision`, `too_many_arguments`, `needless_range_loop`) | The port keeps the C++ literals (`3.14159265f`), parameter lists and index loops, as the engine port did with its expressions; rewriting them is what the proof forbids | When the C++ toolkit is gone (P7C), as cleanup with the pixel parity as the guard |
| ~~The registry-bound widgets (`settingRow`, `settingRowHeight`, `keyConflict`, `formatSettingValue`) and `copyToClipboard` stay C++~~ | — | **Ported in P7C** (`vigil-app/src/rows.rs`, `vigil-ui::sys`) |
| The gallery's numbers are bounded (±100 000) and polygons to 256 points, in both interpreters | A scene file must not be able to ask for unbounded work (ear clipping is cubic in the worst case) or casts out of `int` range, where C++ and Rust would differ | — |
| ~~"uncertain finding language" (`ui_logic`) is host-only~~ | — | **Mirrored in P7C** (`vigil-app/tests/ui_logic.rs`) |
| `toolkit_parity` needs OpenGL with framebuffer objects; hosted CI runners have only GDI's software OpenGL 1.1, so CI reports it skipped | The pixel proof runs on every developer build (CTest) and in every pass's gate; the fixtures, parser and `ui_logic` run in CI | If a runner with a GPU driver becomes available, make the UI smoke job (and the parity) required |

## Introduced deliberately in the Rust P7A completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| **The removal shipped without an L24 report** (the "no regression for one release" of the switch) | The user's decision (P7A_COMPLETION_PLAN §1.2): the switch shipped in 1.0-dev.23, the removal in a later release (§11.4 holds), but no live run of the switch was reported. The release that carries the removal runs **L25**, which carries L24's checks; a regression found there is fixed in Rust — there is no C++ implementation to fall back to | L25 |
| A Rust failure **restarts fresh services once per game start**, then stops them; a restart loses the identity state (resolved owners, counters) and the utilities' state (a scheduled `/who`, a party batch) | Without C++ services there is no take-over partner; a fresh service is what the engine does since the P5 completion. Players are observed again as the game sees them (at the latest after the next world change), so lookups are repeated | — |
| The **frozen reference holds digests** for most sessions (`tests/fixtures/services-reference`: one line per session, 100 + 50 sessions in full) | The full streams are 65 MB (13 MB compressed); a digest names the differing session, and `services_reference.py diff` the line for a session held in full. A difference in another session is diagnosed by regenerating it (its stream is written) — but its C++ lines are gone | — |
| `uuidVersion` and `normalizeUuid` stay C++ (the Players page shows the UUID version of a player the identity service has not seen) | Pure, 20 lines; checked against the frozen `parsers.txt` (`VigilServices --fixtures`) | With the UI (P7C) |
| The C ABI keeps the engine's unused shadow-role functions (`set_marks`, `load_history`) | Dropping them is an ABI change (§11.5) for no behavioral gain (as decided at the P5 completion); the services needed no ABI change at all (ABI 4) | At the next ABI version that is needed for another reason |

## Introduced deliberately in Rust P7A (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two implementations of the services run in the game again**, roles exchanged: the Rust services drive, the C++ services are the standby~~ | RUST_PLAN §11.4 | **Removed at the P7A completion** (with the fallback mode, the P6 shadow and `diagnostics.servicesShadow`/`cppServices`) |
| `identity::Service::instance()` is a **façade** with a *driver*: its changing calls go to the Rust service, its reads read a **view** (a copy of the Rust state, applied in the Rust tap after every section and checked against the section's digest) | The C++ UI reads the identity service in 12 places (`find` per visible player per frame); a copy keeps those reads local and exact, as the engine view does since P5 | Kept at the P7A completion (only the view remains); gone with the C++ UI (P7C) |
| **Found at the P7A completion — a defect of the switch release:** with the hidden standby switch off (`"diagnostics.servicesShadow": false`) the Party Queue Detector never ran (the mirrors answered `active()` from a C++ object nobody called) | The default (standby on) was never affected | **Fixed at the P7A completion**: the clients read the getters from the Rust state (`aw.state`, `qp.state`); regression test in `services_tests` |
| **The HTTPS transport is C++** (`net::get`, WinHTTP), injected as the Rust service's fetcher through ABI 4 | Decided at the switch (P7_PLAN §3.5): the switch changes only which implementation decides; every byte on the wire is still produced by the code L5/L23 ran live; a Rust WinHTTP port would add unsafe Win32 FFI without an offline oracle | With the platform layer (P10), or earlier if `vigil-ffi` gains Windows bindings for the launcher (P8) |
| The Rust identity service calls back into the host (settings, transport, log, tap, clock) from its worker thread — the first callbacks across the C ABI | The threaded service needs the host's registry and transport; every callback catches every exception; `config`, `clock` and `tap` run under the Rust lock and never call it back (lock order: Rust → façade → standby queue) | — |
| A take-over (since the P7A completion: a restart) **never waits** for the Rust worker: its handle is freed, the worker finishes a request in flight against the abandoned state (one more request and, for a skin owner, one more "identity" log line), and the hooks it may still call are kept (a few hundred bytes, until the process ends) | Joining could block the game thread for up to the 8 s transport timeout | — |
| ~~After a difference the C++ utility objects are no longer fed~~ | — | Gone with the C++ services |
| `ServicesAccess`: the façade's driver and view (and, for the harness, private façades and the activity log's digest) | The only door into the façade's state (as `EngineAccess` for the engine model) | With the view (P7C) |
| `Activity` and `LiveState` stay C++ | UI data written by the runtime; nothing decides on them (P6 A9); their Rust twins are compared with them on every generated session (`VigilServices --reference`) | With the UI (P7C) |
| The C ABI is version 4 (the identity handle and `VigilRsIdentityHost`, which joins the layout digest) | Adding functions and a struct is an ABI change (§11.5); ABI 3 unchanged | The services shadow handle is the utilities' driving handle since the switch (not removable); see the P7A completion's ABI row above |

## Found in Rust P6

| Item | Risk | Recommendation |
|---|---|---|
| ~~**`identity::parseBedBreak` can throw.**~~ MSVC's `std::regex` gives up with `regex_error` (`error_complexity`) on a chat line with about a thousand unmatched `bed #` candidates (≈ 19 KB; measured, P6_PLAN A10); nothing caught it before the JNI native | — | **Fixed in P7A** (P7_PLAN §3.8): `Service::onChatLine` (live and in replay) catches the parsers' `regex_error` and treats the line as no counter line — what the Rust matcher answers; tested and falsified. In Rust mode the Rust matcher (linear, cannot throw) decides anyway. `parseBedBreak` itself is unchanged: `tests/fixtures/services/parsers.txt` keeps the documented divergence |
| ~~**`QueuePartyDetector::poll` never ends on a run of ids ending at `INT_MAX`**~~ | — | **Gone with the C++ services** (P7A completion); the Rust port's range terminates |
| `utilities::Activity` reads the wall clock itself | Only timestamps shown to the user; no decision depends on them | The identity service is Rust (its own clock, the same `GetSystemTimePreciseAsFileTime`); `Activity` stays C++ until P7C |

## Introduced deliberately in Rust P6 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| ~~**Two implementations of the services run in the game**~~ (the P6 shadow) | — | **Removed at the P7A completion** |
| ~~`identity::Service` reads its settings once per locked section and has a tap~~ | — | Gone with the C++ services (the Rust service keeps both: its tap feeds the view) |
| ~~`friend struct ServicesAccess` in four utility classes~~ | — | Gone with the C++ services (the façade and `Activity` keep it) |
| **The HTTPS transport stays C++** (`net/http.cpp`, WinHTTP) | A shadow can never send a request (lookups would be doubled; Bordic keys are rate-limited), so a Rust transport could only be validated live after a switch | **Decided in P7A**: the C++ transport injected as the Rust service's fetcher (above) |
| The C ABI is version 3 (services added); the engine's shadow-role functions are still there | Adding functions is a change of the ABI (§11.5); nothing of ABI 2 changed (layout digest identical) | Drop the shadow-role functions at the next ABI version, as planned |
| Services digests exist twice (`src/shadow/services_digest.cpp`, `vigil-services/src/digest.rs`) | Since the P7A completion only the identity digests over the façade remain (the view check) and the activity log's (the harness) | With the view (P7C) |
| ~~The tap's events of the shadow are kept until the next pump~~ | — | Gone with the P6 shadow |

## Introduced deliberately in the Rust P5 completion (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The C++ engine's outputs are a **frozen reference** (`tests/fixtures/engine-reference`, ≈ 450 KB) instead of a live oracle | No C++ engine remains to run; the reference keeps every comparison that ran against it (corpus × 416, 1 000 generated scenarios with sinks, marks scripts, 1 008 host sessions, the retired tests' counts) | It must change only with an intended behavior change (its README); from then on it describes the Rust engine. A generator or corpus change invalidates it too — regenerate with the change and say so |
| `src/detection` keeps the engine **model** (state types, the view's target) and the **declaration** (checks' `registerSettings`, global parameters) | The UI (C++ until P7) reads both; the declaration is proven equal to the Rust one (`engine-schema.json`, the registry dump in the corpus reference) | Gone with the C++ UI (P7): the UI reads the Rust declaration and state directly |
| A Rust failure restarts a fresh Rust engine **once** per game start, then stops detection (records kept) | Without a C++ engine there is no failover partner; a fresh engine is what P5 did without a standby in agreement. One restart bounds a deterministic failure | If a restart is ever seen live, find the cause first; revisit the count only with evidence |
| A failed engine's queued log lines and journal lines of the call it failed in are lost | They belong to the engine that failed; the fresh engine starts a new session | If it is ever seen live, have the host drain the log queue of a poisoned handle (an ABI addition) |
| The ABI's shadow-role functions (`set_marks`, `load_history`) remain in ABI 2, unused by the host | Removing them changes ABI 2's meaning (RUST_PLAN §11.5) for no behavioral gain; they keep their tests | Drop them in the next ABI version (when the host or the UI moves to Rust) |
| `diagnostics.cppEngine` / `diagnostics.engineShadow` may stay in users' `config.json` | Unknown keys are kept and written back (format rule); they do nothing | — |

## Introduced deliberately in Rust P5 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The UI reads a **view** — a C++ `Engine` holding a copy of the Rust engine's state — instead of the engine itself | The UI is C++ until P7; RUST_PLAN §6.1's record mirror. Incremental (only what changed), exact by construction, checked after every call | Removed with the C++ UI (P7) |
| `detection::EngineAccess` is a friend of `Engine`, `Session`, `MatchTracker`, `Marks`, `ConfidenceModel` | The view and the failover must set private state; five one-line declarations instead of public setters the engine never needs | **Kept at the completion of P5**: the view still needs it (it writes the model's private state, and the stopped host gives the marks store its path); gone with the view (P7) |
| The marks the user edits are edited on the view's C++ marks store (`Marks`), then pushed to the Rust engine, which saves them | The UI calls the C++ `Marks` API directly (`page_players`, `page_records`); the Rust engine owns the file and every engine-side mark change. Same file bytes as before (V5) | **Decided at the completion of P5:** the store stays (UI-side) and also writes the file when no Rust engine is left (Stopped, Unavailable); gone with P7 |
| In Rust mode the C++ engine runs beside the Rust engine (the standby): two engines per frame again | One release of live comparison and an exact failover partner (RUST_PLAN §6.3 with the roles exchanged). Cost ≈ 20 µs per frame (report V10), budgeted at 2 ms | **Removed** (completion of P5) |
| The view's confidence models carry only their displayed state (value, last detection), not the decay clock and gate window | The view never evaluates them; nothing in the UI reads more (audited) | Gone with the view (P7) |
| After a failover without a standby in agreement, the C++ engine starts a new session | It has no state to continue from; a new session is what `/vigil reset` does. With the standby (the default) the session continues exactly | **Superseded** (completion of P5): a fresh Rust engine starts the new session |
| A Rust panic in the middle of a frame can leave that frame's journal lines incomplete (the Rust engine wrote some, the standby has no journal path) | The standby takes over with the complete state and log; only the journal of that one frame is affected | **Superseded** (completion of P5): see the restart entry above |
| A Rust engine running another configuration than the UI's is treated as a failure (the view cannot equal it) | The host pushes and verifies every configuration change; a mismatch can only come from a fault | Since the completion of P5 a fresh Rust engine (given the UI's configuration) takes over |
| `log::DivertScope` (thread-local diversion of one log channel) in `core/log` | The standby's "detections" lines must not be written twice, but must be written if it takes over in the middle of a call | **Removed** (completion of P5; `core/log` is byte-identical to 1.0-dev.17's) |

## Introduced deliberately in Rust P4 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two engines run in the game (the Rust engine in shadow mode beside the C++ engine) | RUST_PLAN §6.3: one release of live comparison before the switch. Cost measured offline (report V7); bounded live by a 2 ms/frame budget, a caught-panic stop and a hidden switch (`diagnostics.engineShadow`) | **Removed** with the C++ engine (completion of P5) |
| The C ABI header `src/shadow/vigil_rs.h` is written by hand (no `cbindgen`: no third-party crates) | Small, data-only boundary; checked at every start by a layout digest (sizes, alignments, every field offset) and an ABI version | If the ABI grows past a few structs, generate it (and admit the tool with a recorded reason) |
| Shadow digests exist twice (`src/shadow/digest.cpp`, `digest.rs`) and must list the same fields | Comparing the full text dump every frame is far too slow in a long session (megabytes); the twins are proven equal on every build (`engine_parity.py` `shadow` lines) | **Kept** at the completion of P5: the host checks the view against the Rust engine with them after every call; `engine_parity.py` still proves them twins. Gone with the view (P7) |
| The shadow stops comparing at the first difference of a run | After a difference the two engines no longer hold the same state; every later frame would repeat it. A run therefore reports at most one difference; the live criterion counts sessions | **Removed** with the shadow (completion of P5) |
| Rust's `std` adds imports to `Vigil.dll`: `bcryptprimitives.dll!ProcessPrng` (hash-map seeds), `api-ms-win-core-synch-l1-2-0.dll` (`WaitOnAddress`), `ntdll` (`NtWriteFile`, `RtlNtStatusToDosError`) and a few `kernel32` functions; the DLL grows by ≈ 0.8 MB; 112 bytes of static TLS, no TLS callbacks | What any Rust code in a DLL brings (RUST_PLAN §9, antivirus heuristics) | Recheck with common antivirus before P5; `ProcessPrng` disappears if the engine's one `std::HashMap` (the schema index) moves to a fixed hasher |
| `.cargo/config.toml` builds every Rust target with the static CRT (`+crt-static`) | The C++ side is `/MT`; one CRT in one DLL (RUST_PLAN §6.2). Every CRT fixture re-proves the engine under it | **Found in P5:** the file was never committed, so CI built against the dynamic CRT (P5_PLAN §1.3 A2). CMake now refuses `VIGIL_RUST_ENGINE` without it. **Committed** after P5 (`9deb582`) |
| A trace cannot carry non-finite numbers (written as 0) and does not record settings or marks changed mid-session | Pre-existing format limits; the shadow does not use traces (frames cross the ABI as `#[repr(C)]` mirrors, bit for bit), but a live difference is reproduced offline from a trace (LIVE_VALIDATION §6) | A trace format 2 with exact non-finite numbers and configuration/marks events, if a live difference ever needs it |

## Found in Rust P3B, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| **Importing a crafted profile can terminate the process.** `SnapshotStore::uniqueId` names a profile after its save time through `localtime_s`; for a time it cannot represent (`savedAt` ≥ 3.25 × 10¹⁶ ms, or `1e300`, which casts to `INT64_MIN`) the CRT's invalid-parameter handler fail-fasts (`0xC0000409`, probed in P3B). Inside the game that would close Lunar | A hostile file from another person (Records → Import, or the imports folder) crashes Vigil and the game. Never seen in practice; no Vigil writer produces such a time | Treat a save time outside `0 … 32 536 799 999 s` like a missing one (use the current time), as the Rust port does; one line in `stampOf`/`uniqueId`, with a records test |
| `Engine::setConfig` (C++) accepts a snapshot of a *compatible* schema; the Rust `set_config` checks only the number of values (a Rust `EngineConfig` carries no schema) | None today: every Rust snapshot is built against the engine's own schema | **Addressed in P4** at the boundary: the ABI takes configuration documents (all parameters required), the shadow checks at start that both engines declare the same schema document, and after every change that the snapshots are equal bit for bit. The Rust `set_config` itself is unchanged |
| 129 tracked files are stored with CRLF in the index since the P3A commit (most fixtures, several docs, some Rust sources) | None: every reader strips `\r`; `VigilFormats check` compares without `\r` | Commit `.gitattributes` with `* text=auto` and `tests/fixtures/** -text`, then `git add --renormalize .` in a commit of its own |
| `Marks::save` does not check that the temporary file was fully written (`out << …` unchecked) | A full disk could replace marks.json with a truncated file | Check the stream before renaming (the profile store already does) |

## Introduced deliberately in Rust P3B (accepted)

| Item | Why | When to revisit |
|---|---|---|
| The Rust side reproduces MSVC `std::sort` (`msvcsort`) | `Marks::all()` and the profile list order equal keys the way MSVC's introsort does above 32 elements | After P5, a stable sort may replace it as a deliberate, reviewed change |
| Wall clock and local time are injected (`clock`); the default local time is UTC | Rust `std` has no time zones and the workspace allows neither `unsafe` nor dependencies | **Settled in P5:** nothing crosses the ABI. The Rust engine's system clock is the C++ engine's (`GetSystemTimePreciseAsFileTime` both); the only local time the engine's files need is the log timestamp, which the host's `core/log` adds. Local time returns when the profile store (UI-side, C++) is ported |
| A registry stand-in in the Rust tests (`tests/common/registry.rs`) | Three engine-facing tests go through the C++ settings registry, which is host code | When `core/settings` is ported, replace the stand-in with the real registry |
| `tests/sim.h` hashes every frame a test feeds (`test_framework.h --counts`) | The test parity matrix proves each Rust test feeds the same frames as its C++ original | Kept: the C++ suites live on, driving the Rust engine through the host; remove with them (P7 or when the host is Rust) |

## Introduced deliberately in Rust P3A (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two engines (C++ drives the product; `vigil-detection` is proven identical) | The hybrid period (RUST_PLAN §6): P4 runs the Rust engine in shadow, P5 switches | **Done** (completion of P5, the release after the switch) |
| The Rust engine reproduces MSVC `std::unordered_map` iteration order (`hashorder`) | The order decides record order, evidence/detection ids, alert order and combat tie-breaks; reproducing it is what makes full-state parity possible | After P5, when no C++ engine remains, the order may be simplified (insertion order) as a deliberate, separately reviewed change |
| Expression-for-expression shapes (C++-style `max`/`min`/`clamp`, explicit `f32`/`f64` promotions, allowed clippy lints for manual range checks) | Port behavior first (RUST_PLAN §11.3) | Refactor after P5 |
| ~~Engine sinks not ported yet: history file, session journal, "detections" log channel, the UI-facing marks actions, profile capture~~ | Write-only or UI-side; none influences a decision (P3_PLAN §2) | **Resolved in P3B**: ported, and compared byte for byte with the C++ sinks on 1 000 generated scenarios and 300 marks scripts |

## Found in Rust P3A, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| `VigilParity`'s FNV offset is `1469598103934665603`, one digit short of the FNV-1a basis `14695981039346656037` | None on behavior: it is a digest, and both tools use the same constant. Worth knowing before comparing digests with another FNV implementation | Leave (changing it would change every recorded digest); document, as here |
| `VigilParity` prints `MatchTracker::matchCount()` (`uint64_t`) with `%d` | Prints the low 32 bits; harmless below 2³¹ matches. The Rust dump mirrors it | Use `%llu` together with a format number bump of the parity output |
| `summarize` keys an outcome's players by name: of two records with one name, the later one wins | Outcome files of sessions with name collisions show one of the two players | Key by record key, with a `vigil-outcome` format bump |

## Resolved in Rust P1 (engine configuration)

| Debt | Before | After |
|---|---|---|
| Checks read thresholds through `Setting*` into the global registry | 248 live pointers into `Settings::instance()`; the engine's behavior depended on process-wide state | Immutable `EngineConfig` snapshot handed over between frames; only `detection/config_binding.*` knows the registry (CI-enforced) |
| Traces could only be replayed with default settings | — | `VigilReplay --config`; configuration documents round-trip exactly |

## Found in Rust P1, left as they are (behavior-preserving pass)

| Item | Effect | Suggested fix |
|---|---|---|
| `Setting::reset()` snaps to the step, but registration stores the unsnapped default. Indicator weights are declared as `float` (`0.8f` = 0.80000001192…), so "Reset check" stores 0.8, and `isDefault()` (1e-9 tolerance) then reports those weights as modified | After "Reset check", the reset button can stay visible and weights show as changed; detection unaffected beyond a 1e-8 weight difference | Declare weights as exact doubles, or make `isDefault()` compare after snapping; a deliberate change with its own golden review |
| `Settings::load()` assigns a JSON boolean to any setting type without clamping, and `strtod` accepts `nan`/`inf` | A hand-edited `config.json` can put out-of-range or non-finite values in the registry (the engine then runs with them) | Type-check booleans and refuse non-finite numbers on load |

## Introduced deliberately in Rust P2 (accepted)

| Item | Why | When to revisit |
|---|---|---|
| Two implementations of every file format (C++ and `vigil-formats`) | The hybrid period (RUST_PLAN §6); both are held to one contract by shared fixtures and CI round trips | Delete the C++ readers one release after the Rust side owns each format |
| A hand-written JSON layer in Rust instead of `serde` | Byte-identical output needs the C++ number rule and byte strings; zero dependencies | When no C++ writer remains, consider `serde` for new formats |
| Rust refuses hexadecimal float literals that the C++ parser (`strtod`) accepts | No Vigil writer produces them; documented in `tests/fixtures/formats/divergences.txt` | Never, unless a format starts using them |
| `.gitattributes` (with `tests/traces/** -text`) is untracked in this checkout | It protects the golden trace's exact bytes; every reader and test also tolerates `\r` | Commit it, and add `tests/fixtures/** -text` so CRLF test inputs keep their bytes (still open in P3B; see the CRLF row above) |

## Resolved in 1.0-dev.9

| Debt | Before | After |
|---|---|---|
| One library for pure and service code | `vigil_core` held detection, WinHTTP and identity threads | `vigil_core` / `vigil_detection` / `vigil_services` / `vigil_ui`, enforced by the linker |
| Copy-pasted test harness | Two suites with their own `EXPECT`, globals and `main` | `tests/test_framework.h`; simulator shared in `tests/sim.h` |
| No recorded-input regression path | Real sessions could not become tests | Trace format, `VigilReplay`, golden trace in CI, in-game recording |
| JSON lost precision (`%.6g`) | Values written and read back changed | Shortest exact representation |
| Settings dropped unknown keys | A downgrade or side-by-side version lost settings | Unknown keys kept and written back; `writtenBy` recorded |
| Marks overwritten regardless of format | An older build could destroy newer data | Format-guarded, read-only when newer or unreadable |
| Stale embedded runtime undetectable | NMake mtime trap could ship an old DLL silently | Build ID + self-check + hash comparison in CI |
| Release job with a write token on every run | — | Read-only by default; write only when publishing |
| Expectations implicit in prose | "the limit with 1.40x movement is …" | `EvidenceValue::Role` + derived `Envelope` |

## Resolved in 2.0

| Debt | Before | After |
|---|---|---|
| God function | `PumpMinecraftClientLogic`, 760 lines | `game::Runtime::pump`, an explicit pipeline of small steps |
| Monolithic bootstrap | `dllmain.cpp`, 4.1k lines | `platform/dllmain.cpp` + `platform/hooks.cpp` |
| Single-function anticheat | `RunAnticheatChecks`, 1.0k lines | Framework + one file per check |
| Settings via Java static fields polled over JNI | ~30 `GetStaticFieldID` reads per pump | Typed native registry, debounced atomic saves |
| Lost Java sources | 5 classes only as bytecode | 3 retained classes recovered to `java/src`, reproducible build |
| Network stack built on every CI run | libcurl | WinHTTP for the identity tools only |
| Stringly-typed state | `g_redState == "Ingame"` | `detection::GameContext` enum |
| Untestable logic | No tests | Suites + preview harness |

## Remaining debt (known, accepted)

| Item | Why it remains | Suggested next step |
|---|---|---|
| UI reads `PlayerRecord`s straight from the engine | Simple and fast in one process | **Done in P5:** the UI reads the view of the Rust engine (incremental, exact, checked every call) |
| `game/minecraft_util.cpp` still holds Bed Wars team-name helpers and unused legacy string utilities | Team-color resolution is tangled with them and proven in game | Extract a `TeamResolver`; delete the rest after live validation |
| `game/world_render.cpp` keeps the legacy JNI cache structure | Proven RenderGlobal hook path | Shrink after live validation |
| Immediate-mode layout uses hand-tuned constants per page | Speed of delivery | Row/column helpers if pages keep growing |
| Focus order follows drawing order | Matches reading order on every page today | Explicit tab groups if a page ever draws out of reading order |
| Fonts embedded as four static faces (~1.6 MB) | GDI renders static faces reliably | Subset to Latin (~70 % smaller) |
| Scroll state map in `widgets.cpp` grows with unique ids | Bounded in practice | Collect entries unused for N frames |
| UI smoke renders are informational in CI | Hosted runners have software OpenGL 1.1 only | Promote to required after a stable streak |
| No code signing | No certificate | Sign releases when one is available; SHA256SUMS meanwhile |

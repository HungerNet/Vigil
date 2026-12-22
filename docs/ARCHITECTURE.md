# Vigil architecture

For developers working on Vigil. How the pieces fit, where data flows, which thread owns what,
what is persisted, and which boundaries must not be crossed. Testing is in
[VALIDATION.md](VALIDATION.md); releases in [RELEASE_PROCESS.md](RELEASE_PROCESS.md); the
long-term Rust plan in [../RUST_PLAN.md](../RUST_PLAN.md).

## 1. Shape

```
                 Vigil.exe (launcher)                         Lunar Client (javaw.exe)
            ┌──────────────────────────┐            ┌────────────────────────────────────────┐
            │ self-check · extract     │  LoadLibrary│ Vigil-<ver>.dll                        │
            │ runtime · find game ·    │────────────▶│  platform/  dllmain · hooks · guard   │
            │ version handshake        │  events +  │  game/      JNI adapter               │
            └──────────────────────────┘  shared mem│  shadow/    engine host; the Rust     │
                                                     │             engine, services and UI   │
                                                     │  detection/ configuration, traces     │
                                                     │  identity/ utilities/ net/ core/      │
                                                     └────────────────────────────────────────┘
```

| Layer | Library (CMake) | Depends on | May use | Must never use |
|---|---|---|---|---|
| `core/` | `vigil_core` | std, shell32 (paths) | JSON, logging, settings registry | JNI, OpenGL, game types |
| `detection/` (since the P7D completion: the configuration and its documents, the registry binding, the frame types, traces) | `vigil_detection` | `vigil_core` | std only | Windows, JNI, OpenGL, WinHTTP, UI |
| `identity/`, `utilities/`, `net/` (the services' C++ side: the identity façade and its view, settings, the activity log, the HTTPS transport) | `vigil_services` | `vigil_core`, WinHTTP | — | JNI, OpenGL, threads of its own |
| `shadow/` (engine host, Rust wrapper, the query records) | `vigil_shadow` | `vigil_detection`, `vigil_runtime.lib` (Rust, C ABI) | the C ABI in `vigil_rs.h`; `core/log` for the Rust engine's "detections" lines | JNI, OpenGL, UI, the registry; any file (the Rust engine writes its own) |
| `shadow/` (the services: the driver, the utility clients, the identity views and their digests, the services' ABI wrappers) | `vigil_services_driver` | `vigil_services`, `vigil_shadow` | `ServicesAccess` (the façade's view; the activity log's digest for the harness); the transport, settings and log **the host injects** | JNI, OpenGL, UI, the registry; files; a transport of its own |
| `shadow/` (the interface: the driver, the Rust UI's host bridge and its `ui::Host` contract, the interface's settings declarations) | `vigil_ui_driver` | `vigil_shadow`, `vigil_services_driver` | the settings registry, the identity façade, the activity log **through the host bridge's queries and actions** | JNI; GL state of its own (the Rust UI owns its GL objects); C++ drawing |
| `game/` (the runtime's decisions on the query answers: `alerts`, `chat_language`, `highlight.h`) | `vigil_runtime` | `vigil_core` (and the query records' header) | std only | JNI, Windows, OpenGL, the engine host |
| `game/`, `platform/` (DLL) | `Vigil` (shared) | `vigil_runtime`, `vigil_shadow`, `vigil_services_driver`, `vigil_ui_driver` | JNI, Win32 hooks | — |
| launcher (Rust, since P8: `rust/crates/vigil-launcher`) | `VigilApp` → `Vigil.exe` (cargo, profile `launcher`, with `vigil_launcher_res`: `launcher.rc` + the embedded `Vigil.dll`) | `vigil-ui` (no embedded fonts), `vigil-formats` | Win32, COM, version.dll | JNI; anything of the game process; `unsafe` outside `src/sys.rs` |

The library split is enforced by the linker: `vigil_detection` links only `vigil_core`, so any
accidental dependency on Windows, the UI or the network fails the build. There is no C++ drawing code
left: the C++ interface was removed in P7C-1, and the rest of the C++ toolkit (`src/ui`, `vigil_toolkit`)
with the C++ launcher at the **P8 completion** — `Vigil.exe` is the Rust launcher and the preview has its
own GL helpers (`tools/preview/preview_gl.*`). Everything that runs the engine — the DLL, the
preview, the host suites, `VigilParity`, `VigilFormats`, `VigilShadow` — links `vigil_shadow` and runs
the Rust engine through the engine host, as the product does. Since the **P7D completion** there is no
C++ engine model, view or C++ declaration left: the Rust engine's state crosses the C ABI only as the
runtime's query records, the interface's reads (inside Rust) and the tools' readouts (dump, digests,
`vigil_rs_engine_parity`).

**Rust (`rust/`, RUST_PLAN P2–P5).** A Cargo workspace beside the C++ tree. Its engine is linked into
`Vigil.dll` (`vigil-ffi`, linked through `vigil-runtime` → `vigil_runtime.lib` since P9; C ABI `src/shadow/vigil_rs.h`) and is **Vigil's detection
engine** (§2): the interface and (since P7D) the runtime read it directly, and it writes the user's files. The C++ engine
drove until P4, ran beside the Rust engine as the standby and fallback for the P5 release, and was
**removed** when P5 completed (P5_COMPLETION_PLAN.md); what it produced on the offline instruments
is kept as a frozen reference (`tests/fixtures/engine-reference`). `vigil-formats` reads and writes
every persisted format and the trace/outcome pair byte-for-byte like `core/json` and the C++ readers
(VALIDATION.md §8); the C++ tool `VigilFormats` is its twin and generates the shared fixtures in
`tests/fixtures/formats`. `vigil-detection` is the engine (P3A), ported expression for expression
from the C++ engine and proven byte-identical to it on the scenario corpus under every
configuration and on generated scenarios, and (P3B) the user's marks, profile capture and the
profile store, the cross-session history, the session journal and the "detections" log channel,
which write the C++ bytes (VALIDATION.md §9). `VigilParity` (through the host) and `vigil-parity`
(the engine alone) are twins, and both equal the C++ engine's reference. Every C++ engine test has a
Rust counterpart of the same name that counts the same expectations and feeds the engine the same
frames (VALIDATION.md §10); the C++ suites now drive the Rust engine through the host. A file's
meaning is still defined by the C++ reader where one exists (the formats are shared and proven both
ways).

**The services in Rust (P6, P7A).** `vigil-services` holds the utilities and identity tools ported
expression for expression (the two `std::regex` patterns as matchers that follow MSVC's backtracking
order), the identity service's state machine and a threaded service with an injectable fetcher and
clock, and the services' settings declaration. In P6 it ran beside the C++ services in shadow mode;
at the services switch (P7A, 1.0-dev.23) it began to drive with the C++ services as the standby; **at
the P7A completion the C++ services were removed** (P7A_COMPLETION_PLAN.md) — what they produced on
the generated sessions is kept as a frozen reference (`tests/fixtures/services-reference`). The Rust
services are Vigil's only utilities and identity tools (`shadow::ServicesDriver`,
`shadow/services_driver.h`):

* **Utilities.** `UtilitiesRuntime` calls **clients** with the old objects' methods
  (`shadow/services_script.h`); each call is written as its services-script event and answered by the
  Rust services (`vigil_rs_services_run`, one ABI call); the client returns the values of the result
  line. The getters the runtime reads (`active()`, `maxPartySize()`, …) are script queries
  (`aw.state`, `qp.state`) of the Rust state.
* **Identity.** The threaded Rust service runs behind its own handle (ABI 4, `shadow/rust_identity.h`)
  with the host's callbacks: the settings (`identity::currentConfig()`), the **transport** (the C++
  `net::get`), the "identity" log, and a **tap** that receives every section it runs — its
  services-script event with what it read, its result, and the **view** of what it touched.
  `identity::Service::instance()` is a **façade**: its changing calls go to the Rust service; its
  reads (`find`, `nicked`, `stats`, what the UI shows) read a copy of the Rust state, applied in the
  tap and checked against the section's digest.
* **Failure.** A Rust failure (a caught panic or refusal in a call, a panic on the Rust worker, a view
  that does not match, a result a client cannot read) **restarts fresh Rust services once per game
  start** (the old identity handle freed without waiting; the façade shows the fresh service); a
  second failure stops them for that game start (idle answers, no requests). Unavailable at start:
  the same idle answers.

`Activity` and `LiveState` (UI data the runtime writes) stay C++; since P7C the Rust interface reads
them through the host bridge (below). The offline harness compares `Activity` with its Rust twin on
every generated session.

**The UI toolkit in Rust (P7B).** `vigil-ui` is the toolkit of `src/ui` — the OpenGL 1.x renderer
(`gfx`), GDI typography with the embedded Inter faces (`font`), themes, the 78 icons and the mark,
motion, the synthesized sounds, and the widgets with keyboard focus and numeric entry — ported
expression for expression, so it issues the C++ toolkit's GL calls with the same values and draws the
same pixels (VALIDATION.md §14). Its Win32, WGL, OpenGL, GDI, winmm, clipboard and CRT bindings are one
module (`sys.rs`), the only place `unsafe` is allowed. Its harness is `vigil-preview`, which interprets
the gallery's scene language (`vigil-ui/src/gallery.rs`); the C++ interpreter was removed in P7C-1 and
its captures are the frozen reference (`tests/fixtures/ui-reference/gallery.json`). In `Vigil.dll` it
is built without its embedded fonts (feature `embedded-fonts` off): the host hands it the module's font
resources. The C++ toolkit's `widgets` and `sound` went with the C++ interface (P7C-1), its drawing
core with the C++ launcher (the P8 completion); its UI fixtures are frozen (`tests/fixtures/ui`).

**The launcher in Rust (P8).** `vigil-launcher` is `Vigil.exe`: the C++ launcher's work (`flow.rs`: the
four steps — prepare, find the game, start inside it, come online — over an `Env`; extraction with its
hash and version checks and cleanup; the window search and score; `CreateRemoteThread(LoadLibraryW)`;
the handshake's wait), its half of the version handshake (`guard.rs`: the runtime info block, the
module-list fallback, the failure channel, `compareRuntime`), the pinned-taskbar label (`taskbar.rs`),
`launcher.log` (`logfile.rs`), the 2.0 migration (`paths.rs`), `--self-check`/`--version`
(`selfcheck.rs`) and the frame (`view.rs`, on `vigil-ui`), ported expression for expression; its Win32,
COM and version bindings are one module (`sys.rs`). Kernel object names, shared blocks, file names,
messages and log lines are the C++ launcher's, so a Rust launcher and a C++ runtime (or the reverse)
understand each other. The worker runs behind `catch_unwind` (`flow::run_guarded`): a panic ends the
start with "Vigil could not start" — "Vigil hit an internal error. The log explains why." instead of a
window that waits forever (the C++ launcher had no such boundary: an exception on its worker ended the
process); the window loop runs behind its own (`flow::run_window_guarded`: logged, exit code 1). Its
fonts are the module's RCDATA 201–204, as in `Vigil.dll`. Paths stay UTF-16 end to end (the C++
launcher narrowed some to the ANSI code page). The C++ launcher was removed at the **P8 completion**
(after L13 passed on 1.0-dev.31); its behaviour and frames are the frozen references the Rust launcher
is checked against (VALIDATION.md §16).

**The interface in Rust (P7C).** `vigil-app` is the interface the C++ `src/ui` was — every page, the
HUD, onboarding, the shell, records, search and the suspicion language — ported expression for
expression onto `vigil-ui` and proven to draw the C++ interface's pixels and do the same things
(VALIDATION.md §15). **It is Vigil's only interface** behind ABI 5/6 (`vigil_rs_ui_*`,
`shadow/rust_ui.h`), owned by `shadow::UiDriver` (`shadow/ui_driver.h`). The C++ interface was the
hidden fallback and take-over partner for the switch release (1.0-dev.25–28) and was **removed in
P7C-1** (P7C_COMPLETION_PLAN.md); what it drew and did is the frozen reference
(`tests/fixtures/ui-reference`):

* **Data.** The Rust interface reads the **Rust engine directly**: the frame is given the engine's
  handle (`vigil_rs_ui_render`), never a C++ copy of it (the view, removed at the P7D completion). Its marks edits are queued and applied to the engine
  after the frame (so the frame reads one consistent state; a panic there poisons the engine, which
  the host restarts). Without a running engine it keeps its own marks store. Saved profiles are its
  own `SnapshotStore` (`vigil-formats`/`vigil-detection`). What stays C++ it reads through the **host
  bridge** — queries and actions with `wire` records (`vigil-app/src/host.rs`, `shadow/rust_ui.cpp`):
  the settings registry (declarations, values, revisions; writes go through `Setting::set`, so
  clamping and snapping are C++'s), the identity façade, the activity log and live state, the
  runtime status, faces, the version, the log tail, report/open-folder/new-session/trace actions. A
  frame asks each question once (`FrameCache`; an action clears it).
* **Settings.** The interface's settings (appearance, accessibility, sounds, alerts, keybinds, the
  introduction, the theme editor, then the utilities' and identity tools') are declared by
  `shadow::registerInterfaceSettings()` (`shadow/ui_settings.cpp`) — the C++ App's declarations,
  moved unchanged and checked against the frozen declaration reference.
* **Highlight colors.** The runtime's world highlight (nametag outline, marker ring, verdict) takes its
  colors from the Rust theme (ABI 6 `vigil_rs_theme_highlight`, `UiDriver::highlightColors`): no
  handle, so it outlives a stopped interface. The interface applies the settings in idle frames too,
  so a theme change reaches the highlight with the menu closed.
* **Failure (P7C-1).** A caught panic or refusal in any interface call (frame, input, command, state):
  the driver frees the handle and creates a **fresh interface at once** (records folder, preview mode;
  command 17, *resume*, so alerts and the briefing the failed one announced are not announced again);
  a menu that was open reopens on Overview; the failing input is not replayed; the GL state of the
  failed frame is restored by its guard (`Renderer::abort_frame`). At most once per game start: a
  second failure — or a fresh interface that cannot start — **stops** it (no menu, no HUD; open
  requests are answered in chat; the menu's host screen is released). An interface that cannot start
  at all is *unavailable* (the same). Detection, the files, chat alerts, the chat briefing, alert sounds
  and the world highlight never depend on the interface. Diagnostics *Interface*: "Rust",
  "Rust · restarted" (with the reason), its frames and frame time; the log names every transition.
* **Thread.** Every call after `start` is on the client thread; the first call names it, and a call
  from another thread is logged once and counted (`otherThreadCalls`).

**The runtime reads the Rust engine (RUST_PLAN P7D).** The runtime's own surfaces — chat alerts, the
chat briefing, the world highlight and its hook trigger, `/vigil <player>`, the "records:" log line —
read three ABI 7 queries through the host (`EngineHost::queryState`, `queryAlerts(after)`,
`queryPlayers`; records decoded by `shadow/engine_queries.*`): the state (alert sequence, match count
and start, in match, last frame time, the marks file's load state), the alerts after a sequence (with
the check's name and the player's marks now) and the session's players in session order (with their
marks and the first reason). The state and the players are cached until the next host call or
interface frame (`noteExternalChange`: the frame may have applied marks edits). The decisions on them
are pure functions in the library `vigil_runtime` (`game/chat_language.*`, `game/alerts.*`,
`game/highlight.h` — no JNI), the suspicion language's C++ half moved from the C++ interface; key names
are `core/key_names.*` (shared with the launcher). The engine settings are declared from the **Rust
declaration** (`vigil_rs_schema_document`, parsed by `detection::schemaFromJson`; each warning
predicate is `vigil_rs_schema_warns`), and the host owns the configuration (`EngineHost::setConfig`).

**What remains in `src/detection` (since the P7D completion).** `config.*` (the `ConfigSchema` the
Rust declaration is parsed into, the `EngineConfig` snapshot, their JSON documents), `config_binding.*`
(the declaration's registration in the settings registry, `configFromSettings`, `ConfigCache`,
`SettingsSync`), `types.h` (the `WorldFrame` the sampler fills) and `trace.*` (the trace recorder and
reader). None of it computes a detection; it moves to Rust with the runtime and the registry (P9).
The C++ engine model — `Engine`, `Session`, `PlayerRecord`, `MatchTracker`, the checks' C++
declaration, the marks store, saved profiles, outcomes — was removed with the view
(docs/RUST_P7D_COMPLETION_REPORT.md).

## 2. Data flow (one client tick)

```
 Minecraft client thread (scheduled VigilClientPump, ~20 Hz)
   Runtime::pump
     settingsSync.sync ────────── registry changed? → host.setConfig(EngineConfig snapshot)
     context.poll ─────────────── scoreboard → GameContext
     chat.poll ────────────────── chat lines → utilities, identity, next frame
     sampler.sample ───────────── WorldFrame { tick, time, context, chat, players[PlayerFrame] }
        │                          (+ optional TraceWriter: the same frame to traces/*.vtrace)
        ▼
     host.frame(WorldFrame) ───── shadow/host.cpp
        inputs ──────── the configuration, if it changed → the Rust engine (its digest checked)
        Rust engine ─── vigil_rs_engine_frame (C ABI), the pipeline:
        match tracker ─ phase & scene (Lobby · Queue · Match · Post-game · Replay)
        tracks ──────── per entity history (positions, swings, air segments, data quality)
        classify ────── Player / NPC / Duplicate (roster.h)
        records ─────── PlayerRecord per person (session.h): relevance, presence, carry-over
        exemptions ──── per-tick situations (knockback, liquids, stalls …) + user exemptions
        checks ──────── evidence (with behavioral envelope) → ConfidenceModel → Detection/Alert
        combat ──────── attributed hits → onCombat / onHitTaken
        log ─────────── the Rust engine's queued "detections" lines → core/log
        check ───────── the configuration the Rust engine runs = the one it was given
        queries ─────── vigil_rs_engine_query: state, players, new alerts (cached per call)
        failure ─────── a fresh Rust engine with a new session (once per game start); a second
                        failure stops detection until the game restarts
     utilities.update ─ Auto Who, party detectors, Fast Buy: each call answered by the Rust services
                        through the clients (P7A)
     services ──────── the Rust services' health: a worker panic or a view that does not match
                        restarts them (once per game start), a second failure stops them
     dispatchAlerts ── queryAlerts(after) → chat line (vigil_runtime), Minecraft sound
     announceMatch ─── queryState → BriefingClock; queryPlayers → the chat briefing line
     handleMenu ────── opens/closes the host screen (an interface that stopped: a chat notice)
 Render thread (SwapBuffers hook)
   UiDriver::render ── the Rust interface: menu (pages) or HUD (notifications, briefing, notices);
                       a failure: a fresh interface (once per game start), then none
   onRenderEntities ── the world highlight: queryPlayers → highlightStyle (vigil_runtime); colors
                       from the Rust theme (vigil_rs_theme_highlight)
```

**The engine host (RUST_PLAN P5, P7D).** `shadow::EngineHost` (src/shadow/host.*) owns the Rust
engine. The runtime reads it through the host's queries (since the P7D switch); an engine that is not
running answers no players and no alerts. The Rust interface reads the Rust engine itself (§1). Edits
reach the engine only as inputs: the settings through the registry snapshot (as since P1), the marks
as the interface's edits, applied by the interface's own code on the engine after its frame
(`vigil_app::state::apply_edits`; the offline tools through `vigil_rs_engine_edit_marks`, ABI 8) — the
Rust engine saves them. Until the P7D completion the host also kept a C++ copy of the engine's state
(the view), checked after every call, as the runtime's reference and hidden fallback; it was removed
with the C++ engine model after L28. The Rust engine is the only
writer of the marks, history and journal; its "detections" lines go through the host to
`core/log`. The host is in one of four states (P5_COMPLETION_PLAN.md §3.2):

| State | When | Detection | The user's marks |
|---|---|---|---|
| Running | The Rust engine started | Rust | Saved by the Rust engine |
| Restarted | It failed (a caught panic, a refusal, another configuration than it was given) and a fresh one took over with a new session — at most once per game start; the interface and the alert sequence follow it (`engineGeneration`, given to every interface frame) | Rust | Saved by the fresh Rust engine, which loads the file |
| Stopped | A second failure, or the restart failed | None until the game restarts | Saved by the interface's standby store (`vigil-app`, a Rust marks store on the file), which loads the file |
| Unavailable | The Rust engine could not start | None until the game restarts | The interface's standby store loads and saves the file |

Before P5 completed, the host also ran the C++ engine — beside the Rust engine as the standby
(compared after every frame, the failover partner), or as the driver in the hidden fallback mode
with the Rust engine in P4's shadow mode (`shadow::Shadow`). Both were removed with the C++ engine.

`WorldFrame` is the **only input** to detection besides its configuration. Everything Vigil
concludes is a function of the frame sequence and one `EngineConfig` snapshot, which is what made
traces, golden tests and the Rust port checkable (§6).

**Configuration (RUST_PLAN P1).** The engine declares its 248 parameters in a `ConfigSchema` — in
C++ (`detection/config.h`, the checks' `registerSettings`) for the registry, and identically in Rust
(proven by `tests/fixtures/engine-schema.json`) — and reads them only from an immutable `EngineConfig`
snapshot. The settings
registry never reaches the engine directly: `detection/config_binding.*` registers the parameters
in the registry (labels, ranges, warnings, presets — what the UI shows) and, at the top of every
pump, hands the engine a new snapshot if anything changed. The interface reads the registry itself
(it builds the configuration from the bridge's values, rebuilt when the registry's revision changes),
so a toggle shows its new state on the frame it is clicked; the engine applies it from the next pump. Since the UI and the pump run on the same client thread, no setting can
change in the middle of `Engine::onFrame`.

## 3. Threads

| Thread | Owns | Notes |
|---|---|---|
| Bootstrap (DLL main thread) | JVM attach, class lookup, hook installation, pump scheduling every 50 ms | Exits only with the process |
| Minecraft client thread | `Runtime::pump`, the engine, sampler, utilities, chat, menu screen | Every JNI call happens here |
| Render thread (Lunar: the same thread) | `UiDriver::render` → the Rust interface (`vigil_rs_ui_render`); HUD, fonts, GL objects | The Rust interface reads the Rust engine between pumps (same thread) and mutates only marks (applied after its frame), settings (through the registry) and records. The driver is started on the injection thread before the first frame; its first call names the client thread, and a call from any other thread is logged once and counted |
| Window procedure | input routing into `UiDriver::onKey/onMouse…` | Queues; never touches GL or JNI |
| Identity worker | HTTPS lookups (Mojang, Bordic) | **The Rust worker** (spawned by the Rust service, requests through the host's transport callback); each section it runs, under the Rust lock, hands the tap its view (applied to the façade under the façade's lock). Lock order: Rust → façade; nothing holding the façade's lock calls Rust; a restart holds the driver's lock while freeing the old handle (which waits for a section in progress, then calls no tap) but never the façade's. Since the P7A completion there is no C++ worker |

## 4. Persistence (`%LOCALAPPDATA%\Vigil`)

| Path | Owner | Format | Version rules |
|---|---|---|---|
| `config.json` | `Settings` | `{format:1, writtenBy, settings{}}` | Unknown keys are kept and written back |
| `history/players.json` | The Rust engine's session | cross-session player history | — |
| `history/marks.json` | The Rust engine's marks (the Rust interface edits the engine after its frame); without a running engine, the interface's own store | format 2 (watch, confirmed, exempt, notes) | Format 1 loads; newer formats open read-only |
| `profiles/*.json` | The Rust interface's records service (`SnapshotStore`) | `vigil-profile` format 1 | Checks referenced by id; newer formats refused with a message |
| `exports/`, `imports/` | The Rust interface's records service | profile files in/out | Imports are re-serialized, never copied verbatim |
| `sessions/*.jsonl` | The Rust engine's session journal | evidence/detection lines | Optional (Settings → Data) |
| `traces/*.vtrace` | `TraceWriter` | `vigil-trace` format 1 | Off by default; capped 15 min / 64 MB |
| `diagnostics/*.txt` | Status → Diagnostics | plain text | No player names |
| `shadow/difference-*.txt` | No longer written (P4/P5 difference reports of the two-engine releases; old files are left alone) | plain text | Contain player names |
| `shadow/services-difference-*.txt` | No longer written (the services' difference reports of the two-implementation releases, P6–P7A; old files are left alone) | plain text | Contain chat lines and names; the Bordic key is masked |
| `logs/<channel>.log` | `log` | text, 4 MB rotation | — |
| `runtime/Vigil-<ver>.dll` | launcher | the extracted runtime | SHA-256 + version verified before use |

## 5. Key modules

| Module | Responsibility |
|---|---|
| `detection/config.*` | `ConfigSchema` (the engine's parameter declaration, parsed from the Rust engine's), `EngineConfig` (the snapshot it runs on), their JSON documents |
| `detection/config_binding.*` | The only detection code that knows the settings registry: registration, snapshots, sync |
| `detection/types.h` | `WorldFrame`, `PlayerFrame`: what the sampler fills and the C ABI marshals |
| `detection/trace.*` | Diagnostic traces (the recorder and the reader) |
| `core/clock.*` | The epoch clock the trace header reads |
| `shadow/host.*` | The engine host: the Rust engine, its configuration (owned, pushed and checked after every call), files and log lines, the Rust declaration, the runtime's queries, restart and stop |
| `shadow/engine_queries.*` | The runtime's query answers (ABI 7 records): `RuntimeState`, `RuntimeAlert`, `RuntimePlayer`, bounded decoders, comparison |
| `game/chat_language.*`, `game/alerts.*`, `game/highlight.h` | `vigil_runtime`: the chat alert lines, the briefing and its clock, the highlight style and hook trigger, `/vigil` lookups — pure functions of the query answers |
| `shadow/rust_engine.*` | One Rust engine behind the C ABI: start checks, frame marshalling, documents, digests, queries, marks edits, parity readouts, dump, log queue |
| `shadow/vigil_rs.h` | The component C ABI in `vigil_runtime.lib` (twin of `vigil-ffi/src/abi.rs`; layout checked at start; ABI 3 adds the services, ABI 4 the identity service's handle, ABI 5 the interface, ABI 6 the highlight colors, ABI 7 the runtime's queries and the declaration, ABI 8 removes the view and adds the marks edits and the parity readouts) |
| `shadow/vigil_tape.h` | P9 Stage 1: the JNI proxy and the runtime tape in `vigil_runtime.lib` (twin of `vigil-jni/src/sys/exports.rs`; `vigil_rs_jni_*`, `vigil_rs_tape_*`). Checked by `tests/jni` (V1 layout against `jni.h`, V2 forwarding) |
| `shadow/vigil_runtime_abi.h`, `shadow/rust_log.cpp` | P9 Stage 1: the runtime's own C ABI 9 (twin of `vigil-runtime/src/sys/exports.rs`; `vigil_rs_log_*`, `vigil_rs_data_directory`), and the Rust log installed as `core/log`'s sink in `Vigil.dll` (one log writer, P9_PLAN.md D10). Checked by `tests/runtime/runtime_log.cpp`. The runtime's entries (`sys/entries.rs`) too: `vigil_rs_runtime_start` does everything before the claim (`start.rs`), `vigil_rs_runtime_swap` the present hook's pump and frame |
| `shadow/clock_taps.h`, `game/win_taps.h`, `core/file_events.h`, `shadow/file_taps.cpp`, `core/diagnostics.h` | P9 Stage 1: the C++ runtime's boundary on the runtime tape (P9_PLAN.md §4.2): its clock reads, its window and platform calls, and the files it writes (reported by `vigil_core` and `vigil_detection`, recorded by `Vigil.dll`); the hidden `diagnostics.*` switches read at DLL load. With no recording running, each is the plain call. Checked by `host_tests` |
| `shadow/ui_driver.*` | The interface (P7C-1): the Rust interface and its failure handling (running, restarted, stopped, unavailable), the thread rule, the highlight colors; the App-shaped calls the runtime and the preview make; Diagnostics *Interface* |
| `shadow/rust_ui.*` | The Rust interface behind ABI 5/6: the host bridge's answers (settings, identity, activity, status, faces, log) and actions, each catching every exception; the font resources; the probes the harness compares; reference mode (fixed version and log times) for the instruments |
| `shadow/ui_host.h` | `ui::Host` and its status structs: what the runtime (and the preview) give the interface |
| `shadow/ui_settings.*` | `registerInterfaceSettings()`: the interface's, the utilities' and the identity tools' settings declarations (moved from the C++ App) |
| `shadow/services_driver.*` | The Rust services (P7A): utilities per call, the identity façade's changing calls; the view applied and checked in the Rust tap; restart once, then stop; status |
| `shadow/rust_identity.*` | The Rust identity service behind ABI 4: the host's callbacks (settings, transport, log, tap, clock), each catching every exception; free without waiting (a restart) |
| `shadow/services_script.*` | The services script, C++ side: the utility clients (each call an event answered by Rust), reading the Rust service's views, key masking (twin of `vigil-services/src/script.rs`, `view.rs`) |
| `shadow/services_digest.cpp`, `services_access.h` | The view's digests (twin of `vigil-services/src/digest.rs`), the activity log's digest, and the only door into the façade's state |
| `shadow/rust_services.*` | The Rust services behind the C ABI (library checks shared with `RustEngine`) |
| `identity/identity.*` | The identity façade (a view of the Rust service, whose changing calls go to the driver), its settings, and two UI helpers (`uuidVersion`, `normalizeUuid`) |
| `utilities/utilities.*` | The utilities' settings, the activity log and the live state (UI data), the result types the clients return |
| `assets/resources.h` | Resource ids shared by the `.rc` scripts and their readers: the fonts (`Vigil.dll`, `Vigil.exe`), the icon, the embedded runtime (twin: `vigil-launcher/src/lib.rs` `res`) |
| `game/chat_language.*` | The suspicion language of the runtime's chat lines (tiers, glyphs, marks, the match briefing), moved from the C++ interface |
| `core/key_names.*` | Virtual-key names for the chat notices and the launcher |
| `tools/preview/preview.cpp` | `VigilPreview`: the simulated arena under the engine host and the Rust interface through the driver; reference mode, scripts, probes, dumps, fault injection (restart, stop, unavailable), the settings declarations (VALIDATION.md §15) |
| `rust/crates/vigil-app` | The Rust interface (P7C): pages, HUD, onboarding, shell, records, search, suspicion; the host bridge (`host.rs`, `wire.rs`), the settings cache, the marks edits |
| `tests/fixtures/ui/` | The UI fixtures the Rust toolkit is checked against (CRT math, themes, motion, highlight colors, sounds), frozen from the C++ toolkit (its generator, `VigilUiFixtures`, left at the P8 completion) |
| `tests/fixtures/ui-reference/` | The C++ interface's frozen references (pages, workflows, gallery, settings declarations), recorded from 1.0-dev.28 |
| `game/sampler.*` | JNI reads into `PlayerFrame`, binding report |
| `game/runtime.*` | Orchestration, commands, alerts, highlight, trace recording, `Host` for the UI |
| `platform/runtime_guard.*` | The runtime's half of the version handshake (inside the game): the per-process claim, the info block it publishes, the failure reason, the launcher's events; the launcher's half is `vigil-launcher/src/guard.rs` |
| `rust/crates/vigil-launcher` | `Vigil.exe` (since P8): self-check, extraction, the game search, injection, the handshake, the window; `vigil-launcher-harness` |
| `tests/launcher/`, `tests/fixtures/launcher-reference/` | The launcher instruments: the probe game, the test runtimes, scenes, flows and score corpus; the C++ launcher's frozen behaviour, frames and frame cost (VALIDATION.md §16) |

## 6. The engine contract (what a port must preserve)

Written for the C++ engine and preserved by the Rust port; since P5 completed it is the Rust
engine's contract, anchored to the C++ engine's last outputs (`tests/fixtures/engine-reference`,
VALIDATION.md §9). A deliberate change of any point below is a behavior change, reviewed as such.

* **Input:** a sequence of `WorldFrame`s (types.h) and an `EngineConfig` (config.h), which may be
  replaced between frames. Nothing else: the engine reads no global state (enforced by
  `validate_repo.py engine-globals` and the "engines share nothing" test).
* **Configuration document:** `{"kind":"vigil-engine-config","format":1,"values":{key: value}}`,
  in schema order, switches as JSON booleans, numbers exact. Unknown keys are ignored and missing
  ones keep their default; wrong types and newer formats are refused. The declaration itself is
  `tests/fixtures/engine-schema.json` (`VigilFormats declaration`).
* **Output:** `Session` records (per player: evidence with values and envelopes, per-check
  confidence history, detections, timeline, behavior stats), alerts, engine stats; plus write-only
  diagnostic lines to `core/log` ("detections" channel), which never influence a decision.
* **Determinism:** the same frames and configuration produce the same outcome. Wall-clock time is
  used only for statistics (tick cost) and epoch stamps on marks/history, never for decisions.
* **Comparison:** an outcome (`vigil-detection/src/replay.rs`, `replay-check`; `detection/replay.h`
  until the P7D completion) reduces an engine's state to what two implementations must agree on (per
  player and check: observations, detections, confidence);
  `VigilParity` compares the *full* state (every evidence value, contribution, timeline entry and
  alert) across a scenario corpus and every parameter (VALIDATION.md §4).
* **Order is part of the contract:** the engine visits entities in `std::unordered_map<int, …>`
  order, which decides the order records are created, evidence and detection ids are assigned,
  alerts are queued and equal combat candidates are tie-broken. A port reproduces MSVC's iteration
  order (the Rust engine does: `hashorder`, proven against `tests/fixtures/formats/hash-order.txt`);
  changing the C++ container would be a behavior change in its own right.
* **Text is part of the contract:** evidence summaries, details and debug lines are `vsnprintf`
  output (512-byte buffer); a port reproduces the UCRT's formatting, including ties, signed zeros
  and non-finite values (`printf`, proven against `printf.txt`). The "detections" log lines are
  `log::writef` messages (2 048-byte buffer).
* **Sort order of ties is part of the contract:** the marks' `all()` and the saved-profile list are
  sorted with `std::sort`, which is not stable above 32 elements; a port reproduces MSVC's
  introsort (`msvcsort`, proven against `sort-order.txt`).
* **Wall clock and local time are host inputs:** the journal file name, history `lastSeen`, mark
  times and a profile's save time read the wall clock; profile ids and log lines read local time.
  None of them influences a decision. The Rust side takes both from the host (`clock`) and the
  harness masks them when comparing.

## 7. Boundaries worth keeping

1. Nothing below the interface knows it exists; the interface reaches the game only through
   `ui::Host` (`shadow/ui_host.h`, through the host bridge), and nothing the game needs — detection,
   the files, chat alerts, the briefing, the highlight — depends on the interface running.
2. The engine never reads marks to judge anyone; it only skips players the user exempted.
3. The engine never reads the settings registry or any other global; parameters arrive as an
   `EngineConfig` between frames (only `detection/config_binding.*` may include `core/settings.h`).
4. JNI calls happen on the Minecraft thread only, through `game/`.
5. The UI never blocks: file and network work is small (records) or on the identity worker.
6. Persisted formats carry a format number; readers never destroy what they don't understand.
7. Every Rust entry point catches panics (RUST_PLAN §5); a failure restarts or stops the engine, it
   never reaches the game. Nothing crosses the C ABI but data; nothing is freed on the other side.
8. One writer per file: the Rust engine while it runs; the interface's standby store only when no
   Rust engine is left.
9. No C++ copy of the engine's state (since the P7D completion): the runtime reads the engine's
   answers, the tools its readouts; the services' internals only through `ServicesAccess`.
10. One implementation of each service, and one transport: the Rust services decide, the C++ side
    only carries their calls and shows their state (the façade's view never computes). Each request
    is sent once, through the host's transport.
11. Rust calls into the host only through the `VigilRsIdentityHost` callbacks (P7A) and the
    `VigilRsUiHost` queries and actions (P7C), which never throw and never call the Rust side back.
12. One interface (P7C-1): no C++ drawing code in `Vigil.dll` or `Vigil.exe`, and since the P8
    completion none in the tree.
13. The launcher and the runtime meet only through named kernel objects (`Local\Vigil.<kind>.<pid>`:
    Ready, Failed, FailReason, RuntimeInfo, Runtime) and the runtime file; either side can be C++ or
    Rust, and the names and block layouts never change meaning.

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
            └──────────────────────────┘  shared mem│  ui/        OpenGL interface + HUD    │
                                                     │  shadow/    engine host + Rust engine │
                                                     │  detection/ engine model (the view)   │
                                                     │  identity/ utilities/ net/ core/      │
                                                     └────────────────────────────────────────┘
```

| Layer | Library (CMake) | Depends on | May use | Must never use |
|---|---|---|---|---|
| `core/` | `vigil_core` | std, shell32 (paths) | JSON, logging, settings registry | JNI, OpenGL, game types |
| `detection/` (engine model, declaration, marks store, profiles, traces, outcomes) | `vigil_detection` | `vigil_core` | std only | Windows, JNI, OpenGL, WinHTTP, UI |
| `identity/`, `utilities/`, `net/` | `vigil_services` | `vigil_core`, WinHTTP | worker threads (identity) | JNI, OpenGL |
| `ui/` | `vigil_ui` | all of the above | OpenGL 1.x, GDI fonts, winmm | JNI |
| `shadow/` (digests, dump, view) | `vigil_shadow_core` | `vigil_detection` | std only; `EngineAccess` (the view writes model internals) | Windows, JNI, OpenGL, the registry |
| `shadow/` (engine host, Rust wrapper) | `vigil_shadow` | `vigil_shadow_core`, `vigil_rs.lib` (Rust, C ABI) | the C ABI in `vigil_rs.h`; `core/log` for the Rust engine's "detections" lines | JNI, OpenGL, UI, the registry; any file (the Rust engine writes its own; the marks store only when no Rust engine is left) |
| `shadow/` (the services: the driver of the switch, the Rust identity service's ABI wrapper, the P6 shadow, mirrors, identity event lines and views, services digests, the services' ABI wrapper) | `vigil_services_shadow` | `vigil_services`, `vigil_shadow` | `ServicesAccess` (the digests, the façade's view, the standby read and write the services' private state); one report file; the transport, settings and log **the host injects** | JNI, OpenGL, UI, the registry; a transport of its own |
| `game/`, `platform/` (DLL) | `Vigil` (shared) | `vigil_ui`, `vigil_shadow`, `vigil_services_shadow` | JNI, Win32 hooks | — |
| launcher | `VigilApp` → `Vigil.exe` | `vigil_ui` | Win32, BCrypt, version.lib | JNI |

The library split is enforced by the linker: `vigil_detection` (the engine model) links only
`vigil_core`, and `vigil_shadow_core` only `vigil_detection`, so any accidental dependency on
Windows, the UI or the network fails the build. Everything that runs the engine — the DLL, the
preview, the engine-level suites, `VigilReplay`, `VigilParity`, `VigilFormats`, `VigilShadow` —
links `vigil_shadow` and runs the Rust engine through the engine host, as the product does.

**Rust (`rust/`, RUST_PLAN P2–P5).** A Cargo workspace beside the C++ tree. Its engine is linked into
`Vigil.dll` (`vigil-ffi` → `vigil_rs.lib`, C ABI `src/shadow/vigil_rs.h`) and is **Vigil's detection
engine** (§2): the UI reads a view of its state and it writes the user's files. The C++ engine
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
clock, and the services' settings declaration. In P6 it ran beside the C++ services in shadow mode.
**Since the services switch (P7A) the Rust services drive** (`shadow::ServicesDriver`,
`shadow/services_driver.h`):

* **Utilities.** `UtilitiesRuntime`'s three utility objects stay behind their mirrors
  (`shadow/services_script.h`); each call is written as its services-script event and answered by the
  Rust services (`vigil_rs_services_run`, one ABI call); the mirror returns the values of the Rust
  result line. The C++ object — the **standby** — runs the same call first, and its result line
  (with its state digest) must equal Rust's.
* **Identity.** The threaded Rust service runs behind its own handle (ABI 4, `shadow/rust_identity.h`)
  with the host's callbacks: the settings (`identity::currentConfig()`), the **transport** (the C++
  `net::get`, unchanged), the "identity" log, and a **tap** that receives every section it runs —
  its services-script event with what it read, its result, and the **view** of what it touched.
  `identity::Service::instance()` is a **façade**: its changing calls go to the Rust service; its
  reads (`find`, `nicked`, `stats`, what the UI shows) read a copy of the Rust state, applied in the
  tap and checked against the section's digest. The standby — a C++ identity service in *replay mode*
  — replays the sections once per pump and compares every result.
* **Failure.** A difference stops the standby (a report; Rust keeps driving). A Rust failure (a caught
  panic or refusal, a panic on the Rust worker, a view that does not match) is a **take-over**: the C++
  services drive from the Rust state (the façade from its view, the job the Rust worker had in flight
  queued again; the utility objects from their standby state). `diagnostics.cppServices` is the
  fallback mode: the C++ services drive with P6's shadow beside them.

`Activity` and `LiveState` (UI data the runtime writes) stay C++ until the UI moves (P7C).

**What remains in `src/detection` (until the UI is Rust, P7).** The engine *model*: the types and
state the UI reads (`Engine`, `Session`, `PlayerRecord`, `MatchTracker`, `ConfidenceModel`'s
displayed value…), which the view fills; the engine's *declaration* (every check's identity,
indicators, parameters, presets and warnings, and the global parameters), which the settings
registry shows; and UI-side code that is not the engine — the marks store, saved profiles, traces,
outcomes, the settings binding. None of it computes a detection.

## 2. Data flow (one client tick)

```
 Minecraft client thread (scheduled VigilClientPump, ~20 Hz)
   Runtime::pump
     settingsSync.sync ────────── registry changed? → engine.setConfig(EngineConfig snapshot)
     context.poll ─────────────── scoreboard → GameContext
     chat.poll ────────────────── chat lines → utilities, identity, next frame
     sampler.sample ───────────── WorldFrame { tick, time, context, chat, players[PlayerFrame] }
        │                          (+ optional TraceWriter: the same frame to traces/*.vtrace)
        ▼
     host.frame(WorldFrame) ───── shadow/host.cpp
        inputs ──────── the UI's configuration and marks edits, if they changed → the Rust engine
        Rust engine ─── vigil_rs_engine_frame (C ABI), the pipeline:
        match tracker ─ phase & scene (Lobby · Queue · Match · Post-game · Replay)
        tracks ──────── per entity history (positions, swings, air segments, data quality)
        classify ────── Player / NPC / Duplicate (roster.h)
        records ─────── PlayerRecord per person (session.h): relevance, presence, carry-over
        exemptions ──── per-tick situations (knockback, liquids, stalls …) + user exemptions
        checks ──────── evidence (with behavioral envelope) → ConfidenceModel → Detection/Alert
        combat ──────── attributed hits → onCombat / onHitTaken
        log ─────────── the Rust engine's queued "detections" lines → core/log
        view ────────── vigil_rs_engine_view → the view (what the UI reads); checked with the
                        digests against Rust (pulse, marks, one sweep slot); a full update repairs
        failure ─────── a fresh Rust engine with a new session (once per game start); a second
                        failure stops detection until the game restarts
     utilities.update ─ Auto Who, party detectors, Fast Buy: each call answered by the Rust services
                        (the C++ objects behind the mirrors stand by and are compared; P7A)
     services ──────── the Rust services' health; the C++ standby replays the identity sections
                        and compares (P7A) — or, in the fallback mode, the P6 shadow's pump
     dispatchAlerts ── chat line, Minecraft sound
     handleMenu ────── opens/closes the host screen
 Render thread (SwapBuffers hook)
   App::render ─────── menu (pages) or HUD (notifications, briefing, notices)
```

**The engine host (RUST_PLAN P5).** `shadow::EngineHost` (src/shadow/host.*) owns the Rust engine
and the view. The runtime and the UI read only `host.engine()` — always the view. The UI's edits
reach the engine only as inputs: the settings through the registry snapshot (as since P1), the
marks by revision before the next call — the Rust engine saves them. The Rust engine is the only
writer of the marks, history and journal; its "detections" lines go through the host to
`core/log`. The host is in one of four states (P5_COMPLETION_PLAN.md §3.2):

| State | When | Detection | The user's marks |
|---|---|---|---|
| Running | The Rust engine started | Rust | Saved by the Rust engine |
| Restarted | It failed (a caught panic, a refusal, a view it cannot be shown through) and a fresh one took over with a new session — at most once per game start; the UI and the alert sequence follow it (`engineGeneration`, `App::setEngine`) | Rust | Saved by the fresh Rust engine (an edit the failed one never received is pushed) |
| Stopped | A second failure, or the restart failed | None until the game restarts | Saved by the UI-side marks store, which becomes the file's writer without reloading |
| Unavailable | The Rust engine could not start | None until the game restarts | The marks store loads and saves the file |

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
pump, hands the engine a new snapshot if anything changed. The UI reads the registry itself
(`ui::liveConfig`), so a toggle shows its new state on the frame it is clicked; the engine applies
it from the next pump. Since the UI and the pump run on the same client thread, no setting can
change in the middle of `Engine::onFrame`.

## 3. Threads

| Thread | Owns | Notes |
|---|---|---|
| Bootstrap (DLL main thread) | JVM attach, class lookup, hook installation, pump scheduling every 50 ms | Exits only with the process |
| Minecraft client thread | `Runtime::pump`, the engine, sampler, utilities, chat, menu screen | Every JNI call happens here |
| Render thread (Lunar: the same thread) | `App::render`, HUD, fonts, GL objects | Reads engine state; the UI mutates only marks, settings and records |
| Window procedure | input routing into `App::onKey/onMouse…` | Queues; never touches GL or JNI |
| Identity worker | HTTPS lookups (Mojang, Bordic) | **The Rust worker** since P7A (spawned by the Rust service, requests through the host's transport callback); each section it runs, under the Rust lock, hands the tap its view (applied to the façade under the façade's lock) and its event for the standby (queued, replayed on the Minecraft thread at the next pump). Lock order: Rust → façade → standby queue; nothing holding the façade's lock calls Rust. The C++ worker runs only after a take-over or in the fallback mode (then with P6's tap) |

## 4. Persistence (`%LOCALAPPDATA%\Vigil`)

| Path | Owner | Format | Version rules |
|---|---|---|---|
| `config.json` | `Settings` | `{format:1, writtenBy, settings{}}` | Unknown keys are kept and written back |
| `history/players.json` | The Rust engine's session | cross-session player history | — |
| `history/marks.json` | The Rust engine's marks (the UI edits the view's store, the host pushes the edits); the UI-side store only when no Rust engine runs (Stopped, Unavailable) | format 2 (watch, confirmed, exempt, notes) | Format 1 loads; newer formats open read-only |
| `profiles/*.json` | `SnapshotStore` | `vigil-profile` format 1 | Checks referenced by id; newer formats refused with a message |
| `exports/`, `imports/` | `RecordsService` | profile files in/out | Imports are re-serialized, never copied verbatim |
| `sessions/*.jsonl` | The Rust engine's session journal | evidence/detection lines | Optional (Settings → Data) |
| `traces/*.vtrace` | `TraceWriter` | `vigil-trace` format 1 | Off by default; capped 15 min / 64 MB |
| `diagnostics/*.txt` | Status → Diagnostics | plain text | No player names |
| `shadow/difference-*.txt` | No longer written (P4/P5 difference reports of the two-engine releases; old files are left alone) | plain text | Contain player names |
| `shadow/services-difference-*.txt` | The services driver's standby (P7A) or, in the fallback mode, the services shadow (P6), on its first difference | plain text (events, C++ and Rust results) | Contain chat lines and names; the Bordic key is masked |
| `logs/<channel>.log` | `log` | text, 4 MB rotation | — |
| `runtime/Vigil-<ver>.dll` | launcher | the extracted runtime | SHA-256 + version verified before use |

## 5. Key modules

| Module | Responsibility |
|---|---|
| `detection/engine.*` | The engine model: the state the view fills and the UI reads (records, alerts, statistics, match, marks), `playerState`, and the global parameters' declaration |
| `detection/config.*` | `ConfigSchema` (the engine's parameter declaration), `EngineConfig` (the snapshot it runs on), their JSON documents |
| `detection/config_binding.*` | The only detection code that knows the settings registry: registration, snapshots, sync, presets |
| `detection/check.*`, `checks/*` | One file per check: its declaration (identity, explanation, indicators, parameters, presets, warnings, required signals); the evaluation is Rust (`vigil-detection/src/checks`) |
| `detection/evidence.*` | Evidence and the behavioral envelope (`deriveEnvelope`, used by profile import), the confidence model's displayed value |
| `detection/match.*`, `roster.*` | Game phases and scenes (state); entity kinds and name/UUID rules |
| `detection/marks.*` | The user's decisions (watch, confirmed, exempt), name binding |
| `detection/snapshot.*` | Saved profiles: format, capture, store, export/import |
| `detection/trace.*`, `replay.*` | Diagnostic traces and outcome comparison |
| `shadow/host.*` | The engine host: the Rust engine, its inputs, files and log lines, the view and its checks, restart and stop |
| `shadow/view.*` | The view of the Rust engine (reader of `view.rs` updates) and `EngineAccess`, the only door into model internals |
| `shadow/rust_engine.*` | One Rust engine behind the C ABI: start checks, frame marshalling, documents, digests, view, log queue |
| `shadow/digest.*`, `dump.*` | Digests (twins of `vigil-detection/src/digest.rs`; the view check) and the `VigilParity` full-state dump |
| `shadow/vigil_rs.h` | The C ABI of `vigil_rs.lib` (twin of `vigil-ffi/src/abi.rs`; layout checked at start; ABI 3 adds the services) |
| `shadow/services_driver.*` | The services switch (P7A): the Rust services drive — utilities per call, the identity façade's changing calls; the view applied and checked in the Rust tap; the C++ standby's replay and comparison; differences, take-over, report, status |
| `shadow/rust_identity.*` | The Rust identity service behind ABI 4: the host's callbacks (settings, transport, log, tap, clock), each catching every exception; free without waiting (take-over) |
| `shadow/services_shadow.*` | P6's shadow (the fallback mode since P7A): the Rust services beside the C++ services, one Rust call per pump, comparison, stop and report |
| `shadow/services_script.*` | The services script, C++ side: the utility mirrors (recording, and driving since P7A), the identity tap's event and result lines, reading the Rust service's events and views, key masking (twin of `vigil-services/src/script.rs`, `view.rs`) |
| `shadow/services_digest.cpp`, `services_access.h` | The services digests (twin of `vigil-services/src/digest.rs`) and the only door into the services' private state (the façade's view and take-over, the standby) |
| `shadow/rust_services.*` | The Rust services behind the C ABI (library checks shared with `RustEngine`) |
| `identity/identity.*` | Nick detection, textures, counters, the denicker service (worker, injectable fetcher, settings snapshot per section, tap; since P7A a façade with a driver and a view, and a replay mode for the standby) |
| `utilities/utilities.*` | Auto Who, the party detectors, Fast Buy's menu test, the activity log |
| `ui/app.cpp` | Shell: rail, top bar, keyboard routing, settings for appearance/accessibility, match cleanup |
| `ui/widgets.*` | Immediate-mode controls, keyboard focus, numeric entry, scrolling |
| `ui/page_*.cpp` | One file per page; `page_records.cpp` hosts the add-player picker |
| `ui/records.*` | Save/export/import actions, clipboard import, result messages |
| `ui/suspicion.*` | The suspicion language: tiers, halos, marks, category wording, briefing |
| `ui/sound.*` | Synthesized interface sounds (optional) |
| `game/sampler.*` | JNI reads into `PlayerFrame`, binding report |
| `game/runtime.*` | Orchestration, commands, alerts, highlight, trace recording, `Host` for the UI |
| `platform/runtime_guard.*` | Version/build checks between exe, embedded, extracted and running runtimes |
| `platform/launcher.cpp` | Vigil.exe: self-check, extraction, injection, handshake window |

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
  `tests/fixtures/engine-schema.json` (`VigilReplay --engine-schema`).
* **Output:** `Session` records (per player: evidence with values and envelopes, per-check
  confidence history, detections, timeline, behavior stats), alerts, engine stats; plus write-only
  diagnostic lines to `core/log` ("detections" channel), which never influence a decision.
* **Determinism:** the same frames and configuration produce the same outcome. Wall-clock time is
  used only for statistics (tick cost) and epoch stamps on marks/history, never for decisions.
* **Comparison:** `detection/replay.h` reduces an engine's state to an outcome (per player and
  check: observations, detections, confidence) that two implementations must agree on;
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
* **Sort order of ties is part of the contract:** `Marks::all()` and the saved-profile list are
  sorted with `std::sort`, which is not stable above 32 elements; a port reproduces MSVC's
  introsort (`msvcsort`, proven against `sort-order.txt`).
* **Wall clock and local time are host inputs:** the journal file name, history `lastSeen`, mark
  times and a profile's save time read the wall clock; profile ids and log lines read local time.
  None of them influences a decision. The Rust side takes both from the host (`clock`) and the
  harness masks them when comparing.

## 7. Boundaries worth keeping

1. Nothing below `ui/` knows the UI exists; the UI reaches the game only through `Host`.
2. The engine never reads marks to judge anyone; it only skips players the user exempted.
3. The engine never reads the settings registry or any other global; parameters arrive as an
   `EngineConfig` between frames (only `detection/config_binding.*` may include `core/settings.h`).
4. JNI calls happen on the Minecraft thread only, through `game/`.
5. The UI never blocks: file and network work is small (records) or on the identity worker.
6. Persisted formats carry a format number; readers never destroy what they don't understand.
7. Every Rust entry point catches panics (RUST_PLAN §5); a failure restarts or stops the engine, it
   never reaches the game. Nothing crosses the C ABI but data; nothing is freed on the other side.
8. One writer per file: the Rust engine while it runs; the UI-side marks store only when no Rust
   engine is left. The view never computes; the engine model has no code that could.
9. Only `shadow/` touches the model's internals, and only through `detection::EngineAccess`; the
   services' internals only through `ServicesAccess`.
10. A shadow never acts: the services shadow sends no request, sends no chat line and changes no C++
    service; it only compares (RUST_PLAN §6.3). Neither does the standby (P7A): it replays and
    compares, and acts only after a take-over, when it has become the driver. One implementation sends
    each request, through one transport.
11. Rust calls into the host only through the `VigilRsIdentityHost` callbacks (P7A), which never throw
    and never call the Rust service back.

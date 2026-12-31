# Vigil architecture

For developers working on Vigil. How the pieces fit, where data flows, which thread owns what,
what is persisted, and which boundaries must not be crossed. Testing is in
[VALIDATION.md](VALIDATION.md); releases in [RELEASE_PROCESS.md](RELEASE_PROCESS.md); why
things are as they are in [DESIGN.md](DESIGN.md).

## 1. Shape

```
        Vigil.exe (launcher, Rust)                       Lunar Client (javaw.exe)
   ┌──────────────────────────┐            ┌──────────────────────────────────────────────┐
   │ self-check · extract     │ LoadLibrary│ Vigil-<ver>.dll                              │
   │ runtime · find game ·    │───────────▶│  vigil-dll        DllMain, the join          │
   │ version handshake        │ events +   │  vigil-platform   entry thread · hooks       │
   └──────────────────────────┘ shared mem │  vigil-runtime    the game runtime           │
             vigil-handshake: both halves  │  vigil-jni        JNI, the runtime tape      │
                                           │  vigil-detection · vigil-services            │
                                           │  vigil-app · vigil-ui                        │
                                           └──────────────────────────────────────────────┘
```

Both products are Rust, and cargo links both. The C++ engine, services, interface, launcher, runtime, and platform
were replaced one after the other and removed ([below](#9-history)); what they did is kept as frozen
references that every build is compared with ([VALIDATION.md](VALIDATION.md)). The comments in the Rust code name the
C++ file each part was ported from; those files are in the git history (the last commit with the C++ runtime is
`227451b`, with the C++ platform `2d150be`).

| Part | Depends on | May use | Must never use |
|---|---|---|---|
| `vigil-dll` | `vigil-platform`, `vigil-runtime`, `vigil-handshake` | `DllMain`; the join of the platform with the runtime | Any decision of its own; anything but two system calls in `DllMain` |
| `vigil-platform` | `vigil-handshake` | Win32: the entry thread, the claim, the window search, the window procedure, and the `SwapBuffers` hook | The runtime, but through the trait `Runtime`; JNI; settings; files; `unsafe` outside `sys.rs` |
| `vigil-handshake` | — | The kernel objects `Local\Vigil.*`, module, and version lookups | Anything only one of the two sides needs; `unsafe` outside `sys.rs` |
| `vigil-runtime` | every crate below but `vigil-launcher` | JNI through `vigil-jni`, Win32, WinHTTP, legacy OpenGL for the world highlight | `unsafe` outside `src/sys` |
| `vigil-jni` | — | The JVM's function tables | Windows; `unsafe` outside `src/sys` |
| `vigil-detection` | `vigil-formats` | std | Windows, JNI, OpenGL, the settings registry, mutable statics (`validate_repo.py engine-globals`) |
| `vigil-services` | `vigil-formats`, `vigil-detection` | std, one worker thread | A transport of its own (the runtime injects it) |
| `vigil-app` | `vigil-ui`, `vigil-detection`, `vigil-formats` | The host bridge's queries and actions | `unsafe`; JNI |
| `vigil-ui` | `vigil-detection` (printf) | OpenGL (`gl1.rs`, old, and `gl3.rs`, 3.2 core, and newer, only: shapes and text write a list of triangles, a back end draws it), GDI, winmm, the clipboard | `unsafe` outside `sys.rs` and its part `sys/modern.rs` |
| `vigil-launcher` | `vigil-handshake`, `vigil-ui`, `vigil-formats`; on Linux and macOS `vigil-attach` | Windows: Win32, COM, version.dll, WinHTTP, and CNG (updates). Linux: X11 and D-Bus over their sockets. macOS: AppKit | JNI; anything of the game's process; `unsafe` outside `sys.rs`, `sys/`, and `unix/mac/objc.rs` |
| `vigil-attach` | `vigil-handshake` | Unix sockets and a signal: how Vigil Inject comes into a game on Linux and macOS ([DESIGN.md](DESIGN.md)) | The game's memory; what the game was started with, but for its version; `unsafe` outside `sys.rs` |

**The platform (`vigil-platform`).** It knows the runtime only as the trait `Runtime`: start, attach, detach,
initialize, schedule the pump, swap, window message, the log line, and the tape's marks. `vigil-dll/src/join.rs` implements it
with `vigil_runtime::sys::entries` and gives the runtime three functions to call back: signal the launcher, how many
present-hook slots, whether the window hook is active. `start` does everything before the claim (the data folder, the
log, the tape); `swap` is the whole present hook, the pump if one is due and then the frame. `Vigil.dll` exports
`DllMain` and nothing else.

* **Input hook** (`input.rs`). Each time Vigil hooks it uses a window procedure of its own, with the original stored
  before the hook is set, and only the newest one of a window tells the runtime. So a chain with Vigil in it twice cannot
  go round in circles, whatever another tool forwards. When another tool replaces the procedure, a message with no
  meaning to the game asks whether Vigil is still in the chain; only a clear no makes it hook again. Status calls the
  hook missing only when messages do not reach Vigil, not when another tool is in front of it.
* **Present hook** (`present.rs`, `imports.rs`). The import slots of `gdi32!SwapBuffers` in every loaded module but
  known overlays. Every read of a module is checked against its size.
* **Failure.** A panic never leaves a hook: the game's own function is called. A start that is refused or fails tells
  the launcher why, and unloads the DLL only while nothing of it can be called any more.

**The game runtime (`vigil-runtime`).** `game/` is the Minecraft adapter: member resolution by MCP and
obfuscated names through the game's class loader (`class_finder`, `mc`), the sampler (one `WorldFrame` per
tick), the scoreboard context, the chat reader, Auto Who, party detectors, and Fast Buy (1.8.9 only), the world highlight,
and `runtime.rs`, which orders them. `host.rs` owns the engine, `services.rs` the utilities and identity
tools, `ui_driver.rs` and `ui_host.rs` the interface; `registry.rs` and `declarations.rs` the settings and
`config.json`; `log.rs` the one log writer; `sys/http.rs` the one HTTPS transport.

* **Failure.** Every entry catches panics (`game/failure.rs`). The first failure in a game start drops the
  adapter's caches and resolves them again; the second stops the runtime: the hooks stay installed and do
  nothing, the game goes on, and Status, chat, and the log say so. A panic in `start` or `initialize` is a
  refused start: the launcher is told why.
* **The tape (`vigil-jni`).** With `diagnostics.recordTape`, every call across the runtime's boundary — JNI,
  the components, Win32, clocks, files, HTTPS — is recorded in order with its arguments and result
  (`developer recordings/*.vdev`; it holds names and chat, is off by default, and stops after 10 minutes). `vigil-runtime-harness replay`
  runs the same runtime against the tape and compares every call ([VALIDATION.md](VALIDATION.md)).

**The parts (`vigil-runtime/src/parts/`).** The runtime holds the engine, the services, and the interface each in a `Part`:
every call goes through one place that catches a panic, refuses every later call of a part that had one, and writes the
call on the tape while one is recorded. The parts are Rust values called with Rust types; there is no `unsafe` between them.
The tape's records keep the form they had when this was a C interface (version 8, `vigil_rs_*` in a tape's dump), so the frozen tapes of the
C++ runtime are still replayed strictly.

* **Engine.** `host.rs` keeps the configuration (`EngineConfig`) pushed and checked, answers the runtime's
  queries — the state, the alerts after a sequence, the players in session order — and replaces a failed
  engine once per game start.
* **Services.** The utilities are calls into `vigil-services`, one script event each. The identity service
  runs threaded behind its own handle, with the host's callbacks: settings, transport, log, and a **tap** that
  hands over the view of what each section touched, checked against the section's digest. The façade the
  runtime and the interface read shows that view and computes nothing. A failure restarts both once per game
  start; a second stops them.
* **Interface.** `vigil-app` on `vigil-ui`. It reads the engine directly (its frame is given the engine's
  handle); its marks edits are queued and applied to the engine after the frame. Everything else — settings,
  identity, activity, runtime status, faces, the log's tail, reports, and folders — it asks the host for with
  `wire` records, each question once per frame. A failure restores the frame's GL state and creates a fresh
  interface once per game start; a second stops it. Detection, files, chat alerts, and the highlight never
  depend on it. The highlight takes its colors from the interface's theme without a handle.

**The launcher (`vigil-launcher`).** Four steps over an `Env` (`flow.rs`): prepare (extraction with hash and
version checks, cleanup), find the game (window search and score), start inside it
(`CreateRemoteThread(LoadLibraryW)`), come online (the handshake in `guard.rs`). The worker and the window
loop each run behind a panic boundary. Before the game is touched its version is checked (`vigil_handshake::score`), and only
one Vigil.exe at a time prepares files and loads into a game (named mutexes, `guard::take_turn`). `Vigil.exe --background`
is the icon beside the clock (`sys/tray.rs`). Its menu is drawn in memory (`menu.rs`) and shown in a small window of its own
(`sys/tray_menu.rs`); where a screen reader runs or Windows shows a high contrast it is Windows' own menu, and on Linux and macOS the
desktop draws it. Every two seconds `background.rs` looks at the list of windows, `watch.rs` picks
each supported game once, and `flow.rs` does the same work as for the window. `install.rs` puts the program, the shortcut and
the registry's entries into their places and removes them, `ask.rs` is what the window asks before that, and `update.rs` looks for
a signed newer version (`sys/http.rs`, `sys/crypto.rs`). The reasons: [DESIGN.md](DESIGN.md). The rest: the taskbar label (`taskbar.rs`), `launcher.log`, the 2.0
migration (`paths.rs`), `--self-check`, and `--version` (`selfcheck.rs`), the frame on `vigil-ui` (`view.rs`).
On Linux and macOS the same crate is `vigil-inject`: the window's course (`window.rs`), the questions, the waiting Vigil, and the updates are the same code;
`src/unix` has the way into the game, the window, the icon, and the installation ([DESIGN.md](DESIGN.md)).

## 2. Data flow (one client tick)

```
 Minecraft client thread (scheduled VigilClientPump, ~20 Hz)
   Runtime::pump
     settingsSync.sync ────────── registry changed? → host.setConfig(EngineConfig snapshot)
     context.poll ─────────────── scoreboard → GameContext
     chat.poll ────────────────── chat lines → utilities, identity, next frame
     sampler.sample ───────────── WorldFrame { tick, time, context, chat, players[PlayerFrame] }
        │                          (+ while a match is recorded: the same frame into its replay)
        ▼
     host.frame(WorldFrame) ───── vigil-runtime/src/host.rs
        inputs ──────── the configuration, if it changed → the Rust engine (its digest checked)
        Rust engine ─── RustEngine::frame (parts/engine.rs), the pipeline:
        match tracker ─ phase & scene (Lobby · Queue · Match · Post-game · Replay)
        tracks ──────── per entity history (positions, swings, air segments, data quality)
        classify ────── Player / NPC / Duplicate (roster.rs)
        records ─────── PlayerRecord per person (session.rs): relevance, presence, carry-over
        exemptions ──── per-tick situations (knockback, liquids, stalls …) + user exemptions
        checks ──────── evidence (with behavioral envelope) → ConfidenceModel → Detection/Alert
        combat ──────── attributed hits → onCombat / onHitTaken
        log ─────────── the Rust engine's queued "detections" lines → log.rs
        check ───────── the configuration the Rust engine runs = the one it was given
        queries ─────── RustEngine's readouts: state, players, new alerts (cached per call)
        failure ─────── a fresh Rust engine with a new session (once per game start); a second
                        failure stops detection until the game restarts
     utilities.update ─ Auto Who, party detectors, Fast Buy: each call answered by the Rust services
                        through the clients (P7A)
     services ──────── the Rust services' health: a worker panic or a view that does not match
                        restarts them (once per game start), a second failure stops them
     dispatchAlerts ── query_alerts(after) → chat line, Minecraft sound
     announceMatch ─── query_state → BriefingClock; query_players → the chat briefing line
     afterTheMatch ─── the end's line, or the world left → "gg", and who is confirmed and not reported
     handleMenu ────── opens/closes the host screen (an interface that stopped: a chat notice)
 Render thread (SwapBuffers hook)
   UiDriver::render ── the Rust interface: menu (pages) or HUD (notifications, briefing, summary, notices);
                       a failure: a fresh interface (once per game start), then none
   onRenderEntities ── the world highlight: query_players → highlight_style; colors
                       from the Rust theme (parts::interface::theme_highlight)
```

**The engine host (`vigil-runtime/src/host.rs`).** It owns the engine. Edits reach the engine only as inputs:
the settings through the registry's snapshot, the marks as the interface's edits, applied by the interface's
own code on the engine after its frame (`vigil_app::state::apply_edits`). The engine is the only writer of
the marks, history, and journal; its "detections" lines go through the host to the log. An engine that is not
running answers no players and no alerts. The host is in one of four states:

| State | When | Detection | The user's marks |
|---|---|---|---|
| Running | The Rust engine started | Rust | Saved by the Rust engine |
| Restarted | It failed (a caught panic, a refusal, another configuration than it was given) and a fresh one took over with a new session — at most once per game start; the interface and the alert sequence follow it (the engine's generation, given to every interface frame) | Rust | Saved by the fresh Rust engine, which loads the file |
| Stopped | A second failure, or the restart failed | None until the game restarts | Saved by the interface's standby store (`vigil-app`, a Rust marks store on the file), which loads the file |
| Unavailable | The Rust engine could not start | None until the game restarts | The interface's standby store loads and saves the file |

`WorldFrame` is the **only input** to detection besides its configuration. Everything Vigil
concludes is a function of the frame sequence and one `EngineConfig` snapshot, which is what made
traces, golden tests, and the Rust port checkable (§6).

**Configuration.** The engine declares its 248 parameters in a `ConfigSchema` (`vigil-formats/src/config.rs`;
the document is `tests/fixtures/engine-schema.json`) and reads them only from an immutable `EngineConfig`
snapshot; the settings registry never reaches it. `declarations.rs` registers the parameters in the registry
(labels, ranges, warnings, presets: what the interface shows), and `SettingsSync` (`support.rs`) hands the
engine a new snapshot at the top of a pump if anything changed. The interface reads the registry through the
host bridge, so a toggle shows its new state on the frame it is clicked; the engine applies it from the next
pump. Both run on the client thread, so no setting can change in the middle of a frame.

## 3. Threads

| Thread | Owns | Notes |
|---|---|---|
| Bootstrap (DLL main thread) | JVM attach (as a daemon), class lookup, hook installation, the shutdown hook, pump scheduling every 50 ms | Exits only with the process |
| Shutdown hook (Java's, when the game ends) and `vigil-close` | `Runtime::shutdown`: writes unsaved settings and the history, closes a trace, and a tape | Java waits for its hook, and the hook waits for `vigil-close` at most 2 s: the runtime's lock may be held by a thread that hangs. No call into Java |
| Minecraft client thread | `Runtime`: the pump, the engine, sampler, utilities, chat, menu screen | Every JNI call happens here |
| Render thread (Lunar: the same thread) | `UiDriver::render` → the interface; HUD, fonts, GL objects | The interface reads the engine between pumps (same thread) and mutates only marks (applied after its frame), settings (through the registry) and records. The driver is started on the injection thread before the first frame; its first call names the client thread, and a call from any other thread is logged once and counted |
| Window procedure | input routing into `UiDriver::on_key`/`on_mouse_…` | Queues; never touches GL or JNI |
| Identity worker | HTTPS lookups (Mojang, Bordic) | Spawned by the identity service; its requests go through the runtime's transport. Each section it runs, under the service's lock, hands the tap its view, applied to the façade under the façade's lock. Lock order: service → façade; nothing holding the façade's lock calls the service; a restart holds the driver's lock while freeing the old handle (which waits for a section in progress, then calls no tap) but never the façade's |
| Compatibility list (`compatibility.rs`) | one HTTPS request a day for the project's `compatibility.json` | Not in a replay or with a private data folder. It shares only the list, which the interface reads for Status; off the tape |
| Discord (`discord.rs`) | the pipe (elsewhere the socket) of the Discord app on this computer | Begins when the player switches it on, and not in a replay or with a private data folder. Once a second the pump hands it what to show (`game/presence.rs` decides that); it never holds the pump up. At most one change in 5 s; every 30 s it says it again, which finds a Discord that was closed. Off the tape |

## 4. Persistence (`%LOCALAPPDATA%\Vigil`)

| Path | Owner | Format | Version rules |
|---|---|---|---|
| `config.json` | `Settings` | `{format:1, writtenBy, settings{}}` | Unknown keys are kept and written back; those of settings that are gone (`registry.rs`, `GONE`) are left out |
| `history/players.json` | The Rust engine's session | cross-session player history | — |
| `history/marks.json` | The Rust engine's marks (the Rust interface edits the engine after its frame); without a running engine, the interface's own store | format 2 (watch, confirmed, exempt, notes) | Format 1 loads; newer formats open read-only |
| `profiles/*.json` | The Rust interface's records service (`SnapshotStore`) | `vigil-profile` format 1 | Checks referenced by id; newer formats refused with a message |
| `history/matches.json` | The Rust interface's records service (`matches.rs`) | the past matches, at most 500 | Optional (Settings → Data) |
| `matches/*.json` | The same | `vigil-profile` format 1: the flagged players as they were when a match ended | At most 5 for each match, and 100 in all; the oldest go |
| `cards/*.png` | The same | evidence cards (`evidence_card.rs`) | Only what the user saves |
| `exports/`, `imports/` | The Rust interface's records service | profile files in/out | Imports are re-serialized, never copied verbatim |
| `sessions/*.jsonl` | The Rust engine's session journal | evidence/detection lines | Optional (Settings → Data) |
| `replays/*.vreplay` | The film recorder (`game/film_recorder`) | whole matches to watch again (`film/`), and beside the picture a `vigil-trace` with what the checks saw | Off by default; the oldest go when the room is full, but not those that were renamed or kept (`replay_files.rs`, `history/kept-replays.json`) |
| `check recordings/*.vcheck` | Versions until 1.0-alpha.16 | `vigil-trace` format 1 | The one of a recorded match goes into its replay (`replay_convert.rs`); others stay. Help can still send them |
| `developer recordings/*.vdev` | The tape recorder (`vigil-jni`) | `vigil-tape` format 1 | Off by default (`diagnostics.recordTape`, read at start); capped at 10 min / 256 MB. Holds names, chat, and server addresses; never the Bordic key, what is typed into a text field, or the game's command line beyond the program, Java's memory, and the version (`secrets.rs`) |
| `diagnostics/*.txt` | Status → Diagnostics, in older versions | plain text | No player names |
| `shadow/difference-*.txt` | No longer written (P4/P5 difference reports of the two-engine releases; old files are left alone) | plain text | Contain player names |
| `shadow/services-difference-*.txt` | No longer written (the services' difference reports of the two-implementation releases, P6–P7A; old files are left alone) | plain text | Contain chat lines and names; the Bordic key is masked |
| `logs/<channel>.log` | `log.rs` | text, 4 MB rotation | — |
| `runtime/Vigil-<ver>.dll` | launcher | the extracted runtime | SHA-256 + version verified before use |
| `mod/<hash>/Vigil-mod.dll` | the Vigil mod ([DESIGN.md](DESIGN.md)) | the same runtime, for Java to load | Compared with the mod's own copy at every start; earlier versions' are removed |
| `run/` | Vigil Inject on Linux and macOS | empty files, held locked | What one running Vigil tells another (`signals.rs`); Windows has named events for it |
| `launcher.json` | launcher | `{looksForUpdates, lookedAt, told, asksFirst, opened}` | Only an installed Vigil. The start with Windows is not here: the registry's entry is the switch |

**When the game ends.** `config.json` is written a second after a change and the history once a minute. What is newer is
written at two moments. When the game's window closes (`WM_CLOSE`, `WM_DESTROY`), the settings and the history are saved and
nothing stops: a change to full screen destroys the window too. When Java ends (`System.exit`, or the last thread returns),
`java/src/VigilShutdown.java` calls `Runtime::shutdown` (`sys/entries.rs`), and after it no entry does anything. A game that is
killed keeps what was written before. `"diagnostics.shutdownHook": false` in `config.json` (shown nowhere) leaves only the first.

## 5. Key modules

| Module | Responsibility |
|---|---|
| `vigil-dll/src/lib.rs`, `join.rs` | `DllMain` and the thread it starts; the platform joined with the runtime, and its records on the tape |
| `vigil-platform/src/bootstrap.rs` | That thread: the claim, the window search, the hooks, the pump's schedule |
| `vigil-platform/src/{input,present,imports,window}.rs` | The window procedure; the `SwapBuffers` import slots; the choice of the game's window |
| `vigil-handshake/src/lib.rs`, `score.rs` | Both halves of the version handshake: the per-process claim, the information block (a failed start says so in it), the failure reason, the events; how much a window looks like the game |
| `vigil-runtime/src/game/runtime/` (`mod`, `talk`, `keys`, `pictures`, `answers`) | Orchestration: initialization, the pump, chat commands, the menu's lifecycle, alerts, the briefing, window input, the frame, Status |
| `vigil-runtime/src/game/sampler.rs` | JNI reads into `PlayerFrame`, and the report of what was found |
| `vigil-runtime/src/game/world_render/` (`mod`, `lookup`, `hook`, `draw`) | The world highlight: outlines through the game, the tinted volume and marker in legacy OpenGL |
| `vigil-runtime/src/game/{alerts,chat_language}.rs` | The chat lines, the briefing's line, the highlight's style, `/vigil` lookups: pure functions of the query answers. The tiers, their shapes, and who is in the briefing are `vigil-app/src/language.rs`, for the menu too |
| `vigil-runtime/src/game/greeting.rs` | "glhf": which beginnings of a match count (on a server for PvP also an arena: armor on, and nobody else but the opponent) |
| `vigil-runtime/src/game/after_match.rs` | "gg", the reminder, and who was reported: from the menu, by a click in the chat (which only writes the command; Vigil sends it) or typed |
| `vigil-runtime/src/game/bytecode.rs`, `java/` | The Java classes Vigil defines in the game, embedded from `java/classes` (built from `java/src` by `tools/build_java.py`) |
| `vigil-runtime/src/{host,services,ui_driver,ui_host}.rs` | The engine host, the services driver, the interface's driver, and host bridge |
| `vigil-runtime/src/{registry,declarations,support}.rs` | The settings registry and `config.json`, every declaration, the engine's snapshot, the trace writer |
| `vigil-runtime/src/replay.rs`, `vigil-jni/src/{tape,record,session,replay,hygiene}.rs` | The runtime tape: recording, strict replay, the JNI rules checked on a tape |
| `vigil-runtime/src/parts/` | The guard around the engine, the services, and the interface (§1) |
| `rust/crates/vigil-app` | The interface: pages, HUD, onboarding, shell, records, search; the host bridge (`host.rs`, `wire.rs`), the marks edits |
| `rust/crates/vigil-launcher` | `Vigil.exe`; `vigil-inject` for Linux and macOS; `vigil-launcher-harness` |
| `assets/resources.h` | Resource ids shared by the `.rc` scripts and their readers: the fonts, the icon, the embedded runtime (twin: `vigil-launcher/src/lib.rs` `res`) |
| `vigil-runtime-harness` | A tape dumped, checked, summarized, or replayed; the engine host, services, text, registry, and transport instruments ([VALIDATION.md](VALIDATION.md)) |
| `vigil-app-preview` | The interface outside the game: a simulated arena under the engine host; a window, captures, scripts, probes, planted failures ([VALIDATION.md](VALIDATION.md)) |
| `tests/probe-game/` | The probe game: Java stand-ins of Minecraft's classes and a native window, for `Vigil.dll` in a real JVM |
| `tests/launcher/`, `tests/fixtures/launcher-reference/` | The launcher's instruments ([VALIDATION.md](VALIDATION.md)) |

## 6. The engine contract (what a port must preserve)

Held to what the engine was recorded to do (`tests/fixtures/engine-reference`, [VALIDATION.md](VALIDATION.md)). A deliberate change of any point below is a
behavior change, reviewed as such.

* **Input:** a sequence of `WorldFrame`s and an `EngineConfig`, which may be
  replaced between frames. Nothing else: the engine reads no global state (enforced by
  `validate_repo.py engine-globals` and the "engines share nothing" test).
* **Configuration document:** `{"kind":"vigil-engine-config","format":1,"values":{key: value}}`,
  in schema order, switches as JSON booleans, numbers exact. Unknown keys are ignored and missing
  ones keep their default; wrong types and newer formats are refused. The declaration itself is
  `tests/fixtures/engine-schema.json`.
* **Output:** `Session` records (per player: evidence with values and envelopes, per-check
  confidence history, detections, timeline, behavior stats), alerts, engine stats; plus write-only
  diagnostic lines to the log ("detections" channel), which never influence a decision.
* **Determinism:** the same frames and configuration produce the same outcome. Wall-clock time is
  used only for statistics (tick cost) and epoch stamps on marks/history, never for decisions.
* **Comparison:** an outcome (`vigil-detection/src/replay.rs`, `replay-check`) reduces an engine's state to
  what two implementations must agree on (per player and check: observations, detections, confidence);
  `vigil-parity` compares the *full* state (every evidence value, contribution, timeline entry, and alert)
  across a scenario corpus and every parameter ([VALIDATION.md](VALIDATION.md)).
* **Order is part of the contract:** the engine visits entities in `std::unordered_map<int, …>`
  order, which decides the order records are created, evidence, and detection ids are assigned,
  alerts are queued and equal combat candidates are tie-broken. A port reproduces MSVC's iteration
  order (the Rust engine does: `hashorder`, proven against `tests/fixtures/formats/hash-order.txt`);
  changing the order would be a behavior change in its own right.
* **Text is part of the contract:** evidence summaries, details, and debug lines are `vsnprintf`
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

1. Nothing below the interface knows it exists; the interface reaches the game only through its host bridge,
   and nothing the game needs — detection, the files, chat alerts, the briefing, the highlight — depends on
   the interface running.
2. The engine never reads marks to judge anyone; it only skips players the user exempted.
3. The engine never reads the settings registry or any other global; parameters arrive as an
   `EngineConfig` between frames.
4. JNI calls happen on the Minecraft thread only, through `vigil-runtime/src/game`.
5. The UI never blocks: file and network work is small (records) or on the identity worker.
6. Persisted formats carry a format number; readers never destroy what they don't understand.
7. Every entry of the runtime and of the component boundary catches panics; a failure restarts
   or stops the part, it never reaches the game.
8. One writer per file: the Rust engine while it runs; the interface's standby store only when no
   Rust engine is left.
9. One implementation of each part, one transport, one log writer. Each network request is sent once.
10. The components call the runtime only through the identity host's callbacks and the interface host's queries
    and actions, which never fail outward and never call the component back.
11. The platform decides nothing about the game, and the runtime installs no hook: they meet in the trait `Runtime`.
12. The launcher and the runtime meet only through named kernel objects (`Local\Vigil.<kind>.<pid>`:
    Ready, Failed, FailReason, RuntimeInfo, Runtime) and the runtime file; the names and
    block layouts never change meaning, so a launcher and a runtime of different releases understand each other.

## 8. Technical debt

What could be better in the code and its tests, and why it is as it is. What will be done about it is in the [roadmap](../ROADMAP.md). No defects are known.

### Shapes kept from the C++ code

Vigil was a C++ program first ([below](#9-history)). Nothing holds these any more but the work: each can be simplified on its own, as long as the
results of the checks on the recordings stay the same.

| Item | Why it is there |
|---|---|
| The tape's records of the calls into the engine, the services, and the interface keep the form of the C interface that is gone (`parts/`): packed records, an interface version of 8, a layout's number | It worked. New tapes can be recorded at any time (`BEHAVIOUR` in `replay.rs`) |
| `identity::Service`'s façade, its views, and digests, and the services script as the utilities' calling convention | The same; the services' references are written in it |
| The engine reproduces MSVC's `std::unordered_map` order (`hashorder`) and `std::sort` (`msvcsort`), and UCRT's `printf` | The order decides record order, ids, alert order, and ties, and the recorded references hold it |
| Expression-for-expression shapes in the ported crates (C++-style `max`/`min`/`clamp`, explicit promotions, index loops; a few clippy lints allowed for them) | They were what made the comparison with C++ possible |
| A registry stand-in in the engine's tests (`vigil-testgen/src/registry.rs`) | Three mirrored tests go through a settings registry; the real one is in `vigil-runtime`, which the engine's crate cannot depend on |
| A hand-written JSON layer instead of `serde` | Byte-identical output needs the C++ number rule and byte strings; zero dependencies |

### Failure handling

| Item | Why | When to revisit |
|---|---|---|
| The engine, the services, the interface, and the runtime's own adapter each restart **once** per game start, then stop | One restart bounds a deterministic failure that would otherwise loop on every frame. A stopped part never stops the others | If a restart is ever seen live |
| A services restart loses the identity state (resolved owners, counters) and the utilities' state (a scheduled `/who`, a party batch); a failed engine's queued log and journal lines are lost | They belong to the part that failed | The same |
| `UiDriver` logs and counts calls from another thread instead of refusing them | Refusing could leave the menu stuck on a host with an unexpected threading model. In the newer versions it is normal with the mod Ixeris, which gives the window a thread of its own (`turns.rs`) | — |

### Validation

| Item | Why | When to revisit |
|---|---|---|
| The services' sessions and the text functions were recorded from C++ and have no `--record` | Nothing has changed there since | With the first change that is meant |
| The probe game is informational in CI | It follows real-time timers and needs a window | Required after a stable streak |
| The two cost budgets are **machine-bound** (`perf.json`), and only a machine with a graphics card compares its frames with the ones drawn in memory | Hosted runners have no usable OpenGL | The development machine's gate |
| A cost budget of 1.10 × catches a regression beyond it, but one near it only usually (3 of 4 runs with a planted one) | Timing noise of a few per cent | — |
| Strict replay does not compare the wall-clock stamps and addresses inside the Status page's log lines | Neither is on the tape, and the lines themselves are compared where they are written | — |
| Nothing presses *Open folder* in a real `Vigil.dll`, and the calls to Windows' own clipboard are proven by review | It would open Explorer, and replace the clipboard, on the machine that runs the tests. What the interface does with a clipboard is tested with one of its own (`use_own_clipboard`) | — |
| Injection into the real game, real monitors, the taskbar, and antivirus products are proven only live ([VALIDATION.md](VALIDATION.md#in-the-real-game)) | A real Lunar Client cannot run in the instruments | — |
| The "Windows denied access to the game process" branch of the launcher is proven by review only | It needs another integrity level or account | — |
| A trace (in a `*.vreplay`) cannot carry non-finite numbers and does not record marks that changed meanwhile | The marks name accounts. The runtime tape has them | — |

### Smaller items

| Item | Why it remains | Suggested next step |
|---|---|---|
| Diagnostics keeps the row label *Engine view* ("direct · N reads") | The label is in every frozen page capture | The next deliberate refresh of the page references |
| `--self-check` passes a runtime with this build's version and build but other bytes | CI compares the hash with the DLL it built, and the extraction verifies the hash at run time | — |
| Rust's `std` adds imports to `Vigil.dll` (`bcryptprimitives.dll`, `api-ms-win-core-synch-l1-2-0.dll`, a few of `ntdll`) | What any Rust code in a DLL brings; recorded by `runtime_perf` | — |
| Immediate-mode layout uses hand-tuned constants per page; focus order follows drawing order | Matches reading order on every page today | Row/column helpers if pages keep growing |
| Fonts embedded as four static faces (~1.6 MB) | GDI renders static faces reliably. Tried on 2026-12-24: files without what Vigil never reads save 0.6 MB, but GDI then draws text a little differently (295 of 300 captures), and the frozen tapes hold the files' sizes | — |
| No code signing | No certificate | Sign releases when one is available; SHA256SUMS meanwhile |

## 9. History

The plans and reports of finished work are not kept beside the code: they said what was true then. All of them are in Git under the tag
[`plans-and-reports`](https://github.com/HungerNet/Vigil/tree/plans-and-reports/docs/history), in `docs/history` and `docs/plans`. What still holds of them is here and in
[DESIGN.md](DESIGN.md). What each version brought is on its [release page](https://github.com/HungerNet/Vigil/releases).

| Versions | What |
|---|---|
| 2.0, then counted anew from 1.0-dev.7 | A new beginning under the name Vigil: new detection, an interface of its own, one file to download |
| 1.0-dev.10 to .36 | From C++ to Rust, one part after the other, each compared with the C++ one before it took over: formats, engine (.18), services (.23), interface (.25), launcher (.31), game runtime (.34), platform (.36) |
| 1.0-dev.37 to .41 | Drawing without old OpenGL; the first start and a simpler interface; installing and updating; Vanilla and Forge 1.8.9 |
| 1.0-dev.42, .43 | Minecraft 1.21.11, then 26.1.2 to 26.4.1 with Vulkan |
| 1.0-dev.44 to .52 | Vigil Mod; Linux and macOS; asking before it connects |
| 1.0-dev.53 to .69 | Rules of combat, checks for modern combat, server profiles, recordings to send; Vigil Inject for Linux and macOS (.58); updates by itself (.61, the mod .65); the code tidied (.66) |
| 1.0-alpha.1 and later | 2026-12-26 |

The last commit with the C++ runtime is `227451b`, with the C++ platform `2d150be`. The repository's recordings from the time of C++ say in their README which build made them.

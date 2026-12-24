# Live validation

For whoever tests a Vigil build in Lunar Client before (or right after) a release. Everything
that can be proven outside the game is proven by CI ([VALIDATION.md](VALIDATION.md)); this page
covers the rest: what is already confirmed in game, what is not, and exactly how to check each
item without guessing.

## 1. Tools for live testing (new in 1.0-dev.9)

| Tool | Where | Use it to |
|---|---|---|
| **Diagnostics report** | Status → Diagnostics → Copy report / Save report | Capture versions, hooks, every signal and the binding behind it, the engine, services and changed settings. No player names, keys or notes. Paste it into the bug report. |
| **Game bindings** | Status → Diagnostics (row and tooltip), and the report | See which Minecraft members are missing and which resolved only through an obfuscated fallback name |
| **Trace recording** | Status → Diagnostics → Record a trace | Record exactly what Vigil saw; a developer replays it with `replay-check --engine` and can turn it into a regression test. Stops itself after 15 min or 64 MB. Contains player names. |
| **Runtime tape** (Rust P9) | `"diagnostics.recordTape": true` in `config.json`, set with the game closed | Record every call between Vigil's runtime and the game, for the first 10 minutes after the game starts (or 256 MB); a developer replays it with `vigil-runtime-harness replay`. One `.vtape` file per game start in `%LOCALAPPDATA%\Vigil\tapes`. Contains player names, chat and server addresses. Set it back to `false` afterwards |
| **Logs** | `%LOCALAPPDATA%\Vigil\logs` | `launcher.log` (new: versions, runtime handshake, failure reasons), `vigil.log`, `runtime.log` (sampler signals, hooks, traces), `detections.log` |
| **Self-check** | `Vigil-<ver>.exe --self-check report.json` | Prove the downloaded file is intact (versions, build IDs, embedded runtime hash) without starting anything |
| **Engine** (Rust P5) | Status → Diagnostics (row and tooltip) and the report's `[Rust engine]` section | See that the Rust engine runs: "Rust", or "Rust · restarted" (it failed once and a fresh one took over with a new session), "stopped" (it failed again: no detection until the game restarts), "unavailable" (it could not start) — with the reason |
| **Engine view** (Rust P5; since the P7D completion) | Status → Diagnostics (row, tooltip and the report's `[Rust engine]` section) | How the interface and the runtime see the engine: "direct · N reads" — both read the Rust engine itself, N counts the runtime's reads — or "off" when no engine runs. (From P5 to the P7D switch release it counted the updates of a checked copy, "N updates · verified".) |
| **Services** (Rust P7A) | Status → Diagnostics (row, tooltip and the report's `[Rust services]` section) | The utilities and identity tools are Rust (the C++ ones were removed at the P7A completion): "Rust · N events · verified" (utility calls and identity sections; what the identity tools show is checked after every change), or "Rust · restarted" (they failed once and fresh ones took over), "stopped" (they failed again: off until the game restarts), "unavailable" (they could not start) — with the reason |

## 2. Status of every live-only system

✅ confirmed in game · ⚠️ implemented and tested outside the game, not yet confirmed in game ·
🆕 new in this version

| # | System | Since | Status | Degrades to |
|---|---|---|---|---|
| L1 | JVM attach, client pump, SwapBuffers hook, menu host screen | 2.0 | ✅ | — |
| L2 | Core sampler signals (positions, rotation, swing, hurt, items, potions, blocks) | 2.0 | ✅ | — |
| L3 | Movement-speed attribute (`generic.movementSpeed`) | dev.7 | ⚠️ | Potion effects / conservative 1.45× |
| L4 | Player skins (faces) | dev.7 | ⚠️ | Initials on a disc |
| L5 | Chat reader | dev.7 | ⚠️ | Auto Who, party detectors, post-game detection unavailable (Status says so) |
| L6 | Fast Buy | dev.7 | ⚠️ | Off |
| L7 | Tab list presence (`getPlayerInfo`) | dev.8 | ⚠️ | NPC rules fall back to UUID/name |
| L8 | Ping (`getResponseTime`) | dev.8 | ⚠️ | Velocity assumes 150 ms |
| L9 | `Entity#isBurning` | dev.8 | ⚠️ | Burning victims not skipped by Velocity |
| L10 | Over-head markers (`RenderManager` view angles) | dev.8 | ⚠️ | Markers skipped |
| L11 | Post-game from chat announcements | dev.8 | ⚠️ | Next world change ends the match |
| L12 | WndProc probe re-hook, overlay-aware IAT patching | dev.8 | ⚠️ | — |
| L13 | The launcher: since Rust P8 `Vigil.exe` is the Rust launcher — fresh start and injection, the version handshake (launcher ↔ running runtime, per-process claim), every failure the game can cause, the window (DPI, drag, Escape, Open logs), the taskbar pin label, antivirus (§6.10) | dev.9; Rust P8 | ✅ 1.0-dev.31 (the Rust launcher): injection into Lunar Client works, every launcher function behaves normally, no regressions, no antivirus warning or block (the user's report). The P8 completion then removed the C++ launcher | The previous release's `Vigil.exe` (the C++ launcher kept for 1.0-dev.31 was removed at the P8 completion) |
| L14 | Keyboard navigation through the game's window procedure (Tab, Enter, arrows) | dev.9 | 🆕 | Mouse |
| L15 | Interface sounds (`PlaySound` inside the game process) | dev.9 | 🆕 | Silent (off by default) |
| L16 | Clipboard import of a file copied in Explorer (`CF_HDROP`) | dev.9 | 🆕 | Imports folder |
| L17 | Trace recording during real play | dev.9 | 🆕 | — |
| L18 | Records, exemptions, saved profiles persist across game restarts | dev.9 | 🆕 | — |
| L19 | Settings reach the engine on the next client tick (EngineConfig sync at the top of each pump) | Rust P1 | 🆕 | — |
| L20 | The Rust engine in shadow mode: no live differences; no effect on the game (frame rate, stability) | Rust P4 | ✅ 1.0-dev.16/17: no differences in the checklist sessions (the user's report; per-session counts not recorded) | Switched off: `"diagnostics.engineShadow": false` in `config.json` (the C++ engine is unaffected either way) |
| L21 | The Rust engine drives Vigil: everything behaves as on the C++ engine; the C++ standby agrees on every frame; no effect on the game | Rust P5 | ✅ 1.0-dev.18 (and dev.19/20, runtime unchanged): *Engine* "Rust" and *Engine parity* "no differences" in every session, nothing took over, no regression (the user's report; per-session counts not recorded; the one-time fallback-switch trial not reported — the switch was then removed) | — (the C++ engine and its switches were removed after this release) |
| L22 | The Rust engine is Vigil's only engine (the C++ engine removed): everything behaves as before; the view is verified after every call; no restart; records persist | Rust P5 completion | ✅ 1.0-dev.22 (run with L23): no regressions (the user's report; per-session counts not recorded) | A failure: a fresh Rust engine with a new session (*Engine* "Rust · restarted"); a second one: no detection until the game restarts, records kept (*Engine* "stopped") |
| L23 | The Rust services run beside the C++ services: no differences on any event; no request of their own; no effect on the game | Rust P6 | ✅ 1.0-dev.22: no service differences, no regressions — "Rust services ready for promotion" (the user's report; per-session event counts not recorded; no difference report, so nothing to classify). The gate of the services switch, met | Off: `"diagnostics.servicesShadow": false` (the C++ services are unaffected either way) |
| L24 | The Rust services drive (the services switch): utilities, lookups and announcements behave as before; the C++ standby agrees on every event; no take-over; no effect on the game | Rust P7A | **Not reported** (1.0-dev.23): the P7A completion proceeded on the user's decision without an L24 report (P7A_COMPLETION_PLAN §1.2). Superseded by **L25**, which carries its checks | — (the C++ services and their switches were removed after this release) |
| L25 | The Rust services are Vigil's only services (the C++ services removed): utilities, lookups and announcements behave as before; what the identity tools show is verified after every change; no restart; no effect on the game | Rust P7A completion | 🆕 | A failure: fresh Rust services (*Services* "Rust · restarted"; players are looked up again as they are seen); a second one: the utilities and identity tools are off until the game restarts (*Services* "stopped") |
| L26 | The Rust interface draws (the UI switch): every page, the HUD, onboarding, search and records behave and look as before; keyboard, sounds, clipboard import and copy, nametag colors; no take-over; the C++ fallback (`diagnostics.cppUi`) draws when asked | Rust P7C | ✅ 1.0-dev.25 (released again as 1.0-dev.28): completed successfully — the switch phase accepted (the user's report; per-session counts not recorded). The gate of the P7C completion, met | — (the C++ interface and `diagnostics.cppUi` were removed after this release, P7C-1) |
| L27 | The Rust interface is Vigil's only interface (the C++ interface removed): everything behaves and looks as on 1.0-dev.25–28; nametag and marker colors follow the theme (now from the Rust theme), also after a theme change with the menu closed; never "restarted"; `diagnostics.cppUi` in `config.json` does nothing | Rust P7C-1 | ✅ the P7C-1 release: passed with no regressions (the user's report; per-session counts not recorded). The gate of the P7D switch, met | A failure: a fresh interface at once (*Interface* "Rust · restarted"; an open menu reopens on Overview); a second one: no menu or HUD until the game restarts — the menu key and `/vigil` answer in chat; detection, chat alerts, the briefing and the highlight continue |
| L28 | The runtime reads the Rust engine (the P7D switch): chat alerts (hover, click to report or to open), the match briefing in chat, the world highlight and markers (threshold, confirmed players, exempt players never), `/vigil <player>`, the "records:" line, settings — all as on the P7C-1 release; `runtime.log` at game close: "runtime queries: N checks, no differences"; the fallback (`diagnostics.viewQueries`) reads the same | Rust P7D | ✅ 1.0-dev.29: no regressions, no runtime query differences reported, the hidden view fallback tested (the user's report; per-session counts not recorded). The gate of the P7D completion, met | A query difference: logged once, `shadow\queries-difference-*.txt` written, the runtime keeps reading the Rust engine (nothing visible). The fallback `"diagnostics.viewQueries": true` reads the checked C++ view instead — the data path of the P7C-1 release |
| L29 | The view and the C++ engine model removed (the P7D completion): everything as on 1.0-dev.29 — detection, chat alerts (hover, click), the chat briefing, the highlight and markers, `/vigil <player>`, Records (confirm, watch, exempt, a note, add by name, remove) and settings; *Engine view* "direct · N reads"; `runtime.log` at game close: "the Rust engine stopped with the game (N frames, M runtime queries, R restarts)"; `diagnostics.viewQueries` in `config.json` does nothing | Rust P7D completion | ✅ 1.0-dev.30: no regressions (the user's report; per-session counts not recorded). P7 complete | A failure: a fresh Rust engine with a new session (*Engine* "Rust · restarted"); a second one: no detection until the game restarts, the Records (marks, notes, profiles) keep working and saving |
| L30 | The game runtime in Rust, beside the C++ one (P9 Stage 1). The C++ runtime drives; the Rust JNI adapter reads the game beside it, read-only, and reports any difference; the tape recorder is available. Three kinds of session: shadow, tape and preview (§6.11) | Rust P9 (1.0-dev.33) | ✅ 1.0-dev.33, 2026-12-22. **Shadow** on Lunar `v2.23.43-2651`: 33,433 pumps, 211,340 steps, no differences. **Tape** and **preview** on `b8fae84/dev`: both tapes replay strictly. One session of each, not two builds each, by the user's decision. Not seen live: §6.11, *Result* | The shadow off: `"diagnostics.jniShadow": false`. The preview: `"diagnostics.runtime"` |
| L31 | The Rust runtime drives (the switch, P9 Stage 2): the L29 checklist and the runtime's surfaces (§6.12); `vigil.log` says "the Rust runtime drives", `runtime.log` never "the runtime failed"; one fallback session (`diagnostics.runtime: 1`, a switch of that release) | Rust P9 (1.0-dev.34) | ✅ 1.0-dev.34, 2026-12-22, on `b8fae84/dev`: no failure, nothing stuttered or missing; the fallback session showed no differences. Not seen live: Fast Buy, a party (§6.12, *Result*) | In that release `"diagnostics.runtime": 1`: the C++ runtime with its shadow (the 1.0-dev.33 configuration) |
| L32 | The Rust runtime is Vigil's only runtime (the C++ one removed, the P9 completion): one session, everything as on 1.0-dev.34; the old switches in `config.json` change nothing; no log line about a shadow or a second runtime (§6.13) | Rust P9 completion (1.0-dev.35) | ✅ 1.0-dev.35, 2026-12-22: no failure, the old switch changed nothing, nothing looked wrong; a new taskbar pin reads "Vigil 1.0-dev.35" (§6.13, *Result*) | A failure: the runtime restarts once, then stops (the game keeps running). A runtime that cannot start: Vigil says so and stays off, and the game goes on; there is no other runtime to take over |
| L33 | `Vigil.dll` is a Rust library (the platform: the start, the window search, the hooks): everything as on 1.0-dev.35, also with your own overlay (§6.14) | Rust P10 Stage 1 (1.0-dev.36) | Passed on 2026-12-23, after three sessions: the user's decision | A hook that fails lets the game's own function run. A start that fails says so, and the game goes on |
| L34 | Vigil saves what is unsaved when the game ends (§6.15) | Rust P10 Stage 2 (1.0-dev.38) | Passed on 2026-12-23 | The game waits for Vigil at most 2 s. `"diagnostics.shutdownHook": false` switches that part off |
| L35 | Vigil installs itself, waits beside the clock, connects to each game, and can be removed (§6.16) | 1.0-dev.39 | Open | The tests use folders of their own and a registry in memory: the real registry, Start menu, icon and notifications are first used here |
| L36 | The first start in four steps, the new Overview, plain evidence, compact alerts, and the new drawing (§6.17) | 1.0-dev.39 | Passed on 2026-12-23 (1.0-dev.41) | As L27: a failure starts the interface anew, a second one leaves it off until the game restarts; detection goes on |
| L37 | Vigil in Vanilla 1.8.9 and in Forge 1.8.9 (§6.18; N7 of docs/plans/GAME_PROFILES.md) | 1.0-dev.40 | Passed on 2026-12-23 (1.0-dev.41) | GitHub plays both by itself with a server of its own (`tests/real-game/play_1_8_9.py`); Hypixel and a real graphics card are first used here. Until it passes, Vigil says "should work" there |
| L38 | Detection after the three corrections: players without a team, landings between two positions, positions that come late (§6.19) | 1.0-dev.41 | Passed on 2026-12-23 (1.0-dev.41) | Compared with the C++ engine's results only with the corrections switched off (`Engine::set_careful`); GitHub plays Vanilla and Forge 1.8.9 with cheating and honest bots. Hypixel's rhythm is first met here |
| L39 | Vigil in Minecraft 1.21.11: Vanilla, Fabric, NeoForge (§6.20; M6 of docs/plans/MC_1_21_11.md) | 1.0-dev.42 | Open | GitHub plays all three by itself with two clients of its own (`tests/real-game/play.py`); Hypixel, Lunar Client's 1.21.11 and a real graphics card are first used here. The checks are on trial until recordings of honest play are clean |
| L40 | Vigil in Minecraft 26.1.2, 26.2, 26.3, 26.4 and 26.4.1: Vanilla, Fabric, NeoForge, Forge (§6.21; docs/plans/MC_26.md) | 1.0-dev.43 | Passed on 2026-12-23 in 26.4.1 (Fabric, Vulkan), but for F11 with the menu open: corrected in 1.0-dev.45 | GitHub plays them by itself (`tests/real-game/play.py`), without a graphics card: a game that draws with Vulkan is first met here |
| L41 | The Vigil mod (§6.22; docs/plans/MOD.md) | 1.0-dev.44 | Passed on 2026-12-23 in Fabric 26.4.1, but for the match: open | GitHub plays it in Fabric, NeoForge and Forge, on Windows and Linux (`tests/real-game/play.py --mod`), without a graphics card and without other mods |
| L42 | Vigil Inject asks before it connects (§6.23; docs/plans/ASK_FIRST.md) | 1.0-dev.47 | Open | The tests play it with a stand-in for the game; a real game, over the whole screen and with other programs that load into it, is first used here |

**Note on L28 and L29 (found in the P9 audit, P9_PLAN G4).** The "at game close" `runtime.log` lines
those items list ("engine host: runtime queries: …" and "the Rust engine stopped with the game …")
cannot appear. They are written only by `Runtime::shutdown()`, which no code calls (docs/TECH_DEBT.md).
Both items passed on the user's report of everything else; neither line is a criterion from now on.
P9 preserves this behaviour. Since P10's Stage 2 (1.0-dev.38) `Runtime::shutdown()` runs when the game ends, and the
second line appears.

## 3. How to validate each item

Before starting: enable Settings → Data → Session journal (default on) and keep Status open in a
second pass. For every ⚠️/🆕 item, record ✅ or ❌ in the checklist (§4) with the evidence named here.

| # | Steps | Expected evidence | If it fails, send |
|---|---|---|---|
| L3 | Bed Wars, drink a Speed potion, sprint-jump for 10 s | Status: *Movement attribute* ok; no Speed evidence on yourself with Settings → General → Analyze yourself on | Report, trace of the 10 s |
| L4 | Open Players in a full lobby | Real faces in halos, not initials | Report (bindings) |
| L5 | Join any game; type in chat | Status → Utilities: *Chat reader* "N lines read" increasing | Report |
| L6 | Turn on Fast Buy, open Quick Buy, left-click an item | Bought with one click; Utilities activity line | Report, `runtime.log` |
| L7 | Bed Wars lobby with shopkeepers | Players roster footer "N NPCs ignored"; shopkeepers absent from Players | Report |
| L8 | Any match | Report: *Player latency* ok; a 200 ms+ player taking knockback produces no Velocity evidence | Report, trace |
| L9 | Stand in fire/lava edge while someone swings nearby | No Velocity evidence on you (Analyze yourself on) | Trace |
| L10 | Confirm a player (or reach High), look at them in first person | Small ring marker above their head | Report |
| L11 | Finish a game (win or lose) | Status: phase *Post-game* until the world changes; no evidence after the announcement | `runtime.log`, trace around the end |
| L12 | Run with OBS/Discord overlay; open and close Vigil 10 times | No freeze or crash; Status: input hook ok | Report, logs |
| L13 | The checklist of §6.10 (since Rust P8: the Rust launcher). In short: (a) run Vigil.exe twice with the game open; (b) with an older Vigil running in the game, run this one; (c) the window, the failures, the pin and the antivirus | (a) "Vigil is already running". (b) "Restart Lunar Client to update" — "Vigil 1.0-dev.8 is running in this game. …" and nothing injected. (c) As §6.10 | `launcher.log` |
| L14 | Open Vigil; press Tab repeatedly, Enter on a page, arrows on a slider and in Players | Focus ring moves in reading order; Enter activates; arrows adjust/select; Esc closes popups then Vigil; the game never receives these keys | Video or description |
| L15 | Settings → Accessibility → Interface sounds On; save a profile; confirm a player | A short quiet tick / two-note sound; nothing on clicks or navigation | — |
| L16 | Export a profile; in Explorer copy the file (Ctrl+C); Records → Saved → Import | "Imported 1 profile"; it opens | The file |
| L17 | Record a 2-minute trace in a match; stop | File in `traces/`; `replay-check --engine` on it reproduces the session's detections | The trace (contains names) |
| L18 | Exempt a friend, confirm someone by name, save a profile; restart the game | All three are still in Records; the friend is listed but never judged | `history/marks.json`, report |
| L19 | Settings → General → Analyze yourself on, sprint-jump low under a slab (or any self-evidence); then switch Checks → Speed off, then Monitoring off; finally restart the game | Evidence on yourself starts as soon as Analyze yourself is on; stops at once when Speed is off; Status says *paused* immediately with Monitoring off; after the restart every setting is as you left it and is applied | Report (changed settings), trace |
| L20 | Every session of this checklist counts. Start **Record a trace** at the beginning of each game (it stops itself after 15 min). During play also: confirm, exempt and watch a few players, add one by name, change a check's sensitivity, start a new session (`/vigil reset`), change worlds. At the end of each session open Status → Diagnostics | *Engine parity* reads "N frames · no differences" with N growing; *Tick cost* and fps as without the shadow (compare with `"diagnostics.engineShadow": false` once); no stutter, no crash. Write N down per session | If it reads "difference found": the report, `shadow\difference-*.txt` and the session's trace (both contain names — send privately). If "stopped": the report (reason) and `runtime.log` |

| L21 | (1.0-dev.18–20, done) Every session of the checklist with *Engine* "Rust" and *Engine parity* — the C++ standby — "N frames · no differences"; the fallback switch once | Met on the user's report (§2) | — |
| L23 | (1.0-dev.22, done) In the same sessions as L22: Auto Who, the party detectors and Fast Buy in Bed Wars; a nicked player met; with a Bordic key, both counters | Met on the user's report (§2) | — |
| L24 | (1.0-dev.23) Not reported; superseded by L25 (§2) | — | — |
| L25 | Every session of this checklist counts. In Bed Wars, turn on Auto Who, the Party Detector, the Party Queue Detector and Fast Buy (join a few lobbies and queues, buy from Quick Buy); turn the skin denicker on and meet a nicked player (any lobby: the owner is looked up by the Rust service, through Vigil's usual HTTPS transport); with your Bordic key and the number denicker on, see a final kill and a bed break of a nicked player. At the start and end of each session open Status → Diagnostics. If your `config.json` holds `"diagnostics.servicesShadow"` or `"diagnostics.cppServices"`, leave them: they do nothing now | *Services* "Rust · N events · verified" with N growing in every session (never "restarted", "stopped" or "unavailable"); `/who`, party and queue announcements (the Party Queue Detector finds queue parties), Quick Buy, the Identity tab (owner, candidates), the "nick → real" chat lines and Utilities → Identity tools (requests, nicked players) exactly as before; *Tick cost* and fps as on dev.22/23. Write N down per session | "restarted", "stopped" or "unavailable": the report (reason) and `runtime.log`. A utility or lookup that behaves differently: the report, `runtime.log` and what you saw (chat lines and names — send privately) |
| L29 | Every session of this checklist counts. Use Vigil as on 1.0-dev.29 (L28): a match with chat alerts (hover, click), the chat briefing, the highlight and markers, `/vigil <name>`; in Records confirm (with reasons), watch, exempt, add a note, add a player by name and remove one; change a check's sensitivity; `/vigil reset` and a world change. Open Status → Diagnostics at the start and the end of each session. Restart the game once in the middle of the release; check that every mark and note is still there. At game close open `runtime.log` | Everything as on 1.0-dev.29: chat alert lines, the briefing, outlines and markers, lookups; marks, notes and profiles persist across restarts. *Engine* "Rust" throughout (never "restarted", "stopped" or "unavailable"); *Engine view* "direct · N reads" with N growing. `runtime.log` at game close: "the Rust engine stopped with the game (N frames, M runtime queries, 0 restarts)". Write N and M down per session | "restarted", "stopped" or "unavailable": the report (reason), `runtime.log` and the session's trace (contains names — send privately). A mark or note lost, or anything that behaves differently from 1.0-dev.29: the report, `runtime.log`, `history\marks.json` (contains names — send privately) and what you saw |
| L30 | The three kinds of session of §6.11: shadow sessions as the release ships; tape sessions with `"diagnostics.recordTape": true` (the first 10 minutes after the game starts are recorded); one preview session with `"diagnostics.runtime": 2` and the tape on. Edit `config.json` with the game closed; set the switches back afterwards | Shadow: Status → Diagnostics, *JNI shadow* says "no differences". Tape: nothing changes in game; one `.vtape` file per game start in `%LOCALAPPDATA%\Vigil\tapes`. Preview: everything as with the C++ runtime |
| L31 | Use Vigil normally on 1.0-dev.34, with no setting changed (§6.12). Cover what L30 did not see: a chat alert (hover, click), the briefing, Fast Buy, Auto Who, a party, `/vigil reset`. Close the game with *Quit Game*. One session with `"diagnostics.runtime": 1` | Everything as on 1.0-dev.33. `vigil.log`: "the Rust runtime drives". `runtime.log`: no line "the runtime failed". Fallback session: "diagnostics.runtime is 1: the C++ runtime drives", and *JNI shadow* "no differences" | "the runtime failed in … restarted": `runtime.log`, and what you were doing. A crash: also Lunar's `hs_err_pid*.log`. Then set `"diagnostics.runtime": 1` to play on with the C++ runtime |
| L32 | One session on 1.0-dev.35 (§6.13): first set `"diagnostics.runtime": 1` in `config.json`, with the game closed; then the checklist of L31 once through: a lobby, a match, the menu by key and by `/vigil`, a chat alert (hover, click), the briefing, the highlight, *Quit Game*. Look at *Tick cost* and the frames per second. Afterwards remove the switch or leave it: it does nothing | Everything as on 1.0-dev.34. `runtime.log`: no line "the runtime failed". `vigil.log` and `runtime.log`: no line about a shadow, a second runtime or `diagnostics.runtime`; Status → Diagnostics has no *JNI shadow* row | `runtime.log`, `vigil.log` and what you were doing. A crash: also Lunar's `hs_err_pid*.log`. To play on: 1.0-dev.34 |
| L33 | A few days of normal use on 1.0-dev.36 or later, at least five sessions, with the steps of §6.14 once each | No freeze, no lost input, no crash. With this, **L12** passes too | `runtime.log`, `vigil.log`, what you were doing, and the name of the overlay. A crash: also Lunar's `hs_err_pid*.log` |
| L34 | On 1.0-dev.38, change a setting and quit within a second: once by *Quit Game*, once by closing the window (§6.15) | The settings are kept. The game closes as fast as before. `vigil.log` ends with "Vigil stopped" | `vigil.log`, `runtime.log`, and how you closed the game |
| L35 | On 1.0-dev.39, install Vigil and let it connect by itself (§6.16) | Each step does what §6.16 says | `%LOCALAPPDATA%\Vigil\logs\launcher.log`, and the step |
| L36 | On 1.0-dev.39, one normal session, and the introduction once (§6.17) | Nothing looks broken, is cut off or stutters | What you saw, best with a screenshot; `runtime.log` |
| L37 | On 1.0-dev.40, one match in Vanilla 1.8.9 and one in Forge 1.8.9 (§6.18) | Both as in Lunar Client | `vigil.log`, `runtime.log`, and the mods in Forge |
| L38 | On 1.0-dev.41, one or two normal matches (§6.19) | No alerts on players who play honestly; cheaters are found as before | `vigil.log`, and the names in any alert that looks wrong |
| L39 | On 1.0-dev.42, one match in 1.21.11 (§6.20) | Nothing looks wrong or stutters; the evidence that is collected fits what was seen | `vigil.log`, `runtime.log`, and the recording |
| L40 | On 1.0-dev.43, one match in one of the 26 versions, best 26.4.1 (§6.21) | As in 1.21.11; the menu and the highlight are drawn as the game is | `vigil.log`, `runtime.log`, a screenshot if something is drawn wrong |
| L41 | On 1.0-dev.44, one match with the mod (§6.22) | As with the injection | `vigil.log`, `runtime.log`, the list of mods; on Linux also the system and the desktop |
| L42 | On 1.0-dev.47, start the game twice with "Ask before connecting" on (§6.23) | Vigil asks, does not disturb the game, and connects only after "Connect" | `launcher.log`, `vigil.log`, and what else you loaded into the game |
| L28 | Every session of this checklist counts. Everything of L27 (use Vigil as usual: pages, Records, search, Settings, the HUD; L14–L16), and in particular what the runtime does itself: (1) **chat alerts** — Settings → Alerts → chat alerts on; get an alert (a real one in a match, or Analyze yourself on and sprint-jump low under a slab): hover it (the check, the confidence, the reasons), click it (with "click to report" on: `/wdr <name>`; off: `/vigil <name>` opens Vigil on them); confirm and watch a player, then see their next alert carry ✖ / ◎; (2) **the chat briefing** — Settings → Alerts → Match briefing "Screen and chat"; start a match with a confirmed, a watched or an earlier-detected player in it: three seconds in, one chat line "Match briefing · N players: …" naming them as the on-screen card does; (3) **the highlight** — a confirmed player is outlined with "Highlight confirmed players" on, not with it off unless above the threshold; change the threshold; exempt a highlighted player: the outline goes at once; the markers follow "Over-head markers"; (4) **`/vigil <name>`** for a player in the game (opens their profile) and for a name not in the game (search); (5) `/vigil reset`, a world change, then an alert: announced once. At game close open `runtime.log`. **Once** (last session): set `"diagnostics.viewQueries": true` in `config.json`, play a few minutes (alerts, the highlight), close the game, set it back | Everything as on the P7C-1 release (L27): chat alert lines (text, hover, click), the briefing line, outlines and markers identical; never an alert announced twice. `runtime.log` at game close: "engine host: runtime queries: N checks, no differences" (N in the thousands); in the fallback session "… (read from the view)". No `shadow\queries-difference-*.txt` in Vigil's data folder. Write N down per session | A `queries-difference` line or file: the file (contains names — send privately), `runtime.log` and the session's trace. Anything that behaves differently: the report, `runtime.log` and what you saw (chat lines and names — send privately) |
| L27 | (the P7C-1 release, done) Every session of this checklist counts. Use Vigil as usual, as for L26: every page and tab, Records (confirm with reasons, watch, exempt, a note, add by name, remove), search, Settings (a slider, a typed value, a key rebinding, a theme, the theme editor, Accessibility), onboarding, the HUD (alerts, the briefing, a utility hotkey notice); L14–L16 on it. Change the theme from Settings (a light one makes it obvious), close Vigil and look at a highlighted player (nametag outline, marker ring); then restart the game and, **without opening Vigil**, look at a highlighted player again. At the start and end of each session open Status → Diagnostics. If your `config.json` holds `"diagnostics.cppUi"`, leave it: it does nothing now | *Interface* "Rust" in every session (never "Rust · restarted"), with its frame time; everything behaves and looks as on 1.0-dev.25–28; the highlight's colors follow the theme in both cases; no chat line saying the menu is unavailable | "restarted", a chat line "Vigil's menu is unavailable…", or anything that behaves differently: the report (its `[Interface]` section), `runtime.log` (the `interface:` lines name the failure) and what you saw (a screenshot helps; names: send privately) |
| L26 | (1.0-dev.25–28, done) Every session of this checklist counts. Use Vigil as usual: every page and tab, a profile's Evidence inspector, Records (confirm with reasons, watch, exempt, a note, add by name, remove), search (a player, a setting, an action), Settings (a slider, a typed value, a key rebinding, a theme, the theme editor, Accessibility), onboarding (search "Replay the introduction"), the HUD (alerts, the briefing, a utility hotkey notice). Run L14–L16 on it (keyboard, sounds, clipboard import of a copied file, a path and JSON text; Copy name and Copy report). At the start and end of each session open Status → Diagnostics. Last session: set `"diagnostics.cppUi": true` in `config.json`, start the game, open Vigil and Status → Diagnostics, then set it back | *Interface* "Rust" in every session (never "took over"), with its frame time; everything behaves as on 1.0-dev.23/24 — presentation as before; nametag colors follow the theme; the last session's *Interface* reads "C++ · fallback" and Vigil works the same | "took over" or anything that behaves differently: the report (its `[Interface]` section), `runtime.log` and what you saw (a screenshot helps; names: send privately) |
| L22 | Every session of this checklist counts (a trace per game; confirm, exempt and watch players, add one by name, change a check's sensitivity, `/vigil reset`, change worlds). At the start and the end of each session open Status → Diagnostics. Restart the game once in the middle of the release | *Engine* "Rust" throughout (never "restarted", "stopped" or "unavailable"); *Engine view* "N updates · verified" with N growing, never "repaired"; records, exemptions, notes and profiles persist across restarts as before (L18); alerts, highlights and the briefing as before; *Tick cost* and fps as on dev.18–20. Write N down per session | "restarted", "stopped", "unavailable" or "repaired": the report (reason), `runtime.log` and the session's trace (contains names — send privately) |

## 4. Per-release checklist

Copy this block into the release's tracking issue and fill it in.

```
Vigil <version> — live validation            tester: ____   date: ____   Lunar build: ____
[ ] Downloaded Vigil-<version>.exe; SHA-256 matches SHA256SUMS
[ ] Vigil-<version>.exe --self-check → "ok": true
[ ] Fresh start: launcher reaches "Vigil is active"; activation card in game
[ ] Status: no issues (or every issue explained below); Diagnostics report saved
[ ] Game bindings: 0 missing   (if not: list them)
L3  movement attribute ......... [ ]     L11 post-game from chat ........ [ ]
L4  skins ...................... [ ]     L12 overlays / re-hook ......... [ ]
L5  chat reader ................ [ ]     L13 launcher (§6.10) ........... [ ]
L6  Fast Buy ................... [ ]     L14 keyboard navigation ........ [ ]
L7  tab list / NPCs ............ [ ]     L15 interface sounds ........... [ ]
L8  ping / Velocity window ..... [ ]     L16 clipboard import ........... [ ]
L9  isBurning .................. [ ]     L17 trace recording ............ [ ]
L10 over-head markers .......... [ ]     L18 records persist ............ [ ]
                                         L19 settings applied live ...... [ ]
L22 Rust engine only ........... [ ]   sessions: __
    Engine row "Rust" in every session, never restarted/stopped ......... [ ]
L25 Rust services only ......... [ ]   sessions: __  events verified: ______  restarts: __
    Utilities used in Bed Wars; a nicked player looked up; counters (key) [ ]
    Services row "Rust" in every session, never restarted/stopped ....... [ ]
L27 Rust interface only ........ [ ]   sessions: __  restarts: __
    Every page, HUD, search, records, settings; L14-L16 on it ........... [ ]
    Interface row "Rust" in every session, never restarted .............. [ ]
    Highlight colors follow the theme (menu closed; after a restart, unopened) [ ]
L13 Rust launcher (P8) ....... [ ]   Windows build: ____  display scale(s): ____  antivirus: ____
    Fresh start → "Vigil is active", closes by itself; activation card ... [ ]
    Again with the game open → "Vigil is already running" ............... [ ]
    Older Vigil in the game → "Restart Lunar Client to update", nothing loaded [ ]
    Game closed while "Coming online" → "The game closed" ............... [ ]
    Window: sharp at every scale, drag, Escape, ×, Open logs, hover ...... [ ]
    Waiting for the game: started Vigil first, then Lunar → found ........ [ ]
    Taskbar pin: label "Vigil <version>", before and after a start ...... [ ]
    Antivirus: no warning, no quarantine (name the product) ............. [ ]
    launcher.log has the start line and nothing unexpected .............. [ ]
L29 Engine model removed ...... [ ]   sessions: __  restarts: __
    Alerts, briefing, highlight, /vigil as on 1.0-dev.29 ................ [ ]
    Records: confirm, watch, exempt, note, add by name, remove; kept after a restart [ ]
    Engine row "Rust", Engine view "direct · N reads" in every session ... [ ]
L28 Runtime reads Rust ......... [ ]   sessions: __
    Chat alerts: text, hover, click (report / open), marks shapes ✖ ◎ ...... [ ]
    Chat briefing ("Screen and chat") names the right players ........... [ ]
    Highlight: threshold, confirmed on/off, exempt never, markers ....... [ ]
    /vigil <name in game> opens the profile; <name not in game> searches  [ ]
    /vigil reset and a world change: no alert announced twice ........... [ ]
L32 Rust runtime only .......... [ ]   sessions: __  "the runtime failed" (runtime.log): __
    No log line about a shadow or a second runtime ...................... [ ]
    Tick cost and frames per second as on the release before ............ [ ]
[ ] One full Bed Wars game: no false detection on legitimate players you know
[ ] Two minutes of sprint-jumping with Analyze yourself on: no evidence on yourself
Notes / failures (attach report, logs, traces):
```

## 5. After validation

* Mark items confirmed in §2 (⚠️ → ✅) in the same pull request that records the checklist.
* A failure gets an issue with the report and, where possible, a trace; once fixed, the trace (or a
  synthetic equivalent) becomes a regression test ([VALIDATION.md](VALIDATION.md) §4).

## 6. When something goes wrong, and the live items in detail

Vigil has one implementation of everything now, so nothing compares it with another one while you play. A
problem in the game is handled in three steps:

1. **Collect.** The Diagnostics report, `runtime.log`, `vigil.log` and what you saw. For a detection: a trace of
   the session (Status → Diagnostics → Record a trace). For anything else Vigil does in the game: a runtime tape
   (§1). Traces and tapes contain names: send them privately.
2. **Reproduce offline.** A trace: `replay-check <trace> <outcome.json> --engine`. A tape:
   `vigil-runtime-harness replay <tape>`. The utilities and identity tools: their events as a script for
   `vigil-services run`. The interface: `vigil-app-preview`. The launcher: `vigil-launcher-harness`. If it matters whether
   the C++ runtime did the same, 1.0-dev.34 still has it (`"diagnostics.runtime": 1`).
3. **Fix** the Rust code, and add the trace, the script or a scene of the probe game as a test (VALIDATION.md §3, §17).

§6.0 to §6.12 are the records of the live items, as they were written for their releases. Until P9 most
releases carried two implementations, and some of the offline programs they name (`VigilShadow`,
`VigilServices`, `VigilPreview`) were C++: they left with the C++ runtime (P9 completion; the last commit that
has them is `227451b`), and so did the switches in `config.json`, except `diagnostics.recordTape`.

### 6.0 Engine parity (L20): the shadow-mode exit criterion of RUST_PLAN P4

RUST_PLAN P4 closes after **one release with no meaningful live differences across the checklist
sessions**, with every observed difference reviewed and classified and no unresolved regression.
How a difference is handled:

1. **Collect.** The difference report (`%LOCALAPPDATA%\Vigil\shadow\difference-<time>.txt`) names
   the frame, the tick and which comparison differed, and holds both engines' full state, the first
   differing line, the configuration and marks, and the last 200 frames. The session's trace is what
   makes it reproducible from the session's start.
2. **Reproduce offline.** Replay the trace through both engines: `VigilShadow --trace <file>
   --config <cfg.json> --marks <marks.json> [--history <players.json>]` (the configuration and marks
   sections of the report saved as files; the history file from the data folder), or `replay-check
   --engine`. A trace holds the frames only — settings or marks changed during the
   session are not in it — so a difference that does not reproduce points at those, at the host (the
   order of host calls, marks or configuration mirroring), or at an input the trace did not capture.
3. **Classify** (RUST_PLAN §6.3) and record it in the release's tracking issue:
   * *expected implementation difference* — documented (e.g. the C++ crash on an unrepresentable
     profile time, P3B report §7);
   * *benign* — no effect on any decision or anything the user sees; masked from the comparison
     with a written reason;
   * *regression* — fixed on the Rust side, with the trace (or a synthetic equivalent) added as a
     test. **Only regressions block P5.**
4. A run stops comparing at its first difference (the engines no longer hold the same state), so a
   session yields at most one difference; the next game start compares afresh.

### 6.1 P5 (L21, 1.0-dev.18–20): the C++ engine beside the Rust engine

The procedure above applies unchanged with the roles exchanged: the Rust engine drives, the C++
engine is the standby, and *Engine parity* counts the frames on which they agreed. The difference
report says "driving engine: Rust". RUST_PLAN P5 closes after **one release with no regression
reports**; every difference is classified as above, and only regressions block the removal of the
C++ engine. Two more things can appear in Diagnostics:

* *Engine* "C++ · took over from Rust": the Rust engine failed during the session (its reason is in
  the report and `runtime.log`) and the C++ engine continued from the same state. Not a regression
  of what you see, but always a bug report: send the report and `runtime.log`.
* *Engine* "C++ · Rust could not start": the DLL's Rust engine refused to start (the reason says
  why); Vigil ran on the C++ engine. Send the report.

**Result (L21).** 1.0-dev.18 (and dev.19/20, whose runtime is unchanged) ran with the Rust engine
driving and no regression report: *Engine* "Rust" and *Engine parity* "no differences" in every
session, nothing took over (the user's report; per-session counts were not recorded; no difference
report exists, so nothing needed classifying). RUST_PLAN P5's live criterion is met.

**The switches of the two-engine releases** — `"diagnostics.cppEngine"` (the C++ engine drives) and
`"diagnostics.engineShadow"` (the engine beside the driving one) — were removed with the C++ engine.
A `config.json` that still holds them keeps them (unknown keys are written back) and they do
nothing.

### 6.2 Since P5 completed (L22): the Rust engine only

There is no second engine to compare with live any more; what remained live was the check of the
view against the Rust engine after every call (*Engine view*, until the P7D completion removed the
view: §6.9), and what remains is the engine's own failure handling (*Engine*). Offline, every build still compares the Rust engine with the C++ engine's recorded
outputs (VALIDATION.md §9, §12). A live problem is handled as in §6: collect (the
Diagnostics report, `runtime.log`, the session's trace), reproduce offline (`replay-check --engine`,
with `--config` when the settings were changed), fix the Rust side and add the trace as a test.

* *Engine* "Rust · restarted": the Rust engine failed (a caught panic, a refused input, another
  configuration than it was given; until the P7D completion also a view it could not be shown through) and a fresh one took over with a new session — as after `/vigil
  reset`. Always a bug report.
* *Engine* "stopped": it failed a second time in this game start; no detection until the game
  restarts. Records, exemptions and notes keep working and are saved.
* *Engine* "unavailable": the Rust engine could not start (the reason says why); no detection until
  the game restarts; Records work.
* *Engine view* "… repaired" (until the P7D completion): a copy of the engine's state differed from
  the engine and was replaced by a complete one. What you saw afterwards was exact; still a bug report.

### 6.3 The services shadow (L23, RUST_PLAN P6)

The procedure of §6.0 applies to the services: the C++ services drive, the Rust services run beside
them, and *Services shadow* counts the events on which they agreed. A run stops comparing at its first
difference and writes `shadow\services-difference-<time>.txt`: the event, the C++ and the Rust result,
and the whole chunk of that pump (the Bordic key masked). Reproduce it offline by running the chunk's
events with `vigil-services run` (the identity events carry everything the C++ service read, so no
trace is needed), classify it (RUST_PLAN §6.3) and, for a regression, fix the Rust side and add the
case to the generator or the fixtures. **Only regressions block the services switch**, which is the
first step of P7. A shadow that stopped (a caught panic, a refused chunk, more than 4 096 identity
events between two pumps, above its cost budget) is a bug report too, but never affects Vigil.

**Result (L23).** 1.0-dev.22 ran the shadow with no service difference and no regression (the user's
report, with L22): the gate of the services switch is met. Since the switch, the P6 shadow is the
fallback mode's (`"diagnostics.cppServices": true`).

### 6.4 The services switch (L24, RUST_PLAN P7A)

The roles are exchanged: the Rust services drive — the utilities call by call, the identity tools as
the Rust service with its own worker, sending its requests through Vigil's usual HTTPS transport — and
the C++ services run beside them as the **standby**: the C++ utility objects receive every call, and a
C++ identity service replays every section the Rust one ran; *Services* counts the events on which
they agreed. What the UI shows of the identity tools is a copy of the Rust state, checked after every
section. The procedure of §6.0 applies with these differences:

* A **difference** writes `shadow\services-difference-<time>.txt` ("Driving: the Rust services"; the
  event, both results, the last comparisons; the key masked) and stops the standby; **the Rust services
  keep driving** — what you see is still exactly what they decide. Reproduce the identity events with
  `vigil-services run`; classify; a regression is fixed on the Rust side.
* *Services* "C++ · took over from Rust": the Rust services failed (a caught panic, a refused call, a
  panic on the Rust worker, a copy of the state that did not match) and the C++ services continued from
  the Rust state — the lookup the Rust worker had in flight is sent again. Always a bug report: the
  report and `runtime.log`.
* *Services* "C++ · Rust could not start": the Rust services refused to start (the reason says why);
  Vigil runs as in 1.0-dev.22.

RUST_PLAN P7A's live criterion is **no regression for one release**; then the C++ services are removed
(P7A completion).

**Result (L24).** Not reported for 1.0-dev.23. The P7A completion proceeded on the user's decision
(P7A_COMPLETION_PLAN §1.2); L25 carries L24's checks.

### 6.5 Since P7A completed (L25): the Rust services only

The C++ services, the standby, the fallback mode and the P6 shadow were removed; the two hidden
settings do nothing (a `config.json` that holds them keeps them). *Services* reads "Rust · N events ·
verified": N counts the utility calls the Rust services answered and the identity sections they ran,
and every section's copy of the state was checked. There is nothing to compare live and nothing to
fall back to; the procedure of §6.0 changes accordingly:

* *Services* "Rust · restarted": the Rust services failed once (a caught panic, a refused call, a
  panic on the Rust worker, a copy of the state that did not match) and fresh ones took over — a
  scheduled `/who` or a party being collected is forgotten, and nicked players are looked up again as
  they are seen. Always a bug report: the report and `runtime.log`.
* *Services* "stopped" (a second failure) or "unavailable" (they could not start): the utilities and
  identity tools are off until the game restarts. A bug report.
* A utility or a lookup that behaves differently from 1.0-dev.22/23 is a regression: describe it, send
  the report and `runtime.log`; it is reproduced offline (`vigil-services run` on the services script)
  and fixed in Rust.

### 6.6 The UI switch (L26, RUST_PLAN P7C)

The Rust interface draws every page, the HUD, onboarding, search and records; the C++ interface is
initialized beside it and follows it without drawing (its theme colors the nametags), ready to take
over. Diagnostics → *Interface* says which one draws, how many frames and their average and peak time;
the diagnostics report has an `[Interface]` section. Offline, both interfaces drew the same pixels and
did the same things on every page, workflow and key sequence of the instruments (VALIDATION.md §15) —
live checks what the harness cannot reach: the game's window procedure and GL context, real sounds,
the real clipboard, the nametags, long sessions.

* *Interface* "C++ · took over from Rust": the Rust interface failed (a caught panic or a refusal) and
  the C++ interface draws for the rest of that game start. Always a bug report: the report and
  `runtime.log` (the log line names the failure).
* *Interface* "C++ · Rust could not start": the library refused to create the interface (the log says
  why); the C++ interface draws. A bug report.
* `diagnostics.cppUi` (hidden, in `config.json`) selects the C++ interface from the next start — the
  fallback for this release. It is removed with the C++ interface at the P7C completion.
* Anything that behaves differently from 1.0-dev.23/24 is a regression: describe it with a screenshot
  if you can, send the report and `runtime.log`; it is reproduced in `VigilPreview` (`--ui compare`)
  and fixed in Rust.

### 6.7 Since P7C-1 (L27): the Rust interface only

L26 completed successfully on 1.0-dev.25 (released again as 1.0-dev.28): the switch phase was
accepted. At P7C-1 the C++ interface, its fallback mode and the take-over were removed; the hidden
`diagnostics.cppUi` does nothing (a `config.json` that holds it keeps it). Diagnostics → *Interface*
reads "Rust" with its frames and frame time; offline, every page, workflow, key sequence, search query
and settings declaration is compared with the C++ interface's frozen references (VALIDATION.md §15).
There is nothing to fall back to, so the procedure of §6.0 changes:

* *Interface* "Rust · restarted": the interface failed once (a caught panic or a refusal) and a fresh
  one replaced it at once; an open menu reopened on Overview (where you were in the menu is lost; your
  records and settings are not). Always a bug report: the report and `runtime.log` (the `interface:`
  line names the failure).
* No menu, and the chat says "Vigil's menu is unavailable until the game restarts": the interface
  stopped after a second failure (or could not start). Detection, chat alerts, the match briefing,
  alert sounds and the world highlight continue. A bug report: `runtime.log` and the diagnostics report
  of the next start.
* The world highlight's colors now come from the Rust theme. A wrong color (or a light grey ring and
  verdict: the library refused the colors, logged once) is a regression.
* Anything that behaves differently from 1.0-dev.25–28 is a regression: describe it with a screenshot
  if you can, send the report and `runtime.log`; it is reproduced in `vigil-app-preview` and
  fixed in Rust.

### 6.8 The runtime reads the Rust engine (L28, RUST_PLAN P7D)

L27 passed with no regressions on the P7C-1 release. In the P7D switch the runtime's own work — chat
alerts, the chat briefing, the world highlight and its hook, `/vigil <player>`, the "records:" log
line, and the engine settings' declaration and configuration — reads the **Rust engine** through ABI 7
queries instead of the C++ view. The view stays for this release as the **checked reference**: after
every engine call the host builds the same answers from the view and compares them field by field
(floats by bits). Offline, the queries equaled the view after every call of the instruments, and the
runtime's decisions on them equaled the pre-switch runtime's on the view, output for output
(VALIDATION.md §12). Nothing in the interface changed; Diagnostics has no new row.

* At game close `runtime.log` reads `engine host: runtime queries: N checks, no differences`. N counts
  host calls compared (one per frame and per settings, marks or session change).
* `engine host: the runtime's queries differ from the view in …` (once) and a file
  `shadow\queries-difference-<time>.txt` in Vigil's data folder: the comparison found a difference and
  stopped; the runtime kept reading the Rust engine. Always a bug report: the file (both answers;
  contains names — send privately), `runtime.log` and the session's trace.
* `diagnostics.viewQueries` (hidden; `true` in `config.json`, read every pump) makes the runtime read
  the view's answers — the data path of the P7C-1 release and earlier. The close line then ends "(read
  from the view)". Removed with the view at the P7D completion.
* An engine that **stopped** (two failures in one game start) now gives the runtime no players: no
  highlight, and `/vigil <name>` searches instead of opening a profile. Before, the stopped engine's
  last state stayed highlighted (P7D_PLAN §6, D1). Never seen in normal play.
* Anything the runtime does differently from the P7C-1 release (a chat alert's text, hover or click, the
  briefing line, an outline, a marker, a lookup) is a regression: send the report, `runtime.log` and
  what you saw; it is reproduced with `VigilShadow --runtime` on the session's trace.

### 6.9 The view and the engine model removed (L29, RUST_PLAN P7D completion)

L28 passed on 1.0-dev.29: no regressions, no runtime query differences, the hidden fallback tested.
The P7D completion removed what that release kept as the checked reference: the C++ view of the
engine, its digests and checks, the hidden fallback (`diagnostics.viewQueries`) and the C++ engine
model under it (the C++ `Engine`, its declaration, the C++ marks store, saved profiles and outcomes).
The interface and the runtime read the Rust engine directly, as they did on 1.0-dev.29; the user's
marks are edited on the Rust engine as before, and when no engine runs (stopped or unavailable) the
interface's own marks store saves them. Offline, every instrument ran against its frozen reference:
the engine through the host on 1 008 sessions (`host-sessions.txt`), the runtime's outputs
(`runtime-outputs.txt`), the full engine state under 416 configurations and 1 000 generated sessions,
every page, workflow and setting declaration (docs/RUST_P7D_COMPLETION_REPORT.md).

* *Engine view* now reads "direct · N reads" (N: the runtime's reads, answered by the Rust engine);
  "off" when no engine runs. It never says "verified" or "repaired" any more.
* At game close `runtime.log` reads `the Rust engine stopped with the game (N frames, M runtime
  queries, R restarts)`. There is no `queries-difference` file any more.
* `"diagnostics.viewQueries"` in an older `config.json` stays there (unknown keys are written back) and
  does nothing.
* Anything that behaves differently from 1.0-dev.29 is a regression: send the report, `runtime.log`
  and what you saw; it is reproduced with `replay-check --engine` on the session's trace.

### 6.10 The Rust launcher (L13, RUST_PLAN P8)

Since the P8 switch `Vigil.exe` is the Rust launcher (`rust/crates/vigil-launcher`), drawing its window
with the Rust toolkit (`vigil-ui`). It does what the C++ launcher did, with the same messages, files, log
lines and kernel objects, and draws the same pixels: offline, the launcher instruments compared the two
on 44 flow scenarios against a probe game with `Vigil.dll`'s own handshake code, the self-check on 10
intact and damaged executables, 49 window states at five display scales (245 captures, 0 differing
bytes), the window score and every user-visible string (docs/RUST_P8_REPORT.md). What cannot be proven
offline is the real game: injection into Lunar Client, the real runtime's handshake, the window on real
monitors, the taskbar and antivirus products. That is **L13**, and P8 is not complete until it passes.
`Vigil.dll` is unchanged but for how it signals the launcher (the same events, now through one
function in `runtime_guard.cpp`, since P10 `vigil-handshake`).

**Have ready:** this release's `Vigil-<version>.exe`; an earlier release's `Vigil-<earlier>.exe` (for
item 4; 1.0-dev.30 when L13 was first run); Lunar Client 1.8.9. If an item fails, run the previous
release's `Vigil.exe` the same way and note whether it behaves differently — that tells a launcher
regression from anything else. (For 1.0-dev.31 the C++ launcher of the same build was the CI artifact
`vigil-launcher-cpp`; it was removed at the P8 completion.)

| # | Do | Expect |
|---|---|---|
| 1 | `Vigil-<version>.exe --self-check report.json` | Exit code 0; `"ok": true`; six checks pass |
| 2 | Close Lunar Client. Start Vigil first, then Lunar Client 1.8.9 | The window opens centred and fades in: "Starting Vigil"; *Preparing Vigil* done ("Version <version>"); *Finding Lunar Client* spins with "Start Minecraft 1.8.9 in Lunar Client"; footer "Keep this window open until Vigil is active." When the game window appears: "Found the game", "Loaded", "Waiting for the game to finish loading", then **"Vigil is active"** with "Press <your menu key> in game, or type /vigil in chat." and a shrinking bar; the window closes by itself about 3 s later. In game: the activation card |
| 3 | With the game still open, run the same `Vigil-<version>.exe` again | **"Vigil is already running"**, *Starting inside the game* "Already running", the same "Press …" line; closes by itself. Nothing new in game; `launcher.log`: `a Vigil runtime is already loaded: <version> (build <id>)` |
| 4 | Restart Lunar Client; load Vigil with **`Vigil-1.0-dev.30.exe`** (the previous release, the C++ launcher); then run this `Vigil-<version>.exe` | **"Restart Lunar Client to update"** in red; *Starting inside the game* failed, "Vigil 1.0-dev.30 is running"; message "Vigil 1.0-dev.30 is running in this game. Close Lunar Client, start it again, then run Vigil <version>."; buttons *Open logs* and *Close*. Nothing is loaded: in game the 1.0-dev.30 interface stays (Status shows 1.0-dev.30) |
| 5 | On the failure window of item 4: hover the buttons and ×; click *Open logs*; drag the window by its background; press Escape. Open it again and click *Close* | Hand cursor and highlight on the buttons and ×; Explorer opens `%LOCALAPPDATA%\Vigil\logs`; the window follows the drag; Escape and *Close* close it |
| 6 | Restart Lunar Client. Run Vigil and **close the game** while the window shows "Waiting for the game to finish loading" (if the timing cannot be hit, note it and skip) | **"The game closed"**, "Lunar Client exited before Vigil finished starting." |
| 7 | Start Vigil with the game closed and click × while it waits | The window and the process end at once (no `Vigil.exe` left in Task Manager) |
| 8 | At a second display scale (Settings → Display → Scale, e.g. 125 % or 150 %; sign out if Windows asks), item 2 again | Text and icons sharp, the layout as at 100 % (the window is 480 × 340 at 100 %) |
| 9 | Pin `Vigil-<version>.exe` to the taskbar (or keep a pin of an earlier version of the same file path), start Vigil from it once | The pin's tooltip and name read "Vigil <version>", already before that start (up to 1.0-dev.34 a new pin read "Vigil 1.0-dev" until then); `launcher.log`: `updated a pinned taskbar label to Vigil <version>` |
| 10 | Antivirus: the download, the first start and the injection with Microsoft Defender (and the antivirus you normally use, if another) | No warning, block or quarantine. Name the product and its version |
| 11 | `launcher.log` after the items above | Each start begins with `Vigil.exe <version> (build <id>) starting`; no line you cannot explain (`could not inspect pinned taskbar shortcuts (error 2)` only means there is no pinned-taskbar folder; it is harmless and the C++ launcher wrote it too) |

**Optional:** Lunar Client run as administrator with Vigil not elevated → "Vigil could not reach the
game" ("Windows denied access to the game process. …"). Not reproducible offline.

**Pass:** items 1–5 and 7–11 as expected (6 when the timing can be hit; 8 on a second scale when one is
available). Any difference from the expectations above is a regression: send `launcher.log`, a screenshot
of the window and whether the previous release's `Vigil.exe` behaves the same.

**Result (L13).** Passed on **1.0-dev.31** (the user's report): injection into Lunar Client works, every
launcher function behaves normally, no regressions, no antivirus warning or block. The P8 completion
([P8_COMPLETION_PLAN.md](../P8_COMPLETION_PLAN.md), [RUST_P8_COMPLETION_REPORT.md](RUST_P8_COMPLETION_REPORT.md))
then removed the C++ launcher, its toolkit (`src/ui`) and the C++ side of the launcher instruments; the
instruments check the Rust launcher against the frozen references. The completion adds **no live item**:
`Vigil.exe` and `Vigil.dll` behave exactly as on 1.0-dev.31 (the DLL's imports and size unchanged; the
launcher's only code change is where its panic boundaries live, now unit-tested). This checklist stays
the launcher's per-release regression check (L13 in §5).

### 6.11 The Rust game runtime beside the C++ one (L30, RUST_PLAN P9 Stage 1)

1.0-dev.33 carries two game runtimes. The **C++ runtime drives**, exactly as in 1.0-dev.32. The Rust one is
complete and, offline, does the same thing call for call in a test game (docs/RUST_P9_REPORT.md). What
only Lunar Client can show is that the same holds with Lunar's real classes, names and players. L30 collects
that evidence. It decides whether 1.0-dev.34 lets the Rust runtime drive.

**Done on 2026-12-22** (*Result*, below). Session 2, the tape, still works the same way and is here for a later fix
that needs one; the shadow, the preview and their two switches left with the C++ runtime.

**The switches** are in `%LOCALAPPDATA%\Vigil\config.json`, under `"settings"`. Edit the file with the game
closed; a change takes effect at the next game start.

| Switch | Default | Meaning |
|---|---|---|
| `diagnostics.jniShadow` | `true` | The Rust adapter reads the game beside the C++ runtime and compares |
| `diagnostics.recordTape` | `false` | Records a tape of the runtime's traffic with the game |
| `diagnostics.runtime` | `0` | `0` and `1`: C++ drives. `2`: Rust drives (the preview) |

**The shadow does not run while a tape records**, or in the preview, so the sessions are separate:

| # | Session | Settings | Do | Expect |
|---|---|---|---|---|
| 1 | **Shadow** (two or more matches) | As shipped | Play normally. Open Status → Diagnostics at the end | *JNI shadow* says "no differences". A difference stops the shadow (the game is unaffected) and writes a file in `%LOCALAPPDATA%\Vigil\shadow`: send it |
| 2 | **Tape** (enough game starts to cover the list below) | `"diagnostics.recordTape": true` | The list below. Only the **first 10 minutes** after each game start are recorded (or 256 MB), so restart the game for each part | Nothing changes in game. One `.vtape` file per game start in `%LOCALAPPDATA%\Vigil\tapes` |
| 3 | **Preview** (one or more game starts) | `"diagnostics.runtime": 2` and `"diagnostics.recordTape": true` | The list below, briefly | `vigil.log` says `diagnostics.runtime is 2: the Rust runtime drives`; Status → Diagnostics has no *JNI shadow* row. Everything as with C++: no crash, no stutter, no missing message |
| 4 | Afterwards | Set `runtime` to `0` and `recordTape` to `false` | Start the game once | The C++ runtime drives again |

**The list** (sessions 2 and 3):

* Alerts: the chat line, its hover text, a click with *click to report* on and off; the briefing in chat.
* The highlight and its markers on a flagged, a confirmed and a watched player.
* The menu: open with its key; close with Escape; close because another screen replaces it.
* `/vigil`, `/vigil help`, `/vigil status`, `/vigil search <text>`, `/vigil <player>`, `/vigil reset`, and every page.
* Enter in chat with an ordinary message, the utilities' shortcuts, F11 and F2 with the menu open.
* Auto Who, both party detectors, Fast Buy, a nicked player.
* Status → *Trace recording* on and off, *Copy report* and *Open folder* (not exercised offline).
* A world change, and a server other than Hypixel with "Run outside Hypixel" off, then on.
* The end of a session: in at least one tape session, quit the game normally (*Quit Game*) and in another close its
  window (Alt+F4), both **before the 10 minutes are over**. The tape then shows what the game sends its window as it
  closes, which P10 needs.
* The open items L3–L12 of §2, where they come up.

**Send** the tapes, `runtime.log`, `vigil.log` and the Lunar build numbers **privately**: a tape holds player names, chat
lines and server addresses. The Bordic key and the Windows user name are masked.

**Pass:** 0 shadow differences (the shadow also compares which game members each runtime
found); the preview behaves as C++ does. The tapes are then replayed against the Rust runtime (Stage 2's gate:
`runtime_parity.py live`, [VALIDATION.md](VALIDATION.md) §17), which also lists what no tape contains.

**Result** (1.0-dev.33, 2026-12-22):

| Session | Lunar build | Result |
|---|---|---|
| Shadow, 10 minutes of SkyWars in the log | `v2.23.43-2651` | 33,433 pumps, 211,340 steps, no differences. The Rust reads cost 0.43 × of the C++ ones |
| Tape, 208 s: a lobby, two SkyWars games, the highlight | `b8fae84/dev` | 8,501,520 calls equal in order and value |
| Preview, 321 s: the menu, 4 `/vigil` commands, chat, trace recording on and off, *Copy report*, *Open folder*, a server other than Hypixel | `b8fae84/dev` | Never restarted; the tape replays twice with the same outcome, 6,700,820 calls |

Both runtimes found the same 175 game members. **Not seen live**: a chat alert and its click, the briefing, Fast Buy,
Auto Who, a party, a nicked player, *Report* in the menu, `/vigil reset`, F2 and F11, the menu replaced by another
screen, the game closing. On the C++ side the menu and the commands are not on a tape either: there the two
runtimes were compared in the probe game only. L31 covers these.

A tape reached its 256 MB limit after 3.5 to 5.5 minutes, before the 10 minutes were over: keep a session that must
include the game's end under 3 minutes.

### 6.12 The Rust game runtime drives (L31, RUST_PLAN P9 Stage 2)

In 1.0-dev.34 the **Rust runtime drives**, and nothing should look or feel different. No setting needs changing: a
`config.json` in which `diagnostics.runtime` is missing or `0` now means Rust.

1. **Which runtime drives**: `%LOCALAPPDATA%\Vigil\logs\vigil.log` says "the Rust runtime drives" at every game start.
2. **Play normally**, several games. Cover what L30 did not see (above) when it comes up. Quit once with *Quit Game*.
3. **Afterwards**, `runtime.log` must not contain "the runtime failed". One such line followed by "restarted" means
   that Vigil recovered; "stopped until the game restarts" means that it switched itself off and left the game running.
4. **The fallback**, one short session: with the game closed, set `"diagnostics.runtime": 1`. `vigil.log` says
   "diagnostics.runtime is 1: the C++ runtime drives", and Status → Diagnostics shows *JNI shadow* "no differences".
   Set it back to `0`.

**Pass:** everything as on 1.0-dev.33, no "the runtime failed", no crash or stutter. One Lunar Client build is enough
(P9_PLAN §8). L31 decided whether 1.0-dev.35 removes the C++ runtime.

**Result** (1.0-dev.34, 2026-12-22, Lunar `b8fae84/dev`): **passed**.

| Session | Result |
|---|---|
| Normal play, 5 minutes: lobbies, one SkyWars game, the menu by key and by `/vigil`, the highlight | "the Rust runtime drives"; no failure in `runtime.log`. The user saw a valid briefing, hovered over a chat alert and clicked it, and Auto Who worked; nothing stuttered, looked wrong or was missing |
| Fallback, 1 minute: a lobby and the menu | "diagnostics.runtime is 1: the C++ runtime drives"; *JNI shadow* "no differences"; the Rust reads cost 0.40 × of the C++ ones |

**Not seen live**, by the user's decision: Fast Buy and a party. The probe game covers both on the Rust runtime (scripts
`bedwars` and `queue`). A nicked player did not come up, and `/vigil reset` was not reported on.

### 6.13 The Rust game runtime only (L32, the P9 completion)

1.0-dev.35 removes the C++ runtime, the live shadow and the two switches `diagnostics.runtime` and
`diagnostics.jniShadow`. The Rust runtime is the one that has driven since 1.0-dev.34, and offline it still makes
the C++ runtime's calls, one for one, on the frozen tapes (docs/RUST_P9_COMPLETION_REPORT.md). Nothing should look or feel
different. What only a live session can show is that nothing else in the DLL depended on what left.

One session is enough, on one Lunar Client build:

1. **Before the first start**: pin `Vigil-1.0-dev.35.exe` to the taskbar and hover over the button. It must read
   "Vigil 1.0-dev.35" at once (TECH_DEBT). Then, with the game closed, set `"diagnostics.runtime": 1` in
   `config.json`, under `"settings"`. In 1.0-dev.34 it chose the C++ runtime; now it must change nothing.
2. **Play** the checklist of L31 (§6.12) once through: a lobby and a match; the menu by its key and by `/vigil`;
   a chat alert, hovered and clicked; the briefing; the highlight. Quit with *Quit Game*.
3. **Compare** *Tick cost* (Status → Diagnostics) and the frames per second with 1.0-dev.34.
4. **Afterwards** look at `%LOCALAPPDATA%\Vigil\logs`: no "the runtime failed" in `runtime.log`; no line about a shadow or a
   second runtime in `runtime.log` or `vigil.log`; the switch is still in `config.json` (unknown keys are kept).

**Pass:** everything as on 1.0-dev.34, no crash or stutter. **P9 is complete when L32 passes.** If it fails, 1.0-dev.34
has both runtimes and reads the same files.

**Result: passed on 2026-12-22**, on the released 1.0-dev.35 (the download's checksum matches), one Lunar Client build.

| Session | What was seen |
|---|---|
| Normal play, 3 minutes: a lobby, two SkyWars games, the menu by key and by `/vigil`, the highlight's hook; then the user closed the game | No failure or restart in `runtime.log`; no line about a shadow, a second runtime or `diagnostics.runtime`, which was 1 and stayed in `config.json`; no other setting changed. The user: nothing looked wrong |
| The taskbar pin, made before the first start | Reads the full version number |

**Not reported on**: a chat alert's hover and click, and *Tick cost*. L31 covered the first on the same runtime; the cost is held by
`runtime_perf`. A watcher outside the game saw the window go and the process end 2.4 s later with exit code 0.

**With this, P9 is complete.**

### 6.14 The platform in Rust (L33, RUST_PLAN P10 Stage 1)

In 1.0-dev.36 `Vigil.dll` has no C++ left: the thread that starts Vigil in the game, the search for the window and the two hooks
(input and frame) are Rust. Offline they make the C++ platform's decisions, also beside a test overlay in every order
([report](RUST_P10_REPORT.md)). What only live use can show is your own overlay, your graphics driver, and days instead of minutes.

Use Vigil as usual for a few days, at least five sessions. Once in them:

1. **Fullscreen** on and off five times (F11), then open the menu.
2. **The overlay** you normally use (Discord, Steam, NVIDIA, Medal or another): open and close it, and Vigil's menu, a few times (**L12**).
3. **A character outside your system's code page** in the chat field, for example Ω or あ: it must appear as typed (up to 1.0-dev.35
   it became "?"). Delete it again.
4. **Start `Vigil.exe` a second time** in the same game: it says that Vigil is already running, and the first one goes on.

**Pass:** no freeze, no lost input, no crash. A crash counts against Vigil when Java's crash log (`hs_err_pid*.log` in the game
folder) names `Vigil.dll`, or when the same steps do not crash without Vigil. If it fails, 1.0-dev.35 reads the same files.

**Result:** open; 1.0-dev.36 is released since 2026-12-22. First session 2026-12-23: the user's overlay, Ω and Fast Buy work. Two
faults, both fixed for 1.0-dev.37:

* After F11, Status said *Input hook* "missing" although every menu key arrived. The overlay hooks the new window after Vigil, and
  Status asked whether Vigil was *in front* instead of whether messages reach it. As old as the Status row.
* The second start "doesn't work correctly". Both times `launcher.log` has the right decision ("a Vigil runtime is already loaded").
  The message could stay behind a borderless fullscreen game, and closes by itself after 3 s; it now comes to the front.

Second session, on 1.0-dev.37, the same day: both are confirmed fixed (the second start shows "Vigil is already running"; F11 five times
with the overlay open). The four steps above are done; three ordinary sessions are left, and:

1.0-dev.37 brings one more change to try once (open): turn *Click to report* off (Settings, Alerts) and click an alert. The chat closes and
Vigil opens on the player. Up to 1.0-dev.36 the game sent `/vigil <name>` to the server instead.

Third session, on 1.0-dev.38, the same day: the click on an alert works as it should. **Passed** by the user's decision after three
sessions instead of five; there was no freeze, no lost input and no crash in them.

### 6.15 The game close (L34, RUST_PLAN P10 Stage 2)

Up to 1.0-dev.37 a setting changed in the last second before the game closed was lost, and so was the player history of the last minute.
In 1.0-dev.38 Vigil saves both when the game's window closes and when Java ends.

1. Change a setting in the menu and quit within a second by *Quit Game*. Start the game again: the setting is kept.
2. The same, but close the game's window instead.
3. Look at how fast the game closes. It must feel as before.
4. `%LOCALAPPDATA%\Vigil\logs\vigil.log` ends with "Vigil stopped" after each. If the client ends its process without telling Java, that
   line is missing and the settings are kept all the same; the item then passes, and the note says so.

**Pass:** nothing is lost and nothing is slower. If closing hangs, set `"diagnostics.shutdownHook": false` in `config.json`, or
go back to 1.0-dev.37.

**Result: passed on 2026-12-23**, on 1.0-dev.38. The user: settings survive *Quit Game* and closing the window, and the game closes as
fast as before. `vigil.log` ends with "Vigil stopped". What the logs cannot show: they hold one session, whose last saved setting is 46 s older
than its end, so a change in the last second rests on the user's word and on the probe game's test (`runtime_ends`).

### 6.16 Installing (L35, docs/plans/INSTALLING.md)

About ten minutes, with the game closed at first. If a step does not do what it says: `launcher.log`.

1. Start the downloaded `Vigil-<version>.exe`. It asks whether to install Vigil. **Only this time**: the known window. Close it, start the file again, and
   **Install**, with "Connect by itself" ticked. The window comes back, now from its new place.
2. Close the window. The V is beside the clock (maybe under the small arrow); the text at the mouse says "Waiting for Minecraft 1.8.9".
3. Start Lunar Client 1.8.9. Vigil is in the game without a click. Close the game and start it again: again.
4. Start another version, for example 1.20: nothing happens in the game; the menu of the V says which version is open.
5. Sign out of Windows and in again: the V is there. In its menu switch "Start with Windows" off and on: Task Manager's list of autostart apps
   follows.
6. In the V's menu choose "Look for a new version now": it says that Vigil is up to date. (Once a newer version is out: a notification, and a
   click leads to its download page.)
7. In Windows' settings, Apps, find Vigil with its version, and uninstall it, without the data. The V is gone, the entry in the Start menu too, and
   `%LOCALAPPDATA%\Vigil\config.json` is still there. Install it again if you like it.

**Result:** in part, on 2026-12-23. The user: installing works. `launcher.log`: installed at 16:30, waiting from 16:31, and connected again to the
next game (steps 1 to 3). Open: another version of Minecraft, signing in to Windows, the look for a new version, uninstalling (steps 4 to 7).

### 6.17 The first start and the interface (L36, docs/UI_UX.md)

1. Settings, "Replay the introduction": go through the four steps. In the second one a sample alert appears; the key that it names opens the sample player.
2. Play one normal match. Look at an alert, at Overview, and at one player's evidence.
3. Press the menu key while the menu is open: it closes.
4. Compare the game with 1.0-dev.38: as smooth with the menu closed, and at least as smooth with it open. Nothing of the game looks different after
   the menu was open (colours, the hotbar, the hand).

**Pass:** everything can be read, nothing flickers, and the game looks and runs as before.

**Result:** in part, on 2026-12-23. The user: the introduction works, and it looks great. Open: a match (step 2).

### 6.18 Vanilla and Forge 1.8.9 (L37, docs/plans/GAME_PROFILES.md)

One match in each, about ten minutes together.

1. Start Minecraft 1.8.9 from Mojang's launcher. An installed Vigil connects by itself; otherwise start `Vigil.exe`.
2. Status says "Minecraft 1.8.9" (Vanilla or Forge) and "should work".
3. Play one match on Hypixel. The players around you are in the roster with their names, chat alerts can be hovered and clicked, and the highlight,
   if a player is highlighted, is drawn at the right place.
4. Open and close the menu a few times: the mouse and the keys belong to the menu, afterwards to the game. The game's picture is as before.
5. Close the game: it closes as fast as without Vigil.
6. The same in Forge 1.8.9, best with the mods that you would normally use.

**Pass:** everything as in Lunar Client.

**Result:** not run yet.

On 2026-12-24 the released 1.0-dev.47 ran in Lunar Client 1.8.9 with its Forge, in a world of its own: no issues, none of 60 clicks lost, F11 four times,
and Alt+F4 with the menu open. One fault: Status called it "Forge 1.8.9" and not "Lunar + Forge 1.8.9". Corrected after 1.0-dev.47.

### 6.19 Detection after the three corrections (L38)

One or two normal matches on Hypixel, in any of the three clients.

1. Play as always. BHop, Speed and Scaffold are the checks that changed.
2. If somebody gets an alert from one of them, watch them for a moment, or look at the evidence: does it fit?
3. In a mode with teams, your teammates are marked as such in the roster, and nobody else is.

**Pass:** no alert on somebody who evidently plays honestly.

**Result:** not run yet.

### 6.20 Minecraft 1.21.11 (L39, docs/plans/MC_1_21_11.md)

One match on Hypixel in Vanilla, Fabric or NeoForge 1.21.11, about ten minutes. The more of the three, the better.

1. Start the game. An installed Vigil connects by itself; otherwise start `Vigil.exe`. Status says "1.21.11" and "should work".
2. Status → Record a trace, before the match begins. It stays on this computer. These recordings decide the limits of the checks.
3. Play as always. Look at the roster, open the menu a few times, click an alert if one comes, and highlight a player.
4. Afterwards look at the evidence of players who evidently played honestly. The checks are on trial and do not alert by themselves.
5. Close the game: it closes as fast as without Vigil.
6. If you have Lunar Client's 1.21.11: start it once with Vigil. It may say that it does not know this game's names; then `vigil.log` helps.

**Pass:** everything is there and in the right place, and honest players have little or no evidence.

**Result:** open for Hypixel. On 2026-12-23 1.0-dev.45 ran in Lunar Client 1.21.11 (without Fabric, OpenGL, AMD), in a world of its own: named "Lunar Client 1.21.11", client pump 49 a second and again after leaving the world and joining it (the log says that the game threw Vigil's task away),
no issues in Status, F11 both ways and Alt+F4 with the menu open, `/vigil` and its words suggested.
The same in Lunar Client 1.21.11 **with** its Fabric (client pump 53 a second, F11 three times and Alt+F4 with the menu open).

On 2026-12-24 the released 1.0-dev.47 there again, without Fabric, with Fabric, and as the mod with Fabric: no issues in Status, none of 60 clicks lost,
F11 four times and Alt+F4 with the menu open, the search field, `/vigil` suggested and run.

### 6.21 Minecraft 26 (L40, docs/plans/MC_26.md)

As §6.20, in 26.4.1 if possible. What is new there and was not seen on a real graphics card yet:

1. 26.4 can draw with Vulkan. Then the game itself draws Vigil's picture. The menu, the alerts and the highlight are at the right place, sharp, in
   the right colours, and the game stays as fast as before.
2. Resize the window and switch to full screen and back, with the menu open and closed.
3. Type in Vigil's search field, and close the menu: the mouse belongs to the game again.

**Pass:** as in 1.21.11, with Vulkan too.

**Result:** 2026-12-23, 1.0-dev.43, 26.4.1 with Fabric and Vulkan, one full match on Hypixel: colours, sharpness, search field, highlight, resizing, Alt+F4
and speed are right, and the evidence looked good. Two faults, corrected in 1.0-dev.45: with the menu open F11 worked only once, and a game whose window
a mod had renamed was not found. **To try again there:** both of these.

The same day 1.0-dev.45 ran in Lunar Client 26.3 (without Fabric, AMD), in a world of its own: named "Lunar Client 26.3", every class and member found,
client pump 55 to 57 a second, no issues in Status, F11 four times and Alt+F4 with the menu open, typing in the search field, `/vigil` suggested and run.

2026-12-24, the 1.0-dev.47 candidate on the same computer, Lunar Client with an AMD graphics card, each in a world of its own and never on a server:
26.4.1, 26.4, 26.3, 26.2 and 26.1.2, with Fabric (and the mods that were there) and, but for 26.3, without. In each: every name found, client pump running, no issues
in Status, F11 four times and Alt+F4 with the menu open, the search field, `/vigil` suggested and run. **Clicks:** with the mod Ixeris, which gives the window
a thread of its own, 27 of 60 clicks in Vigil's menu were lost in 1.0-dev.46 and none of 60 in 1.0-dev.47. Open: a match in each.

**Long runs** (2026-12-24, 1.0-dev.48, the same computer): 13 minutes each in Lunar Client 1.8.9, 1.21.11 with Fabric and 26.4.1, the menu closed, open with
420 clicks, and closed again. Neither the game's memory, nor the graphics card's, nor the handles grew, and no click was lost. In 26.4.1 the game drew only 30
pictures a second after a minute in Vigil's menu: it thought that nobody was there. Corrected after 1.0-dev.48 (70 to 73 there with the menu open, about 150
without; the game's own blur behind the menu is part of the difference). 1.21.11 did not have the fault: 204 with the menu open.

**Alt+F4 and Replay Mod:** Lunar Client asks at the next start whether to recover a recording if the game was closed with Alt+F4 in a world. It does so without
Vigil, too.

**A crash that is not Vigil's:** Lunar Client 26.3 with Fabric once ended in the main menu with "Failed to complete GPU fence: 0", at the first F11, with Vigil Mod in it.
Minecraft waited for the graphics driver there, and the driver answered with an error. The same report exists from games without Vigil in Mojang's tracker,
and Lunar Client has a check of its own for it that names AMD's drivers. Six starts with Vigil and six without, each with F11 four times in the main menu:
no crash in any. If a report with that line comes in, ask whether it also happens without Vigil, and for the driver's version.

### 6.22 The Vigil mod (L41, docs/plans/MOD.md)

In the game and with the loader that you would normally use, best with your usual mods.

1. Close the game. Put `Vigil-Mod-1.0-dev.44.jar` into its folder `mods`, and start it without Vigil.exe.
2. Vigil says that it is connected, and Right Shift opens it. The loader's list of mods names Vigil with its version.
3. Play one match. Everything is as with the injection.
4. Start Vigil.exe beside it: it says that Vigil is already running, and changes nothing. (Windows)
5. Close the game while Vigil's menu is open, with Alt+F4 or the window's X. It closes as fast as without Vigil.
6. Take the file out again: the game starts without Vigil.

**Pass:** each step does what it says.

**Result:** on 2026-12-23 (1.0-dev.44, Fabric 26.4.1 with Sodium, Fabric API, Mod Menu and Placeholder API) everything but the match: no issues.
The chat did not suggest `/vigil`: added in 1.0-dev.45. Open: step 3.

On 2026-12-24 (the 1.0-dev.47 candidate) steps 1, 2 and 5 in Lunar Client 26.4.1, 26.4, 26.3, 26.2 and 26.1.2 with Fabric, each in a world of its own:
no issues, none of 60 clicks lost in any, F11 four times with the menu open, and the game closed within five seconds with Alt+F4.

### 6.23 Ask before connecting (L42, docs/plans/ASK_FIRST.md)

Vigil has to be installed (§6.16): its icon beside the clock is where the switch is.

1. Right-click the icon beside the clock and switch on *Ask before connecting*.
2. Start the game in a window. Once it is open, Vigil asks in the corner by the clock, and the game keeps the keyboard. Load your other programs, then
   click *Connect*: Vigil connects as usual.
3. Start the game over the whole screen. A notification says the same; a click on it shows the question. Click *Not this time*: Vigil does not ask again
   while this game is open. *Open Vigil* in the icon's menu still connects.
4. Start the game once more and close it while the question is there: the question goes away.
5. Switch it off again, if you do not want it: the next game is connected to at once.

**Pass:** each step does what it says.

**Result:** open.

# Validation

For developers: how Vigil is tested, what each test proves, and what to do when one fails. What only a person in a real game can check is at the [end](#in-the-real-game);
how a release is made, in [RELEASE_PROCESS.md](RELEASE_PROCESS.md).

## The tests

| Tests | They show | Where |
|---|---|---|
| Rust tests | The engine, formats, services, interface, launcher, platform, and runtime behave as specified | `cargo test` (CTest `rust_tests`) |
| Golden trace | The engine reaches the committed outcome on a recorded match | `replay-check` (CTest `golden_outcome`) |
| Engine | Its whole state, its files, and the user's marks are as recorded, in 1.8.9 and in newer versions | `engine_parity.py` |
| Engine host | The same for the engine as `Vigil.dll` runs it, and for the alerts, briefings and answers made of it | `host_parity.py` (CTest `runtime_host_parity`) |
| Services | The utilities and identity tools give the recorded results | `services_parity.py`, `host_parity.py --mode services` |
| Toolkit and interface | Pixels, focus, labels, and workflows are as recorded; its own failures end well | `toolkit_parity.py`, `page_parity.py`, `ui_workflows.py`, `ui_switch.py`, `ui_memory.py` |
| Launcher | What `Vigil.exe` does, says, and draws | `launcher_parity.py` |
| Game runtime | What Vigil asks the game for and tells it, call for call; `Vigil.dll` in a real JVM; failures and cost | `runtime_parity.py`, `runtime_fixtures.py`, `transport_parity.py`, `tests/jni` |
| Platform | Every window message reaches Vigil and the game once; a refused start leaves nothing behind | `vigil-platform`'s tests, `platform_checks.py` |
| Real games | Vigil in Minecraft itself, on Windows, Linux, and macOS | [tests/real-game](../tests/real-game/README.md) |

The scripts are in `tools/ci`; each says in its first lines what it does and how it is called.

```powershell
ctest --test-dir build -C Release -j 5 --output-on-failure     # everything; -N lists, -R <pattern> chooses
cd rust; cargo test --release -p vigil-detection marks         # tests whose name contains "marks"
```

## Recorded references

Much of Vigil is compared with what an earlier Vigil did with the same input. That shows what a change altered without anybody meaning to. It does
not show that the earlier Vigil was right: that is what the Rust tests and the real games are for.

**When a comparison fails**, find out why first. A difference that nobody meant is a bug: correct it. One that was meant is recorded anew **in the
same commit**, which says what changed and why, after a look at every line or picture that is different. Never record to make a test pass.

| Reference (`tests/fixtures`) | Recorded anew with |
|---|---|
| `engine-schema.json`, `engine-config.default*.json`, `formats/check*.json` | `VIGIL_RECORD=1 cargo test -p vigil-detection --test declaration` |
| `ui-reference/settings-declarations.txt` | `VIGIL_RECORD=1 cargo test -p vigil-runtime --lib declarations` |
| `scenarios` | `VIGIL_RECORD=1 cargo test --release -p vigil-detection` |
| `engine-reference/*.gz` | `engine_parity.py --record` |
| `engine-reference/host-sessions.txt`, `runtime-outputs.txt` | `host_parity.py --record` |
| `runtime-reference` | `runtime_parity.py record` (needs a JDK and a window) |
| `ui-reference/gallery.json`, `pages.json`, `workflows.json` | `toolkit_parity.py --record`, `page_parity.py --record`, `ui_workflows.py --record` |
| `launcher-reference` | `launcher_parity.py --record` |
| `tests/traces/golden-arena.expect.json` | `replay-check trace.vtrace expected.json --engine --write expected.json` |
| `services-reference`, `formats/canon`, `runtime` | By hand; their README says how |

Some were recorded from the C++ program that Vigil was before ([history](ARCHITECTURE.md#9-history)), and hold because nothing has changed there since.

## Writing a test

1. Choose the crate by subject. What a check does → `rust/crates/vigil-detection/tests` (build a `World`, add `Sim`s, step them, call `w.frame()`; look
   at the records, detections, and alerts). What the runtime does in the game → a script of the probe game.
2. Show **both sides**: the honest variant stays quiet *and* the cheating one is caught. A correction of a false alarm without a cheat that is
   still caught is not accepted.
3. The name says the behavior; a comment explains the scene.
   What each `World` came to is compared with `tests/fixtures/scenarios` as well, to the last indicator: record a new one, and read its lines.
4. **See it fail once**: take the change back, run the test, put it back.

What always holds has tests of its own, with thousands of random sessions (`vigil-detection/tests/properties.rs`):

* Confidence stays within 0–100, does not fall when evidence arrives, halves in each half-life, and needs enough observations in the window before
  anything is reported. What was carried over from an earlier game cannot complete a detection.
* Players in the queue are listed and not judged; nobody is judged after the game. Who is exempt is never judged, teammates and the user only if the
  settings say so, NPCs are not even listed.
* Every observation has its limit and what the game allows, and lies on the right side of both.
* A marks file that is newer or cannot be read is never overwritten; settings of another version are kept.
* Saved profiles survive a round trip; damaged files are refused.

## Traces

A trace (in a `*.vreplay`; Replays → Record now) holds every frame that the engine was given, as lines of JSON
(`vigil-formats/src/trace.rs`). Numbers are kept exactly, so a replay gives the same session, bit for bit. It also holds what no check uses yet
(`trace::More`). A copy made to be sent (`vigil_formats::share`) has no chat, "Player1" for a name unless the user wants the names in it, and
gives the same outcome.

```powershell
replay-check trace.vtrace expected.json --strict --engine                 # compare (exit 1 on a difference)
replay-check trace.vtrace out.json --engine --write out.json              # write the outcome
replay-check trace.vtrace out.json --engine --config cfg.json             # with other settings
```

`tests/traces/golden-arena.vtrace` is 30 s of a match with an honest sprinter, a cheater who hops low, a player who leaves and returns, and the end of
the game. Real traces hold names: only made ones are committed.

## The engine

`vigil-testgen` writes the inputs, the same for the same seed; `vigil-parity` runs the engine on them and writes a digest of its **whole** state: every
value and text of the evidence, limits, detections, the timeline, confidence, statistics, alerts, and debug lines.

* **Fixed scenes** in which every check of 1.8.9 fires, with every one of its parameters moved up and down on its own, and settings changed while they run.
  The same scenes as a newer version.
* **Generated sessions** for both: random players, phases, lag, marks, and settings, with the files that the engine writes (journal, history, log, marks,
  profiles).
* **Random actions** on the user's marks.

On a difference it names the first line and run, and writes that run's full state. Times of the clock are masked; none of them decides anything.
CI also runs the scenes twice: the same input gives the same bytes. `validate_repo.py engine-globals` shows that the engine has no state outside of itself.

The engine host (`vigil-runtime/src/host.rs`) is tested the same way, with what happens to it in a game: marks and settings that change
between frames, new worlds, new sessions. A panic there starts a fresh engine once; a second one stops detection until the game starts again. Status →
Diagnostics says "restarted" or "stopped" then, which is always a bug.

## Formats and services

`vigil-formats` reads and writes every file of Vigil. For each input in [`tests/fixtures/formats`](../tests/fixtures/formats/README.md) it gives the
committed bytes, or refuses with the committed reason. A new format gets a new number and new inputs; the older ones stay readable, and stay tested.

The services (`vigil-services`) are tested in one language, the services script (`script.rs`): an *event* is a call of the runtime, its
*result* what came back and a digest of the state. 1 000 generated sessions run through the runtime's own driver, 100 of them are compared in full.

## The interface

A frame is compared as it is **drawn in memory** (`vigil-ui/src/soft.rs`: additions, multiplications, and divisions only, the same on every computer),
exactly. The graphics card gets the same triangles and has to come close: at most 1 value in 20 000 more than 8 of 255 apart. OpenGL has to
be afterwards as it was before, also with modern OpenGL and with the state that a game may leave. Without a graphics card this part is skipped.

* `toolkit_parity.py`: the scenes in `tests/fixtures/ui/gallery`, every control, and drawing, in all 9 themes. A new control gets a scene.
* `page_parity.py`: every page, tab, and overlay in all themes and several sizes, with what has the focus and what the labels say, keyboard sequences and
  searches. A new page or element gets a view; a new key, a sequence.
* `ui_workflows.py`: what a user's actions leave in the marks, settings, and files.
* `ui_switch.py`: a panic in the interface. A fresh one draws the same frame; a second one stops it, and the engine goes on.
* `ui_memory.py`: a page that is open for long takes no more memory.

`--png` or `--keep` writes the pictures, to be looked at before anything is recorded.

```powershell
python tools\ci\page_parity.py --preview build\cargo\release\vigil-app-preview.exe --work page-parity --themes 0 --scales 1 --only players
build\cargo\release\vigil-app-preview.exe --reference --page players --player Kestrel --shot shot.png
```

## The launcher

`launcher_parity.py` runs Vigil Inject's real work in folders of its own, with **test runtimes** instead of `Vigil.dll` and a **probe game** (`vigil-testgame`), a
window that answers as a game would. It covers what is asked and said, 51 ways a start can go, the Vigil that waits beside the clock, its menu, updates
(only one that is newer, signed, complete, and able to run takes the program's place), `--self-check` on damaged copies, and the cost of a frame.
On Linux and macOS: `tests/inject`.

`--only flows --flow fresh-ready,game-closed` runs chosen scenes.

## The game runtime

**The tape.** With `diagnostics.recordTape` on, `Vigil.dll` records every call to and from the game: Java, files, clocks, windows, log lines. A **strict
replay** (`vigil-runtime-harness replay`) runs the runtime against a tape instead of the game: every call has to be the tape's next one, with the same values, and is
answered from it. A tape can be replayed by a Vigil that behaves in the same way (`BEHAVIOUR` in `vigil-runtime/src/replay.rs`: one more after each
change of what is asked or told). Tapes of a real game hold names and chat: they stay on the computer that made them.

**The probe game** (`tests/probe-game`) is a small Java program with the names of Minecraft 1.8.9, in a real JVM that checks every call (`-Xcheck:jni`).
It loads the real `Vigil.dll` and plays a script: `idle`, `bedwars`, `lobby`, `queue`, `commands`, or `match`. Each runs with the names of every kind of game
(Lunar, vanilla, Forge, Fabric), with one class missing, and with a Java failure at one call. `tests/probe-game/expected` says what the game has to see.

| `runtime_parity.py` | It shows |
|---|---|
| `replay` | 15 recorded tapes still get the same calls. No Java or window |
| `probe` | Every script and variant gives its events, without a new warning of the JVM, and its tape replays |
| `probe --variant jni-<seed>` | Calls into Java fail all over Vigil: nothing breaks, and the tape replays |
| `probe --overlay <dll>` | Another overlay in the game sees every frame and message once |
| `failure` | A panic planted in every entry: one restart, then a stop; the game goes on |
| `ends` | The game's end in nine ways: what is on the disk, and that it is not held up |
| `gl` | What is drawn in the world, and that OpenGL is left as it was |
| `perf` | A frame costs at most 1.10 times what was recorded for this machine |
| `endure` | By hand: half an hour without memory, handles, or threads that grow |
| `live --tapes <folder>` | By hand: tapes of the real game |

After a change to a script, run all of it also with `--frame-ms 150`, as on a busy computer. `--update-events` writes the expected events anew.

`tests/jni` is C++ on purpose: it compares Rust's table of Java's functions with the JDK's own `jni.h`.

## CI

`.github/workflows/validate.yml` runs for every push and pull request. Nothing is published that it has not passed ([RELEASE_PROCESS.md](RELEASE_PROCESS.md), section 1).

| Job | Required |
|---|---|
| Workflow lint; version, changelog, links, golden trace, engine globals | ✅ |
| Build, test, and self-check: every CTest but the probe game, `cargo fmt`, `clippy`, the two runs of the same input, what is in `Vigil.exe` | ✅ |
| Linux and macOS libraries and their tests; the mod's file; the committed Java classes are their sources' | ✅ |
| Probe game | Informational: it follows Vigil's real timers and needs a window |
| Pictures of the pages | Informational |

GitHub's computers have no graphics card. So before a release everything also runs on a real one:

```powershell
cmake -S . -B build-ci -A x64 -DVIGIL_WARNINGS_AS_ERRORS=ON -DVIGIL_BUILD_RUST=ON
cmake --build build-ci --config Release
ctest --test-dir build-ci -C Release -j 5 --output-on-failure
cd rust; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cd ..
Start-Process build-ci\Release\Vigil.exe -ArgumentList '--self-check','selfcheck.json' -Wait
python tools\ci\validate_repo.py metadata; python tools\ci\validate_repo.py links; python tools\ci\validate_repo.py engine-globals
```

`--self-check` opens no window and touches no game.

## In the real game

What only a person can check, beside the tests above and GitHub's [real games](../tests/real-game/README.md).

### Tools

| Tool | Where | Use it to |
|---|---|---|
| **Diagnostics report** | Status → Diagnostics → Copy report / Save report | Capture versions, hooks, what was found in the game, the engine, services, and changed settings. No names, keys, or notes. Paste it into the issue |
| **Recording** | Replays → Record now, then Help → Recordings | Record what Vigil saw; `replay-check --engine` replays it. The copy has no chat, and no names unless you want them |
| **Runtime tape** | `"diagnostics.recordTape": true` in `config.json`, set with the game closed (Windows) | Record every call between Vigil and the game, for the first 10 minutes or 256 MB after each start; `vigil-runtime-harness replay` replays it. Holds names, chat, and server addresses: only for finding a fault in Vigil, never in public. Set it back afterwards |
| **Logs** | `%LOCALAPPDATA%\Vigil\logs` | `launcher.log`, `vigil.log`, `runtime.log`, `detections.log` |
| **Self-check** | `Vigil-Inject-<version>-windows.exe --self-check report.json` | Prove that the downloaded file is whole, without starting anything |

### After each release

1. Download it; the SHA-256 is the one in `SHA256SUMS`.
2. Start it: Vigil is in the game, and Status has no issues.
3. One match: no alert on players who play honestly. Two minutes of jumping with "Analyze yourself" on: no evidence on yourself.
4. The menu, a player's profile, Records, a setting that is changed and still there after a restart of the game.
5. Close the game: it ends as fast as without Vigil.

### When something goes wrong

1. **Collect** the diagnostics report, the logs, and what you saw; for a detection a recording. A crash of the game: also its `hs_err_pid*.log`.
2. **Reproduce** without the game: `replay-check <recording> <outcome.json> --engine`, `vigil-runtime-harness replay <tape>`, `vigil-app-preview` for the interface, `vigil-launcher-harness` for the launcher.
3. **Fix** it, and keep the recording (or a made one like it) as a test.

### Open live tests

#### L35: installing

About ten minutes, with the game closed at first. If a step does not do what it says: `launcher.log`.

1. Start the downloaded `Vigil-Inject-<version>-windows.exe`. It asks whether to install Vigil. **Only this time**: the known window. Close it, start the file again, and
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

#### L39: Minecraft 1.21.11 on Hypixel

One match on Hypixel in Vanilla, Fabric, or NeoForge 1.21.11, about ten minutes. The more of the three, the better.

1. Start the game. An installed Vigil connects by itself; otherwise start `Vigil.exe`. Status says "1.21.11" and "should work".
2. Help → Record now, before the match begins. It stays on this computer. These recordings decide the limits of the checks.
3. Play as always. Look at the roster, open the menu a few times, click an alert if one comes, and highlight a player.
4. Afterwards look at the evidence of players who evidently played honestly. The checks are in beta and do not alert by themselves.
5. Close the game: it closes as fast as without Vigil.
6. If you have Lunar Client's 1.21.11: start it once with Vigil. It may say that it does not know this game's names; then `vigil.log` helps.

**Pass:** everything is there and in the right place, and honest players have little or no evidence.

**Result:** open for Hypixel. On 2026-12-23 1.0-dev.45 ran in Lunar Client 1.21.11 (without Fabric, OpenGL, AMD), in a world of its own: named "Lunar Client 1.21.11", client pump 49 a second and again after leaving the world and joining it (the log says that the game threw Vigil's task away),
no issues in Status, F11 both ways and Alt+F4 with the menu open, `/vigil` and its words suggested.
The same in Lunar Client 1.21.11 **with** its Fabric (client pump 53 a second, F11 three times, and Alt+F4 with the menu open).

On 2026-12-24 the released 1.0-dev.47 there again, without Fabric, with Fabric, and as the mod with Fabric: no issues in Status, none of 60 clicks lost,
F11 four times and Alt+F4 with the menu open, the search field, `/vigil` suggested and run.

#### L41: a match with Vigil Mod

In the game and with the loader that you would normally use, best with your usual mods.

1. Close the game. Put `Vigil-Mod-<version>.jar` into its folder `mods`, and start it without Vigil.exe.
2. Vigil says that it is connected, and the key opens it (Right Shift, unless you changed it). The loader's list of mods names Vigil with its version.
3. Play one match. Everything is as with the injection.
4. Start Vigil.exe beside it: it says that Vigil is already running, and changes nothing. (Windows)
5. Close the game while Vigil's menu is open, with Alt+F4 or the window's X. It closes as fast as without Vigil.
6. Take the file out again: the game starts without Vigil.

**Pass:** each step does what it says.

**Result:** on 2026-12-23 (1.0-dev.44, Fabric 26.4.1 with Sodium, Fabric API, Mod Menu, and Placeholder API) everything but the match: no issues.
The chat did not suggest `/vigil`: added in 1.0-dev.45. Open: step 3.

On 2026-12-24 (the 1.0-dev.47 candidate) steps 1, 2, and 5 in Lunar Client 26.4.1, 26.4, 26.3, 26.2, and 26.1.2 with Fabric, each in a world of its own:
no issues, none of 60 clicks lost in any, F11 four times with the menu open, and the game closed within five seconds with Alt+F4.

#### L42: asking before it connects

Vigil has to be installed (L35): its icon beside the clock is where the switch is.

1. Right-click the icon beside the clock and switch on *Ask before connecting*.
2. Start the game in a window. Once it is open, Vigil asks in the corner by the clock, and the game keeps the keyboard. Load your other programs, then
   click *Connect*: Vigil connects as usual.
3. Start the game over the whole screen. A notification says the same; a click on it shows the question. Click *Not this time*: Vigil does not ask again
   while this game is open. *Open Vigil* in the icon's menu still connects.
4. Start the game once more and close it while the question is there: the question goes away.
5. Switch it off again, if you do not want it: the next game is connected to at once.
6. With the switch on, update Vigil while a game is open (from 1.0-alpha.5 on): it asks about that game too.

**Pass:** each step does what it says.

**Result:** open.

L1 to L34, L36 to L38, and L40 passed or were in use, from 2.0 to 1.0-dev.43.

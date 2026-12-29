# Live validation

What only a person in a real game can check, beside what the tests ([VALIDATION.md](VALIDATION.md)) and GitHub's real games ([tests/real-game](../tests/real-game/README.md)) prove.

## Tools

| Tool | Where | Use it to |
|---|---|---|
| **Diagnostics report** | Status → Diagnostics → Copy report / Save report | Capture versions, hooks, what was found in the game, the engine, services and changed settings. No names, keys or notes. Paste it into the issue |
| **Recording** | Status → Record this session, then "Make a copy to send", or "Copy all" for every recording | Record what Vigil saw; `replay-check --engine` replays it. The copy has no chat, and no names unless you want them |
| **Runtime tape** | `"diagnostics.recordTape": true` in `config.json`, set with the game closed (Windows) | Record every call between Vigil and the game, for the first 10 minutes or 256 MB after each start; `vigil-runtime-harness replay` replays it. Holds names, chat and server addresses: only for finding a fault in Vigil, never in public. Set it back afterwards |
| **Logs** | `%LOCALAPPDATA%\Vigil\logs` | `launcher.log`, `vigil.log`, `runtime.log`, `detections.log` |
| **Self-check** | `Vigil-Inject-<version>-windows.exe --self-check report.json` | Prove that the downloaded file is whole, without starting anything |

## After each release

1. Download it; the SHA-256 is the one in `SHA256SUMS`.
2. Start it: Vigil is in the game, and Status has no issues.
3. One match: no alert on players who play honestly. Two minutes of jumping with "Analyze yourself" on: no evidence on yourself.
4. The menu, a player's profile, Records, a setting that is changed and still there after a restart of the game.
5. Close the game: it ends as fast as without Vigil.

## When something goes wrong

1. **Collect** the diagnostics report, the logs and what you saw; for a detection a recording. A crash of the game: also its `hs_err_pid*.log`.
2. **Reproduce** without the game: `replay-check <recording> <outcome.json> --engine`, `vigil-runtime-harness replay <tape>`, `vigil-app-preview` for the interface, `vigil-launcher-harness` for the launcher.
3. **Fix** it, and keep the recording (or a made one like it) as a test.

## Open

### L35: installing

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

### L39: Minecraft 1.21.11 on Hypixel

One match on Hypixel in Vanilla, Fabric or NeoForge 1.21.11, about ten minutes. The more of the three, the better.

1. Start the game. An installed Vigil connects by itself; otherwise start `Vigil.exe`. Status says "1.21.11" and "should work".
2. Status → Record this session, before the match begins. It stays on this computer. These recordings decide the limits of the checks.
3. Play as always. Look at the roster, open the menu a few times, click an alert if one comes, and highlight a player.
4. Afterwards look at the evidence of players who evidently played honestly. The checks are in beta and do not alert by themselves.
5. Close the game: it closes as fast as without Vigil.
6. If you have Lunar Client's 1.21.11: start it once with Vigil. It may say that it does not know this game's names; then `vigil.log` helps.

**Pass:** everything is there and in the right place, and honest players have little or no evidence.

**Result:** open for Hypixel. On 2026-12-23 1.0-dev.45 ran in Lunar Client 1.21.11 (without Fabric, OpenGL, AMD), in a world of its own: named "Lunar Client 1.21.11", client pump 49 a second and again after leaving the world and joining it (the log says that the game threw Vigil's task away),
no issues in Status, F11 both ways and Alt+F4 with the menu open, `/vigil` and its words suggested.
The same in Lunar Client 1.21.11 **with** its Fabric (client pump 53 a second, F11 three times and Alt+F4 with the menu open).

On 2026-12-24 the released 1.0-dev.47 there again, without Fabric, with Fabric, and as the mod with Fabric: no issues in Status, none of 60 clicks lost,
F11 four times and Alt+F4 with the menu open, the search field, `/vigil` suggested and run.

### L41: a match with Vigil Mod

In the game and with the loader that you would normally use, best with your usual mods.

1. Close the game. Put `Vigil-Mod-<version>.jar` into its folder `mods`, and start it without Vigil.exe.
2. Vigil says that it is connected, and the key opens it (Right Shift, unless you changed it). The loader's list of mods names Vigil with its version.
3. Play one match. Everything is as with the injection.
4. Start Vigil.exe beside it: it says that Vigil is already running, and changes nothing. (Windows)
5. Close the game while Vigil's menu is open, with Alt+F4 or the window's X. It closes as fast as without Vigil.
6. Take the file out again: the game starts without Vigil.

**Pass:** each step does what it says.

**Result:** on 2026-12-23 (1.0-dev.44, Fabric 26.4.1 with Sodium, Fabric API, Mod Menu and Placeholder API) everything but the match: no issues.
The chat did not suggest `/vigil`: added in 1.0-dev.45. Open: step 3.

On 2026-12-24 (the 1.0-dev.47 candidate) steps 1, 2 and 5 in Lunar Client 26.4.1, 26.4, 26.3, 26.2 and 26.1.2 with Fabric, each in a world of its own:
no issues, none of 60 clicks lost in any, F11 four times with the menu open, and the game closed within five seconds with Alt+F4.

### L42: asking before it connects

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

## Done

| # | What | Passed |
|---|---|---|
| L1, L2 | The way into the game; what Vigil reads there | 2.0 |
| L20 to L32 | Each part in Rust: first beside the C++ one without a difference, then alone | 1.0-dev.16 to .35 |
| L33, L12 | The platform in Rust, also with other overlays | 1.0-dev.36 |
| L34 | Saving when the game ends | 1.0-dev.38 |
| L36 | The first start, the new Overview, compact alerts | 1.0-dev.41 |
| L37, L38 | Vanilla and Forge 1.8.9; three corrections of the checks | 1.0-dev.41 |
| L40 | Minecraft 26.4.1 with Vulkan (Fabric) | 1.0-dev.43; F11 with the menu open corrected in .45 |

L3 to L11 and L13 to L19 were single features (skins, chat reader, Fast Buy, ping, markers, keyboard, sounds, importing a profile …) from 1.0-dev.7 to .9. Nobody ticked them off one by one: they count as used,
not as checked.

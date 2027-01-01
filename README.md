<p align="center"><img src="assets/brand/vigil-app-icon.png" width="96" alt="Vigil"></p>

<h1 align="center">Vigil</h1>
<p align="center">Cheat detection and player analysis for Hypixel in Minecraft 1.8.9 (Lunar Client, Vanilla, Forge, Fabric), 1.21.11, and 26.1.2 to 26.4.1 (Vanilla, Fabric, NeoForge, Forge)</p>

![Evidence Explorer](docs/images/evidence.png)

Vigil observes the players around you, measures their behavior against what vanilla Minecraft
allows, and reports only what it can explain. Every detection is backed by recorded evidence:
the measured values, the limits they were compared against and the reasoning that connects them.

## Which one do I need?

Vigil comes in two versions, which do the same in the game. Take one of them.

| | **Vigil Inject** | **Vigil Mod** |
|---|---|---|
| What it is | A program that connects to the game while it runs | A mod that the game loads when it starts |
| For | Vanilla, Lunar Client, or any mod loader | Fabric or Forge (1.8.9, and 1.21.11 and later), NeoForge (1.21.11 and later) |
| Windows | `Vigil-Inject-<version>-windows.exe` | `Vigil-Mod-<version>.jar` |
| Linux (x64) | `Vigil-Inject-<version>-linux` | the same file |
| macOS | `Vigil-Inject-<version>-macos.dmg` | the same file |

On Linux and macOS, Lunar Client lets no program connect: [there the launcher starts Vigil](#lunar-client-on-linux-and-macos).

All have the same version number and are in the same [release](https://github.com/HungerNet/Vigil/releases). Having both does no harm: Vigil starts only
once in a game.

## Vigil Inject on Windows

1. Download **`Vigil-Inject-<version>-windows.exe`** (for example `Vigil-Inject-1.0-alpha.17-windows.exe`) from the latest
   release. `SHA256SUMS` next to it lets you verify the download. Does the browser, Windows, or your antivirus warn you or stop it?
   [What to click on each screen](docs/ANTIVIRUS.md).
2. Run it. It asks whether to install Vigil: then it is in the Start menu, and it connects by itself whenever Minecraft
   1.8.9 (Lunar Client, Vanilla, Forge or Fabric), or a newer supported version (1.21.11, 26.1.2, 26.2, 26.3, 26.4, or 26.4.1; Vanilla, Fabric, NeoForge, or Forge) starts (the V
   beside the clock). Or choose **Only this time**: Vigil waits in its
   window for the game and leaves nothing installed. If an older Vigil is already running in the game, it asks you to restart the game instead of
   loading a second one.
   If other programs have to be in the game first, switch on **Ask before connecting** in the menu of Vigil's icon: then Vigil asks each time.
3. In game, press **Right Shift** (rebindable) or type `/vigil`.

Installing copies the one file to `%LOCALAPPDATA%\Programs\Vigil`; it needs no administrator rights, and Windows' list of
apps removes it. Vigil stores its settings and data in `%LOCALAPPDATA%\Vigil` (Settings → Data opens it).

## Vigil Inject on Linux

1. Download **`Vigil-Inject-<version>-linux`** and allow it to run: right click → Properties → Executable, or `chmod +x Vigil-Inject-*-linux`.
2. Open it. As on Windows it asks whether to install Vigil: then it is in your applications menu, waits in the background, and connects by itself whenever
   Minecraft starts. Or choose **Only this time**.
3. In game, press **Right Shift** (rebindable) or type `/vigil`.

While Vigil waits, its icon is beside the clock, with the menu you know from Windows (**Ask before connecting** is there). GNOME shows such icons only with the
extension [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/); without it Vigil works all the same, and a right click on Vigil in the
applications menu quits it, looks for a new version or removes it.

The program is one file in `~/.local/lib/vigil` and needs no password. Vigil's settings and data are in `~/.local/share/Vigil`. In a terminal, `--list` shows the games
that are open and `--pid NUMBER` connects to one of them without a window.

## Vigil Inject on macOS

1. Download **`Vigil-Inject-<version>-macos.dmg`** and open it, and then **Vigil** in it.
2. macOS refuses the first time, because Vigil is not registered with Apple: open System Settings → Privacy & Security, choose **Open Anyway**, and open it again.
3. It asks whether to install Vigil: then it is among your applications, waits in the menu bar and connects by itself whenever Minecraft starts. Or choose **Only this
   time**.
4. In game, press **Right Shift** (rebindable) or type `/vigil`.

The icon in the menu bar has the menu you know from Windows; **Remove Vigil…** is there too. Vigil's settings and data are in `~/Library/Application Support/Vigil`.

## Lunar Client on Linux and macOS

Lunar Client is closed to programs that want to connect while it runs. There Java can start Vigil together with the game (not tried yet). Run the program once with
`--install` in a terminal, on macOS `/Applications/Vigil.app/Contents/MacOS/vigil-inject --install`. It puts Vigil's file where it stays and shows a line such as

```
-javaagent:/home/you/.local/share/Vigil/Vigil-Inject.jar
```

Write that line into the launcher's **JVM arguments**, behind what is there already and with a space before it. This works for any other game that is closed in the same
way. To update, run the new version with `--install`; the line stays the same.

**To remove Vigil, take the line out first**, and only then delete the file: Java does not start a game whose file is missing.

## Vigil Mod

1. Install [Fabric](https://fabricmc.net/use/), [NeoForge](https://neoforged.net/) or [Forge](https://files.minecraftforge.net/) for your Minecraft version. For 1.8.9, Fabric comes from [Legacy Fabric](https://legacyfabric.net/). Vigil needs no other mod.
2. Put **`Vigil-Mod-<version>.jar`** into the folder `mods` of your game, and start the game.
3. In game, press **Right Shift** (rebindable) or type `/vigil`. Vigil's button in the list of mods opens it too (in Fabric with
   [Mod Menu](https://modrinth.com/mod/modmenu), in NeoForge, and in Forge for the newer versions).

If other programs have to be in the game first, switch on **Settings → General → Wait for the key that opens Vigil**: from the next start of the game on, Vigil leaves
the game untouched until you press that key.

Vigil tells you in the chat when there is a new version, and Settings → About gets it for you: it starts with your next game. With "Update by itself" on, you need not even ask. The file in `mods` stays as it is, unless you switch on "Replace the file in mods, too". (Now and then a version needs a new file of the mod; then Vigil opens its download page.) To remove Vigil, delete it. Vigil's settings and data are in `%LOCALAPPDATA%\Vigil`, on Linux in `~/.local/share/Vigil`, on macOS in
`~/Library/Application Support/Vigil`.

## In game

| In game | |
|---|---|
| Right Shift | Open Vigil: in a world, or over the title screen, the pause menu, the settings, and the server list. While a detection notification is on screen, opens that player. |
| `/vigil <player>` | Investigate a player (searches if they weren't observed this session) |
| `/vigil search <text>` | Search players, checks, settings, and evidence |
| `/vigil status` · `/vigil records` · `/vigil reset` | Open Status · open Records · start a new session |
| Ctrl K or `/` (in Vigil) | Search everything |
| Tab · Enter · arrows (in Vigil) | Move between controls · activate · adjust sliders, choices, and lists |

## What's inside

How each check works, with its limits: [docs/CHECKS.md](docs/CHECKS.md).

- **Sixteen checks on one framework:** KillAura, Reach, HitFlick, AutoClicker, Velocity, AutoBlock, FakeLag, Speed,
  BHop, NoSlow, Scaffold (Keep-Y), Scaffold (Flat), LegitScaff, SafeWalk, Nuker, and Throwpot, each with independent
  indicators, a confidence model with decay and an evidence gate. Movement limits follow each
  player's real movement modifiers; measurements account for latency, lag catch-ups, and server
  stalls. In 1.8.9, HitFlick, LegitScaff, FakeLag, Nuker, SafeWalk, and Throwpot are in beta, and in 1.21.11 and later all of them (Throwpot is in 1.8.9 only): they collect evidence, but alert only while "Beta checks" is on, in the side bar of the menu.
- **Twelve more for newer versions:** Fly, AutoTotem, AutoMace, LungeSwap, AutoPearlCatch, TriggerBot, HitBoxes, BreachSwap, ShieldBreaker, CrystalAura, AutoAnchor, and Criticals, from Minecraft 1.21.11 on and in beta as well.
  Which checks fit a server's combat, 1.8's, or modern, Vigil finds out itself, or you choose.
- **Focused on your game:** Vigil knows lobbies, queues, matches, and post-game. The roster shows
  the current game first; NPCs, bots, and duplicate entities never appear or get analyzed. A short
  match briefing names the players worth knowing about.
- **SMPs and PvP servers:** add them to the list in Settings, or make a profile for one, and Vigil observes there by itself. A profile also says how a player is reported there:
  `/report <player>` for the server's own window, with a reason, or a command of your own. PvP Club, Minemen Club, Cat PvP, and PvPHQ are known already.
- **Other servers, if you want:** with "Run outside Hypixel" on, the checks run elsewhere too. In 1.21.11 and later they begin there with the first
  hit between two players, because nobody can fight in a lobby.
- **Your matches, recorded if you want:** "Save matches as replays" keeps each match as one file, to watch again in Minecraft. You can rename
  replays, and keep the ones you like; the oldest of the others go first when they take too much room. The files stay on your computer. They
  also hold what Vigil saw: recordings of honest play are what takes a check out of beta.
- **Help improve the checks:** Replays → "Record now", then Help → Recordings. The file holds no chat, and no names unless you switch
  them on. Vigil sends nothing itself: attach the zip file to an [issue](https://github.com/HungerNet/Vigil/issues) and say who cheated, by the
  numbers in it. A copy with names is for somebody you trust, not for a public page.
- **Confidence you can read at a glance:** every player wears a halo — a ring that fills and grows
  heavier with Vigil's confidence — in the roster, profiles, notifications, and the world.
- **Your conclusions, kept separate (Records):** confirm, watch, or exempt anyone — a player in
  your game or any username. Search and review confirmations with reasons and notes; exempt friends
  so Vigil never judges them. Vigil never does any of this on its own, and your records never
  change its confidence.
- **Player profiles:** confidence over the session, what drives it, and how it evolved; the
  evidence timeline with an inspector that shows, for every observation, what vanilla play would
  have produced, what was observed, and why the difference is suspicious; behavior; identity.
  Save a profile, export it to share, import one you received.
- **Evidence to watch:** "Watch replay" shows the seconds around a piece of evidence in a top view, a side view, or 3D: where both players stood and looked, and each hit. And one click makes
  an evidence card, a picture with the name, Vigil's confidence, and the strongest evidence, to send to others.
- **Whole matches:** switched on in Settings → Recordings, Vigil records your matches, and what you see on SMPs if you like, with blocks, players, items, mobs, and signs. "Watch in Minecraft" plays one again in the game itself:
  fly around, pause, go back, see through a player's eyes, or jump from one piece of evidence to the next.
- **Your past matches:** how long they were, whom Vigil flagged, and whom you reported, with the evidence as it was, and how often that happens on each server.
- **Utilities:** Auto GLHF, Auto GG, a match summary, a reminder of players you confirmed but have not reported, Auto Who,
  Fast Buy (1.8.9), Party Detector, Party Queue Detector, and two denickers — all off until you turn them on.
- **Help:** something is wrong, or Vigil missed a cheater? Choose what to send; Vigil puts it into one file and begins the email. You send it.
- **Status:** a live view of every part of Vigil, plus a diagnostics report for bug reports.
- **Yours:** nine themes plus an editor for your own (with a code to share it), rebindable shortcuts, full keyboard navigation, notifications, and cards wherever you drag them,
  an interface from half to twice the size, higher-contrast text, motion settings, and optional quiet sounds, and clicks in five packs.

## Privacy

No analytics, telemetry, usage tracking, or automatic reports. Players are looked up only by the
denickers, only once you turn them on, and only for nicked players: the skin denicker asks Mojang's
public profile service who owns a skin, and the number denicker (needs your own key) asks Bordic.
Everything else stays on your computer.

Once a day, Vigil gets the newest [list of what it works with](docs/COMPATIBILITY.md) from this project on GitHub, for the Status page. It sends
nothing about you, and Settings → Updates switches it off.

An installed Vigil can look for a new version every few hours: it fetches one small file from this project's releases on GitHub
and sends nothing about you. You are asked before, and the menu of Vigil's icon switches it off. On Windows, Vigil then takes the new version
from the same place once you choose **Update**, but only if it is signed with this project's own key. On Linux and macOS it opens the download page.
Vigil Mod asks for a small file of the same kind every few hours of play; Settings → Updates switches it off. It takes the new version when you choose
**Update to …**, or by itself if you switched that on, and starts only one that is signed with the same key.

Everything in full, also what is stored where and how to delete it: [privacy policy](docs/PRIVACY.md).

## Antivirus

Vigil loads itself into the game process — the same technique every in-game mod loader uses — so
some antivirus products may warn about it: [the guide](docs/ANTIVIRUS.md) goes through every such screen. Vigil does not hide or obfuscate anything: it writes
one file, `%LOCALAPPDATA%\Vigil\runtime\Vigil-<version>.dll`, and its own program if you install it (the mod: `Vigil\mod\<hash>\Vigil-mod.dll`), never asks for
administrator rights, and each release publishes `SHA256SUMS` so you can verify your download
(`Get-FileHash Vigil-Inject-<version>-windows.exe`). `Vigil-Inject-<version>-windows.exe --self-check report.json` checks that
the file and the runtime inside it belong together, without starting anything.
Exactly [what Vigil does on your computer](docs/ANTIVIRUS.md#what-vigil-does-on-your-computer), and the [code signing policy](docs/ANTIVIRUS.md#code-signing-policy).

## Build

Requirements: Visual Studio 2022 Build Tools (x64), CMake ≥ 3.20, Rust (`rustup`; the toolchain is pinned in
`rust/rust-toolchain.toml`), and Python 3 and a JDK for the tests.

```powershell
cmake -S . -B build -A x64 -DVIGIL_BUILD_RUST=ON    # without the option: Vigil.exe, Vigil.dll and the launcher's, and JNI tests only
cmake --build build --config Release
ctest --test-dir build -C Release --output-on-failure   # every test and every comparison with the frozen C++ references
build\cargo\release\vigil-app-preview.exe           # UI + engine with a simulated arena
build\cargo\release\vigil-app-preview.exe --shot out.png --page players --player Kestrel --tab evidence --theme 7
build\Release\Vigil.exe --self-check report.json   # verifies the exe and its embedded runtime; starts nothing

cd rust; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test --release; cd ..
build\cargo\release\replay-check.exe tests\traces\golden-arena.vtrace tests\traces\golden-arena.expect.json --strict --engine
python tools\ci\runtime_parity.py probe --dll build\Release\Vigil.dll --host build\Release\VigilProbeHost.dll --harness build\cargo\release\vigil-runtime-harness.exe --work build\probe   # Vigil.dll in a real JVM over Java stand-ins of the game
```

Vigil is a Rust program: `Vigil.exe`, the launcher, and `Vigil.dll`, which runs in the game. The DLL is a small
platform layer (its entry, the `SwapBuffers` and window hooks, the version handshake) and the game runtime over it, with
the detection engine, the utilities and identity tools, and the interface. Each part replaced a C++ one that was removed
([how](docs/ARCHITECTURE.md#9-history)); what the C++ code did on the same inputs is frozen under `tests/fixtures`
and `tests/probe-game/expected`, and CTest compares with it on every build
([docs/VALIDATION.md](docs/VALIDATION.md)). The tests that draw are skipped without OpenGL framebuffer
objects, the probe game without a JDK.

`build\Release\Vigil.exe` is the distributable (published as `Vigil-Inject-<version>-windows.exe`); it embeds
`Vigil.dll`. CMake builds both through cargo with their resources (`rust/crates/vigil-dll`, `vigil-launcher`). The
version comes from `version.yaml`. The Java shims (`java/classes/`, embedded in the Rust runtime) are
generated from `java/src` with `python tools/build_java.py`, which builds the Vigil mod's classes (`java/mod`,
[docs/DESIGN.md](docs/DESIGN.md)) too; brand assets with
`python tools/make_brand_assets.py`. CI and releases: [docs/RELEASE_PROCESS.md](docs/RELEASE_PROCESS.md).

## Layout

```
java/            the Java shims Vigil defines in the game (source and compiled classes)
rust/            Cargo workspace (rust/README.md): vigil-dll (Vigil.dll), vigil-platform (its entry thread
                 and hooks), vigil-handshake (what Vigil.exe and Vigil.dll agree on), vigil-runtime (the
                 game runtime, its replay harness, and preview), vigil-jni
                 (JNI bindings, the recording proxy, the runtime tape), vigil-detection (the engine),
                 vigil-services (utilities and identity tools), vigil-app (the interface),
                 vigil-ui (its toolkit), vigil-formats (every file format),
                 vigil-launcher (Vigil.exe); for tests vigil-testgen (generated test sessions) and
                 vigil-testgame (a game for the launcher's tests)
tests/           golden trace, fixtures, and the C++ code's frozen results
                 (tests/fixtures/*-reference), the probe game (tests/probe-game), the JNI tests
                 (tests/jni), the launcher's test programs (tests/launcher)
tools/           the comparison instruments and repository checks (tools/ci), Java and brand
                 asset builders
docs/            checks, architecture, design, validation, release process
```

## Documentation

**For players:** [How each check works](docs/CHECKS.md) · [What works where](docs/COMPATIBILITY.md) · [Antivirus, and what Vigil does on your computer](docs/ANTIVIRUS.md) · [Privacy](docs/PRIVACY.md)

**For developers:** [Architecture](docs/ARCHITECTURE.md) · [Design](docs/DESIGN.md) · [Interface and brand](docs/UI_UX.md) · [Validation](docs/VALIDATION.md) · [What the checks were tried against](docs/TRIED_AGAINST.md) · [Release process](docs/RELEASE_PROCESS.md) · [Roadmap](ROADMAP.md)

## License

Vigil is free software: you may use, study, change, and share it under the [GNU General Public License, version 3](LICENSE)
(`GPL-3.0-only`). Whoever passes on a changed version must pass on its source under the same license. It comes without any warranty.
An [additional permission](ADDITIONAL_PERMISSION.md) allows combining Vigil with Minecraft and its mod loaders, and passing that on.

Copyright © 2026 the Vigil authors.

Inter typeface © The Inter Project Authors, SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).

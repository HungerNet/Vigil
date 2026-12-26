# The Vigil mod (ROADMAP.md, step 7)

A mod for those who play with a mod loader: they put one file into the folder `mods`, and Vigil is there whenever the game starts.
Vigil.exe is not needed for it, and does not get in its way. Everyone else (Vanilla, Lunar Client) uses Vigil.exe.

**State**: plays in the real 1.21.11 and in the 26 versions with Fabric and NeoForge, on Windows and Linux (GitHub's computers), and in
Forge 1.8.9. The author agreed on 2026-12-23 that it is published with a release of Vigil when it is ready; not on Modrinth or CurseForge
(see [Before it is published](#before-it-is-published)).

## One file

`Vigil-mod.jar`, made by [tools/make_mod.py](../../tools/make_mod.py) with every build, beside Vigil.exe. Each loader looks for its own description of a
mod and leaves the others' alone, so one file serves all:

| Loader | Minecraft | Reads | Starts |
|---|---|---|---|
| Fabric | 1.21.11; 1.8.9 through Legacy Fabric | `fabric.mod.json` | `vigil.mod.Fabric`, when it starts the client's mods |
| NeoForge | 1.21.11 | `META-INF/neoforge.mods.toml` | `vigil.mod.NeoForge`, which has its annotation |
| Forge | 1.8.9 | `mcmod.info` | `vigil.mod.Forge`, once all mods are loaded |
| Forge | 1.21.11 | `META-INF/mods.toml`, `pack.mcmeta` | the same class, which Forge makes an object of |

* The versions of Minecraft come from vigil-handshake's `SUPPORTED`, the list that Vigil.exe goes by. A loader refuses the mod in any other.
* The classes are Java 8 bytecode, which Java 8, 21 and 25 all load. They are compiled against stubs ([java/mod/stubs](../../java/mod/stubs)), as the
  classes are that Vigil defines in the game: no loader is downloaded, and no Gradle is needed. Fabric's API is not needed either.
* The same input always gives the same file, byte for byte.

## What the Java part does

[Library.java](../../java/mod/src/vigil/mod/Library.java), about 190 lines. It writes the library for this system to `%LOCALAPPDATA%\Vigil\mod\<hash>\Vigil-mod.dll`
(Linux: `~/.local/share/Vigil/mod/<hash>/libVigil-mod.so`; macOS: `~/Library/Application Support/Vigil/mod/<hash>/libVigil-mod.dylib`) and has Java load it (`System.load`). Nothing is injected, and no other program is touched.

* The folder is named after the file's contents. Windows does not let go of a library that another game still uses, so another version gets a
  folder of its own. Those of earlier versions are removed at the next start.
* The file is compared with the mod's copy at every start and written again if it differs, first beside its place and then moved there: two
  games that start together cannot get half a file.
* Whatever goes wrong is one line in the game's log, `[Vigil] …`, and the game starts without Vigil. So it is where the file has no library
  for the system or its processor.

**Java 24 and later** warn when a program loads a library of its own ("restricted method … `System::load`"), and a later one is to refuse it, unless the
program was started with `--enable-native-access`. Minecraft starts itself with `--enable-native-access=ALL-UNNAMED` since 26.1.2 (read in Mojang's version
files), because its own libraries need it. That covers Fabric's mods, and NeoForge's too: 26.4.1 loads it with Java 25.

## What is different in the library

It is the same `Vigil.dll`. By the name of its file it knows that Java loaded it (`vigil_handshake::is_the_mods`):

* **It waits longer for the game's window**: 10 minutes instead of 45 seconds. Mods are started before the window exists, and other mods may take their time.
* **No message box**, only the log: a mod must not stand in the way of a game that starts.
* **It waits for the game's own thread.** NeoForge 26 starts mods while the game is still on a thread called "main". Asked then, Java gives a second copy of
  Minecraft that nobody runs (and starts it), and Vigil read that one and gave up (seen and corrected on 2026-12-23).
* **It is never unloaded**, also when it could not start: Java holds on to what it loaded.
* **It says so in its claim** on the game. Vigil.exe then leaves it alone, whatever its version: asking to restart the game for an update, as it does with an
  older Vigil of its own, would only load the same mod again.

Forge 1.8.9 and NeoForge show a picture while they load, drawn by a thread of their own in the game's window. Vigil draws on the game's thread only, so it leaves
those frames alone. That is needed with Vigil.exe too and is part of step 5.

## Tests

| Test | What |
|---|---|
| `mod_file` (CTest) | Made twice it is the same; exactly the files it should have; each description names this version, the right versions of Minecraft and a class that is there |
| `mod_loads` (CTest, needs a JDK) | A Java program starts the mod: the library is written, repaired, replaced and loaded; two games at once; a broken library; Vigil without a Minecraft gives up quietly and the program goes on |
| `launcher_parity` | Vigil.exe meets the mod in a game: "already running", no notification |
| `play.py --mod` (by hand) | The whole real-game test with Vigil as a mod instead of loaded from outside |

## Steps

| # | What | State |
|---|---|---|
| M1 | The file, the Java part, the library's differences, the tests above | written |
| M2 | `play.py --mod` in Fabric and NeoForge 1.21.11 | done on 2026-12-23: loaded, connected, drawn and closed in both. Fabric 46 of 49 as expected, NeoForge 48 of 49; the rest are bots that were not noticed, or noticed as something else, with 29 frames a second, as without the mod ([MC_26.md](MC_26.md)) |
| M3 | `play_1_8_9.py --mod`: Forge 1.8.9 | done on 2026-12-23: 0 problems |
| M4 | The 26 versions, when step 8 has added them to `SUPPORTED` | done on 2026-12-23, of 49 checks right: Fabric 26.2 47 to 48, 26.3 46 to 48 (Linux and Windows), 26.4.1 49, 26.1.2 on Linux 48; NeoForge 26.1.2 47, 26.3 47 (Linux 46), 26.4.1 49. The rest are bots taken for something else, and BHop on honest running ([MC_26.md](MC_26.md)) |
| M5 | Publishing: `Vigil-Mod-<version>.jar`, in the same release as the injection and with the same version number (decided on 2026-12-23) | the workflow is written ([RELEASE_PROCESS.md](../RELEASE_PROCESS.md)); see below |

## Before it is published

1. **The licence.** Vigil is under the GPL-3.0, Minecraft is not free software, and a mod runs as one program with it. Whether the GPL allows passing
   on such a combination is disputed. An [additional permission](../../ADDITIONAL_PERMISSION.md) (GPL-3.0, section 7) allows it: **decided by the author on
   2026-12-23**. It is in the mod's file beside the licence. It holds only as long as every contributor agrees to it.
2. **Modrinth and CurseForge.** Modrinth forbids mods that give an unfair advantage. Whether Fast Buy, the denickers and the highlight count
   is to be asked first (ROADMAP.md §5).
3. **Updates.** Mods are updated by hand or by the launcher that installed them. The mod looks for a newer version itself (vigil-runtime's `new_version.rs`) and opens
   the release's page; it installs nothing.

## Waiting for the key

Some programs have to be in the game before Vigil. Vigil.exe can ask before it connects; the mod comes with the game, so it has the setting `mod.waitsForKey`. With it the
library is loaded, claims the game and then only reads the keyboard (vigil-dll's `wait.rs`): on Windows `GetAsyncKeyState` while the game's window is in front, on Linux the
display's own answer (vigil-handshake's `x11.rs`; no Xlib, whose errors end the program), on macOS Core Graphics. Nothing of the game is looked up before. A game
that runs in Wayland without X11 shows its keys to nobody: there the button in the list of mods starts Vigil. Mod Menu asks every mod for its screen as soon as the list
opens, so only the second question of the same list counts as a click (`Config.java`).
`play.py --mod … --waits` tries it.

## How it updates itself

Since 1.0-dev.65, and asked for by the user (2026-12-26). Vigil Inject updates itself, and most people never look for a new file of a mod.

The mod's file cannot be replaced while a game runs on Windows, and a second file beside it is a mistake for some loaders. Neither is needed: that file only unpacks
the library and loads it, so a newer library can come from somewhere else.

1. **The release** has a second offer, `Vigil-Mod.update`, beside `Vigil.update`: version, size and SHA-256 of `Vigil-Mod-<version>.jar`, signed with the same key.
2. **A running Vigil** looks for a new version every few hours (`new_version.rs`). As with Vigil.exe, the player decides: Settings → About has the button "Update to …",
   and "Update by itself" does the same without being asked, outside matches; it is off until the player switches it on. The file and its offer go to `mod/next/` in
   Vigil's folder, and Vigil says that the version starts with the next game.
3. **`Newer.java`** looks there at the next start. It checks the signature of the offer and the file itself, with Java's own `SHA256withECDSA`: whatever else could write
   into that folder must not be able to have the game load something. A version that is not newer than the mod's own is left where it is: another game of the player's may
   have an older file of the mod.
4. **If it does not do well**, an earlier one is used. `Newer.java` counts each start in `tries`, and Vigil takes the count away when the game ends well: Java's shutdown
   hook runs, there is no new report in `crash-reports`, and Vigil had not stopped itself. Ten minutes in a world are enough too, so that a player who always kills the
   game keeps the update. (Until 1.0-dev.66 the first frame was enough.) After two starts in a row without that, the next one that is newer than the mod's own file is
   loaded: `mod/good/` has the last version that did well, moved there when the one after it is fetched, with a count of its own; then comes the file's own library. The
   player is told in the chat, and About offers to fetch the version again. While the mod waits for its key (`mod.waitsForKey`), and in a Minecraft that Vigil does not
   know, nothing is counted. A file that is damaged or not signed is refused at once.
5. **The mod's own Java classes stay old.** They have a number (`Newer.CLASSES`), and the offer names the one that its library needs. A library that calls something new in
   them raises it; players with an older file are then only told of that version. `loader` in the mod's folder tells Vigil which classes loaded it. (`good` came with
   1.0-dev.67's classes. An older file of the mod goes back to its own library.)
6. **The game's list of mods** has read the version from the mod's file. Vigil puts its own there (`game/mod_list.rs`), in what the mod loader keeps of the mod. The file is
   not touched, so a launcher's list, which reads that, shows the old version.
7. **A newer Minecraft** needs no new file: from 26.1.2 on the mod loaders may load it in every version. In one that Vigil does not know, Vigil does nothing in the game, writes
   so into the list of mods, and looks for a newer version like everywhere else. (With a fixed list, as until 1.0-dev.66, the loader stops the game before Vigil could look.)

`tools/ci/mod_checks.py loads` goes through the loading with a key of its own, and `tests/real-game/updates.py` through all of it in a real game.

**The file itself** is replaced only if the player switched that on ("Replace the file in mods, too", since 1.0-dev.68; the user's wish of 2026-12-26). Launchers and
modpacks know their files by their contents, and may put the old one back or call the new one damaged; and it is what Vigil goes back to when nothing else works. So only a
version that did well takes its place, and only when a game with it has ended well. Windows keeps the file locked while the game runs: therefore Vigil starts a small program
at the end, `Swap.java` out of the fetched file, with the game's own Java. It waits up to two minutes, puts the new file in the old one's place in one step, and then changes
the name, if that was `Vigil-Mod-<version>.jar`. A link, or a file that is not the mod's, is left alone. What came of it is in the next game's log.

Off for a file from a site that keeps its mods up to date itself, once there is one (Modrinth, CurseForge): the launcher does it there. Their rules, read on 2026-12-26,
do not forbid it.

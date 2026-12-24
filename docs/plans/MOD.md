# The Vigil mod (ROADMAP.md, step 7)

A mod for those who play with a mod loader: they put one file into the folder `mods`, and Vigil is there whenever the game starts.
Vigil.exe is not needed for it, and does not get in its way. Everyone else (Vanilla, Lunar Client) uses Vigil.exe.

**State**: on branch `next-mod`, tried in the real games on GitHub's computers. It is published with a release of Vigil as soon as they all pass; the
author agreed on 2026-12-23. Not on Modrinth or CurseForge (see [Before it is published](#before-it-is-published)).

## One file

`Vigil-mod.jar`, in a release `Vigil-Mod-<version>.jar`, made by [tools/make_mod.py](../../tools/make_mod.py) with every build, beside Vigil.exe. Each loader looks for its own description of a
mod and leaves the others' alone, so one file serves all:

| Loader | Minecraft | Reads | Starts |
|---|---|---|---|
| Fabric | 1.21.11 | `fabric.mod.json` | `vigil.mod.Fabric`, when it starts the client's mods |
| NeoForge | 1.21.11 | `META-INF/neoforge.mods.toml` | `vigil.mod.NeoForge`, which has its annotation |
| Forge | 1.8.9 | `mcmod.info` | `vigil.mod.Forge`, once all mods are loaded |
| Forge | 1.21.11 | `META-INF/mods.toml` | the same class, which Forge makes an object of |

* The versions of Minecraft come from vigil-handshake's `SUPPORTED`, the list that Vigil.exe goes by. A loader refuses the mod in any other.
* The classes are Java 8 bytecode, which Java 8, 21 and 25 all load. They are compiled against stubs ([java/mod/stubs](../../java/mod/stubs)), as the
  classes are that Vigil defines in the game: no loader is downloaded, and no Gradle is needed. Fabric's API is not needed either.
* The same input always gives the same file, byte for byte.

## What the Java part does

[Library.java](../../java/mod/src/vigil/mod/Library.java), about 170 lines. It writes the library to `%LOCALAPPDATA%\Vigil\mod\<hash>\Vigil-mod.dll` and has Java load it
(`System.load`). Nothing is injected, and no other program is touched.

* The folder is named after the file's contents. Windows does not let go of a library that another game still uses, so another version gets a
  folder of its own. Those of earlier versions are removed at the next start.
* The file is compared with the mod's copy at every start and written again if it differs, first beside its place and then moved there: two
  games that start together cannot get half a file.
* Whatever goes wrong is one line in the game's log, `[Vigil] …`, and the game starts without Vigil. So it is on Linux and macOS until step 9.

**Java 24 and later** warn when a program loads a library of its own ("restricted method … `System::load`"), and a later one is to refuse it, unless the
program was started with `--enable-native-access`. Minecraft starts itself with `--enable-native-access=ALL-UNNAMED` since 26.1.2 (read in Mojang's version
files), because its own libraries need it. That covers Fabric's mods. NeoForge gives each mod a named module, which it may not cover: to be seen in M2 and M4.

## What is different in the library

It is the same `Vigil.dll`. By the name of its file it knows that Java loaded it (`vigil_handshake::is_the_mods`):

* **It waits for the game**: for its thread, before which nothing of Minecraft may be touched, and for its window, 10 minutes each instead of 45
  seconds for the window. Mods are started before the window exists, and other mods may take their time.
* **No message box**, only the log: a mod must not stand in the way of a game that starts.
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
| `mod_checks.py made` (CI) | The file that is published has the library that Vigil.exe has, and the right version |
| `play.py --mod`, `play_1_8_9.py --mod` (by hand) | The whole real-game test with Vigil as a mod instead of loaded from outside |

## Steps

| # | What | State |
|---|---|---|
| M1 | The file, the Java part, the library's differences, the tests above | written |
| M2 | `play.py --mod` in Fabric and NeoForge 1.21.11 | done, 2026-12-23; Fabric also beside Sodium, Iris and other mods |
| M3 | `play_1_8_9.py --mod`: Forge 1.8.9 | done, 2026-12-23: 0 problems |
| M4 | The 26 versions, when step 8 has added them to `SUPPORTED`: nothing to change here | |
| M5 | Publishing | see below |

## Before it is published

1. **The licence.** Vigil is under the GPL-3.0, Minecraft is not free software, and a mod runs as one program with it. Whether the GPL allows passing
   on such a combination is disputed. An [additional permission](../../ADDITIONAL_PERMISSION.md) (GPL-3.0, section 7) allows it: **decided by the author on
   2026-12-23**. It is in the mod's file beside the licence. It holds only as long as every contributor agrees to it.
2. **Modrinth and CurseForge.** Modrinth forbids mods that give an unfair advantage. Whether Fast Buy, the denickers and the highlight count
   is to be asked first (ROADMAP.md §5). Until then: only GitHub.
3. **Updates.** Mods are updated by hand or by the launcher that installed them. Vigil's own check for updates must not offer Vigil.exe to someone who uses the mod: only an installed
   Vigil.exe looks for one, so the mod never does.

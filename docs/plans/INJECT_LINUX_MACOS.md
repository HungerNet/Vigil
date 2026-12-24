# Vigil Inject on Linux and macOS

Begun on 2026-12-24, on branch `next-inject-unix`. **A plan and a first draft; not released, and not decided.** Until it is, Linux and macOS have only the Vigil mod
([LINUX_MACOS.md](LINUX_MACOS.md)).

## What it is for

A game without a mod loader: Vanilla, and Lunar Client without Fabric or Forge. With a loader the mod does the same, and is easier to set up.

## The way in

Two ways, the same file and the same code behind both (decided on 2026-12-24):

| Way | |
|---|---|
| **1. Java's "attach", into a game that is open** | As on Windows: start a program, and Vigil is in the game. Every Java up to now allows it. Java 21 and later write a warning into the game's log, and a later one will refuse unless the game was started with permission ([JEP 451](https://openjdk.org/jeps/451)) |
| **2. `-javaagent:`, when the game starts** | For the day when the first is refused, and for whoever wants Vigil in each game without a program. A standard option of Java: no warning, and no plan to restrict it. The launcher is told once |
| The system: `ptrace`, `LD_PRELOAD`, `DYLD_INSERT_LIBRARIES` | No. The first needs administrator's rights on many systems; macOS keeps the last from protected programs; both look like an attack, and need a program for each system |

## 1. The program

`vigil-inject` ([vigil-attach](../../rust/crates/vigil-attach)) waits until one Minecraft of the player's own is open, and asks its Java to start Vigil's file. That is what Java's own tools do
(`jcmd`): a file and a signal ask Java to open a socket, and an order goes through it. No other program's memory is touched, and no right is needed that the player does not
have. Before the signal it looks whether the program is a Java that waits for it: any other would end of it. If Java refuses, the program says which line to write into the
launcher (below).

Vigil's file is inside the program (`VIGIL_FILE` when it is built), as `Vigil.dll` is inside `Vigil.exe`; it puts it into Vigil's folder as `Vigil-Inject.jar`. A program built without it
looks for one in its own folder.

For macOS the file lies beside the program, in one `.zip`: whatever is added to a finished program there breaks its signature, and only a Mac can link one. macOS also
stops programs from the internet that Apple does not know, until the player allows them in the system's settings; there the second way may be the easier one.

GitHub builds both with every push (`vigil-inject` among the results of `validate.yml`) and tries the Linux one in a Java.

## 2. The option

The option names the mod's file, which is on the player's computer anyway:

```
-javaagent:/home/me/Vigil/Vigil-Mod.jar
```

Java calls [Agent.java](../../java/mod/src/vigil/mod/Agent.java), in both ways. It looks at the name of the program that starts; if that is no game it does nothing (`=always` after
the file's name leaves the question out). Then it is the mod's own way: [Library.java](../../java/mod/src/vigil/mod/Library.java) puts the library into Vigil's folder and loads it. The library
is called `libVigil-start` there, so that Vigil knows that it is no mod and calls itself "Vigil Inject". A mod and the option together load it once: the first one leaves a note
in Java's properties.

## Where the player writes it

| Launcher | Where | Known from |
|---|---|---|
| Minecraft Launcher | Installations → Edit → More options → JVM arguments; `javaArgs` in `launcher_profiles.json` | general knowledge; **not tried here** |
| Lunar Client | JVM arguments in the settings of a profile, since November 2025 | [Lunar's news](https://www.lunarclient.com/news/lunar-client-monthly-recap-november-2025); **not tried with `-javaagent:`** |
| Prism Launcher | Settings → Java → JVM arguments | **not tried** |

`javaArgs` replaces the launcher's own arguments (how much memory the game gets), so whoever writes it has to keep those.

**Later, a small program** could do this for the player: put the file into Vigil's folder, write the line after asking, take it out again. The first release would do with
instructions on vigilclient.com. An update would then only replace the file, whose name must stay the same.

## What can go wrong

| Question | State |
|---|---|
| Java 24 and later warn when a library is loaded ("restricted method"), and a later Java will want permission ([JEP 472](https://openjdk.org/jeps/472)) | The same holds for the mod and for the game's own libraries. If the game does not allow it itself, the line gets a second part: `--enable-native-access=ALL-UNNAMED` |
| Linux may forbid one program to look into another (a sandbox: the launcher from Flatpak or Snap) | To be tried. The game's folder for temporary files is found through `/proc`, which also works for a container of the player's own |
| macOS may refuse a library that Apple does not know | To be tried on a Mac with a downloaded file; on Apple's processors a library needs at least a signature of its own ("ad hoc"). The mod has the same question |
| Lunar Client may refuse the option, or its rules may | To be tried on Windows first (the launcher is the same), in a world of one's own. Its rules are to be read before Vigil recommends it |
| The file is moved or deleted: Java then does not start the game at all | The instructions must say so. The file belongs into Vigil's folder, not among the downloads |
| Vigil fails while it starts | The game goes on without it (`mod_checks.py`: "broken") |

## Steps

| # | What | Proof | State |
|---|---|---|---|
| J1 | `Agent.java`, the line `Premain-Class` in the file, the name of the library | `mod_checks.py loads`: "by Java" | written |
| J2 | Vanilla 1.21.11 and 26 in the real game on Linux | `play.py --agent` on GitHub's computer | Done on 2026-12-24: Vanilla 26.4.1 and 1.21.11, everything as with the mod; again with all that 1.0-dev.52 brought |
| J3 | The same on macOS | GitHub's Mac | 26.4.1 on 2026-12-24: as with the mod there, 18 of 19. `/vigil` and Enter do not open the menu, its key does. How it looks nobody knows yet: the graphics card of GitHub's Macs is a virtual one ([LINUX_MACOS.md](LINUX_MACOS.md), X6) |
| J4 | Lunar Client | By hand, a world of one's own | |
| J5 | 1.8.9 without a loader on Linux: Vigil's own classes stand where the game calls them, as in the mod for Forge | `play_1_8_9.py --agent` | Done on 2026-12-24: Vanilla 1.8.9, all as it should be |
| J5b | The program: the same three versions, each into the open game; Java 8 to 25 in `mod_checks.py` | `--inject` in all three scripts | On Linux done on 2026-12-24 for Vanilla 26.4.1 and 1.8.9 (Java 8), and with Java 17, 21 and 25; 1.21.11 with all its cheats, and macOS with 26.4.1 (only `/vigil` and Enter do not open the menu there, as in J3). All of them again with 1.0-dev.52 |
| J6 | The words: instructions ([a draft](INJECT_INSTRUCTIONS.md)), `compatibility.json` (Inject on Linux and macOS is "not planned" there), the site, the introduction inside the game | | after the decision |
| J7 | The file inside the program (written); the program's names for each system; what macOS says to a program from the internet | | |

**To decide before J6:** whether it is released at all, and whether the file has one name for both uses or a second one (`Vigil-Inject-<version>.jar`, the same content).

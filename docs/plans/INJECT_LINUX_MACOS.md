# Vigil Inject on Linux and macOS

Begun on 2026-12-24, decided on 2026-12-25, in every release from 1.0-dev.58 on. How a player uses it: [README](../../README.md). The mod for the same systems:
[LINUX_MACOS.md](LINUX_MACOS.md).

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

`vigil-inject` is the same program as `Vigil.exe` ([vigil-launcher](../../rust/crates/vigil-launcher)): the same window, the same questions, the same waiting Vigil with its
icon, the same settings (`launcher.json`). Only what the system does is written for each: `src/windows`, `src/unix` and `src/unix/mac`.

| | Windows | Linux | macOS |
|---|---|---|---|
| The way into the game | the launcher's own loader | Java's "attach" (below) | the same |
| The window | OpenGL | X11, also on Wayland desktops (XWayland); drawn by the processor (`soft.rs`) | AppKit, drawn the same way |
| The icon | beside the clock | StatusNotifierItem and its menu, over D-Bus (KDE, Cinnamon, Xfce, …; GNOME with an extension) | in the menu bar |
| Notifications | Windows' | the desktop's, over D-Bus | macOS'; if Vigil may not, through `osascript` |
| Installed as | `%LOCALAPPDATA%\Programs\Vigil` | `~/.local/lib/vigil`, an entry among the applications | `/Applications/Vigil.app`, or `~/Applications` without administrator's rights |
| Starts with the login | registry | `~/.config/autostart/vigil.desktop` | `~/Library/LaunchAgents/io.github.hungernet.vigil.plist` |
| What one Vigil tells another | named events | locked files in Vigil's folder `run` | the same |
| What the Vigil in the game says | shared memory | a locked file `.vigil_pid<number>` beside Java's own (`vigil-handshake`, `elsewhere.rs`) | the same |
| A new version | takes it, when there is a key | tells of it and opens the page | the same |

The program for Linux is one file that needs nothing from the system, not even its C library: so it speaks X11 and D-Bus itself, over their sockets (`x11.rs`, `dbus.rs`), and
asks `curl` or `wget` for the list of versions. Without a screen it does its work in words, as it does with `--pid`, `--list` and `--install`.

**The way in** ([vigil-attach](../../rust/crates/vigil-attach)) is what Java's own tools do (`jcmd`): a file and a signal ask Java to open a socket, and an order goes through it.
No other program's memory is touched, and no right is needed that the player does not have. Before the signal it looks whether the program is a Java that waits for it: any
other would end of it.

Vigil's file is inside the program for Linux (`VIGIL_FILE` when it is built), as `Vigil.dll` is inside `Vigil.exe`, and in `Contents/Resources` of the application for macOS. The
program puts it into Vigil's folder as `Vigil-Inject.jar`. On macOS the copy is in `~/Library/Vigil`, because Vigil's own folder has a space in its name there, at which a launcher
would cut the line below in two.

**Which games it finds**: every Java of the player's own that was started with the game's class or a loader's (`game.rs`), also in a container (Flatpak's Minecraft or Prism
Launcher: the program puts the file into the container's own folder for temporary files, where that game sees it). A game whose version nobody can tell counts as one that Vigil
knows: once inside, it looks itself.

**Lunar Client** starts its Java with `-XX:+DisableAttachMechanism`: nothing is to come in while the game runs. Vigil respects that and does not look for a way around; the
window says that the game is closed to it. Any other game that is started like this gets the same answer.

**macOS** gets a disk image with the application, made by [make_mac_app.py](../../tools/make_mac_app.py). Apple has not signed it (that costs a yearly fee), so macOS stops it once,
until the player allows it in the system's settings.

`tests/inject/on_linux.py` and `on_mac.py` do what a player does: open the window, install, use the icon's menu, start games, answer the question, remove it. GitHub runs the first
with every push, and the second on Macs with Apple's processor.

## 2. The option

The option names the file that `vigil-inject --install` puts there (it has the same content as the mod's):

```
-javaagent:/home/me/.local/share/Vigil/Vigil-Inject.jar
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

`vigil-inject --install` puts the file there and shows the line; the player writes it. An update replaces only the file, whose name stays the same. **Later** the program
could write the line itself after asking, and take it out again.

## What can go wrong

| Question | State |
|---|---|
| Java 24 and later warn when a library is loaded ("restricted method"), and a later Java will want permission ([JEP 472](https://openjdk.org/jeps/472)) | The same holds for the mod and for the game's own libraries. If the game does not allow it itself, the line gets a second part: `--enable-native-access=ALL-UNNAMED` |
| Linux may forbid one program to look into another (a sandbox: the launcher from Flatpak or Snap) | Tried with a container like Flatpak's in every build (`mod_checks.py --container`). Not tried with a real Flatpak or Snap |
| macOS may refuse a library that Apple does not know | To be tried on a Mac with a downloaded file; on Apple's processors a library needs at least a signature of its own ("ad hoc"). The mod has the same question |
| Lunar Client may refuse the option, or its rules may | To be tried on Windows first (the launcher is the same), in a world of one's own. Its rules are to be read before Vigil recommends it |
| The file is moved or deleted: Java then does not start the game at all | The instructions must say so. The file belongs into Vigil's folder, not among the downloads |
| Vigil fails while it starts | The game goes on without it (`mod_checks.py`: "broken") |

## Steps

| # | What | Proof | State |
|---|---|---|---|
| J1 | `Agent.java`, the line `Premain-Class` in the file, the name of the library | `mod_checks.py loads`: "by Java" | written |
| J2 | Vanilla 1.21.11 and 26 in the real game on Linux | `play.py --agent` on GitHub's computer | Done on 2026-12-24: Vanilla 26.4.1 and 1.21.11, everything as with the mod; again with all that 1.0-dev.52 brought |
| J3 | The same on macOS | GitHub's Mac | Done on 2026-12-25: 1.8.9, 1.21.11, 26.1.2, 26.3, 26.4 and 26.4.1 without a loader, all as on Windows. How it looks on a real graphics card nobody knows yet: that of GitHub's Macs is a virtual one ([LINUX_MACOS.md](LINUX_MACOS.md), X6) |
| J4 | Lunar Client, by the line in its launcher | By hand, a world of one's own | Open; the program itself is not let in (above) |
| J5 | 1.8.9 without a loader on Linux: Vigil's own classes stand where the game calls them, as in the mod for Forge | `play_1_8_9.py --agent` | Done on 2026-12-24: Vanilla 1.8.9, all as it should be |
| J5b | The program, into the open game: each version with each loader; Java 8 to 25 in `mod_checks.py` | `--inject` in all three scripts | Done on 2026-12-25: all 27 on Linux; 21 of 27 on macOS, the others were still waiting for a Mac. Vigil was let in and drew in every one |
| J6 | The words: README, `compatibility.json`, the site | | README and `compatibility.json` done with 1.0-dev.58; the site is open |
| J7 | What macOS says to an application from the internet | A real Mac and a download | Open |
| J8 | The window, the icon, the installation and the waiting Vigil, as on Windows; the application for macOS in a disk image | `on_linux.py`, `on_mac.py`, and `play_1_8_9.py --inject`, which has the waiting Vigil find the game | With 1.0-dev.61 on GitHub's computers. Open: a person's own desktop, above all its icons, notifications and sizes of the screen |

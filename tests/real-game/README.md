# Vigil in a real Minecraft

The probe game ([tests/probe-game](../probe-game)) is a stand-in: it has what we know of the game. Here Vigil runs in the game itself,
1.21.11 ([MC_1_21_11.md](../../docs/plans/MC_1_21_11.md), M2b), and 26.1.2 to 26.4.1 ([MC_26.md](../../docs/plans/MC_26.md)). Not part of CTest:
by hand on Windows, or on one of GitHub's computers, where it is slow (about 30 frames a second).

```powershell
python tests\real-game\get.py 1.21.11 --to C:\games\test --runtime   # about 500 MB, once; --fabric, --neoforge or --forge for those
python tests\real-game\play.py C:\games\test\1.21.11\launch-vanilla.json --dll build\cargo\release\Vigil.dll `
    --harness build\cargo\release\vigil-runtime-harness.exe --work C:\games\test\run
```

`--runtime` brings the Java that Mojang's launcher runs that version with (21 for 1.21.11, 25 for 26). `javac` of Java 21 has to be on the path,
or named with `--javac`; the game runs in Mojang's Java, or in the one named with `--java`.

With `--mod build\Release\Vigil-mod.jar` instead of `--dll`, the first client starts with the Vigil mod ([MOD.md](../../docs/plans/MOD.md); Fabric and
NeoForge). Nothing is loaded from outside then.

With `--exe build\Release\Vigil.exe` instead, `Vigil.exe` is started beside the first client and connects by itself, as for a player.

`get.py … --beside sodium iris lithium` also brings other people's mods (from Modrinth, their newest release for that version). The first client has
them then, beside Vigil.

Two clients start. The first opens a world to this computer only and has Vigil in it, the second joins and does what the script says: the
ways an honest player moves, fights and builds, then a cheat for each check. It takes seven minutes, refuses to start while somebody uses
the computer or memory is short, and stops by itself when somebody comes back or memory gets short. Nobody is signed in; Mojang's sign-in
addresses lead nowhere.

| File | What it is |
|---|---|
| `get.py` | Downloads the game and its Java from Mojang (and Fabric's loader, or NeoForge or Forge with its own installer), each file checked against its publisher's SHA-1 |
| `play.py` | The script, and what must come of it |
| `driver/Driver.java` | Runs inside each client and follows orders: presses keys, moves the mouse, plays the bots |
| `driver/Relay.java` | Stands between the second client and the server, and makes its connection a bad one |
| `driver/Names.java` | Calls the game by Mojang's names, whatever names it has |
| `windows.py`, `linux.py`, `mac.py` | Windows, pictures of them, and the memory limit |
| `mac-opengl.m` | OpenGL for a Mac without a graphics card |

Leave the computer alone while it runs, and compile nothing: the clients and their server share it, and a step that comes late looks like
a longer one to the checks. The answer to each order says how many of its ticks a client left out, because it could not keep up.

From 26.4 on the game may draw with Vulkan, and then it draws Vigil's picture as well ([MC_26.md](../../docs/plans/MC_26.md), "Drawing
without OpenGL"). `--game-draws` does the same in 1.21.11 and later where the game has OpenGL: run it once with and once without, and compare
the pictures. Such a run leaves no recording.

`--long 28` plays the same minute again and again for 28 minutes, instead of the honest ways to play and the cheats: a fight, a run, a cheat with
its alerts, the menu. After each round it asks both games for the memory outside of Java, the Java objects held for native code and the open
handles; the second game, without Vigil, shows what the game itself does. From the middle to the end none of the three may grow.
(2026-12-23, drawn with OpenGL: at most 0.5 MB in 1.21.11, 26.1.2, 26.4 and 26.4.1, and not one object. The world stays the same all the time.)

Vulkan without a graphics card (26.4 and later; 26.2 and 26.3 have Vulkan, but no such switch): `preferredGraphicsBackend:"vulkan"` in the game's options, a software driver such as Mesa's lavapipe
(`VK_DRIVER_FILES`), and `JAVA_TOOL_OPTIONS=-Drenderpearl.vulkan.allowcpudevice=1`: without that the game passes over such a driver and quietly takes
OpenGL. The game's log says which it took ("Using graphics backend").

On a Mac without a graphics card (GitHub's have a virtual one that knows no OpenGL): build `mac-opengl.m` as its second line says, and start the script with
`JAVA_TOOL_OPTIONS="-agentpath:…/libsoftgl.dylib -Dorg.lwjgl.vulkan.libname=/no/vulkan"`, `SDL_VULKAN_LIBRARY=/no/vulkan` and `preferredGraphicsBackend:"opengl"`. Without the
last three GitHub's Intel Macs end the game from 26.2 on, before it has a window: it tries Vulkan first, and the virtual card's Metal calls `abort()`. One processor
draws everything then, 3 to 10 pictures a second at 960 × 540: `mac.SLOW = 3` holds the keys longer, and smaller windows after the shop make the rest quick enough.

`--game-input` takes keys, text and the mouse from the game instead of the window ([LINUX_MACOS.md](../../docs/plans/LINUX_MACOS.md), X3), as it is where
Vigil has no hook of the window; 1.21.11 and later. The menu opens with F9 then, for what is typed in the chat goes to the game alone. No recording either.

With the variable `VIGIL_COMPATIBILITY_DOWNLOAD=1` Vigil also fetches `compatibility.json` from GitHub, as it does for a player, and the scripts say whether that
was answered. Nothing else goes online.

`run\1\vigil` holds Vigil's logs and the recording, `run\*.png` the pictures. The game's files belong to Mojang: never commit them.

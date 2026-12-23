# Vigil in a real Minecraft

The probe game ([tests/probe-game](../probe-game)) is a stand-in: it has what we know of the game. Here Vigil runs in the game itself,
1.21.11 for now ([MC_1_21_11.md](../../docs/plans/MC_1_21_11.md), M2b). By hand and on Windows; not on GitHub.

```powershell
python tests\real-game\get.py 1.21.11 --to C:\games\test             # about 250 MB, once; --fabric or --neoforge for those
python tests\real-game\play.py C:\games\test\1.21.11\launch-vanilla.json --dll build\cargo\release\Vigil.dll `
    --harness build\cargo\release\vigil-runtime-harness.exe --work C:\games\test\run --java "C:\Program Files\Java\jdk-21\bin\java.exe"
```

With `--mod build\Release\Vigil-mod.jar` instead of `--dll`, the first client starts with the Vigil mod ([MOD.md](../../docs/plans/MOD.md); Fabric and
NeoForge). Nothing is loaded from outside then.

Two clients start. The first opens a world to this computer only and has Vigil in it, the second joins and does what the script says: the
ways an honest player moves, fights and builds, then a cheat for each check. It takes seven minutes, refuses to start while somebody uses
the computer or memory is short, and stops by itself when somebody comes back or memory gets short. Nobody is signed in; Mojang's sign-in
addresses lead nowhere.

| File | What it is |
|---|---|
| `get.py` | Downloads the game from Mojang (and Fabric's loader, or NeoForge with its own installer), each file checked against its publisher's SHA-1 |
| `play.py` | The script, and what must come of it |
| `driver/Driver.java` | Runs inside each client and follows orders: presses keys, moves the mouse, plays the bots |
| `driver/Names.java` | Calls the game by Mojang's names, whatever names it has |
| `windows.py` | Windows, pictures of them, and the memory limit |

Leave the computer alone while it runs, and compile nothing: the clients and their server share it, and a step that comes late looks like
a longer one to the checks. The answer to each order says how many of its ticks a client left out, because it could not keep up.

`run\1\vigil` holds Vigil's logs and the recording, `run\*.png` the pictures. The game's files belong to Mojang: never commit them.

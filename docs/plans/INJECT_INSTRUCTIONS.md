# Vigil Inject on Linux and macOS: what the player reads

A draft for README.md and vigilclient.com. It moves there with the first release that has these files; until then nothing of it is offered
([INJECT_LINUX_MACOS.md](INJECT_LINUX_MACOS.md)).

## Which one do I need?

With Fabric, NeoForge or Forge, take the **Vigil mod**: it is easier to set up. **Vigil Inject** is for a game without a mod loader: Vanilla, on Linux and macOS.

## Linux

1. Download `Vigil-Inject-<version>-linux`, and allow it to run: right click → Properties → Executable, or `chmod +x Vigil-Inject-<version>-linux`.
2. Start it in a terminal. It waits for Minecraft and connects once the game is open. Then it ends; Vigil stays in the game until you close that.
3. In game, press **Right Shift** (rebindable) or type `/vigil`.

Vigil's settings and data are in `~/.local/share/Vigil`.

## macOS

1. Download `Vigil-Inject-<version>-macos.zip` and open it.
2. Start `vigil-inject`. macOS does not know who made it and refuses at first: open System Settings → Privacy & Security and choose **Open Anyway**.
3. As on Linux.

Vigil's settings and data are in `~/Library/Application Support/Vigil`.

## Without starting a program each time

Java can load Vigil whenever the game starts. In your launcher, open the installation's settings and add this to the end of its **JVM arguments**, in one line and with a space before it:

```
-javaagent:/home/YOU/.local/share/Vigil/Vigil-Inject.jar
```

On macOS the file is the one from the `.zip`; put it where it can stay. Leave the arguments that are there already. To stop using Vigil, take the line out again **before** you delete the
file: Java does not start the game when the file is missing.

## If it does not work

| It says | |
|---|---|
| Waiting for Minecraft … | The game is not open yet, or it belongs to another user of this computer |
| more than one Minecraft is open | `--list` shows them; `--pid NUMBER` chooses one |
| this game's Java lets nothing in while it runs | Use the line above instead |
| Vigil could not start in this game | The game's own log says why. Please report it |

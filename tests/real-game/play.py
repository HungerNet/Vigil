#!/usr/bin/env python3
"""Vigil in a real Minecraft, played by two clients that follow a script. By hand; not on GitHub.

  play.py LAUNCH.json --dll Vigil.dll --harness vigil-runtime-harness.exe --work DIR [--java java.exe] [--javac javac.exe] [--only NAME …]
          [--game-draws]
  play.py LAUNCH.json --mod Vigil-mod.jar …
  play.py LAUNCH.json --agent Vigil-mod.jar …                 Java starts Vigil before the game, without a mod loader (Linux, macOS)
  play.py LAUNCH.json --inject vigil-inject …                 Vigil Inject for Linux or macOS, waiting, finds the game that is open
  play.py LAUNCH.json --exe Vigil.exe …                       Vigil.exe finds the game and connects, as for a player
  xvfb-run play.py LAUNCH.json --dll libvigil_dll.so …        on Linux (1.21.11 and later), on a screen of its own

get.py writes LAUNCH.json. Two clients start, one opens a world of its own to this computer, the other joins it. Vigil is loaded into
the first, or comes with it as a mod (Fabric, NeoForge), and watches the second:

  names    everything Vigil looks up in the game is found
  menu     /vigil opens the menu, Escape closes it
  shop     Fast Buy: a left click in a chest that looks like the shop's Quick Buy page buys, in another chest it is the game's
  honest   the ways an honest player moves, fights and builds give no evidence, but for a single piece of a check now and then: the
           clients and their server share one computer, and a step that comes late looks like a longer one. Never a detection.
           Then the same with a bad connection: far away, wavering, breaking off
  cheats   each check finds its cheat, and alerts appear in the chat
  long     (--long MINUTES, instead of honest and cheats; Windows) the same minute of play again and again: neither the memory outside of Java
           nor what Vigil holds of Java's objects grows, beside a game without Vigil
  end      the game closes by itself, with Alt+F4 while the menu is open, and the recording of it all replays exactly

Nobody is signed in and nothing leaves the computer: Mojang's sign-in addresses point at this computer, where nobody answers. Windows
open and the first may take the mouse, so it refuses to start while somebody uses the computer, and stops when somebody comes back
(--now: neither).
"""
import argparse
import json
import os
import queue
import re
import shutil
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

if sys.platform == "win32":
    import windows
elif sys.platform == "darwin":
    import mac as windows
else:
    import linux as windows

HERE = Path(__file__).resolve().parent
PORT = 25599
MENU_KEY = 0x78  # F9: the game lets go of Shift by itself, if the real key is not down
ONLINE = "VIGIL_COMPATIBILITY_DOWNLOAD"  # with this variable Vigil fetches compatibility.json from GitHub, as it does for a player
GROUND = "execute positioned {x} 0 {z} positioned over motion_blocking run "
PROTECTION = [f"effect give @a minecraft:{e} true" for e in ("regeneration infinite 10", "resistance infinite 2", "saturation infinite 10")]
ARMOR = [("head", "helmet"), ("chest", "chestplate"), ("legs", "leggings"), ("feet", "boots")]
OPTIONS = {
    "pauseOnLostFocus": "false", "tutorialStep": "none", "skipMultiplayerWarning": "true", "joinedFirstServer": "true",
    "onboardAccessibility": "false", "narrator": "0", "renderDistance": "5", "simulationDistance": "5", "maxFps": "60",
    "enableVsync": "false", "guiScale": "2", "fullscreen": "false", "inactivityFpsLimit": '"minimized"',
    "soundCategory_master": "0.0", "autoJump": "false", "entityShadows": "false", "particles": "2",
    "renderClouds": '"false"', "biomeBlendRadius": "0", "mipmapLevels": "0",
}


class Client:
    """One running game. An order returns when the driver has carried it out."""

    def __init__(self, number: int, launch: dict, java: str, classes: Path, home: Path, settings: dict, mod: Path | None,
                 extra: dict) -> None:
        self.name, self.home = f"Dev{number}", home / str(number)
        self.data = self.home / "vigil"
        self.data.mkdir(parents=True)
        (self.data / "config.json").write_text(json.dumps({"settings": settings}), encoding="utf-8")
        self.loader, self.mod, self.beside = launch["loader"], mod, launch.get("mods", [])  # in both games: some add something to the world, and a player without them may not join
        for file in [*self.beside, *([mod] if mod else [])]:
            (self.home / "mods").mkdir(exist_ok=True)
            shutil.copy(file, self.home / "mods")
        (self.home / "options.txt").write_text("".join(f"{k}:{v}\n" for k, v in OPTIONS.items()), encoding="utf-8")
        nobody = "http://127.0.0.1:9"
        natives = self.home / "natives"
        natives.mkdir()
        # (The first is the one that pictures are taken of. The second only plays: a small window leaves the computer more time.)
        size = ("--width", "960", "--height", "540") if number == 1 else ("--width", "480", "--height", "270")
        command = [java, "-Xmx1500m", "--enable-native-access=ALL-UNNAMED", *launch.get("measure", [])]
        command += [f"-Dminecraft.api.{x}.host={nobody}" for x in ("auth", "account", "session", "services", "profiles")]
        command += [f"-D{x}={natives}" for x in ("org.lwjgl.system.SharedLibraryExtractPath", "jna.tmpdir",
                                                 "io.netty.native.workdir", "java.library.path")]
        command += launch.get("jvm", [])
        if sys.platform == "darwin":
            command.append("-XstartOnFirstThread")  # (macOS gives windows only to a program's first thread)
        command += ["-cp", os.pathsep.join([str(classes), *launch["classpath"]]), "driver.Driver", launch["names"],
                    launch["nameFile"] or "-", launch["main"], "--username", self.name, "--version", launch["version"],
                    "--gameDir", str(self.home), "--assetsDir", launch["assets"], "--assetIndex", launch["assetIndex"],
                    "--uuid", f"0000000000003000800000000000000{number}", "--accessToken", "0", "--versionType", "release",
                    *size, *launch.get("arguments", [])]
        self.log = self.home / "game.log"
        self.out = self.log.open("wb")
        self.answers: queue.Queue = queue.Queue()
        self.process = subprocess.Popen(command, cwd=self.home, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.STDOUT, env={**os.environ, "VIGIL_DATA_DIR": str(self.data), **extra})
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        for line in self.process.stdout:
            self.out.write(line)
            self.out.flush()
            at = line.find(b"DRIVER ")
            if at >= 0:
                self.answers.put(line[at + 7:].decode("utf-8", "replace").strip())
        self.answers.put(None)

    def wait_for(self, start: str, timeout: float) -> str:
        end = time.monotonic() + timeout
        while True:
            try:
                line = self.answers.get(timeout=max(0.1, end - time.monotonic()))
            except queue.Empty:
                raise RuntimeError(f"{self.name} did not say {start!r} in {timeout:.0f} s; see {self.log}") from None
            if line is None:
                raise RuntimeError(f"{self.name} ended (exit {self.process.wait(30)}); see {self.log}")
            if line.startswith("failed") or line.startswith("the driver failed"):
                raise RuntimeError(f"{self.name}: {line}; see {self.log}")
            if line.startswith(start):
                return line

    def send(self, order: str) -> None:
        self.process.stdin.write(order.encode() + b"\n")
        self.process.stdin.flush()

    def order(self, order: str, timeout: float = 60) -> None:
        self.send(order)
        self.wait_for("done: " + order.strip(), timeout)

    def ask(self, order: str, start: str, timeout: float = 60) -> str:
        self.send(order)
        answer = self.wait_for(start, timeout)
        self.wait_for("done: " + order.strip(), timeout)
        return answer

    def window(self) -> int:
        return windows.game_window(self.process.pid)


def by_hand(about: float, n: int) -> float:
    """How long a person takes the n-th time (seconds): never as long as the time before. Always the same to the tick is what software does."""
    return about * (1, 1.3, 0.9, 1.6, 1.1, 1.4, 1.2)[n % 7]


class Play:
    one: Client
    two: Client

    def __init__(self, work: Path, version: str) -> None:
        self.work = work
        self.version = version
        self.short = False  # without the cheats
        self.problems: list[str] = []
        self.read = 0

    def check(self, right: bool, what: str) -> None:
        print(("  ok    " if right else "  WRONG ") + what, flush=True)
        if not right:
            self.problems.append(what)

    def commands(self, *texts: str) -> None:
        for text in texts:
            self.one.order("command " + text)

    def journal(self) -> list[dict]:
        """What the checks wrote down since the last time."""
        files = sorted((self.one.data / "sessions").glob("*.jsonl"))
        lines = [json.loads(x) for f in files for x in f.read_text(encoding="utf-8").splitlines()]
        new, self.read = lines[self.read:], len(lines)
        return new

    def log(self, name: str) -> str:
        path = self.one.data / "logs" / name
        return path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""

    def shot(self, name: str) -> None:
        windows.picture(self.one.window(), self.work / f"{name}.png")

    # ── The world ────────────────────────────────────────────────────────────────────────────────

    def prepare(self) -> None:
        self.one.order("world", 120)
        self.one.order("playing", 120)
        self.one.order(f"publish {PORT}")
        self.commands(
            'scoreboard objectives add side dummy {"text":"BED WARS","color":"yellow","bold":true}',
            "scoreboard objectives setdisplay sidebar side", "scoreboard players set a side 3",
            'scoreboard players display name a side {"text":"Red: 3"}', "time set day", "gamerule advance_time false",
            "gamerule send_command_feedback false", "difficulty peaceful")
        # (The second player's connection goes through a relay, which can make it a bad one.)
        self.two.order(f"relay {PORT + 1} {PORT}")
        self.two.order(f"join {PORT + 1}")
        self.two.order("playing", 60)
        self.commands(
            "gamemode survival @a", *PROTECTION,
            "execute as @a run attribute @s minecraft:attack_speed base set 100", "give @a minecraft:iron_sword",
            "item replace entity @a armor.chest with minecraft:iron_chestplate",
            "attribute Dev1 minecraft:knockback_resistance base set 1")
        self.place(3)

    def place(self, apart: float, back: float = 0, up: int = 0) -> None:
        """Both on the ground: Dev2 around the middle, Dev1 so far from it."""
        self.commands(GROUND.format(x=-back, z=0) + "tp Dev1 ~ ~ ~ -90 0",
                      GROUND.format(x=apart, z=0) + f"tp Dev2 ~ ~{up} ~")
        time.sleep(0.7)

    def floor(self, block: str, depth: int = 1) -> None:
        self.commands(GROUND.format(x=0, z=0) + f"fill ~-24 ~-{depth} ~-24 ~24 ~-1 ~24 minecraft:{block}")

    # ── What is played ───────────────────────────────────────────────────────────────────────────

    def game_draws(self) -> bool:
        return "the game draws Vigil's picture" in self.log("runtime.log")

    def connect(self, exe: Path, title: str | None) -> None:
        """Vigil.exe is started beside the first game, which shows its first page. `title`: as mods change the window's."""
        import play_1_8_9 as old
        if title:
            windows.rename(self.one.window(), title)
        launcher = subprocess.Popen([str(exe)], env={**os.environ, "VIGIL_DATA_DIR": str(self.one.data)})
        old.wait("Vigil.exe shows its window", lambda: old.window_of(launcher.pid), 30)
        time.sleep(2)
        windows.picture(old.window_of(launcher.pid), self.work / "launcher-asks.png")
        old.click(old.window_of(launcher.pid), 314, 298)  # Only this time
        try:
            old.wait("Vigil is ready", lambda: "Vigil ready" in self.log("vigil.log"), 60)
            launcher.wait(30)
        finally:
            if launcher.poll() is None:
                windows.picture(old.window_of(launcher.pid), self.work / "launcher.png")
                launcher.kill()
        self.check(launcher.returncode == 0, "Vigil.exe finds the game, loads Vigil into it, and closes by itself")

    def names(self, dll: Path | None, asked_to_draw: bool) -> None:
        if dll:
            self.one.order(f"load {dll.as_posix()}")
        end = time.monotonic() + 20
        while "Vigil ready" not in self.log("vigil.log") or "UI render path" not in self.log("runtime.log"):
            if time.monotonic() > end:
                break
            time.sleep(0.2)
        time.sleep(1)
        log = self.log("vigil.log") + self.log("runtime.log")
        self.check("Vigil ready" in log, "Vigil starts")
        said = re.findall(r"the game has (.*)'s names", log)
        self.check(bool(said) and said[-1].split()[-1] == self.version, f"the game is {self.version} (Vigil: {said[-1] if said else 'nothing'})")
        for what in ("client: ", "reader: "):
            found = [x.split(what)[1] for x in log.splitlines() if what in x]
            numbers = found[-1].split(", ")[-1].split(" of ") if found else ["", "?"]
            self.check(numbers[0] == numbers[1], f"{what.strip(': ')} finds {found[-1] if found else 'nothing'}")
        self.check("In game (BED WARS)" in log, "the sidebar says which game is played")
        how = "through the game" if self.game_draws() else "with OpenGL"
        self.check("UI render path active" in log and (self.game_draws() or not asked_to_draw), f"Vigil draws, {how}")

    def settle(self) -> None:
        """At first Java still translates the game, and a computer without a graphics card draws one or two pictures a second: too few to notice
        a key that is down for a third of a second."""
        quick, end = 0, time.monotonic() + 120
        while quick < 3 and time.monotonic() < end:
            time.sleep(1)
            quick = quick + 1 if int(self.one.ask("fps", "fps").split()[1]) >= 5 else 0

    def waits(self) -> None:
        """The mod was told to wait for its key: until then nothing of Vigil is in the game. (In Windows the test's keys are only for the
        window, and Vigil asks for real ones there: so the button in the list of mods starts it.)"""
        time.sleep(3)
        log = self.log("vigil.log")
        self.check("waiting: Vigil starts when" in log and "attached to JVM" not in log, "the mod waits, and does nothing in the game")
        if sys.platform == "win32":
            self.one.order("menu TitleScreen")
            for _ in range(2):  # Mod Menu asks once when it opens; the second time is the player's click.
                self.one.order("configuration")
                time.sleep(1)
            self.one.order("close")
        else:
            windows.key(self.one.window(), MENU_KEY)
        time.sleep(1)
        started = "the player starts Vigil: the " + ("button" if sys.platform == "win32" else "key")
        self.check(started in self.log("vigil.log"), f"its {started.rsplit(' ', 1)[1]} starts it")

    def by_key(self) -> bool:
        return "input comes from the game" in self.log("runtime.log")

    def open_menu(self) -> str:
        if self.by_key():
            windows.key(self.one.window(), MENU_KEY)
        else:
            self.one.order("chat /vigil")
            time.sleep(0.4)
            windows.key(self.one.window(), 0x0D)
        time.sleep(1)
        return self.one.ask("screen", "screen")

    def menu(self) -> None:
        window, by_key = self.one.window(), self.by_key()
        if hasattr(windows, "front"):
            print(f"  its window is {'' if windows.front(window) else 'not '}in front")
        screen = self.open_menu()
        self.shot("menu")
        self.check("Vigil" in screen, f"{'its key' if by_key else '/vigil'} opens the menu ({screen})")
        windows.key(window, 0x1B)  # the tour
        time.sleep(0.6)
        # The search field, at the window's size at the start; search.png shows what came of it.
        windows.click(window, 732, 48)
        windows.text(window, "reach")
        time.sleep(0.6)
        self.shot("search")
        for _ in range(3):
            windows.key(window, 0x1B)
            time.sleep(0.6)
            screen = self.one.ask("screen", "screen")
            if screen == "screen none":
                break
        self.check(screen == "screen none", f"Escape closes it ({screen})")
        # /vigil is among the commands that the chat suggests, with what it knows.
        some, parts = (self.one.ask(f"suggest {typed}", "suggested") for typed in ("vig", "vigil "))
        self.check("vigil" in some and "status" in parts, f"the chat suggests /vigil ({some}; {parts})")
        self.one.order("chat /vi")
        time.sleep(0.4)
        windows.text(window, "g")  # (The game shows its suggestions once something is typed.)
        time.sleep(0.6)
        self.shot("suggest")
        self.one.order("close")
        if hasattr(windows, "size"):
            self.open_menu()
            sizes = [windows.size(window)]
            for _ in range(4):  # (Fullscreen and back, twice: the first time was never the hard one.)
                windows.key(window, 0x7A)
                time.sleep(2.5)
                sizes.append(windows.size(self.one.window()))
            right = sizes[0] == sizes[2] == sizes[4] and sizes[1] == sizes[3] != sizes[0]
            self.check(right, f"F11 with the menu open changes the window each time ({', '.join(f'{x} x {y}' for x, y in sizes)})")
            for _ in range(3):
                windows.key(self.one.window(), 0x1B)
                time.sleep(0.6)
                if self.one.ask("screen", "screen") == "screen none":
                    break
        if by_key:
            # Entered in the chat, where Vigil has its own in place of the game's: no server sees it.
            self.one.order("chat /vigil")
            time.sleep(0.6)
            chat = self.one.ask("screen", "screen")
            windows.key(window, 0x0D)
            time.sleep(1)
            screen = self.one.ask("screen", "screen")
            self.check("Vigil" in chat and "Input" in screen, f"/vigil opens the menu ({chat}, then {screen})")
            self.leave_menu()
        self.other_menus()

    def leave_menu(self) -> str:
        """Escape until Vigil's menu is closed: which screen is there then."""
        for _ in range(4):
            screen = self.one.ask("screen", "screen")
            if "Vigil" not in screen:
                break
            windows.key(self.one.window(), 0x1B)
            time.sleep(0.6)
        return screen

    def other_menus(self) -> None:
        """Vigil's key in the game's own menus, and back to them; but not over a chest or where somebody types."""
        for name in ("TitleScreen", "PauseScreen", "OptionsScreen", "JoinMultiplayerScreen"):
            self.one.order(f"menu {name}")
            time.sleep(0.6)
            before = self.one.ask("screen", "screen")
            windows.key(self.one.window(), MENU_KEY)
            time.sleep(1)
            opened = self.one.ask("screen", "screen")
            self.shot(f"over-{name}")
            after = self.leave_menu()
            self.check(name in before and "Vigil" in opened and after == before, f"its key opens the menu over {name}, and it goes back there ({opened}, {after})")
        for name in ("chat ", "menu InventoryScreen"):
            self.one.order(name)
            time.sleep(0.6)
            before = self.one.ask("screen", "screen")
            windows.key(self.one.window(), MENU_KEY)
            time.sleep(1)
            after = self.one.ask("screen", "screen")
            self.check(after == before != "screen none" or ("Chat" in before and "Chat" in after), f"but not over {before[7:]} ({after})")
            self.one.order("close")
            time.sleep(0.3)
        listed = any("modmenu" in Path(m).name.lower() for m in self.one.beside)
        # (Fabric has no list of mods of its own.)
        if self.one.mod and (listed or "forge" in self.one.loader):
            self.one.order("menu TitleScreen")
            before = "ModsScreen" if listed else "TitleScreen"
            self.one.order("configuration")
            time.sleep(1.5)
            opened = self.one.ask("screen", "screen")
            self.shot("configuration")
            after, log = self.leave_menu(), self.log("runtime.log")
            self.check("Vigil" in opened and before in after and "menu opened from a list of mods" in log,
                       f"the button in the list of mods opens it, and it goes back there ({opened}, {after})")
            self.one.order("close")

    def drops(self) -> None:
        """What a mod's file lacks can keep a loader from reading the world's rules: then blocks drop nothing."""
        self.commands("loot give Dev2 loot minecraft:blocks/dirt")
        time.sleep(0.5)
        self.check("Dropped 1 [" in self.one.log.read_text(encoding="utf-8", errors="replace"), "a block drops what it should")
        self.commands("clear Dev2 minecraft:dirt")

    def shop(self) -> None:
        """Fast Buy, in a chest that looks like the shop's Quick Buy page. In creative, where the middle button takes a stack and leaves what is
        there: so a purchase can be told from the game's own click, which would empty the place."""
        def chest(first: str) -> None:
            items = ('{Slot:0b,id:"minecraft:nether_star",count:1,components:{"minecraft:custom_name":"%s"}},'
                     '{Slot:21b,id:"minecraft:white_wool",count:16}' % first)
            self.commands("execute at Dev1 run setblock ~1 ~ ~ minecraft:air",
                          "execute at Dev1 run setblock ~1 ~ ~ minecraft:chest{Items:[" + items + "]}")
            time.sleep(0.4)
            self.one.order("bot free 1 pitch=50 pulse=use:2:40")
            time.sleep(1)

        window = self.one.window()
        self.commands("gamemode creative Dev1", "execute at Dev1 run tp Dev1 ~ ~ ~ -90 50")
        for name, first, expected in ("the Quick Buy page", "Quick Buy", (64, 16)), ("another chest", "Blocks", (16, 0)):
            chest(first)
            screen = self.one.ask("screen", "screen")
            if "Screen" not in screen or ("Vigil" in screen) != (self.by_key() and first == "Quick Buy"):
                self.check(False, f"{name} opens ({screen})")
                continue
            x, y = map(int, self.one.ask("place 21", "place").split()[1:])
            windows.click(window, x, y)
            time.sleep(0.8)
            self.shot("shop" if first == "Quick Buy" else "chest")
            holds = tuple(int(n) for n in re.findall(r"\d+", self.one.ask("holds 21", "holds")))
            self.check(holds == expected, f"a left click in {name} {'buys' if first == 'Quick Buy' else 'is the game\'s'} "
                                          f"({screen}; {holds[0]} on the cursor, {holds[1]} in its place)")
            self.one.order("close")
            self.commands("clear Dev1 minecraft:white_wool")
        self.commands("execute at Dev1 run setblock ~1 ~ ~ minecraft:air", "gamemode survival Dev1", "kill @e[type=item]")
        self.place(3)

    def lost_task(self) -> None:
        """The game throws Vigil's waiting task away, as when the player leaves a server. Vigil sends another one."""
        end, line = time.monotonic() + 30, "it gets another one"
        before = self.log("runtime.log").count(line)  # a slow computer can take so long to start the game
        self.one.order("drop")
        while self.log("runtime.log").count(line) == before and time.monotonic() < end:
            time.sleep(1)
        time.sleep(12)
        lines = self.log("runtime.log").count(line) - before
        self.check(lines == 1, f"a task that the game threw away is sent again, and that one is run ({lines} sent again)")

    def honest(self, only: list[str]) -> None:
        run = "bot free 7 turn=1.6 hold=up,sprint pulse=jump:24:48"
        fast = "effect give Dev2 minecraft:speed 30 1 true"
        for name, before, order, after in [
            ("fight", [], "bot legit 18 seed=3", []),
            ("run", [], run, []),
            ("speed effect", [fast], run, ["effect clear Dev2 minecraft:speed"]),
            ("jump effect", ["effect give Dev2 minecraft:jump_boost 30 3 true"], run, ["effect clear Dev2 minecraft:jump_boost"]),
            ("ice", ["floor blue_ice"], run, ["floor sandstone"]),
            ("slime", ["floor slime_block"], run, ["floor sandstone"]),
            ("soul speed", ["floor soul_sand", 'item replace entity Dev2 armor.feet with minecraft:leather_boots[enchantments={soul_speed:3}]'],
             run, ["floor sandstone", "item replace entity Dev2 armor.feet with minecraft:air"]),
            ("swimming", ["pool"], "bot free 7 turn=1.6 pitch=8 hold=up,sprint", ["floor sandstone 5"]),
            ("sneaking", ["item replace entity Dev2 armor.legs with minecraft:leather_leggings[enchantments={swift_sneak:3}]"],
             "bot free 6 turn=1.6 hold=up,sneak", ["item replace entity Dev2 armor.legs with minecraft:air"]),
            ("eating", ["item replace entity Dev2 weapon.mainhand with minecraft:golden_apple 64"],
             "bot free 7 turn=1.6 hold=up,sprint pulse=use:36:40,jump:4:50", ["sword"]),
            ("bow", ["item replace entity Dev2 weapon.mainhand with minecraft:bow", "give Dev2 minecraft:arrow 64"],
             "bot free 7 turn=1.6 hold=up,sprint pulse=use:22:30", ["sword"]),
            ("shield", ["item replace entity Dev2 weapon.offhand with minecraft:shield"],
             "bot free 6 turn=1.6 hold=up,sprint pulse=use:30:40", ["item replace entity Dev2 weapon.offhand with minecraft:air"]),
            ("gliding", ["item replace entity Dev2 armor.chest with minecraft:elytra", "up 45"],
             "bot free 7 turn=2.5 pitch=12 hold=up pulse=jump:1:2", ["item replace entity Dev2 armor.chest with minecraft:iron_chestplate"]),
            ("riptide", ["pool", "item replace entity Dev2 weapon.mainhand with minecraft:trident[enchantments={riptide:3}]"],
             "bot free 7 turn=1 pitch=-25 hold=up pulse=use:14:24", ["floor sandstone 5", "sword"]),
            ("wind charge", ["item replace entity Dev2 weapon.mainhand with minecraft:wind_charge 64"],
             "bot free 7 turn=1.6 pitch=80 hold=up,sprint pulse=use:1:35,jump:3:35", ["sword"]),
            ("horse", ["horse"], "bot free 7 turn=1.6 hold=up pulse=jump:12:50", ["ride Dev2 dismount", "kill @e[type=horse]"]),
            ("knocked away", [], "bot legit 6 seed=9", []),
            ("netherite", [f"item replace entity Dev2 armor.{a} with minecraft:netherite_{b}" for a, b in ARMOR], "bot legit 8 seed=5",
             [f"item replace entity Dev2 armor.{a} with minecraft:air" for a, _ in ARMOR]),
            ("spear", ["item replace entity Dev2 weapon.mainhand with minecraft:iron_spear"],
             "bot legit 12 seed=7 near=3.8 far=4.3 stab=14", ["sword"]),
            ("lunge", ["item replace entity Dev2 weapon.mainhand with minecraft:iron_spear[enchantments={lunge:3}]"], run + " stab=16",
             ["sword"]),
            ("sword block", ["item replace entity Dev2 weapon.mainhand with minecraft:iron_sword[consumable={consume_seconds:3600,"
                             'animation:"block"}]'], "bot legit 12 seed=11 block=1", ["sword"]),
            ("bridging", ["item replace entity Dev2 weapon.mainhand with minecraft:white_wool"], "bot builder 14 seed=4", ["sword"]),
        ]:
            if only and name not in only:
                continue
            up = next((int(b.split()[1]) for b in before if b.startswith("up ")), 0)
            fights = "legit" in order
            for step in before:
                self.step(step)
            self.place(4 if name == "spear" else 3 if fights else 8, 0 if fights else 14, up)
            if name == "horse":
                self.commands("execute at Dev2 run summon horse ~ ~ ~ {Tame:1b,equipment:{saddle:{id:saddle}},Tags:[own]}",
                              "attribute @e[type=horse,limit=1] minecraft:movement_speed base set 0.3",
                              "ride Dev2 mount @e[type=horse,limit=1]")
            if name in ("knocked away", "netherite"):
                self.commands("item replace entity Dev1 weapon.mainhand with minecraft:stick[enchantments={knockback:2}]")
            self.journal()
            if fights:
                self.one.send(f"bot legit {order.split()[2]} seed=1")
            answer = self.two.ask(order, "bot", 90)
            if fights:
                self.one.wait_for("done: bot", 30)
                self.commands("item replace entity Dev1 weapon.mainhand with minecraft:iron_sword")
            self.shot("honest-" + name.replace(" ", "-"))
            self.commands("effect give @a minecraft:slow_falling 3 0 true")
            for step in after:
                self.step(step)
            time.sleep(0.5)
            self.report(name, answer, None)

    def connections(self, only: list[str]) -> None:
        """An honest player with a bad connection: in a fight in which both are hit, and on the run."""
        for name, delays in [
            ("far away", "steady=125"),
            ("a wavering connection", "steady=20 jitter=150"),
            ("a very bad connection", "steady=20 jitter=400"),
            ("a connection that breaks off", "steady=20 stall=600:3000"),
            ("a connection that fills up", "steady=20 wave=500:4000"),
        ]:
            if only and name not in only:
                continue
            self.two.order("connection " + delays)
            self.place(3)
            self.journal()
            self.one.send("bot legit 8 seed=1")
            answer = self.two.ask("bot legit 8 seed=6", "bot", 60)
            self.one.wait_for("done: bot", 30)
            self.place(8, 14)
            self.two.ask("bot free 8 turn=1.6 hold=up,sprint pulse=jump:24:48", "bot", 60)
            self.two.order("connection ")
            time.sleep(1.5)
            # (One push that came a second late is two pieces for Velocity: up and along the ground. That says nothing of anybody yet.)
            self.report(name, answer, None, pieces=2)

    def totems(self, name: str, times: int, wait: float, wanted: str | None) -> None:
        """Dev2 is saved by the totem in the other hand again and again, and has the next one after so many seconds. (The check remembers six:
        those by software must be more, for the ones by hand to be forgotten. Now and then both orders come in one tick, and nobody sees the hand empty.)"""
        self.place(6)
        totem = "item replace entity Dev2 weapon.offhand with minecraft:totem_of_undying"
        self.commands(totem)
        self.journal()
        for n in range(times):
            time.sleep(1)
            self.commands("damage Dev2 1000")
            time.sleep(wait if wanted else by_hand(wait, n))
            self.commands(totem)
        time.sleep(0.5)
        self.report(name, f"{times} totems, each replaced after {'' if wanted else 'about '}{wait} s", wanted)
        # (A totem takes the effects away.)
        self.commands("item replace entity Dev2 weapon.offhand with minecraft:air", *PROTECTION)

    def maces(self, name: str, times: int, wanted: str | None) -> None:
        """Dev2 hits with a mace, as the server tells it: with the target in view all the time, or looking elsewhere until the tick of the hit."""
        self.place(2.5)
        self.journal()
        look = "execute as Dev2 at @s anchored eyes facing entity Dev1 eyes run tp @s ~ ~ ~ "
        hand = "item replace entity Dev2 weapon.mainhand with minecraft:"
        for n in range(times):
            self.commands(hand + "mace")
            if wanted:
                self.commands(look + "~40 ~")
            time.sleep(by_hand(0.3, n))
            hit = "damage Dev1 4 minecraft:mace_smash by Dev2"
            self.commands(f"{look}~ ~ && {hit}" if wanted else hit)
            time.sleep(by_hand(0.3, n + 3))
            self.commands(hand + "iron_sword")
            time.sleep(0.6)
        time.sleep(0.5)
        self.report(name, f"{times} hits with a mace, {'the view jumps onto the target' if wanted else 'the target always in view'}", wanted)

    def stun_slams(self, name: str, times: int, apart: float, wanted: str | None) -> None:
        """Dev2 takes Dev1's raised shield down with an axe and hits with a mace so many seconds later. A shield rests after an axe, each kind
        by itself: so each time it is another one. (Of the mace only the health tells: so nothing may heal it within the same tick.)"""
        self.place(2.5)
        self.commands("effect give @a minecraft:resistance infinite 3 true", "effect clear @a minecraft:regeneration",
                      "effect clear @a minecraft:saturation")
        self.journal()
        hand = "item replace entity Dev2 weapon.mainhand with minecraft:"
        shield = "item replace entity Dev1 weapon.offhand with minecraft:shield[minecraft:use_cooldown={seconds:0.1,cooldown_group:\"dev:%s\"}]"
        self.one.order("press use")
        for n in range(times):
            self.commands(shield % f"{name.replace(' ', '_')}_{n}", hand + "iron_axe")
            time.sleep(1.2)
            blows = ["damage Dev1 4 minecraft:player_attack by Dev2", f"{hand}mace && damage Dev1 4 minecraft:mace_smash by Dev2"]
            if apart:
                self.commands(blows[0])
                time.sleep(apart if wanted else by_hand(apart, n))
                self.commands(blows[1])
            else:
                self.commands(" && ".join(blows))
            time.sleep(0.8)
        self.one.order("release use")
        time.sleep(0.5)
        self.report(name, f"{times} times an axe on the shield and the mace {'' if wanted else 'about '}{apart} s later", wanted)
        self.commands(hand + "iron_sword", "item replace entity Dev1 weapon.offhand with minecraft:air", *PROTECTION)

    def axes(self, name: str, times: int, kept: float, wanted: str | None) -> None:
        """Dev2 fights with a sword, takes Dev1's raised shield down with an axe that is in the hand for so many seconds, and has the sword again.
        By software that is after the same tick of the server each time."""
        self.place(2.5)
        self.journal()
        hand = "item replace entity Dev2 weapon.mainhand with minecraft:"
        shield = "item replace entity Dev1 weapon.offhand with minecraft:shield[minecraft:use_cooldown={seconds:0.1,cooldown_group:\"dev:%s\"}]"
        self.commands(hand + "iron_sword")
        self.one.order("press use")
        for n in range(times):
            self.commands(shield % f"{name.replace(' ', '_')}_{n}")
            time.sleep(1.2)
            blow = f"{hand}iron_axe && damage Dev1 4 minecraft:player_attack by Dev2"
            if wanted:
                self.commands(f"{blow} && wait {round(kept * 20)} && {hand}iron_sword")
            else:
                self.commands(blow)
                time.sleep(by_hand(kept, n))
                self.commands(hand + "iron_sword")
            time.sleep(0.8)
        self.one.order("release use")
        time.sleep(0.5)
        self.report(name, f"{times} times an axe on the shield, in the hand for {'' if wanted else 'about '}{kept} s", wanted)
        self.commands("item replace entity Dev1 weapon.offhand with minecraft:air", *PROTECTION)

    def crystals(self) -> None:
        """Dev2 has end crystals, on ground that carries them and that they do not break; their explosions move nobody and kill nobody."""
        self.floor("obsidian", 2)
        # (Nobody is hurt by an explosion where it is peaceful, and then the server has nothing to say.)
        self.commands(*(f"attribute {who} minecraft:explosion_knockback_resistance base set 1" for who in ("Dev1", "Dev2")),
                      "difficulty easy", "effect give @a minecraft:resistance infinite 3 true", "item replace entity Dev2 weapon.mainhand with minecraft:end_crystal 64")

    def step(self, text: str) -> None:
        word, _, rest = text.partition(" ")
        if word == "floor":
            block, _, depth = rest.partition(" ")
            self.floor(block, int(depth or 1))
        elif word == "pool":
            self.floor("water", 5)
        elif word == "sword":
            self.commands("item replace entity Dev2 weapon.mainhand with minecraft:iron_sword")
        elif word not in ("up", "horse"):
            self.commands(text)

    def report(self, name: str, answer: str, wanted: str | None, pieces: int = 1) -> None:
        """What was found has to be `wanted`; without that nothing may be said of them, and no check may have more than so many pieces of evidence."""
        found: dict[str, list[dict]] = {}
        detected = False
        for e in self.journal():
            if e["player"] == "Dev2":
                detected |= e["type"] == "detection"
                if e["type"] == "evidence":
                    found.setdefault(e["check"], []).append(e)
        each = [f"{check} ({len(l)}, {l[-1]['confidence']:.0f} %; {l[0]['indicator']}: {l[0]['summary']})" for check, l in found.items()]
        if name == "fight":
            hits = [x for x in self.log("detections.log").splitlines() if " reach=" in x and "hit Dev" in x]
            said = sum("said by the server" in x for x in hits)
            self.check(said == len(hits) > 5, f"the server says who hit whom ({said} of {len(hits)} hits)")
            self.check("context: a fight between players" in self.log("runtime.log"), "a fight shows where a match is on an unknown server")
        clean = not detected and all(len(l) <= pieces for l in found.values())
        text = f"{name}: {'; '.join(each) or 'nothing found'}  [{answer}]"
        frames = re.search(r"(\d+) frames a second", answer)
        if wanted == "autoclicker" and wanted not in found and frames and int(frames[1]) < 40:
            # It looks for swings that are all equally far apart. A client takes its 20 steps a second between two frames, so with few of
            # them two steps come together and the next one late: what arrives is uneven, however even the clicking was.
            print(f"  --    {text}: cannot be judged with so few frames", flush=True)
            return
        self.check(clean if wanted is None else any(w in found for w in wanted.split()), text)

    def cheats(self) -> None:
        self.commands("item replace entity Dev1 weapon.mainhand with minecraft:iron_sword")
        hand = "item replace entity Dev2 weapon.mainhand with minecraft:"
        for name, bot, wanted, apart, seconds, before in [
            ("aura", "aura", "killaura", 2, 6, []),
            ("snap", "snap", "killaura", 2, 10, []),
            # (Clicking is judged only where there is no pause between attacks, as on a server with 1.8's combat.)
            ("clicker", "clicker", "autoclicker", 2, 14, ["attribute Dev1 minecraft:attack_speed base set 1024"]),
            ("autoblock", "autoblock", "autoblock", 2, 8, ["attribute Dev1 minecraft:attack_speed base set 4",
                                                          "item replace entity Dev2 weapon.offhand with minecraft:shield"]),
            ("axe behind a shield", "autoblock", "autoblock", 2, 8, [hand + "netherite_axe"]),
            # (A client is not told that somebody resists knockback: what it sees is what it would see of the cheat.)
            ("velocity", "legit", "velocity", 2, 10, ["sword", "item replace entity Dev2 weapon.offhand with minecraft:air",
                                                       "attribute Dev2 minecraft:knockback_resistance base set 1"]),
            ("speed", "speed", "speed", 6, 10, ["attribute Dev2 minecraft:knockback_resistance base set 0"]),
            ("fly", "fly", "fly", 6, 7, []),
            # (Positions come every second tick, so of such short hops only some landings are seen. Then it is caught by its speed.)
            ("low hops", "hop", "bhop speed", 6, 8, []),
            ("noslow", "noslow", "noslow", 6, 5, [hand + "golden_apple 64"]),
            ("bridge", "bridge", "flatscaff", 6, 6, [hand + "white_wool"]),
            # (Haste: the server passes on a swing every 3 ticks instead of 4.)
            ("jump bridge", "jumpbridge", "keepy", 6, 10, ["effect give Dev2 minecraft:haste 15 1 true"]),
            # (Six taps in a row must be seen as at most 2 ticks long. A tap of 2 that comes a tick late counts as 3, and the row begins anew: so more tries.)
            ("edges", "edges", "legitscaff", 6, 40, ["effect clear Dev2 minecraft:haste"]),
            # (The server accepts 3 blocks more than a weapon has, for the sake of slow connections.)
            ("reach", "reach", "reach", 5, 8, ["sword"]),
        ]:
            for step in before:
                self.step(step)
            self.place(apart)
            self.journal()
            if name == "velocity":
                self.one.send(f"bot legit {seconds} seed=1")
            answer = self.two.ask(f"bot {bot} {seconds}", "bot", 60)
            if name == "velocity":
                self.one.wait_for("done: bot", 30)
            time.sleep(0.5)
            self.report(name, answer, wanted)
            if name == "speed":
                self.place(4)
                self.shot("highlight")
        rules = [x.split("combat rules: ")[1].strip() for x in self.log("runtime.log").splitlines() if "combat rules: " in x]
        self.totems("totems by hand", 7, 0.5, None)
        self.totems("totems by software", 14, 0.06, "autototem")
        self.maces("mace by hand", 7, None)
        # (With 30 frames a second only half of the hits have every tick around them seen, and four are needed.)
        self.maces("mace by software", 24, "automace")
        self.stun_slams("stun slam by hand", 5, 0.2, None)
        self.stun_slams("stun slam by software", 14, 0, "automace")
        self.axes("shields by hand", 12, 0.15, None)
        self.axes("shields by software", 24, 0.1, "shieldbreaker")
        for name, bot, wanted in [("critical hits", "jumpcrits", None), ("critical hits without a jump", "crits", "criticals")]:
            self.place(2)
            self.journal()
            answer = self.two.ask(f"bot {bot} 14", "bot", 60)
            time.sleep(0.5)
            self.report(name, answer, wanted)
        for name, elsewhere, wanted in [("lag in fights", "", "fakelag"), ("a bad connection", " lag=7:20", None)]:
            self.journal()
            for n in range(9):  # (Eight fights, with the time before and after each: in five such short ones there is not always enough to see.)
                self.place(14)
                # (A narrow circle: this world shows nobody farther away than 32 blocks.)
                self.two.ask("bot free 12 turn=2.4 hold=up,sprint" + elsewhere, "bot", 60)
                if n < 8:
                    self.place(3)
                    answer = self.two.ask(f"bot legit 12 seed={n + 3} lag=7:20", "bot", 60)
            time.sleep(0.5)
            self.report(name, answer, wanted)
        for name, bot, wanted in [("digging", "digger", None), ("digging without looking", "nuker", "nuker"), ("digging through", "tunnel", "nuker")]:
            self.floor("dirt", 5)
            self.place(6)
            self.journal()
            answer = self.two.ask(f"bot {bot} 9", "bot", 60)
            time.sleep(0.5)
            self.report(name, answer, wanted)
        self.crystals()
        for name, bot, wanted in [("crystals", "crystals", None), ("crystals without looking", "crystalaura", "crystalaura")]:
            self.place(5)
            self.journal()
            answer = self.two.ask(f"bot {bot} 9", "bot", 60)
            time.sleep(0.5)
            self.report(name, answer, wanted)
        self.commands("difficulty peaceful", *PROTECTION)
        # (This world has no pause between attacks from the beginning; the clicker's turn ends with it back.)
        self.check([x.split()[0] for x in rules][-2:] == ["1.8", "Modern"], f"the combat rules follow the server: {'; '.join(rules)}")
        found = [x.split("highlight: ")[1] for x in self.log("runtime.log").splitlines() if "highlight: " in x]
        numbers = found[-1].split(" of ") if found else ["", "?"]
        self.check(numbers[0] == numbers[1], f"the highlight finds {found[-1] if found else 'nothing'} (highlight.png shows it)")
        text = self.one.log.read_text(encoding="utf-8", errors="replace")
        for shown in ("KillAura", "Reach", "Speed"):
            self.check(any("Vigil" in x and shown in x for x in text.splitlines() if "[CHAT]" in x), f"{shown} alerts in the chat")
        self.one.order("chat ")
        time.sleep(0.5)
        self.shot("alerts")
        self.one.order("close")

    def outside_of_java(self, client: Client, jcmd: Path) -> tuple[int, int, int]:
        """KB of memory that Java knows nothing of, the objects that are held for native code, and the things of Windows that are open."""
        def ask(*what: str) -> str:
            p = subprocess.run([jcmd, str(client.process.pid), *what], capture_output=True, text=True, encoding="utf-8", errors="replace")
            if p.returncode:
                raise RuntimeError(f"jcmd {' '.join(what)}: {p.stdout}{p.stderr}")
            return p.stdout
        ask("GC.run")
        # (In Linux what C's `malloc` gave is looked at, of which Java knows its own share; memory that nobody has written to is not there yet.)
        known = r"Total: reserved=\d+KB, committed=(\d+)KB" if sys.platform == "win32" else r"malloc[=:]\s*(\d+)KB"
        java = re.search(known, ask("VM.native_memory", "summary"))
        refs = re.search(r"JNI global refs: (\d+)", ask("Thread.print"))
        if not java or not refs:
            raise RuntimeError("Java does not say what it uses")
        own, held = windows.used_by(client.process)
        return own - int(java[1]), int(refs[1]), held

    def long(self, minutes: float, jcmd: Path) -> None:
        window, rows, began = self.one.window(), [], time.monotonic()
        while time.monotonic() - began < minutes * 60:
            self.place(3)
            self.one.send("bot legit 12 seed=1")
            self.two.ask(f"bot legit 12 seed={len(rows)}", "bot", 60)
            self.one.wait_for("done: bot", 30)
            self.place(8, 14)
            self.two.ask("bot free 10 turn=1.6 hold=up,sprint pulse=jump:24:48", "bot", 60)
            self.place(6)
            self.two.ask("bot speed 8", "bot", 60)
            self.crystals()
            self.place(5)
            self.two.ask("bot crystals 8", "bot", 60)
            self.open_menu()
            windows.click(window, 732, 48)
            windows.text(window, "reach")
            time.sleep(3)
            for _ in range(4):
                if self.one.ask("screen", "screen") == "screen none":
                    break
                windows.key(window, 0x1B)
                time.sleep(0.6)
            rows.append([self.outside_of_java(c, jcmd) for c in (self.one, self.two)])
            with_, without = rows[-1]
            print(f"  {(time.monotonic() - began) / 60:5.1f} min  with Vigil {with_[0] / 1024:.1f} MB, {with_[1]} objects, {with_[2]} handles"
                  f"  |  without {without[0] / 1024:.1f} MB, {without[1]} objects, {without[2]} handles", flush=True)
        # (Whatever is made at the first use is there after a third of the time.)
        for line in self.log("runtime.log").splitlines():
            if "time per frame" in line:
                print("  " + line)
        third = len(rows) // 3
        if not third:
            return self.check(False, "long enough to say something")
        for at, (what, most) in enumerate([("KB of memory outside of Java", 16 << 10), ("objects held", 40), ("handles", 60)]):
            grown = [statistics.median(r[c][at] for r in rows[-third:]) - statistics.median(r[c][at] for r in rows[third:2 * third])
                     for c in (0, 1)]
            self.check(grown[0] - max(0, grown[1]) <= most, f"{what}: {grown[0]:+.0f} with Vigil, {grown[1]:+.0f} without, from the middle to the end")
        return None

    def end(self, harness: Path | None) -> None:
        screen = self.open_menu()
        for client in (self.two, self.one):
            keys = client is self.one and hasattr(windows, "alt_f4")  # (in Linux the desktop makes "close" of it, and the test has none)
            if keys:
                windows.alt_f4(client.window())
            else:
                client.send("stop")
            try:
                client.process.wait(60)
                self.check(True, f"{client.name} closes" + (f" by Alt+F4 with the menu open ({screen})" if keys else ""))
            except subprocess.TimeoutExpired:
                self.check(False, f"{client.name} closes")
                client.process.kill()
        self.check("Vigil" in screen, "the menu was open then")
        self.check("Vigil stopped" in self.log("vigil.log"), "Vigil stops with the game")
        if os.environ.get(ONLINE):
            said = self.log("vigil.log")
            if re.search(r"could not be fetched: 5\d\d", said) and "(fetched)" not in said:
                print("  --    GitHub itself had a fault when Vigil asked it, and Vigil says so", flush=True)
            else:
                self.check("(fetched)" in said, "Vigil's request to GitHub is answered")
        # (It is one match for Vigil from the beginning to the end.)
        matches = [[json.loads(line) for line in p.read_text(encoding="utf-8").splitlines()] for p in (self.one.data / "traces").glob("match-*.vtrace")]
        self.check(len(matches) == 1 and len(matches[0]) > 400 and matches[0][0]["kind"] == "vigil-trace" and "pl" in matches[0][-1],
                   f"the match was recorded ({', '.join(f'{len(m) - 1} ticks' for m in matches) or 'no recording'})")
        lines = [x for m in matches for x in m[1:]]
        items = {i for x in lines for p in x.get("pl", []) for i in p.get("x", []) if i}
        about = {t[0] for x in lines for t in x.get("th", [])}
        wanted, near = ({"iron_sword"}, set()) if self.short else ({"iron_sword", "mace", "shield"}, {"end_crystal"})
        self.check(wanted <= items and near <= about,
                   f"it holds what everybody had and what was about ({len(items)} items, {', '.join(sorted(about)) or 'nothing'})")
        crashed = [p for c in (self.one, self.two) for p in [*c.home.glob("hs_err*"), *c.home.glob("crash-reports/*")]]
        self.check(not crashed, "no crash reports" if not crashed else f"crash reports: {crashed}")
        failed = [x for x in self.one.log.read_text(encoding="utf-8", errors="replace").splitlines() if "Uncaught exception in server thread" in x]
        self.check(not failed, "the world closes without an error")
        bad = [x for x in self.log("runtime.log").splitlines() if "took" in x or "texture of Vigil's" in x or "cannot be seen" in x]
        self.check(not bad, "\n".join(bad) or "nothing went wrong in drawing")
        if harness is None or self.game_draws() or "input comes from the game" in self.log("runtime.log"):
            return None  # which no recording has room for
        tape = next((self.one.data / "tapes").glob("*.vtape"), None)
        if tape is None:
            return self.check(False, "there is a recording")
        for job in (["check", tape], ["replay", tape, "--work", self.work / "replay"]):
            p = subprocess.run([harness, *job], capture_output=True, text=True, encoding="utf-8", errors="replace",
                               env={**os.environ, "VIGIL_DATA_DIR": str(self.work / "replay"), "VIGIL_SHOP_ANYWHERE": "1"})
            said = (p.stdout + p.stderr).strip().splitlines() or ["no answer"]
            self.check(p.returncode == 0, f"{job[0]}: " + (said[0] if p.returncode == 0 else "\n".join(said[:40])))
        return None


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("launch", type=Path)
    way = ap.add_mutually_exclusive_group(required=True)
    way.add_argument("--dll", type=Path, help="loaded into the running game")
    way.add_argument("--mod", type=Path, help="put into the game's folder of mods")
    way.add_argument("--agent", type=Path, help="the mod's file, given to Java instead of to a mod loader")
    way.add_argument("--inject", type=Path, help="Vigil Inject for Linux or macOS as it is released: it asks the running game's Java")
    way.add_argument("--exe", type=Path, help="Vigil.exe, started beside the game")
    ap.add_argument("--harness", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--java", help="the one that get.py brought, or the one on the path")
    ap.add_argument("--javac", default="javac", help="of Java 21 or later, not later than the one that runs the game")
    ap.add_argument("--title", help="with --exe: what the game's window is called when Vigil.exe looks for it")
    ap.add_argument("--only", nargs="+", default=[], help="of the honest ways to play and the connections, only these; no cheats")
    ap.add_argument("--game-draws", action="store_true", help="1.21.11 and later: the game draws Vigil's picture, also where it has OpenGL")
    ap.add_argument("--game-input", action="store_true", help="1.21.11 and later: keys and the mouse from the game, as where Vigil has no hook of the window")
    ap.add_argument("--long", type=float, metavar="MINUTES", help="whether the memory grows, instead of the honest ways to play and the cheats")
    ap.add_argument("--waits", action="store_true", help="with --mod: it waits for its key before it does anything")
    ap.add_argument("--now", action="store_true", help="start and go on also while somebody uses the computer")
    args = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if not args.now and windows.seconds_unused() < 120:
        print("somebody uses the computer; not started (--now starts anyway)")
        return 3
    if windows.memory_free() < 8000:
        print(f"only {windows.memory_free()} MB of memory are free; not started")
        return 3
    windows.limit_memory(3500, 8000)
    launch = json.loads(args.launch.read_text(encoding="utf-8"))
    if args.long:
        launch["measure"] = ["-XX:NativeMemoryTracking=summary"]
    java = args.java or launch.get("runtime") or "java"
    work, mark = args.work.resolve(), args.work.resolve() / "made by play.py"
    if work.exists():
        if not mark.is_file():
            print(f"{work} is not from an earlier run; choose another folder")
            return 3
        shutil.rmtree(work)
    work.mkdir(parents=True)
    mark.touch()
    subprocess.run([args.javac, "-d", work / "classes", *HERE.glob("driver/*.java")], check=True)
    settings = {"general.anyServer": True, "ui.menuKey": MENU_KEY, "identity.skinDenick": False, "diagnostics.recordTape": not args.long, "alerts.trial": True,
                "data.recordMatches": True,
                "highlight.enabled": True, "utilities.fastBuy": True,
                # (What these checks measured is in detections.log then.)
                **{f"checks.{c}.debug": True for c in ("autoclicker", "bhop", "keepy", "reach", "velocity", "autototem", "automace", "nuker", "criticals", "fakelag", "crystalaura", "shieldbreaker")}}
    extra = {"VIGIL_SHOP_ANYWHERE": "1", **({"VIGIL_DRAW_WITH_GAME": "1"} if args.game_draws else {})}
    if args.long:
        extra["VIGIL_TIME_FRAMES"] = "1"
        extra["MALLOC_ARENA_MAX"] = "1"  # Linux: all of it in one place, where it can be counted
    if args.game_input:
        extra["VIGIL_INPUT_FROM_GAME"] = "1"
    if args.waits:
        settings["mod.waitsForKey"] = True
    clients: list[Client] = []
    # (The game is started by the driver here, a name that Vigil does not know.)
    first = {**launch, "jvm": [f"-javaagent:{args.agent.resolve()}=always", *launch.get("jvm", [])]} if args.agent else launch

    def start(n: int) -> Client:
        clients.append(Client(n, first if n == 1 else launch, java, work / "classes", work, settings if n == 1 else {}, args.mod if n == 1 else None, extra))
        if not args.exe and hasattr(windows, "keep_out"):  # (with --exe, Vigil.exe itself has to come in)
            windows.keep_out(clients[-1].process.pid)
        return clients[-1]

    stop = threading.Event()

    def guard() -> None:
        there = 0
        while not stop.wait(1):
            # (The game itself moves the mouse once when it takes it.)
            there = there + 1 if windows.seconds_unused() < 1 else 0
            if there >= 3 and not args.now:
                print("somebody is back at the computer: stopped", flush=True)
                os._exit(5)
            if windows.memory_free() < 5000:
                print("less than 5000 MB of memory are free: stopped", flush=True)
                os._exit(4)

    threading.Thread(target=guard, daemon=True).start()
    began = time.monotonic()
    play = Play(work, launch["version"])
    try:
        one = play.one = start(1)
        if args.exe or args.inject:  # which have one game to choose from
            one.wait_for("ready", 120)
            if args.exe:
                play.connect(args.exe.resolve(), args.title)
            else:
                import play_1_8_9 as old
                old.waits(play, args.inject.resolve(), one.data)
            play.two = start(2)
        else:
            play.two = start(2)
            one.wait_for("ready", 120)
        play.two.wait_for("ready", 120)
        play.prepare()
        print(f"{launch['version']} ({launch['loader']}), ready after {time.monotonic() - began:.0f} s", flush=True)
        if args.waits:
            play.waits()
        play.names(args.dll and args.dll.resolve(), args.game_draws)
        play.settle()
        play.menu()
        play.shop()
        play.lost_task()
        play.drops()
        if args.long:
            play.long(args.long, Path(shutil.which(args.javac) or args.javac).with_name("jcmd" + Path(args.javac).suffix))
        else:
            play.short = bool(args.only)
            play.honest(args.only)
            play.connections(args.only)
            if not args.only:
                play.cheats()
        play.end(None if args.long else args.harness.resolve())
    except RuntimeError as e:
        play.check(False, str(e))
        for c in clients:
            c.process.kill()
    stop.set()
    print("memory: %d MB the largest program, %d MB together" % windows.memory_used())
    print(f"{len(play.problems)} problems, {time.monotonic() - began:.0f} s" if play.problems else f"all right, {time.monotonic() - began:.0f} s")
    return 1 if play.problems else 0


if __name__ == "__main__":
    sys.exit(main())

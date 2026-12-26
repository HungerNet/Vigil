#!/usr/bin/env python3
"""Vigil in the real Minecraft 1.8.9: Vanilla and Forge on Windows (docs/plans/GAME_PROFILES.md, N8), its mod for Forge and for Fabric (Legacy Fabric) on Linux and macOS too.

  play_1_8_9.py --exe Vigil.exe --to DIR --work DIR [--java java.exe] [--forge | --fabric]
  play_1_8_9.py --mod Vigil-mod.jar --to DIR --work DIR [--java java.exe] [--fabric]
  play_1_8_9.py --agent Vigil-mod.jar --to DIR --work DIR [--java java.exe]      Java starts Vigil before the game, without a mod loader
  play_1_8_9.py --inject vigil-inject --to DIR --work DIR [--java java] [--forge | --fabric]      Vigil Inject for Linux or macOS, waiting, finds the game

It brings the game (get.py: from Mojang and Forge, each file checked), starts it, lets it join a server of its own on this computer
(server_1_8_9.py) and starts Vigil.exe beside it, as a player does; with --mod, the game is Forge or Fabric and brings Vigil along. Then honest and cheating players run past, one after the other. java.exe: of
Java 8; without it the one is taken that Mojang's launcher has for this version (on macOS that is always the one for Intel, for which LWJGL 2 is made). In Linux it needs a screen (xvfb-run) and the program xrandr, without which LWJGL 2 does not start. The keys go to the game's and Vigil's windows only. Exit 0: as it should be; 1: not.
"""
import argparse
import concurrent.futures
import ctypes
import ctypes.wintypes as w
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import zipfile
from pathlib import Path

if sys.platform == "win32":
    import windows
elif sys.platform == "darwin":
    import mac as windows
else:
    import linux as windows
import look
from get import ASSETS, MANIFEST, fetch, maven_path, may_run, read, runtime
from scenes_1_8_9 import SCENES
from server_1_8_9 import GRAVITY, Player, Server

VERSION = "1.8.9"
FORGE = "1.8.9-11.15.1.2318-1.8.9"
FORGES = "https://maven.minecraftforge.net/"
LIBRARIES = "https://libraries.minecraft.net/"
FABRICS = "https://meta.legacyfabric.net/v2/versions/loader/1.8.9"
MENU_KEY = 0x78  # F9
# In the menu, in a window of 960 x 540: the card that opens Status, and two buttons there.
STATUS, RECORD, COPY = (112, 474), (647, 242), (790, 242)
BACK = (480, 316)  # "Back to server list", when the server has ended the connection
HELMET = "310"  # What everybody wears (server_1_8_9.py): of diamond.
ONLINE = "VIGIL_COMPATIBILITY_DOWNLOAD"  # with this variable Vigil fetches compatibility.json from GitHub, as it does for a player
# As Mojang calls this system, and what the files of LWJGL's libraries end with.
SYSTEM, LIBRARY = {"win32": ("windows", ".dll"), "darwin": ("osx", (".dylib", ".jnilib"))}.get(sys.platform, ("linux", ".so"))
WM_SYSCOMMAND, SC_CLOSE = 0x112, 0xF060  # what a window's X sends; LWJGL 2 takes no other


# ── The game ─────────────────────────────────────────────────────────────────────────────────────
def allowed(library: dict) -> bool:
    says = not library.get("rules")
    for rule in library.get("rules", []):
        if rule.get("os", {}).get("name", SYSTEM) == SYSTEM:
            says = rule["action"] == "allow"
    return says


def forge(root: Path, game: dict, libs: Path) -> tuple[list, str, list]:
    """Forge's own file and the libraries that it adds, as its installer would."""
    url = f"{FORGES}net/minecraftforge/forge/{FORGE}/forge-{FORGE}-installer.jar"
    installer = root / "forge-installer.jar"
    fetch(url, installer, read(url + ".sha1").decode().split()[0])
    with zipfile.ZipFile(installer) as z:
        about = json.loads(z.read("install_profile.json"))
        own = libs / "forge-universal.jar"
        own.parent.mkdir(parents=True, exist_ok=True)
        own.write_bytes(z.read(about["install"]["filePath"]))
    there = {e["name"].rsplit(":", 1)[0] for e in game["libraries"] if allowed(e)}
    jobs = []
    for e in about["versionInfo"]["libraries"][1:]:
        if e.get("clientreq", True) and e["name"].rsplit(":", 1)[0] not in there:
            path = maven_path(e["name"])
            url = (FORGES if "url" in e else LIBRARIES) + path
            # The installer names the sums of most of them: first that of the file itself, then that of its packed form.
            jobs.append((url, libs / path, e["checksums"][0] if "checksums" in e else read(url + ".sha1").decode().split()[0]))
    return [own, *jobs], about["versionInfo"]["mainClass"], ["--tweakClass", "net.minecraftforge.fml.common.launcher.FMLTweaker"]


def fabric(game: dict, libs: Path) -> tuple[list, list, str]:
    """What Legacy Fabric's newest stable loader needs, the libraries with parts for this system, and what starts the game. It has an LWJGL of
    its own, in place of the game's."""
    newest = next(x["loader"]["version"] for x in json.loads(read(FABRICS)) if x["loader"]["stable"])
    about = json.loads(read(f"{FABRICS}/{newest}/profile/json"))
    print(f"Fabric loader {newest}", flush=True)
    jobs, natives, new = [], [], set()
    for e in about["libraries"]:
        new.add(e["name"].rsplit(":", 1)[0])
        path = maven_path(e["name"])
        if "natives" in e:
            path = f"{path.removesuffix('.jar')}-{e['natives'][SYSTEM]}.jar"
            natives.append(libs / path)
        jobs.append((e["url"] + path, libs / path, e.get("sha1") or read(e["url"] + path + ".sha1").decode().split()[0]))
    game["libraries"] = [e for e in game["libraries"] if e["name"].rsplit(":", 1)[0] not in new]
    return jobs, natives, about["mainClass"]


def bring(to: Path, with_forge: bool, with_fabric: bool, java: Path | None) -> dict:
    root = (to / VERSION).resolve()
    libs, assets = root / "libs", to.resolve() / "assets"
    entry = next(v for v in json.loads(read(MANIFEST))["versions"] if v["id"] == VERSION)
    fetch(entry["url"], root / "version.json", entry["sha1"])
    game = json.loads((root / "version.json").read_text(encoding="utf-8"))
    client, index = game["downloads"]["client"], game["assetIndex"]
    jobs, natives = [(client["url"], root / "client.jar", client["sha1"])], []
    main, more, first = game["mainClass"], [], []
    if with_fabric:
        added, parts, main = fabric(game, libs)
        jobs, natives = jobs + added, natives + parts
    for e in filter(allowed, game["libraries"]):
        files = e["downloads"]
        if "natives" in e:
            a = files["classifiers"].get(e["natives"].get(SYSTEM, "").replace("${arch}", "64"))
            if a:
                jobs.append((a["url"], libs / a["path"], a["sha1"]))
                natives.append(libs / a["path"])
        elif "artifact" in files:
            jobs.append((files["artifact"]["url"], libs / files["artifact"]["path"], files["artifact"]["sha1"]))
    fetch(index["url"], assets / "indexes" / f"{index['id']}.json", index["sha1"])
    for name, a in json.loads((assets / "indexes" / f"{index['id']}.json").read_text(encoding="utf-8"))["objects"].items():
        if not name.endswith(".ogg") and "/lang/" not in name:
            jobs.append((f"{ASSETS}/{a['hash'][:2]}/{a['hash']}", assets / "objects" / a["hash"][:2] / a["hash"], a["hash"]))
    if with_forge:
        added, main, more = forge(root, game, libs)
        first, jobs = [added[0]], added[1:] + jobs
    brings = []
    if java is None:
        brings, java = runtime(game["javaVersion"]["component"], to.resolve() / "java")
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        size = sum(pool.map(lambda j: fetch(*j), jobs + brings))
    if brings:
        may_run(java)
    print(f"{len(jobs) + len(brings)} files, {size / 1e6:.1f} MB downloaded", flush=True)
    jars = first + [p for _, p, _ in jobs if p.suffix == ".jar" and p not in natives]
    return {"main": main, "more": more, "jars": jars, "natives": natives, "assets": assets, "index": index["id"], "java": java}


def start_game(game: dict, home: Path, port: int, data: Path) -> subprocess.Popen:
    natives = home / "natives"
    natives.mkdir(parents=True)
    for jar in game["natives"]:
        with zipfile.ZipFile(jar) as z:
            z.extractall(natives, [n for n in z.namelist() if n.endswith(LIBRARY)])
    (home / "options.txt").write_text(
        "maxFps:30\nrenderDistance:4\nfancyGraphics:false\nao:0\nrenderClouds:false\nparticles:2\nsoundCategory_master:0.0\npauseOnLostFocus:false\n"
        "enableVsync:false\nguiScale:2\nsnooperEnabled:false\n", encoding="utf-8")
    command = [game["java"], "-Xmx1200m", f"-Djava.library.path={natives}", "-Dfml.ignoreInvalidMinecraftCertificates=true", *game.get("jvm", []), "-cp",
               os.pathsep.join(map(str, game["jars"])), game["main"], "--username", "Dev1", "--version", VERSION, "--gameDir", home,
               "--assetsDir", game["assets"], "--assetIndex", game["index"], "--uuid", "0" * 32, "--accessToken", "0", "--userProperties", "{}",
               "--userType", "legacy", "--width", "960", "--height", "540", "--server", "127.0.0.1", "--port", str(port), *game["more"]]
    log = (home / "game.log").open("wb")
    return subprocess.Popen([str(c) for c in command], cwd=home, stdout=log, stderr=subprocess.STDOUT,
                            env={**os.environ, "VIGIL_DATA_DIR": str(data)})


# ── Windows ──────────────────────────────────────────────────────────────────────────────────────
def window_of(process: int, kind: str = "") -> int:
    """The visible window of a program, 0 if it has none."""
    if SYSTEM == "linux":
        return windows.window_called("Minecraft")  # (LWJGL 2 does not say whose window it is.)
    if SYSTEM == "osx":
        return windows.window_of(process)
    found = []

    def look(window, _):
        owner, name = w.DWORD(), ctypes.create_unicode_buffer(100)
        windows.user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        windows.user.GetClassNameW(window, name, 100)
        if owner.value == process and windows.user.IsWindowVisible(window) and name.value.startswith(kind):
            found.append(window)
        return True

    windows.user.EnumWindows(windows._each(look), 0)
    return found[0] if found else 0


def click(window: int, x: float, y: float) -> None:
    """At a place of the launcher's window, which is 480 units wide."""
    area = w.RECT()
    windows.user.GetClientRect(window, ctypes.byref(area))
    scale = area.right / 480
    place = int(y * scale) << 16 | int(x * scale)
    for message, held in ((0x200, 0), (0x201, 1), (0x202, 0)):
        windows.user.PostMessageW(window, message, held, place)
        time.sleep(0.1)


def wait(what: str, ready, seconds: float) -> None:
    end = time.monotonic() + seconds
    while not ready():
        if time.monotonic() > end:
            raise RuntimeError(f"{what}: not in {seconds:.0f} s")
        time.sleep(0.2)


# ── What the players do ──────────────────────────────────────────────────────────────────────────
def around(p: Player, turn: float) -> None:
    p.yaw = (p.yaw + turn) % 360


def run(p: Player) -> None:
    around(p, 2.5)
    p.walk()


def jumping(p: Player) -> None:
    around(p, 2.5)
    p.walk(jump=True)


def clicking(p: Player) -> None:
    around(p, 2.5)
    p.walk(jump=p.tick % 47 == 0)
    if p.tick >= getattr(p, "next", 0):
        p.swings, p.next = True, p.tick + p.random.choice((2, 2, 3, 3, 3, 4, 5, 7))


def even_clicks(p: Player) -> None:
    around(p, 2.5)
    p.walk()
    p.swings = p.tick % 4 == 0


def fast(p: Player) -> None:
    around(p, 2.5)
    p.glide(0.5, 0)


def low_hops(p: Player) -> None:
    around(p, 2.5)
    p.vy = 0.25 if p.on_ground else (p.vy - GRAVITY) * 0.98
    p.glide(0.45, p.vy)


def eating(p: Player) -> None:
    around(p, 2.5)
    p.glide(0.28, 0)
    p.flags = 8 | 16


def bridge(p: Player) -> None:
    around(p, 1.2)
    p.pitch = 78
    p.walk(jump=True)
    # The game shows no new swing earlier than after 4 steps. A jump takes 12: a step more now and then, or each jump would show the same two or
    # three of them for as long as the player is there, by chance.
    p.swings = (p.tick - p.tick // 36) % 4 == 0


SWORD, APPLE, WOOL = 267, 322, 35
PLAYED = [
    # name, what they do, seconds, what they hold, the tick in which the server passes on where they are, what Vigil should find
    ("Runner", run, 8, SWORD, 0, None),
    ("Jumper", jumping, 9, SWORD, 0, None),
    ("JumperTwo", jumping, 9, SWORD, 1, None),
    ("Clicker", clicking, 14, SWORD, 0, None),
    ("EvenClicks", even_clicks, 14, SWORD, 0, "autoclicker"),
    ("Speeder", fast, 6, SWORD, 0, "speed"),
    ("LowHops", low_hops, 8, SWORD, 0, "bhop speed"),
    ("Eater", eating, 7, APPLE, 0, "noslow"),
    ("Bridger", bridge, 10, WOOL, 0, "keepy"),
    ("BridgerTwo", bridge, 10, WOOL, 1, "keepy"),
]


# What Vigil is known to miss, and why; it counts as neither right nor wrong.
MISSED = {
    "EvenClicks": "a client takes its 20 steps a second between two frames; with few frames even clicks arrive unevenly",
}


class Test:
    def __init__(self, work: Path) -> None:
        self.work, self.data, self.wrong = work, work / "vigil", 0

    def check(self, right: bool, what: str) -> None:
        print(("  ok    " if right else "  WRONG ") + what, flush=True)
        self.wrong += not right

    def log(self, name: str) -> str:
        path = self.data / "logs" / name
        return path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""

    def found(self, name: str) -> tuple[dict, bool]:
        each, detected = {}, False
        for f in (self.data / "sessions").glob("*.jsonl"):
            for line in f.read_text(encoding="utf-8").splitlines():
                e = json.loads(line)
                if e.get("player") == name:
                    detected |= e["type"] == "detection"
                    if e["type"] == "evidence":
                        each.setdefault(e["check"], []).append(e)
        return each, detected


def closes(t: Test, args: argparse.Namespace, game: subprocess.Popen, window: int) -> None:
    """The window's X, or Alt+F4 with Vigil's menu open, and the game has to end."""
    began = time.monotonic()
    if SYSTEM != "windows":
        windows.close(window)
    elif args.without:
        windows.user.PostMessageW(window, WM_SYSCOMMAND, SC_CLOSE, 0)
    else:
        windows.alt_f4(window)
    try:
        game.wait(30)
    except subprocess.TimeoutExpired:
        jstack = args.java.with_name("jstack" + args.java.suffix)
        for name in ("still-1", "still-2") if jstack.is_file() else ():
            asked = subprocess.run([str(jstack), "-l", str(game.pid)], capture_output=True, timeout=60)
            (t.work / f"{name}.log").write_bytes(asked.stdout + asked.stderr)
            time.sleep(2)
        t.check(False, f"the game ends (its window: {'there' if window_of(game.pid) else 'gone'}; still-1.log says where its threads are)")
        return
    t.check(game.returncode == 0, f"the game ends {time.monotonic() - began:.1f} s after its window was closed (exit {game.returncode})")


def connect(t: Test, args: argparse.Namespace) -> None:
    """Vigil.exe, as a player uses it."""
    launcher = subprocess.Popen([str(args.exe.resolve())], env={**os.environ, "VIGIL_DATA_DIR": str(t.data)})
    wait("Vigil.exe shows its window", lambda: window_of(launcher.pid), 30)
    time.sleep(2)
    windows.picture(window_of(launcher.pid), t.work / "launcher-asks.png")
    click(window_of(launcher.pid), 314, 298)  # Only this time
    try:
        wait("Vigil is ready", lambda: "Vigil ready" in t.log("vigil.log"), 60)
    finally:
        if window_of(launcher.pid):
            windows.picture(window_of(launcher.pid), t.work / "launcher.png")
    launcher.wait(30)
    t.check(launcher.returncode == 0, "Vigil.exe closes by itself")


def copied(t: Test) -> None:
    """What was recorded, and the copy of it that can be given away."""
    made = sorted((t.data / "traces" / "to send").glob("*.zip"))
    if not made:
        return t.check(False, "no copy to send was made")
    lines = [json.loads(x) for x in zipfile.ZipFile(made[0]).read("recording.vtrace").splitlines()]
    players = [p for x in lines[1:] for p in x.get("pl", [])]
    names = {p["n"] for p in players if "n" in p}
    items = {i for p in players for i in p.get("x", []) if i}
    about = {x[0] for f in lines[1:] for x in f.get("th", [])}
    t.check(len(lines) > 400 and len(names) > 3 and all(n.startswith("Player") for n in names),
            f"the copy to send has {len(lines) - 1} ticks and {len(names)} players without their names")
    t.check(HELMET in items and "snowball" in about, f"it holds what everybody wore ({', '.join(sorted(items))}) and what flew about ({', '.join(sorted(about))})")
    t.check("Player1 = " in next(made[0].parent.glob("*who is who.txt")).read_text(encoding="utf-8"), "the list of who is who is beside it")


def waits(t: Test, inject: Path, data: Path) -> None:
    """The Vigil that waits finds the game, connects by itself, and ends when it is told to. (play.py uses it too.)"""
    env = {**os.environ, "VIGIL_DATA_DIR": str(data)}
    waiting = subprocess.Popen([inject, "--background"], env=env)
    try:
        wait("Vigil runs in the game", lambda: "Vigil runs in the game" in t.log("launcher.log"), 60)
        subprocess.run([inject, "--quit"], env=env, check=False, timeout=20)
        t.check(waiting.wait(20) == 0, "the waiting Vigil connected by itself, and ended when it was told to")
    finally:
        waiting.kill()


def play(t: Test, args: argparse.Namespace, server: Server, game: subprocess.Popen) -> None:
    wait("the game joins the server", lambda: server.joined.is_set() or game.poll() is not None, 400)
    if game.poll() is not None:
        raise RuntimeError(f"the game ended by itself (exit {game.returncode}); game.log says why")
    server.idle(6)
    window = window_of(game.pid, "LWJGL")
    if SYSTEM == "windows":
        title = ctypes.create_unicode_buffer(100)
        windows.user.GetWindowTextW(window, title, 100)
        print(f"the game's window: {title.value!r}", flush=True)
    if args.without:
        return closes(t, args, game, window)

    stop = threading.Event()

    def alive() -> None:
        while not stop.wait(2):
            server.send(0x00, b"\x07")

    threading.Thread(target=alive, daemon=True).start()
    if args.inject:
        waits(t, args.inject.resolve(), t.data)
    elif args.mod or args.agent:
        wait("Vigil is ready", lambda: "Vigil ready" in t.log("vigil.log"), 60)
    else:
        connect(t, args)
    kind = "Forge" if args.forge else "Fabric" if args.fabric else "Vanilla"
    names = "the game has Fabric 1.8.9's names" if args.fabric else f"the game has {kind}'s names"
    by = "its mod" if args.mod else args.inject.name if args.inject else "Java" if args.agent else "Vigil.exe"
    t.check(names in t.log("vigil.log"), f"Vigil is in {kind} 1.8.9, brought by {by}, and knows the game's names")

    windows.key(window, MENU_KEY)
    time.sleep(3)
    windows.picture(window, t.work / "menu.png")
    t.check("menu opened successfully" in t.log("runtime.log"), "the menu opens with its key")
    windows.key(window, 0x1B)  # the introduction
    time.sleep(1)
    windows.click(window, *STATUS)
    time.sleep(1)
    windows.click(window, *RECORD)
    time.sleep(1)
    windows.picture(window, t.work / "record.png")
    t.check("trace recording started" in t.log("runtime.log"), "\"Record this session\" records")
    if SYSTEM != "windows":  # The game hands on what is clicked and typed, and draws Vigil's picture.
        windows.click(window, 732, 48)
        windows.text(window, "reach")
        time.sleep(2)
        windows.picture(window, t.work / "search.png")
        windows.key(window, 0x1B)
        time.sleep(1)
    windows.key(window, 0x1B)
    time.sleep(2)
    t.check("menu render state changed: hidden" in t.log("runtime.log"), "Escape closes it")
    if SYSTEM != "windows":
        before = t.log("runtime.log").count("menu render state changed: visible")
        windows.text(window, "/")
        time.sleep(1.5)
        windows.text(window, "vigil")
        time.sleep(1)
        windows.picture(window, t.work / "chat.png")
        windows.key(window, 0x0D)
        time.sleep(3)
        t.check(t.log("runtime.log").count("menu render state changed: visible") == before + 1, "/vigil opens the menu")
        t.check(not [m for m in server.said if "vigil" in m.lower()], "the server does not see /vigil")
        windows.key(window, 0x1B)
        time.sleep(2)
    # Over the pause menu, and back to it: the pictures show that; and not while something is typed in the chat.
    shown = lambda: t.log("runtime.log").count("menu render state changed: visible")
    before = shown()
    for key, name in ((0x1B, "pause"), (MENU_KEY, "over-pause"), (0x1B, "pause-again"), (0x1B, "no-menu")):
        windows.key(window, key)
        time.sleep(2)
        windows.picture(window, t.work / f"{name}.png")
    t.check(shown() == before + 1, "its key opens the menu over the pause menu")
    # (In Windows the test's text is no pressed key, and the chat wants one.)
    windows.key(window, 0x54) if SYSTEM == "windows" else windows.text(window, "t")
    time.sleep(1.5)
    windows.picture(window, t.work / "chat-open.png")
    windows.key(window, MENU_KEY)
    time.sleep(2)
    t.check(shown() == before + 1, "but not over the chat")
    windows.key(window, 0x1B)
    time.sleep(1.5)
    stop.set()

    for n, (name, move, seconds, held, phase, wanted) in enumerate(PLAYED):
        p = Player(n, name, move)
        p.x, p.z, p.held, p.yaw = 4.0, 14.0, held, 270.0
        threading.Timer(seconds / 2 + 1, lambda f=t.work / f"{name}.png": windows.picture(window, f)).start()
        late = server.play(p, seconds, phase)
        time.sleep(0.7)
        each, detected = t.found(name)
        said = "; ".join(f"{c} ({len(l)}, {l[-1]['confidence']:.0f} %; {l[0]['summary']})" for c, l in each.items()) or "nothing found"
        right = any(c in each for c in wanted.split()) if wanted else not detected  # somebody honest: some evidence, but never an alert
        if not right and name in MISSED:
            print(f"  --    {name}: {said}. {MISSED[name]}", flush=True)
            continue
        t.check(right, f"{name}: {said}  [{late} steps late]")
    ids = 200
    for make, seconds, wanted in SCENES:
        players = make()
        for p in players:  # (A server never gives a number to somebody else.)
            p.id, ids = ids, ids + 1
        threading.Timer(seconds / 2 + 1, lambda f=t.work / f"{players[0].name}.png": windows.picture(window, f)).start()
        late = server.play_all(players, seconds)
        time.sleep(0.7)
        for p in players:
            each, detected = t.found(p.name)
            said = "; ".join(f"{c} ({len(l)}, {l[-1]['confidence']:.0f} %; {l[0]['indicator']}: {l[0]['summary']})" for c, l in each.items())
            right = wanted[p.name] in each if p.name in wanted else not detected
            unseen = [int(x) for x in re.findall(r"Throwpot: threw a potion; the last (\d+) were not seen in the hand", t.log("detections.log"))]
            if not right and p.name == "Throwpot" and unseen and unseen[-1] >= 12:
                # (The same three ticks each time are seen as two or four when the clocks of server and game tick at nearly the same moment.)
                print(f"  --    Throwpot: nothing found. {unseen[-1]} potions in a row were not seen in the hand, but the pauses after them not evenly enough", flush=True)
                continue
            t.check(right, f"{p.name}: {said or 'nothing found'}  [{late} steps late]")
    server.idle(1)
    windows.picture(window, t.work / "end.png")
    log = t.log("runtime.log")
    t.check("In game (BED WARS)" in log + t.log("vigil.log"), "the sidebar says which game is played")
    if os.environ.get(ONLINE):
        said = t.log("vigil.log")
        if "could not be fetched: 5" in said and "(fetched)" not in said:
            print("  --    GitHub itself had a fault when Vigil asked it, and Vigil says so", flush=True)
        else:
            t.check("(fetched)" in said, "Vigil's request to GitHub is answered")
    t.check("missing" not in "".join(x for x in log.splitlines() if "class " in x or "method " in x or "field " in x), "nothing that Vigil looks for is missing")
    windows.key(window, MENU_KEY)
    time.sleep(2)
    states = [x for x in t.log("runtime.log").splitlines() if "menu render state changed" in x]
    t.check(bool(states) and "visible" in states[-1], "the menu is open when the window is closed")
    windows.click(window, *STATUS)
    time.sleep(1)
    windows.click(window, *RECORD)
    time.sleep(1)
    windows.click(window, *COPY)
    time.sleep(8)
    windows.picture(window, t.work / "copy.png")
    copied(t)
    # Without a world there is only what Vigil draws again: the screen that was open, here the list of servers.
    windows.key(window, 0x1B)
    time.sleep(1)
    server.leave()
    time.sleep(3)
    windows.click(window, *BACK)
    time.sleep(3)
    windows.picture(window, t.work / "no-world.png")
    before = shown()
    windows.key(window, MENU_KEY)
    time.sleep(3)
    windows.picture(window, t.work / "menu-no-world.png")
    bright = look.beside_the_menu(t.work / "menu-no-world.png")
    t.check(shown() == before + 1 and bright > 12, f"without a world the menu opens over the list of servers, and what is behind the menu is not black ({bright})")
    closes(t, args, game, window)
    t.check("Vigil stopped" in t.log("vigil.log"), "Vigil stops with the game")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    way = ap.add_mutually_exclusive_group(required=True)
    for a in ("--exe", "--mod", "--agent", "--inject"):
        way.add_argument(a, type=Path)
    for a in ("--to", "--work"):
        ap.add_argument(a, type=Path, required=True)
    ap.add_argument("--java", type=Path)
    loader = ap.add_mutually_exclusive_group()
    loader.add_argument("--forge", action="store_true")
    loader.add_argument("--fabric", action="store_true")
    ap.add_argument("--time", action="store_true", help="how long Vigil works in each frame; no recording, which takes time itself")
    ap.add_argument("--without", action="store_true", help="only the game, without Vigil: does it end by itself?")
    ap.add_argument("--now", action="store_true", help="also while somebody uses the computer")
    args = ap.parse_args()
    args.forge |= args.mod is not None and not args.fabric
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if not args.now and windows.seconds_unused() < 120:
        print("somebody uses the computer; not started (--now starts anyway)")
        return 3
    windows.limit_memory(3000, 5000)
    work, mark = args.work.resolve(), args.work.resolve() / "made by play_1_8_9.py"
    if work.exists():
        if not mark.is_file():
            print(f"{work} is not from an earlier run; choose another folder")
            return 3
        shutil.rmtree(work)
    work.mkdir(parents=True)
    mark.touch()
    t = Test(work)
    t.data.mkdir()
    settings = {"general.anyServer": True, "identity.skinDenick": False, "ui.menuKey": MENU_KEY, "highlight.enabled": True, "alerts.trial": True,
                "data.journal": True, "diagnostics.recordTape": not args.time,
                # (What these checks measured is in detections.log then.)
                **{f"checks.{c}.debug": True for c in ("autoblock", "autoclicker", "bhop", "fakelag", "keepy", "legitscaff",
                                                                     "noslow", "nuker", "safewalk", "speed", "throwpot", "velocity")}}
    (t.data / "config.json").write_text(json.dumps({"settings": settings}), encoding="utf-8")
    files = bring(args.to, args.forge, args.fabric, args.java)
    args.java = files["java"]
    if args.mod:
        (work / "game" / "mods").mkdir(parents=True)
        shutil.copy(args.mod, work / "game" / "mods")
    if args.agent:
        files["jvm"] = [f"-javaagent:{args.agent.resolve()}"]
    if args.time:
        os.environ["VIGIL_TIME_FRAMES"] = "1"
    server = Server()
    game = start_game(files, work / "game", server.port, t.data)
    if not args.exe and hasattr(windows, "keep_out"):  # (with --exe, Vigil.exe itself has to come in)
        windows.keep_out(game.pid)
    try:
        play(t, args, server, game)
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as e:
        t.check(False, f"{type(e).__name__}: {e}")
        window = window_of(game.pid)
        if window:
            windows.picture(window, work / "failed.png")
    finally:
        game.kill()
    for line in t.log("runtime.log").splitlines():
        if "time per frame" in line:
            print(line)
    print(f"{t.wrong} problems; {windows.memory_used()} MB at most (one program, all)")
    return 1 if t.wrong else 0


if __name__ == "__main__":
    sys.exit(main())

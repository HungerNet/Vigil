"""The Vigil mod starts versions of itself that were fetched, in a real game (docs/plans/MOD.md, "How it updates itself").

    updates.py LAUNCH.json --dll Vigil.dll --work DIR --javac javac

LAUNCH.json is get.py's, with Fabric, NeoForge or Forge. On Linux and macOS --dll is their library. Nothing is fetched here: the files are put
where Vigil puts them, signed with a key of the test's own, which a copy of the mod's class has in the real one's place.

It starts the game six times: one that is closed, one that is killed, one that crashes, and one that has to go back to an earlier version; then in
a Minecraft that Vigil does not know, and again as it was.
"""

import argparse
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tools" / "ci"), str(Path(__file__).resolve().parent)]
import look  # noqa: E402
import make_mod  # noqa: E402
import play  # noqa: E402
import sign_update  # noqa: E402

NAME = make_mod.WINDOWS if sys.platform == "win32" else make_mod.MAC if sys.platform == "darwin" else make_mod.LINUX
EARLIER, OWN = "1.0-dev.2", "1.0-dev.1"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("launch", type=Path)
    ap.add_argument("--dll", type=Path, required=True)
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--javac", required=True)
    ap.add_argument("--now", action="store_true", help="start also while somebody uses the computer")
    args = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if not args.now and play.windows.seconds_unused() < 120:
        print("somebody uses the computer; not started (--now starts anyway)")
        return 3
    if play.windows.memory_free() < 8000:
        print(f"only {play.windows.memory_free()} MB of memory are free; not started")
        return 3
    play.windows.limit_memory(3500, 8000)
    launch = json.loads(args.launch.read_text(encoding="utf-8"))
    work = args.work.resolve()
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    classes = work / "classes"
    subprocess.run([args.javac, "-d", classes, *play.HERE.glob("driver/*.java")], check=True)
    key = work / "key.pem"
    sign_update.new_key(key)
    real, test = sign_update.mods_key().encode(), sign_update.public_key(key).encode()
    version, library = make_mod.vigils_version(), args.dll.read_bytes()
    wrong: list[str] = []

    def check(right: bool, what: str) -> None:
        print(f"  {'ok   ' if right else 'WRONG'} {what}", flush=True)
        if not right:
            wrong.append(what)

    def mod(content: bytes, of: str) -> Path:
        files = make_mod.entries({NAME: content}, of, make_mod.minecrafts())
        files["vigil/mod/Newer.class"] = files["vigil/mod/Newer.class"].replace(real, test)
        out = work / "files" / f"Vigil-Mod-{of}.jar"
        make_mod.write(files, out)
        return out

    data, turns = work / "data", iter(range(1, 100))
    data.mkdir()

    def wants(replaced: bool) -> None:
        settings = {"ui.onboarded": True, "mod.replacesFile": replaced, "ui.menuKey": play.MENU_KEY}
        (data / "config.json").write_text(json.dumps({"settings": settings}), encoding="utf-8")

    def put(folder: str, content: bytes, of: str) -> None:
        to = data / "mod" / folder
        if to.exists():
            shutil.rmtree(to)
        to.mkdir(parents=True)
        file = mod(content, of).read_bytes()
        (to / "Vigil-Mod.jar").write_bytes(file)
        (to / "Vigil-Mod.update").write_bytes(sign_update.signed(sign_update.offer_line(file, of, ['"version": "1.0"'], sign_update.mods_classes()), key))

    def said(folder: str, name: str = "tries") -> str | None:
        file = data / "mod" / folder / name
        return file.read_text(encoding="utf-8") if file.is_file() else None

    def game(starts: str, runs: bool = True) -> tuple[play.Client, str]:
        """A game with the mod's own file. Vigil's folder is the same for all of them."""
        home = work / f"game{next(turns)}"
        c = play.Client(1, launch, launch["runtime"], classes, home, {}, own,
                        {"VIGIL_DATA_DIR": str(data), **({} if runs else {"VIGIL_UNKNOWN_MINECRAFT": "1"})})
        c.wait_for("ready", 240)
        sign = "Vigil ready" if runs else "the list of mods"
        end = time.monotonic() + 90
        log = data / "logs" / "vigil.log"
        while time.monotonic() < end and not (log.is_file() and sign in log.read_text(encoding="utf-8", errors="replace")):
            time.sleep(0.5)
        time.sleep(1)
        text = log.read_text(encoding="utf-8", errors="replace")
        log.rename(work / f"{home.name}.log")
        out = c.log.read_text(encoding="utf-8", errors="replace")
        check(f"starting version {starts}, which was fetched" in out and sign in text, f"version {starts} starts")
        return c, c.ask("listed", "listed").removeprefix("listed ")

    def closes(c: play.Client, how: str) -> None:
        if how == "killed":
            c.process.kill()
        else:
            c.send(how)
        c.process.wait(90)
        c.out.close()

    def mods(c: play.Client) -> list[str]:
        return sorted(f.name for f in (c.home / "mods").iterdir() if f.name.startswith("Vigil"))

    own = mod(library, OWN)
    wants(False)
    put("good", library + b"\0" * 16, EARLIER)
    put("next", library, version)
    c, listed = game(version)
    check(listed.startswith(f"{version} | "), f"the list of mods names it ({listed[:60]}…)")
    check(said("next") == f"{version} 1", "while it runs its start is counted")
    # (No world was open yet: play.py cannot see this.)
    if "forge" in launch["loader"]:
        # (Nobody has opened it by its key yet.)
        c.order("configuration")
        time.sleep(3)
        opened = c.ask("screen", "screen")
        play.windows.picture(c.window(), work / "configuration.png")
        check("Vigil" in opened, f"the list of mods opens its menu ({opened})")
        play.windows.key(c.window(), 0x1B)
        time.sleep(1)
    shown = work / "menu.png"
    play.windows.key(c.window(), play.MENU_KEY)
    time.sleep(3)
    opened = c.ask("screen", "screen")
    play.windows.picture(c.window(), shown)
    bright = look.beside_the_menu(shown)
    check("Vigil" in opened and bright > 12, f"its menu opens over the main menu, and what is behind it is not black ({opened}, {bright})")
    play.windows.key(c.window(), 0x1B)
    time.sleep(1)
    closes(c, "stop")
    check(said("next") is None and said("next", "worked") == version, "the game was closed: it did well")
    time.sleep(3)
    check(mods(c) == [f"Vigil-Mod-{OWN}.jar"], "the mod's file stays as it is")
    wants(True)
    c, _ = game(version)
    closes(c, "killed")
    check(said("next") == f"{version} 1", "a game that was killed counts")
    check(mods(c) == [f"Vigil-Mod-{OWN}.jar"], "and leaves the mod's file alone")
    c, _ = game(version)
    closes(c, "crash")
    check(bool(list((c.home / "crash-reports").glob("crash-*"))), "the game crashes")
    check(said("next") == f"{version} 2", f"and that counts too ({said('next')})")
    # (It is this very build under another name here, and would take itself for the version that did well.)
    wants(False)
    c, _ = game(EARLIER)
    check(said("good") == f"{EARLIER} 1" and said("next") == f"{version} 2", "after both the last good version is used")
    closes(c, "stop")

    put("next", library, version)
    c, listed = game(version, runs=False)
    check(f"does not know Minecraft {launch['version']} yet" in listed, f"in a Minecraft it does not know, the list of mods says so ({listed})")
    check(said("next") is None, "which says nothing against the version")
    time.sleep(2)
    check(c.process.poll() is None and "listed" in c.ask("listed", "listed"), "the game goes on")
    closes(c, "stop")
    wants(True)
    c, listed = game(version)
    closes(c, "stop")
    check(said("next") is None, "and it starts again where it is known")
    end = time.monotonic() + 30
    while said(".", "replaced") is None and time.monotonic() < end:
        time.sleep(0.5)
    check(mods(c) == [f"Vigil-Mod-{version}.jar"], f"its file has replaced the mod's own, as the player wants ({said('.', 'replaced')})")
    file = c.home / "mods" / f"Vigil-Mod-{version}.jar"
    check(file.is_file() and file.read_bytes() == (data / "mod/next/Vigil-Mod.jar").read_bytes(), "whole")
    print(f"{len(wrong)} wrong" if wrong else "all right")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())

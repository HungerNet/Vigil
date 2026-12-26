#!/usr/bin/env python3
"""Vigil Inject on Linux as a player uses it, on a screen that nobody sees: its window, its installation, the waiting Vigil with its icon and
notifications, the question before it connects, and its removal. The games are small Java programs that look like Minecraft to Vigil.

  on_linux.py --inject vigil-inject --java java --work DIR      (needs Xvfb, openbox, xdotool, ImageMagick, dbus, python3-dbus, python3-gi)

Everything happens in a home folder of its own under DIR; the pictures are there as well. docs/plans/INJECT_LINUX_MACOS.md
"""
import argparse
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

wrong: list[str] = []


def check(ok: bool, what: str) -> bool:
    print(("  ok     " if ok else "  WRONG  ") + what, flush=True)
    if not ok:
        wrong.append(what)
        if "GITHUB_ACTIONS" in os.environ:
            print(f"::error::{what}", flush=True)  # What a failed job shows to everybody; its log is only for who is signed in.
    return ok


def until(what, seconds: float = 20):
    """Asks until the answer is something, or the time is over."""
    end = time.monotonic() + seconds
    while not (got := what()) and time.monotonic() < end:
        time.sleep(0.2)
    return got


class Desktop:
    """What a desktop offers on the message bus: a place for icons, and notifications."""

    def __init__(self) -> None:
        import dbus
        import dbus.mainloop.glib
        import dbus.service
        from gi.repository import GLib

        dbus.mainloop.glib.threads_init()
        loop = dbus.mainloop.glib.DBusGMainLoop()
        self.dbus, self.icons, self.notes = dbus, [], []
        serving = dbus.SessionBus(mainloop=loop, private=True)
        self.bus = dbus.SessionBus(private=True)
        desktop = self

        class Watcher(dbus.service.Object):
            @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s")
            def RegisterStatusNotifierItem(self, name: str) -> None:
                desktop.icons.append(str(name))

        class Notes(dbus.service.Object):
            @dbus.service.method("org.freedesktop.Notifications", in_signature="susssasa{sv}i", out_signature="u")
            def Notify(self, app, replaces, icon, title, text, actions, hints, timeout):  # noqa: ANN001, ANN201, PLR0913
                desktop.notes.append((str(title), str(text)))
                return len(desktop.notes)

            @dbus.service.signal("org.freedesktop.Notifications", signature="us")
            def ActionInvoked(self, number: int, action: str) -> None:
                pass

        self.watcher_name = dbus.service.BusName("org.kde.StatusNotifierWatcher", serving)
        self.watcher = Watcher(serving, "/StatusNotifierWatcher")
        self.notes_name = dbus.service.BusName("org.freedesktop.Notifications", serving)
        self.shows = Notes(serving, "/org/freedesktop/Notifications")
        self.loop = GLib.MainLoop()
        threading.Thread(target=self.loop.run, daemon=True).start()

    def _of(self, path: str, interface: str):  # noqa: ANN202
        return self.dbus.Interface(self.bus.get_object(self.icons[-1], path, introspect=False), interface)

    def properties(self) -> dict:
        return self._of("/StatusNotifierItem", "org.freedesktop.DBus.Properties").GetAll("org.kde.StatusNotifierItem")

    def tip(self) -> str:
        return str(self.properties()["ToolTip"][3])

    def menu(self) -> dict[str, tuple[int, bool]]:
        """The lines that can be read: their number, and whether they have a tick."""
        path = str(self.properties()["Menu"])
        lines = self._of(path, "com.canonical.dbusmenu").GetLayout(0, -1, self.dbus.Array([], "s"))[1][2]
        return {str(p["label"]): (int(n), bool(p.get("toggle-state", 0))) for n, p, _ in lines if "label" in p}

    def choose(self, line: str) -> None:
        number = self.menu()[line][0]
        self._of("/MenuBar", "com.canonical.dbusmenu").Event(number, "clicked", self.dbus.Int32(0, variant_level=1), self.dbus.UInt32(0))

    def click_note(self) -> None:
        self.shows.ActionInvoked(len(self.notes), "default")


class Test:
    def __init__(self, inject: Path, java: str, work: Path) -> None:
        self.work, self.java, self.home, self.games = work, java, work / "home", []
        self.pictures = 0
        # (Where a browser leaves it.)
        self.program = self.home / "Downloads" / inject.name
        self.program.parent.mkdir(parents=True)
        shutil.copy(inject, self.program)
        self.program.chmod(0o755)
        self.installed = self.home / ".local/lib/vigil/vigil-inject"
        self.data = self.home / ".local/share/Vigil"
        source = work / "games/net/minecraft/client/main/Main.java"
        source.parent.mkdir(parents=True)
        source.write_text("""package net.minecraft.client.main; public class Main { public static void main(String[] a) throws Exception {
            for (int c = System.in.read(); c >= 0; c = System.in.read()) if (c == 'g') { Thread t = new Thread(() -> { try { Thread.sleep(Long.MAX_VALUE); }
            catch (InterruptedException e) { } }, "Render thread"); t.setDaemon(true); t.start(); } } }""")
        subprocess.run([str(Path(java).with_name("javac")), "-d", str(work / "games"), str(source)], check=True)

    def game(self, version: str = "26.4.1") -> subprocess.Popen:
        p = subprocess.Popen([self.java, "-Xmx128m", f"-Duser.home={self.home}", "-cp", str(self.work / "games"), "net.minecraft.client.main.Main", "--version", version],
                             stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.games.append(p)
        return p

    def end(self, game: subprocess.Popen) -> None:
        game.communicate(b"", timeout=30)

    def picture(self, name: str) -> None:
        self.pictures += 1
        subprocess.run(["import", "-window", "root", str(self.work / f"{self.pictures:02}-{name}.png")], check=False)

    def do(self, *what: str) -> str:
        return subprocess.run(["xdotool", *what], capture_output=True, text=True, check=False).stdout.strip()

    def windows(self) -> list[str]:
        return self.do("search", "--onlyvisible", "--class", "vigil").split()

    def click(self, x: int, y: int) -> None:
        """In Vigil's window, whose places are those of view.rs."""
        w = self.windows()[-1]
        self.do("mousemove", "--window", w, str(x), str(y))
        time.sleep(0.3)
        self.do("click", "1")

    def processes(self) -> list[tuple[int, str]]:
        """The running Vigils: number and arguments."""
        found = []
        for p in Path("/proc").iterdir():
            try:
                words = (p / "cmdline").read_bytes().split(b"\0")
            except OSError:
                continue
            if p.name.isdigit() and words[0].decode(errors="replace") in (str(self.program), str(self.installed)):
                found.append((int(p.name), b" ".join(words[1:]).decode(errors="replace").strip()))
        return found

    def log(self) -> str:
        logs = self.data / "logs"
        return "".join(f.read_text(errors="replace") for f in sorted(logs.glob("launcher*"))) if logs.is_dir() else ""

    def waits(self) -> bool:
        return any(a.startswith("--background") for _, a in self.processes())

    def installs(self) -> None:
        print("The first start", flush=True)
        subprocess.Popen([str(self.program)])
        if not check(bool(until(self.windows)), "a window opens"):
            return
        time.sleep(1.5)
        self.picture("install")
        check(not self.installed.exists(), "nothing is installed before it was asked")
        self.do("key", "Return")
        check(bool(until(self.installed.is_file)), "Enter installs it")
        time.sleep(2)
        self.picture("waits-for-the-game")
        check([a for _, a in self.processes()] == [""], f"the installed one is open now ({self.processes()})")
        entry, start = self.home / ".local/share/applications/vigil.desktop", self.home / ".config/autostart/vigil.desktop"
        check(entry.is_file() and start.is_file(), "it is among the applications, and starts with the login")
        said = subprocess.run(["desktop-file-validate", str(entry), str(start)], capture_output=True, text=True, check=False)
        check(said.returncode == 0, f"their entries are as the desktops want them {said.stdout.strip()}")
        self.click(448, 32)
        check(bool(until(lambda: not self.windows())), "the cross closes the window")
        check(bool(until(self.waits)), "and Vigil waits")

    def icon(self, desktop: Desktop) -> None:
        print("The waiting Vigil", flush=True)
        if not check(bool(until(lambda: desktop.icons)), "its icon is there"):
            return
        time.sleep(2.5)
        p = desktop.properties()
        check(p["Title"] == "Vigil" and p["Status"] == "Active" and [int(x[0]) for x in p["IconPixmap"]] == [22, 32, 48], "with its name and picture")
        check(desktop.tip().startswith("Waiting for Minecraft"), f"it says: {desktop.tip()}")
        menu = desktop.menu()
        print("        ", menu, flush=True)
        check(menu["Connect by itself"][1] and menu["Start when I log in"][1] and not menu["Ask before connecting"][1], "the menu's ticks are right")
        desktop.choose("Start when I log in")
        start = self.home / ".config/autostart/vigil.desktop"
        check(bool(until(lambda: not start.exists())), "without its tick it does not start with the login")
        desktop.choose("Start when I log in")
        check(bool(until(start.is_file)), "with it, it does")
        second = subprocess.run([str(self.installed), "--background"], timeout=20, check=False)
        check(second.returncode == 0 and len(self.processes()) == 1, "a second one ends at once")

    def connects(self, desktop: Desktop) -> None:
        print("A game, and Vigil by itself", flush=True)
        game = self.game()
        check(bool(until(lambda: "Connecting" in desktop.tip())), f"it connects ({desktop.tip()})")
        loaded = lambda: "libVigil-start" in Path(f"/proc/{game.pid}/maps").read_text(errors="replace")
        check(bool(until(loaded)), "Vigil is in the game")
        # The program has none of Minecraft's classes: Vigil gives up, and says why.
        game.stdin.write(b"g")
        game.stdin.flush()
        check(bool(until(lambda: desktop.notes, 120)), f"its failure is told ({desktop.notes})")
        print("        ", desktop.notes, desktop.tip(), flush=True)
        subprocess.Popen([str(self.installed)])
        until(self.windows)
        time.sleep(2)
        self.picture("failed-before")
        self.do("key", "Escape")
        until(lambda: not self.windows())
        self.end(game)
        check(bool(until(lambda: desktop.tip().startswith("Waiting"))), "the game is closed: it waits again")
        old = self.game("1.7.10")
        check(bool(until(lambda: "1.7.10" in desktop.tip())), f"a version that Vigil does not know is left alone ({desktop.tip()})")
        self.end(old)

    def asks(self, desktop: Desktop) -> None:
        print("A game, and Vigil asks first", flush=True)
        desktop.choose("Ask before connecting")
        check(bool(until(lambda: desktop.menu()["Ask before connecting"][1])), "the tick is there")
        told = len(desktop.notes)
        game = self.game()
        check(bool(until(self.windows)), "the question opens")
        time.sleep(2)
        self.picture("asks")
        check(bool(until(lambda: len(desktop.notes) > told)), f"a notification tells of it ({desktop.notes[-1:]})")
        desktop.click_note()
        time.sleep(1)
        self.click(420, 298)
        loaded = lambda: "libVigil-start" in Path(f"/proc/{game.pid}/maps").read_text(errors="replace")
        check(bool(until(loaded)), "Connect: Vigil comes into the game")
        time.sleep(1)
        self.picture("connecting")
        self.do("key", "Escape")
        until(lambda: not self.windows())
        self.end(game)
        game = self.game()
        until(self.windows)
        time.sleep(1.5)
        self.click(448, 32)
        until(lambda: not self.windows())
        time.sleep(5)
        check(not self.windows() and not (Path(f"/proc/{game.pid}/maps").read_text().count("libVigil")), "the cross: the game is left alone")
        self.end(game)
        desktop.choose("Ask before connecting")

    def words(self) -> None:
        print("Without a screen", flush=True)
        game = self.game()
        time.sleep(3)
        bare = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS")}
        said = subprocess.run([str(self.program)], env=bare, capture_output=True, text=True, timeout=90, check=False)
        check(said.returncode == 0 and "Vigil's window cannot be shown" in said.stderr, f"it says so, and connects ({said.stdout} {said.stderr})")
        self.end(game)

    def updates(self) -> None:
        print("New versions", flush=True)
        subprocess.Popen([str(self.installed), "--update"])
        until(self.windows)
        time.sleep(6)
        self.picture("update")
        self.do("key", "Escape")
        until(lambda: not self.windows())

    def removes(self) -> None:
        print("Removing it", flush=True)
        subprocess.Popen([str(self.installed), "--uninstall"])
        until(self.windows)
        time.sleep(1.5)
        self.picture("remove")
        self.do("key", "Return")
        time.sleep(1.5)
        check(self.installed.exists(), "Enter alone removes nothing")
        self.click(415, 298)
        check(bool(until(lambda: not self.installed.exists())), "Remove does")
        time.sleep(1)
        self.picture("removed")
        self.do("key", "Escape")
        check(bool(until(lambda: not self.processes())), "no Vigil runs any more")
        left = [str(p.relative_to(self.home)) for p in self.home.rglob("*") if "vigil" in p.name.lower() and self.data not in (p, *p.parents)]
        check(left in ([], [f"Downloads/{self.program.name}"]), f"nothing of it is left but what was downloaded and the data ({left})")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--inject", type=Path, required=True)
    ap.add_argument("--java", default="java")
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--inside", action="store_true", help=argparse.SUPPRESS)
    a = ap.parse_args()
    work = a.work.resolve()
    if not a.inside:
        shutil.rmtree(work, ignore_errors=True)
        (work / "home").mkdir(parents=True)
        env = {k: v for k, v in os.environ.items() if not k.startswith("XDG_") and k != "VIGIL_DATA_DIR"}
        env["HOME"] = str(work / "home")
        again = [sys.executable, __file__, *sys.argv[1:], "--inside"]
        return subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1000x700x24", "dbus-run-session", "--", *again], env=env, check=False).returncode
    desktop = Desktop()
    ready = work / "desktop-is-there"
    manager = subprocess.Popen(["openbox", "--startup", f"touch {ready}"], stderr=subprocess.DEVNULL)
    subprocess.run(["xsetroot", "-solid", "#506070"], check=False)
    test = Test(a.inject.resolve(), shutil.which(a.java) or a.java, work)
    # Without it no window has the keyboard. On a computer where it was never started before it takes a few seconds.
    if not check(bool(until(ready.exists, 60)), "the desktop is there"):
        return 1
    try:
        for part in (test.installs, lambda: test.icon(desktop), lambda: test.connects(desktop), lambda: test.asks(desktop), test.words, test.updates, test.removes):
            try:
                part()
            except Exception as e:  # noqa: BLE001 (whatever it is, the other parts go on)
                check(False, f"this part did not run to its end: {e!r}")
                test.picture("error")
        print("\nIts log:\n" + test.log(), flush=True)
    finally:
        for number, _ in test.processes():
            os.kill(number, 9)
        for game in test.games:
            game.kill()
        manager.kill()
    print(f"{len(wrong)} WRONG" if wrong else "all as it must be")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())

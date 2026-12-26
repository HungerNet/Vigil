#!/usr/bin/env python3
"""Vigil Inject on a Mac as a player uses it: the disk image, the window, the installation, the waiting Vigil with its icon in the menu bar, the
question before it connects, and its removal. The games are small Java programs that look like Minecraft to Vigil.

  on_mac.py --image Vigil-Inject-<version>-macos.dmg --java java --work DIR --here

It works with this Mac's own applications folder and with the user's own Vigil data, and moves the mouse: it is made for a computer that is thrown
away afterwards (GitHub's), so it wants `--here` and refuses when a Vigil is there already. The pictures are in DIR.
docs/plans/INJECT_LINUX_MACOS.md
"""
import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "real-game"))
import mac  # noqa: E402

APP, HOME = Path("/Applications/Vigil.app"), Path.home()
START = HOME / "Library/LaunchAgents/io.github.hungernet.vigil.plist"
DATA = HOME / "Library/Application Support/Vigil"
PROGRAM = "Contents/MacOS/vigil-inject"
wrong: list[str] = []


def check(ok: bool, what: str) -> bool:
    print(("  ok     " if ok else "  WRONG  ") + what, flush=True)
    if not ok:
        wrong.append(what)
        if "GITHUB_ACTIONS" in os.environ:
            print(f"::error::{what}", flush=True)  # What a failed job shows to everybody; its log is only for who is signed in.
    return ok


def until(what, seconds: float = 25):
    """Asks until the answer is something, or the time is over."""
    end = time.monotonic() + seconds
    while not (got := what()) and time.monotonic() < end:
        time.sleep(0.3)
    return got


def vigils() -> list[tuple[int, str, str]]:
    """The running ones: number, file and arguments."""
    found = []
    for line in subprocess.run(["ps", "-axww", "-o", "pid=", "-o", "args="], capture_output=True, text=True, check=False).stdout.splitlines():
        number, _, command = line.strip().partition(" ")
        file, there, arguments = command.partition(PROGRAM)
        if there and command.startswith("/"):
            found.append((int(number), file + PROGRAM, arguments.strip()))
    return found


def about_windows() -> str:
    """For the log: every window with its process, size and layer."""
    windows, out = mac.quartz.CGWindowListCopyWindowInfo(1, 0), []
    for i in range(mac.base.CFArrayGetCount(windows)):
        about, at = mac.base.CFArrayGetValueAtIndex(windows, i), mac.Rect()
        mac.quartz.CGRectMakeWithDictionaryRepresentation(mac.value_in(about, "kCGWindowBounds"), mac.ctypes.byref(at))
        out.append(f"{mac.number_in(about, 'kCGWindowOwnerPID')}: {at.wide:.0f}x{at.high:.0f}+{at.x:.0f}+{at.y:.0f}")
    return f"Vigils {vigils()}; windows {', '.join(out)}"


def ordinary_windows() -> list[int]:
    """The processes of the ordinary windows, from the front to the back."""
    windows = mac.quartz.CGWindowListCopyWindowInfo(1, 0)
    all_of_them = [mac.base.CFArrayGetValueAtIndex(windows, i) for i in range(mac.base.CFArrayGetCount(windows))]
    return [mac.number_in(w, "kCGWindowOwnerPID") for w in all_of_them if mac.number_in(w, "kCGWindowLayer") == 0]


def window() -> list[int]:
    """The place of Vigil's window on the screen, in whichever process and above which others it is; empty: there is none."""
    ours = {v[0] for v in vigils()}
    windows = mac.quartz.CGWindowListCopyWindowInfo(1, 0)
    if not windows:
        return []
    try:
        for i in range(mac.base.CFArrayGetCount(windows)):
            about = mac.base.CFArrayGetValueAtIndex(windows, i)
            if mac.number_in(about, "kCGWindowOwnerPID") in ours:
                at = mac.Rect()
                mac.quartz.CGRectMakeWithDictionaryRepresentation(mac.value_in(about, "kCGWindowBounds"), mac.ctypes.byref(at))
                if at.wide == 480:
                    return [int(at.x), int(at.y)]
        return []
    finally:
        mac.base.CFRelease(windows)


def click(x: int, y: int) -> None:
    left, top = until(window)
    at = mac.Point(left + x, top + y)
    for kind, wait in ((5, 0.4), (1, 0.1), (2, 0.3)):
        mac.post(mac.quartz.CGEventCreateMouseEvent(None, kind, at, 0))
        time.sleep(wait)


def key(number: int) -> None:
    mac.press(number, 0.1)


ENTER, ESCAPE = 36, 53


def menu() -> str:
    """The process whose icon is in the menu bar, for System Events."""
    waiting = [v[0] for v in vigils() if v[2].startswith("--background")]
    return f"menu bar item 1 of menu bar 1 of (first process whose unix id is {waiting[0]})" if waiting else ""


def lines() -> list[str]:
    """The lines of the icon's menu, those with a tick with a + in front. The menu is opened and closed for it."""
    icon = menu()
    if not icon:
        return []
    said = mac.do("osascript", "-e", f"""tell application "System Events"
        ignoring application responses
            click {icon}
        end ignoring
        delay 1
        set out to ""
        repeat with one in menu items of menu 1 of {icon}
            set mark to ""
            try
                if value of attribute "AXMenuItemMarkChar" of one is not missing value then set mark to "+"
            end try
            try
                set out to out & mark & (name of one) & linefeed
            end try
        end repeat
        key code 53
        return out
    end tell""")
    time.sleep(0.5)
    return [x for x in said.splitlines() if x and x != "missing value"]


def choose(line: str) -> None:
    icon = menu()
    if not icon:
        raise RuntimeError("no Vigil waits")
    mac.do("osascript", "-e", f"""tell application "System Events"
        ignoring application responses
            click {icon}
        end ignoring
        delay 1
        click menu item "{line}" of menu 1 of {icon}
    end tell""")
    time.sleep(0.5)


class Test:
    def __init__(self, image: Path, java: str, work: Path, one_kind: bool) -> None:
        self.one_kind = one_kind
        self.image, self.java, self.work, self.pictures, self.games = image, java, work, 0, []
        source = work / "games/net/minecraft/client/main/Main.java"
        source.parent.mkdir(parents=True)
        source.write_text("""package net.minecraft.client.main; public class Main { public static void main(String[] a) throws Exception {
            for (int c = System.in.read(); c >= 0; c = System.in.read()) if (c == 'g') { Thread t = new Thread(() -> { try { Thread.sleep(Long.MAX_VALUE); }
            catch (InterruptedException e) { } }, "Render thread"); t.setDaemon(true); t.start(); } } }""")
        subprocess.run([str(Path(java).with_name("javac")), "-d", str(work / "games"), str(source)], check=True)

    def game(self, version: str = "26.4.1") -> subprocess.Popen:
        p = subprocess.Popen([self.java, "-Xmx128m", "-cp", str(self.work / "games"), "net.minecraft.client.main.Main", "--version", version],
                             stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.games.append(p)
        return p

    def end(self, game: subprocess.Popen) -> None:
        game.communicate(b"", timeout=30)

    def has_vigil(self, game: subprocess.Popen) -> bool:
        return "libVigil-start" in subprocess.run(["lsof", "-p", str(game.pid), "-Fn"], capture_output=True, text=True, check=False).stdout

    def picture(self, name: str) -> None:
        self.pictures += 1
        subprocess.run(["screencapture", "-x", str(self.work / f"{self.pictures:02}-{name}.png")], check=False)

    def opens(self) -> None:
        print("The disk image", flush=True)
        mac.do("hdiutil", "attach", self.image)
        volume = Path("/Volumes/Vigil")
        check(sorted(p.name for p in volume.iterdir() if not p.name.startswith(".")) == ["Applications", "Vigil.app"], "it has the application and the folder")
        said = subprocess.run(["codesign", "--verify", "--deep", "--strict", str(volume / "Vigil.app")], capture_output=True, text=True, check=False)
        check(said.returncode == 0, f"the application is whole {said.stderr.strip()}")
        said = mac.do("lipo", "-archs", volume / "Vigil.app" / PROGRAM).split()
        check(self.one_kind or sorted(said) == ["arm64", "x86_64"], f"it is for both kinds of Mac ({said})")

    def installs(self) -> None:
        print("The first start", flush=True)
        # As with a double click in the disk image's window, which must not cover Vigil's.
        mac.do("osascript", "-e", 'tell application "Finder"', "-e", "activate", "-e", 'open (POSIX file "/Volumes/Vigil" as alias)', "-e", "delay 2",
               "-e", 'open (POSIX file "/Volumes/Vigil/Vigil.app" as alias)', "-e", "end tell")
        if not check(bool(until(window, 60)), "a window opens"):
            print("        ", about_windows(), flush=True)
            return
        time.sleep(2)
        self.picture("install")
        check(not APP.exists(), "nothing is installed before it was asked")
        # (Who is "frontmost" for System Events is only noted: on GitHub's Macs it went on saying Finder while the menu bar was Vigil's and the keys
        # came to it, as the next check shows.)
        order = ordinary_windows()
        check(len(order) > 1 and order[0] in [v[0] for v in vigils()], f"it is in front of Finder's window ({order}; {mac.in_front()})")
        key(ENTER)
        check(bool(until(lambda: (APP / PROGRAM).is_file() and START.is_file())), "Enter installs it, and it starts with the login")
        check(bool(until(lambda: [v[1:] for v in vigils()] == [(str(APP / PROGRAM), "")] and window())), f"the installed one is open now ({vigils()})")
        time.sleep(2)
        self.picture("waits-for-the-game")
        said = subprocess.run(["codesign", "--verify", "--deep", "--strict", str(APP)], capture_output=True, text=True, check=False)
        check(said.returncode == 0, f"it is whole there, too {said.stderr.strip()}")
        check(subprocess.run(["plutil", "-lint", str(START)], capture_output=True, check=False).returncode == 0, "its start is as macOS wants it")
        mac.do("hdiutil", "detach", "/Volumes/Vigil")
        click(448, 32)
        check(bool(until(lambda: not window())), "the cross closes the window")
        check(bool(until(menu)), "and Vigil waits")

    def icon(self) -> None:
        print("The waiting Vigil", flush=True)
        time.sleep(4)
        self.picture("menu-bar")
        said = lines()
        print("        ", said, flush=True)
        if not check(bool(said) and said[0].startswith("Waiting for Minecraft"), "its icon is in the menu bar, with a menu"):
            return
        check("+Connect by itself" in said and "+Start when I log in" in said and "Ask before connecting" in said, "the menu's ticks are right")
        choose("Start when I log in")
        check(bool(until(lambda: not START.exists())), "without its tick it does not start with the login")
        choose("Start when I log in")
        check(bool(until(START.is_file)), "with it, it does")
        mac.do("open", APP)
        check(bool(until(window)), "opened once more, it shows its window")
        time.sleep(1)
        key(ESCAPE)
        check(bool(until(lambda: not window())), "Escape closes it")

    def starts_with_the_login(self) -> None:
        print("The start with the login", flush=True)
        subprocess.run([str(APP / PROGRAM), "--quit"], check=False, timeout=30)
        check(bool(until(lambda: not vigils())), "Vigil is told to end")
        mac.do("launchctl", "bootstrap", f"gui/{os.getuid()}", START)
        check(bool(until(menu)), "what starts it with the login does so")

    def connects(self) -> None:
        print("A game, and Vigil by itself", flush=True)
        game = self.game()
        check(bool(until(lambda: self.has_vigil(game), 40)), "Vigil is in the game")
        # The program has none of Minecraft's classes: Vigil gives up, and says why.
        game.stdin.write(b"g")
        game.stdin.flush()
        check(bool(until(lambda: "Vigil did not come online" in lines(), 120)), "its failure is told")
        self.picture("failure")
        mac.do("open", APP)
        until(window)
        time.sleep(3)
        self.picture("failed-before")
        key(ESCAPE)
        until(lambda: not window())
        self.end(game)
        check(bool(until(lambda: "Waiting" in lines()[0])), "the game is closed: it waits again")

    def asks(self) -> None:
        print("A game, and Vigil asks first", flush=True)
        choose("Ask before connecting")
        check(bool(until(lambda: "+Ask before connecting" in lines())), "the tick is there")
        game = self.game()
        check(bool(until(window, 40)), "the question opens")
        time.sleep(2)
        self.picture("asks")
        check(mac.in_front()[0] not in [v[0] for v in vigils()], f"and leaves the keyboard to the game ({mac.in_front()})")
        click(420, 298)
        check(bool(until(lambda: self.has_vigil(game), 40)), "Connect: Vigil comes into the game")
        self.picture("connecting")
        click(448, 32)
        until(lambda: not window())
        self.end(game)
        game = self.game()
        until(window, 40)
        time.sleep(1.5)
        click(448, 32)
        until(lambda: not window())
        time.sleep(5)
        check(not window() and not self.has_vigil(game), "the cross: the game is left alone")
        self.end(game)

    def removes(self) -> None:
        print("Removing it", flush=True)
        choose("Remove Vigil…")
        until(window)
        time.sleep(2)
        self.picture("remove")
        key(ENTER)
        time.sleep(1.5)
        check(APP.exists(), "Enter alone removes nothing")
        click(415, 298)
        check(bool(until(lambda: not APP.exists() and not START.exists())), f"Remove does (left: {[str(p) for p in (APP, START) if p.exists()]})")
        time.sleep(1)
        self.picture("removed")
        check(bool(window()), "and the window says so")
        key(ESCAPE)
        check(bool(until(lambda: not vigils())), "no Vigil runs any more")

    def log(self) -> str:
        logs = DATA / "logs"
        return "".join(f.read_text(errors="replace") for f in sorted(logs.glob("launcher*"))) if logs.is_dir() else ""


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--image", type=Path, required=True)
    ap.add_argument("--java", default="java")
    ap.add_argument("--work", type=Path, required=True)
    ap.add_argument("--one-kind", action="store_true", help="the program is only for this kind of Mac")
    ap.add_argument("--here", action="store_true", help="use this Mac's own folders")
    a = ap.parse_args()
    if not a.here:
        ap.error("this test works with this Mac's own applications: --here says that it may")
    if APP.exists() or DATA.exists() or vigils():
        print("a Vigil is there already: not started")
        return 3
    work = a.work.resolve()
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    test = Test(a.image.resolve(), shutil.which(a.java) or a.java, work, a.one_kind)
    try:
        for part in (test.opens, test.installs, test.icon, test.starts_with_the_login, test.connects, test.asks, test.removes):
            try:
                part()
            except Exception as e:  # noqa: BLE001 (whatever it is, the other parts go on)
                check(False, f"this part did not run to its end: {e!r}")
                test.picture("error")
        print("\nIts log:\n" + test.log(), flush=True)
    finally:
        for number, _, _ in vigils():
            os.kill(number, 9)
        for game in test.games:
            game.kill()
    print(f"{len(wrong)} WRONG" if wrong else "all as it must be")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())

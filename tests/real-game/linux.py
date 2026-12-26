"""What play.py asks of Linux: `windows.py` for a screen that nobody sees (xvfb-run). It needs xdotool and ImageMagick.

That screen has no window manager: the window that is to get a key or a click is put on top first, and is given the keyboard.
"""
import ctypes
import os
import re
import resource
import subprocess
import time
from pathlib import Path

if "DISPLAY" not in os.environ or not os.environ["DISPLAY"]:
    raise SystemExit("no screen: run play.py with xvfb-run")

KEYS = {0x0D: "Return", 0x1B: "Escape", 0x78: "F9"}


def do(*command: object) -> str:
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}: {done.stderr.strip()}")
    return done.stdout


# ── Memory ───────────────────────────────────────────────────────────────────────────────────────
def limit_memory(each_mb: int, all_mb: int) -> None:
    """Java has its own limit (-Xmx); play.py stops when the computer runs short."""


def memory_used() -> tuple[int, int]:
    """MB at most: the largest program that has ended. All together is not known here."""
    return resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss >> 10, 0


def used_by(game: subprocess.Popen) -> tuple[int, int]:
    """KB that the program has written to in the memory that C's `malloc` gives (with MALLOC_ARENA_MAX=1 but for large pieces), and how many
    files and the like it holds open."""
    kb, inside = 0, False
    for line in Path(f"/proc/{game.pid}/smaps").read_text(encoding="utf-8", errors="replace").splitlines():
        if re.match(r"[0-9a-f]+-[0-9a-f]+ ", line):
            inside = line.endswith("[heap]")
        elif inside and line.startswith("Private_Dirty:"):
            kb += int(line.split()[1])
    return kb, len(list(Path(f"/proc/{game.pid}/fd").iterdir()))


def memory_free() -> int:
    """MB the computer has left."""
    lines = dict(x.split(":", 1) for x in Path("/proc/meminfo").read_text().splitlines())
    return int(lines["MemAvailable"].split()[0]) >> 10


def seconds_unused() -> int:
    """Nobody sits at this screen."""
    return 1 << 20


# ── A game's window ──────────────────────────────────────────────────────────────────────────────
def game_window(process: int) -> int:
    found = do("xdotool", "search", "--onlyvisible", "--pid", process).split()
    if not found:
        raise RuntimeError("the game has no window")
    return int(found[-1])


def window_called(name: str) -> int:
    """0: none."""
    found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", name], capture_output=True, text=True).stdout.split()
    return int(found[-1]) if found else 0


def close(window: int) -> None:
    """What a desktop sends for the X of a window (WM_DELETE_WINDOW)."""
    x = ctypes.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    x.XInternAtom.restype = ctypes.c_ulong
    x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
    x.XCloseDisplay.argtypes = [ctypes.c_void_p]
    screen = x.XOpenDisplay(None)
    # XClientMessageEvent: type, serial, send_event, display, window, message_type, format, five longs; an XEvent has 24.
    event = (ctypes.c_long * 24)(33, 0, 1, 0, window, x.XInternAtom(screen, b"WM_PROTOCOLS", 0), 32, x.XInternAtom(screen, b"WM_DELETE_WINDOW", 0))
    x.XSendEvent(screen, window, 0, 0, event)
    x.XCloseDisplay(screen)


def on_top(window: int) -> None:
    do("xdotool", "windowraise", window, "windowfocus", "--sync", window)
    time.sleep(0.1)


def picture(window: int, path: Path) -> None:
    on_top(window)
    do("import", "-window", window, path)


def key(window: int, code: int) -> None:
    on_top(window)
    do("xdotool", "keydown", KEYS[code])
    time.sleep(0.15)  # As long as a person's. (Vigil asks for its menu's key once a tick, and a tick can be late here.)
    do("xdotool", "keyup", KEYS[code])
    time.sleep(0.1)


def text(window: int, typed: str) -> None:
    on_top(window)
    do("xdotool", "type", "--delay", 30, typed)


def click(window: int, x: int, y: int) -> None:
    on_top(window)
    do("xdotool", "mousemove", "--window", window, x, y)
    time.sleep(0.08)
    do("xdotool", "mousedown", 1)
    time.sleep(0.08)
    do("xdotool", "mouseup", 1)
    time.sleep(0.08)

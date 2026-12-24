"""What play.py asks of macOS: `windows.py` for a Mac. Keys and the mouse go through Quartz, which the program that runs this must be allowed to
(System Settings, Privacy: Accessibility, Screen Recording). GitHub's Macs allow it.
"""
import ctypes
import ctypes.util
import re
import resource
import subprocess
import time
from pathlib import Path

quartz = ctypes.CDLL(ctypes.util.find_library("ApplicationServices"))
base = ctypes.CDLL(ctypes.util.find_library("CoreFoundation"))
KEYS = {0x0D: 36, 0x1B: 53, 0x78: 101}  # Return, Escape, F9


class Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


quartz.CGEventCreateKeyboardEvent.restype = quartz.CGEventCreateMouseEvent.restype = ctypes.c_void_p
quartz.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
quartz.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, Point, ctypes.c_uint32]
quartz.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_wchar_p]
quartz.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
base.CFRelease.argtypes = [ctypes.c_void_p]


def do(*command: object) -> str:
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}: {done.stderr.strip()}")
    return done.stdout


def events(words: str) -> str:
    return do("osascript", "-e", f'tell application "System Events" to {words}').strip()


# ── Memory ───────────────────────────────────────────────────────────────────────────────────────
def limit_memory(each_mb: int, all_mb: int) -> None:
    """Java has its own limit (-Xmx); play.py stops when the computer runs short."""


def memory_used() -> tuple[int, int]:
    """MB at most: the largest program that has ended. All together is not known here."""
    return resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss >> 20, 0


def memory_free() -> int:
    """MB the computer has left."""
    said = do("vm_stat")
    page = int(re.search(r"page size of (\d+)", said).group(1))
    pages = sum(int(re.search(rf"Pages {kind}:\s+(\d+)", said).group(1)) for kind in ("free", "inactive", "speculative", "purgeable"))
    return pages * page >> 20


def seconds_unused() -> int:
    """Nobody sits at this screen."""
    return 1 << 20


# ── A game's window: its program's number ────────────────────────────────────────────────────────
def frame(process: int) -> list[int]:
    """Its place and size on the screen, in points."""
    window = f"window 1 of (first process whose unix id is {process})"
    return [int(n) for n in re.findall(r"-?\d+", events(f"get {{position, size}} of {window}"))]


def game_window(process: int) -> int:
    if len(frame(process)) != 4:
        raise RuntimeError("the game has no window")
    return process


def on_top(process: int) -> None:
    events(f"set frontmost of (first process whose unix id is {process}) to true")
    time.sleep(0.15)


def picture(process: int, path: Path) -> None:
    on_top(process)
    do("screencapture", "-x", "-R" + ",".join(map(str, frame(process))), path)


def post(event: int) -> None:
    quartz.CGEventPost(0, event)
    base.CFRelease(event)


def key(process: int, code: int) -> None:
    on_top(process)
    for down in (True, False):
        post(quartz.CGEventCreateKeyboardEvent(None, KEYS[code], down))
        time.sleep(0.08)


def text(process: int, typed: str) -> None:
    on_top(process)
    for c in typed:
        for down in (True, False):
            event = quartz.CGEventCreateKeyboardEvent(None, 0, down)
            quartz.CGEventKeyboardSetUnicodeString(event, 1, c)
            post(event)
            time.sleep(0.02)


def click(process: int, x: int, y: int) -> None:
    """A place in the game's picture, whose pixels can be smaller than the screen's points; the window has a title."""
    on_top(process)
    left, top, wide, high = frame(process)
    title = max(high - TALL, 0)
    at = Point(left + x * wide / WIDE, top + title + y * (high - title) / TALL)
    for kind, wait in ((5, 0.1), (1, 0.08), (2, 0.08)):  # moved, down, up
        post(quartz.CGEventCreateMouseEvent(None, kind, at, 0))
        time.sleep(wait)


# What play.py makes the picture of the first game's window.
WIDE, TALL = 960, 540

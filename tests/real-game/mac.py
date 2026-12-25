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
# A Mac's numbers of the keys, on an American keyboard.
LETTERS = dict(zip("asdfhgzxcv", range(10))) | dict(zip("bqweryt", range(11, 18))) | {
    "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, "/": 44, "n": 45, "m": 46, " ": 49}


class Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


quartz.CGEventCreateKeyboardEvent.restype = quartz.CGEventCreateMouseEvent.restype = ctypes.c_void_p
quartz.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
quartz.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, Point, ctypes.c_uint32]
quartz.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
quartz.CGEventSetFlags.restype = None
quartz.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
base.CFRelease.argtypes = [ctypes.c_void_p]


def do(*command: object) -> str:
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}: {done.stderr.strip()}")
    return done.stdout


def events(words: str, patience: float = 0) -> str:
    """What System Events answers. It asks the program itself, and a game that needs long for a picture answers late or not at all:
    then it is asked again, for so many seconds."""
    end = time.monotonic() + patience
    while True:
        try:
            return do("osascript", "-e", f'tell application "System Events" to {words}').strip()
        except RuntimeError:
            if time.monotonic() > end:
                raise
            time.sleep(0.5)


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
def frame(process: int, patience: float = 30) -> list[int]:
    """Its place and size on the screen, in points."""
    window = f"window 1 of (first process whose unix id is {process})"
    return [int(n) for n in re.findall(r"-?\d+", events(f"get {{position, size}} of {window}", patience))]


def game_window(process: int) -> int:
    if len(frame(process)) != 4:
        raise RuntimeError("the game has no window")
    return process


def window_of(process: int) -> int:
    """0: it has none."""
    try:
        return process if len(frame(process, 0)) == 4 else 0
    except RuntimeError:
        return 0


def close(process: int) -> None:
    """The red button in its title."""
    on_top(process)
    events(f'click (first button of window 1 of (first process whose unix id is {process}) whose subrole is "AXCloseButton")', 30)


def in_front() -> tuple[int, str]:
    """The program that gets the keys: its number and name."""
    for _ in range(10):
        try:
            number, name = events("get {unix id, name} of (first process whose frontmost is true)").split(", ", 1)
            return int(number), name
        except RuntimeError:  # it changed while it was asked for
            time.sleep(0.2)
    return 0, "nobody"


def on_top(process: int) -> None:
    """In front, where the keys go."""
    if in_front()[0] == process:
        return
    for _ in range(5):
        events(f"set frontmost of (first process whose unix id is {process}) to true", 30)
        time.sleep(1)  # (The game hears of it with one of its next pictures. A key before that is lost.)
        if in_front()[0] == process:
            return
    raise RuntimeError(f"the game does not come to the front: {in_front()[1]} stays there")


def still_in_front(process: int, after: str) -> None:
    number, name = in_front()
    if number != process:
        print(f"  after {after} {name} is in front, not the game", flush=True)


def picture(process: int, path: Path) -> None:
    on_top(process)
    do("screencapture", "-x", "-R" + ",".join(map(str, frame(process))), path)


def post(event: int) -> None:
    quartz.CGEventPost(0, event)
    base.CFRelease(event)


def press(number: int, seconds: float) -> None:
    """Without Shift and the like: after F9 macOS took the next letters for shortcuts with Fn (Fn+C opens its Control Centre, which also
    swallows the next click)."""
    for down in (True, False):
        event = quartz.CGEventCreateKeyboardEvent(None, number, down)
        quartz.CGEventSetFlags(event, 0)
        post(event)
        time.sleep(seconds)


def key(process: int, code: int) -> None:
    on_top(process)
    press(KEYS[code], 0.3)  # (Vigil asks for its menu's key once a tick, and GitHub's Macs have few frames.)
    still_in_front(process, f"key {code:#x}")


def text(process: int, typed: str) -> None:
    """With the keys' own numbers: a character that was only written into the event of another key made Finder come to the front."""
    on_top(process)
    for c in typed:
        press(LETTERS[c], 0.05)
    still_in_front(process, f'"{typed}"')


def click(process: int, x: int, y: int) -> None:
    """A place in the game's picture, whose pixels can be smaller than the screen's points; the window has a title."""
    on_top(process)
    left, top, wide, high = frame(process)
    title = max(high - TALL, 0)
    at = Point(left + x * wide / WIDE, top + title + y * (high - title) / TALL)
    for kind, wait in ((5, 0.5), (1, 0.2), (2, 0.2)):  # moved, down, up; with few frames the game needs time to see what the mouse is over
        post(quartz.CGEventCreateMouseEvent(None, kind, at, 0))
        time.sleep(wait)


# What play.py makes the picture of the first game's window.
WIDE, TALL = 960, 540

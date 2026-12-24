"""What play.py asks of Windows: a limit on the memory, pictures of a game's window, keys for that window."""
import ctypes
import ctypes.wintypes as w
import struct
import subprocess
import time
import zlib
from pathlib import Path

kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)
gdi = ctypes.WinDLL("gdi32", use_last_error=True)


# ── Memory ───────────────────────────────────────────────────────────────────────────────────────
class _Basic(ctypes.Structure):
    _fields_ = [("process_time", ctypes.c_int64), ("job_time", ctypes.c_int64), ("flags", w.DWORD),
                ("smallest", ctypes.c_size_t), ("largest", ctypes.c_size_t), ("processes", w.DWORD),
                ("affinity", ctypes.c_size_t), ("priority", w.DWORD), ("scheduling", w.DWORD)]


class _Extended(ctypes.Structure):
    _fields_ = [("basic", _Basic), ("io", ctypes.c_uint64 * 6), ("process_limit", ctypes.c_size_t),
                ("job_limit", ctypes.c_size_t), ("process_peak", ctypes.c_size_t), ("job_peak", ctypes.c_size_t)]


class _Memory(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("load", w.DWORD)] + [
        (n, ctypes.c_uint64) for n in ("total", "free", "total_page", "free_page", "total_virtual", "free_virtual", "extended")]


kernel.CreateJobObjectW.restype = w.HANDLE
kernel.GetCurrentProcess.restype = w.HANDLE
kernel.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
kernel.SetInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD]
kernel.QueryInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD, ctypes.c_void_p]
_job = None


def limit_memory(each_mb: int, all_mb: int) -> None:
    """For this program and all it starts, which also end with it."""
    global _job
    _job = kernel.CreateJobObjectW(None, None)
    limits = _Extended()
    limits.basic.flags = 0x2000 | 0x100 | 0x200  # end with the job; a limit for each program and for all
    limits.process_limit, limits.job_limit = each_mb << 20, all_mb << 20
    if not kernel.SetInformationJobObject(_job, 9, ctypes.byref(limits), ctypes.sizeof(limits)) or \
            not kernel.AssignProcessToJobObject(_job, kernel.GetCurrentProcess()):
        raise OSError(ctypes.get_last_error(), "Windows refused the memory limit")


def memory_used() -> tuple[int, int]:
    """MB at most: the largest program, all together."""
    got = _Extended()
    kernel.QueryInformationJobObject(_job, 9, ctypes.byref(got), ctypes.sizeof(got), None)
    return got.process_peak >> 20, got.job_peak >> 20


class _Used(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("faults", w.DWORD)] + [(f"other{i}", ctypes.c_size_t) for i in range(8)] + [("own", ctypes.c_size_t)]


def used_by(game: subprocess.Popen) -> tuple[int, int]:
    """KB of memory that this program has to itself, and how many things of Windows it holds open."""
    process = int(game._handle)
    used, held = _Used(ctypes.sizeof(_Used)), w.DWORD()
    if not kernel.K32GetProcessMemoryInfo(w.HANDLE(process), ctypes.byref(used), used.size) or \
            not kernel.GetProcessHandleCount(w.HANDLE(process), ctypes.byref(held)):
        raise OSError(ctypes.get_last_error(), "Windows does not say how much memory the game uses")
    return used.own >> 10, held.value


def memory_free() -> int:
    """MB the computer has left."""
    m = _Memory()
    m.size = ctypes.sizeof(m)
    kernel.GlobalMemoryStatusEx(ctypes.byref(m))
    return min(m.free, m.free_page) >> 20


def seconds_unused() -> int:
    """How long nobody has touched the keyboard or the mouse."""
    class Last(ctypes.Structure):
        _fields_ = [("size", w.UINT), ("time", w.DWORD)]
    last = Last(ctypes.sizeof(Last), 0)
    user.GetLastInputInfo(ctypes.byref(last))
    return ((kernel.GetTickCount() - last.time) & 0xFFFFFFFF) // 1000


# ── A game's window ──────────────────────────────────────────────────────────────────────────────
_each = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
user.SetProcessDpiAwarenessContext.argtypes = [ctypes.c_void_p]
user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user.GetWindowDC.restype, user.GetWindowDC.argtypes = w.HDC, [w.HWND]
user.ReleaseDC.argtypes = [w.HWND, w.HDC]
user.PrintWindow.argtypes = [w.HWND, w.HDC, w.UINT]
gdi.CreateCompatibleDC.restype, gdi.CreateCompatibleDC.argtypes = w.HDC, [w.HDC]
gdi.CreateCompatibleBitmap.restype, gdi.CreateCompatibleBitmap.argtypes = w.HBITMAP, [w.HDC, ctypes.c_int, ctypes.c_int]
gdi.SelectObject.restype, gdi.SelectObject.argtypes = w.HGDIOBJ, [w.HDC, w.HGDIOBJ]
gdi.DeleteObject.argtypes, gdi.DeleteDC.argtypes = [w.HGDIOBJ], [w.HDC]
gdi.GetDIBits.argtypes = [w.HDC, w.HBITMAP, w.UINT, w.UINT, ctypes.c_void_p, ctypes.c_void_p, w.UINT]


def game_window(process: int) -> int:
    found = []

    def look(window, _):
        owner = w.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        name = ctypes.create_unicode_buffer(100)
        user.GetClassNameW(window, name, 100)
        if owner.value == process and name.value.startswith(("GLFW", "SDL")) and user.IsWindowVisible(window):
            found.append(window)
        return True

    user.EnumWindows(_each(look), 0)
    if not found:
        raise RuntimeError("the game has no window")
    return found[0]


def front(window: int) -> bool:
    """In front of the others: since 26.3 (SDL) a game takes no keys, not even sent ones, while another window has the keyboard."""
    now, own = user.GetForegroundWindow(), ctypes.windll.kernel32.GetCurrentThreadId()
    other = user.GetWindowThreadProcessId(w.HWND(now), None) if now else 0
    if other and other != own:  # Windows lets nobody take the keyboard but who has it.
        user.AttachThreadInput(own, other, True)
    user.BringWindowToTop(w.HWND(window))
    user.SetForegroundWindow(w.HWND(window))
    if other and other != own:
        user.AttachThreadInput(own, other, False)
    time.sleep(0.3)
    return user.GetForegroundWindow() == window


def rename(window: int, title: str) -> None:
    user.SetWindowTextW(w.HWND(window), title)


def size(window: int) -> tuple[int, int]:
    """Of what the game draws in."""
    r = w.RECT()
    user.GetClientRect(w.HWND(window), ctypes.byref(r))
    return r.right, r.bottom


def picture(window: int, path: Path) -> None:
    """Of that window only, also when others cover it."""
    area = w.RECT()
    user.GetWindowRect(window, ctypes.byref(area))
    width, height = area.right - area.left, area.bottom - area.top
    dc = user.GetWindowDC(window)
    memory = gdi.CreateCompatibleDC(dc)
    bitmap = gdi.CreateCompatibleBitmap(dc, width, height)
    gdi.SelectObject(memory, bitmap)
    user.PrintWindow(window, memory, 2)
    head = ctypes.create_string_buffer(struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0) + bytes(16))
    pixels = ctypes.create_string_buffer(width * height * 4)
    gdi.GetDIBits(memory, bitmap, 0, height, pixels, head, 0)
    gdi.DeleteObject(bitmap)
    gdi.DeleteDC(memory)
    user.ReleaseDC(window, dc)
    rows = bytearray()
    for y in range(height):
        row = pixels.raw[y * width * 4:(y + 1) * width * 4]
        rgb = bytearray(width * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
        rows += b"\0" + rgb

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(bytes(rows), 3)) + chunk(b"IEND", b""))


def key(window: int, code: int) -> None:
    """Pressed and let go, for that window only; the computer's own keyboard is not touched."""
    scan = user.MapVirtualKeyW(code, 0)
    user.PostMessageW(window, 0x100, code, 1 | scan << 16)
    time.sleep(0.06)
    user.PostMessageW(window, 0x101, code, ctypes.c_long(0xC0000001 | scan << 16).value)
    time.sleep(0.1)


def text(window: int, typed: str) -> None:
    for c in typed:
        user.PostMessageW(window, 0x102, ord(c), 1)
        time.sleep(0.03)


def alt_f4(window: int) -> None:
    """As Windows sends it: Alt, then F4, both with "Alt is down" in the message."""
    for code in (0x12, 0x73):
        user.PostMessageW(window, 0x104, code, 1 | user.MapVirtualKeyW(code, 0) << 16 | 1 << 29)
        time.sleep(0.06)


def click(window: int, x: int, y: int) -> None:
    at = x | y << 16
    if user.GetForegroundWindow() == window:  # (The real pointer, when it is over the window, overrules a position that was only posted.)
        point = w.POINT(x, y)
        user.ClientToScreen(window, ctypes.byref(point))
        user.SetCursorPos(point.x, point.y)
        time.sleep(0.1)
    for message, held in ((0x200, 0), (0x201, 1), (0x202, 0)):
        user.PostMessageW(window, message, held, at)
        time.sleep(0.08)


kernel.CreateFileMappingW.restype = w.HANDLE
kernel.CreateFileMappingW.argtypes = [w.HANDLE, ctypes.c_void_p, w.DWORD, w.DWORD, w.DWORD, w.LPCWSTR]
kernel.MapViewOfFile.restype = ctypes.c_void_p
kernel.MapViewOfFile.argtypes = [w.HANDLE, w.DWORD, w.DWORD, w.DWORD, ctypes.c_size_t]
_kept = []


def keep_out(pid: int) -> None:
    """Tells an installed Vigil that this game already has a newer one, so that it leaves it to the test."""
    m = kernel.CreateFileMappingW(w.HANDLE(-1), None, 4, 0, 256, f"Local\\Vigil.RuntimeInfo.{pid}")
    ctypes.memmove(kernel.MapViewOfFile(m, 2, 0, 0, 256), b"1.0-dev.99\ntest\n\0", 17)
    _kept.append(m)

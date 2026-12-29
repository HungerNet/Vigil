#!/usr/bin/env python3
"""Vigil.dll by itself: the shape of the file, and what it leaves in a process where it cannot start.

  python platform_checks.py shape  --dll Vigil.dll
  python platform_checks.py unload --dll Vigil.dll --work DIR [--runs 10]

shape   exports DllMain, what the mod's Java asks for a screen (vigil.mod.Config), and nothing else; no TLS callback (Windows would call it for every thread of the game);
        only system libraries Vigil has always used; four fonts; a version and a build; where its symbols are, without
        a path of the computer that built it.
unload  a start that is refused or fails, each in throwaway processes that play the game and the launcher:
          claimed  another runtime holds the game: ten loads one after another in each process
          no-java  the process has no Java runtime (Vigil waits 45 s for one)
          panic    the runtime cannot be started: the DLL stays, because threads of it may run
        Each time: the launcher hears "Failed" and the reason, the DLL is gone (or stays), no thread of it and no handle is
        left over but the claim's two, the claim says that the start failed, and the process lives on.

The DLL is only ever loaded into processes this script starts, with a private data folder (VIGIL_DATA_DIR)."""
from __future__ import annotations

import argparse
import ctypes
import os
import shutil
import struct
import subprocess
import sys
import time
from ctypes import wintypes as w
from pathlib import Path

# What the C++ platform's DLL (1.0-dev.35) imported from.
LIBRARIES = {"api-ms-win-core-synch-l1-2-0.dll", "bcryptprimitives.dll", "gdi32.dll", "kernel32.dll", "ntdll.dll", "ole32.dll",
             "opengl32.dll", "shell32.dll", "user32.dll", "winhttp.dll", "winmm.dll",
             "ws2_32.dll"}  # (the last one: the server on this computer that shows a recorded match)


# ── shape ────────────────────────────────────────────────────────────────────────────────────

class Pe:
    """The parts of a 64-bit image that the check reads."""

    def __init__(self, data: bytes) -> None:
        self.d = data
        nt = self.u32(0x3C)
        if data[:2] != b"MZ" or data[nt:nt + 4] != b"PE\0\0" or self.u16(nt + 24) != 0x20B:
            raise ValueError("not a 64-bit Windows image")
        count, optional = self.u16(nt + 6), self.u16(nt + 20)
        at = nt + 24 + optional
        self.base = struct.unpack_from("<Q", data, nt + 48)[0]
        self.size = self.u32(nt + 24 + 56)
        self.sections = [struct.unpack_from("<IIII", data, at + 40 * i + 8) for i in range(count)]
        self.directories = [struct.unpack_from("<II", data, nt + 24 + 112 + 8 * i) for i in range(16)]

    def u16(self, at: int) -> int:
        return struct.unpack_from("<H", self.d, at)[0]

    def u32(self, at: int) -> int:
        return struct.unpack_from("<I", self.d, at)[0]

    def at(self, rva: int) -> int:
        for size, start, raw, offset in self.sections:
            if start <= rva < start + max(size, raw):
                return offset + rva - start
        raise ValueError(f"nothing at {rva:#x}")

    def text(self, rva: int) -> str:
        at = self.at(rva)
        return self.d[at:self.d.index(b"\0", at)].decode()

    def exports(self) -> list[str]:
        rva, _ = self.directories[0]
        if not rva:
            return []
        t = self.at(rva)
        functions, names, table = self.u32(t + 20), self.u32(t + 24), self.u32(t + 32)
        found = [self.text(self.u32(self.at(table) + 4 * i)) for i in range(names)]
        return found + ["(by number)"] * (functions - names)

    def imports(self) -> set[str]:
        at, found = self.at(self.directories[1][0]), set()
        while self.u32(at + 12):
            found.add(self.text(self.u32(at + 12)).lower())
            at += 20
        delayed, _ = self.directories[13]
        return found | ({"(loaded later)"} if delayed else set())

    def tls_callbacks(self) -> int:
        rva, _ = self.directories[9]
        if not rva:
            return 0
        at, n = self.at(struct.unpack_from("<Q", self.d, self.at(rva) + 24)[0] - self.base), 0
        while struct.unpack_from("<Q", self.d, at + 8 * n)[0]:
            n += 1
        return n

    def symbols(self) -> str:
        rva, size = self.directories[6]
        for i in range(size // 28):
            at = self.at(rva) + 28 * i
            if self.u32(at + 12) == 2:  # CodeView
                name = self.u32(at + 24) + 24
                return self.d[name:self.d.index(b"\0", name)].decode()
        return ""

    def resources(self, kind: int) -> list[bytes]:
        """The data of every resource of a type (three levels: type, name, language)."""
        root = self.at(self.directories[2][0])

        def children(at: int) -> list[tuple[int, int]]:
            n = self.u16(at + 12) + self.u16(at + 14)
            return [struct.unpack_from("<II", self.d, at + 16 + 8 * i) for i in range(n)]

        def leaves(at: int) -> list[bytes]:
            out = []
            for _, to in children(at):
                if to & 0x80000000:
                    out += leaves(root + (to & 0x7FFFFFFF))
                else:
                    rva, size = struct.unpack_from("<II", self.d, root + to)
                    out.append(self.d[self.at(rva):self.at(rva) + size])
            return out

        return [x for name, to in children(root) if name == kind for x in leaves(root + (to & 0x7FFFFFFF))]


def version_value(block: bytes, key: str) -> str:
    k = key.encode("utf-16-le") + b"\0\0"
    at = block.find(k)
    if at < 0:
        return ""
    at += len(k)
    at += -at % 4
    text = block[at:].decode("utf-16-le", "replace")
    return text[:text.index("\0")]


def shape(dll: Path) -> list[str]:
    pe, wrong = Pe(dll.read_bytes()), []

    def check(what: str, ok: bool, seen: object) -> None:
        print(f"  {what}: {seen}" + ("" if ok else "   WRONG"))
        if not ok:
            wrong.append(what)

    exports = pe.exports()
    check("exports", sorted(exports) == ["DllMain", *(f"Java_vigil_mod_Config_{name}" for name in ("make", "start", "waits"))], ", ".join(exports[:6]) or "none")
    check("TLS callbacks", pe.tls_callbacks() == 0, pe.tls_callbacks())
    new = sorted(pe.imports() - LIBRARIES)
    check("libraries Vigil did not use before", not new, ", ".join(new) or "none")
    fonts = [r for r in pe.resources(10) if r[:4] in (b"\0\1\0\0", b"OTTO")]
    check("fonts", len(fonts) == 4, len(fonts))
    block = (pe.resources(16) or [b""])[0]
    version, build = version_value(block, "ProductVersion"), version_value(block, "VigilBuild")
    text = pe.d
    check("version", bool(version) and version.encode() in text, version or "none")
    check("build", bool(build) and build.encode() in text, build or "none")
    symbols = pe.symbols()
    check("its symbols", bool(symbols) and "\\" not in symbols and "/" not in symbols, symbols or "none")
    print(f"  size: {len(text)} bytes")
    return wrong


# ── unload ───────────────────────────────────────────────────────────────────────────────────

k = ctypes.WinDLL("kernel32", use_last_error=True) if sys.platform == "win32" else None
if k:
    for name, result, *args in [
            ("CreateEventW", w.HANDLE, ctypes.c_void_p, w.BOOL, w.BOOL, w.LPCWSTR), ("ResetEvent", w.BOOL, w.HANDLE),
            ("CreateMutexW", w.HANDLE, ctypes.c_void_p, w.BOOL, w.LPCWSTR), ("CloseHandle", w.BOOL, w.HANDLE),
            ("OpenMutexW", w.HANDLE, w.DWORD, w.BOOL, w.LPCWSTR),
            ("CreateFileMappingW", w.HANDLE, w.HANDLE, ctypes.c_void_p, w.DWORD, w.DWORD, w.DWORD, w.LPCWSTR),
            ("OpenFileMappingW", w.HANDLE, w.DWORD, w.BOOL, w.LPCWSTR),
            ("MapViewOfFile", ctypes.c_void_p, w.HANDLE, w.DWORD, w.DWORD, w.DWORD, ctypes.c_size_t),
            ("UnmapViewOfFile", w.BOOL, ctypes.c_void_p), ("WaitForSingleObject", w.DWORD, w.HANDLE, w.DWORD),
            ("LoadLibraryW", w.HMODULE, w.LPCWSTR), ("GetModuleHandleW", w.HMODULE, w.LPCWSTR),
            ("GetCurrentProcess", w.HANDLE), ("GetProcessHandleCount", w.BOOL, w.HANDLE, ctypes.POINTER(w.DWORD)),
            ("OpenThread", w.HANDLE, w.DWORD, w.BOOL, w.DWORD), ("CreateToolhelp32Snapshot", w.HANDLE, w.DWORD, w.DWORD)]:
        f = getattr(k, name)
        f.restype, f.argtypes = result, args


def shared(kind: str, size: int, text: bytes | None = None) -> bytes | None:
    """The first line of a block of the handshake; with `text` it is made, and stays."""
    name = f"Local\\Vigil.{kind}.{os.getpid()}"
    h = k.OpenFileMappingW(4, False, name) if text is None else k.CreateFileMappingW(w.HANDLE(-1), None, 4, 0, size, name)
    if not h:
        return None
    view = k.MapViewOfFile(h, 4 if text is None else 2, 0, 0, size)
    out = ctypes.string_at(view, size).split(b"\0")[0] if text is None else ctypes.memmove(view, text + b"\0", len(text) + 1)
    k.UnmapViewOfFile(view)
    if text is None:
        k.CloseHandle(h)
        return out
    return b""


def threads_of(start: int, size: int) -> int:
    """This process's threads that began in the module there. Windows' loader has worker threads of its own, more on a
    busy machine: they are not the DLL's."""
    class Entry(ctypes.Structure):
        _fields_ = [("size", w.DWORD), ("usage", w.DWORD), ("id", w.DWORD), ("owner", w.DWORD), ("a", w.LONG), ("b", w.LONG),
                    ("flags", w.DWORD)]
    snapshot, e, n = k.CreateToolhelp32Snapshot(4, 0), Entry(), 0
    e.size = ctypes.sizeof(e)
    more = k.Thread32First(w.HANDLE(snapshot), ctypes.byref(e))
    while more:
        if e.owner == os.getpid() and (thread := k.OpenThread(0x40, False, e.id)):  # THREAD_QUERY_INFORMATION
            began = ctypes.c_size_t()
            ctypes.windll.ntdll.NtQueryInformationThread(w.HANDLE(thread), 9, ctypes.byref(began), 8, None)
            n += start <= began.value < start + size
            k.CloseHandle(thread)
        more = k.Thread32Next(w.HANDLE(snapshot), ctypes.byref(e))
    k.CloseHandle(snapshot)
    return n


def handles() -> int:
    n = w.DWORD()
    k.GetProcessHandleCount(k.GetCurrentProcess(), ctypes.byref(n))
    return n.value


def wait(what, seconds: float) -> bool:
    end = time.time() + seconds
    while not what():
        if time.time() > end:
            return False
        time.sleep(0.02)
    return True


def child(scenario: str, dll: str) -> int:
    """One process that plays the game and the launcher."""
    k.SetErrorMode(0x8003)
    pid, wrong = os.getpid(), []

    def check(what: str, ok: bool) -> None:
        if not ok:
            wrong.append(what)

    failed = k.CreateEventW(None, True, False, f"Local\\Vigil.Failed.{pid}")
    ready = k.CreateEventW(None, True, False, f"Local\\Vigil.Ready.{pid}")
    shared("FailReason", 512, b"")
    if scenario == "claimed":
        k.CreateMutexW(None, False, f"Local\\Vigil.Runtime.{pid}")
        shared("RuntimeInfo", 256, b"1.0-dev.8\nabc.1\n")
    name, counts, size = os.path.basename(dll), [], Pe(Path(dll).read_bytes()).size
    for _ in range(10 if scenario == "claimed" else 1):
        k.ResetEvent(failed)
        module = k.LoadLibraryW(dll)
        if not module:
            print(f"could not load the DLL (error {ctypes.get_last_error()})")
            return 1
        if k.WaitForSingleObject(failed, 70000) != 0:
            print("the launcher was not told")
            return 1
        if scenario == "panic":
            time.sleep(0.5)
            check("the DLL is gone, and its threads may run", bool(k.GetModuleHandleW(name)))
        else:
            check("the DLL is still loaded", wait(lambda: not k.GetModuleHandleW(name), 5))
            check("a thread of it is left", wait(lambda: threads_of(module, size) == 0, 5))
        counts.append(handles())
    check("Ready was signalled", k.WaitForSingleObject(ready, 0) != 0)
    # The first load may leave what Windows itself keeps (it loads system libraries), and the loader's workers have
    # handles too: what the DLL leaves, it leaves every time.
    check(f"handles are left: {counts}", len(counts) < 2 or counts[-1] - counts[1] < len(counts) - 2)
    info, reason = shared("RuntimeInfo", 256) or b"", shared("FailReason", 512) or b""
    if scenario == "claimed":
        check(f"the reason: {reason}", reason.startswith(b"Vigil 1.0-dev.8 is already running in this game. Restart the game"))
        check(f"the other's claim: {info}", info == b"1.0-dev.8\nabc.1\n")
    else:
        check(f"the claim: {info}", info.count(b"\n") == 3 and info.endswith(b"\nfailed\n"))
    time.sleep(1)  # whatever still runs has the time to crash
    for x in wrong:
        print(x)
    return 1 if wrong else 0


def unload(dll: Path, work: Path, runs: int, scenarios: list[str]) -> list[str]:
    shutil.rmtree(work, ignore_errors=True)
    jobs, wrong = [], []
    for s in scenarios:
        for i in range(runs):
            data = work / f"{s}-{i}"
            data.mkdir(parents=True)
            env = dict(os.environ, VIGIL_DATA_DIR=str(data), PYTHONDONTWRITEBYTECODE="1")
            env.pop("VIGIL_PROBE_PANIC", None)
            if s == "panic":
                env["VIGIL_PROBE_PANIC"] = "start"
            command = [sys.executable, __file__, "child", "--dll", str(dll), "--scenario", s]
            jobs.append((s, i, subprocess.Popen(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                                text=True)))
    good = dict.fromkeys(scenarios, 0)
    for s, i, p in jobs:
        out = p.communicate()[0].strip()
        good[s] += p.returncode == 0
        if p.returncode:
            wrong.append(f"{s} {i}")
            print(f"  {s} {i}: exit code {p.returncode & 0xFFFFFFFF:#x}: {out or 'the process ended'}   WRONG")
    for s in scenarios:
        print(f"  {s}: {good[s]} of {runs} as they must be")
    return wrong


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["shape", "unload", "child"])
    ap.add_argument("--dll", required=True, type=Path)
    ap.add_argument("--work", type=Path)
    ap.add_argument("--runs", type=int, default=10)
    ap.add_argument("--scenario", action="append")
    a = ap.parse_args()
    dll = a.dll.resolve()
    if a.what == "child":
        return child(a.scenario[0], str(dll))
    print(a.what)
    if a.what == "shape":
        wrong = shape(dll)
    else:
        wrong = unload(dll, a.work.resolve(), a.runs, a.scenario or ["claimed", "no-java", "panic"])
    print(f"{len(wrong)} WRONG" if wrong else "all as it must be")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())

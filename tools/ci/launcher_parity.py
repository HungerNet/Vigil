#!/usr/bin/env python3
"""The launcher instruments (RUST_PLAN.md P8; P8_PLAN.md §4, P8_COMPLETION_PLAN.md §4): the Rust launcher
against the frozen references in tests/fixtures/launcher-reference, recorded from the C++ launcher it
replaced (removed at the P8 completion; its last build is 1.0-dev.31, commit 882a1ce).

    launcher_parity.py --build <dir> --rust-dir <dir> --scratch <dir> [--refs <dir>] [--cpp-dir <dir>]
                       [--only about,selfcheck,render,flows,background,update,score,catalog,perf] [--freeze] [--record]
                       [--scales 1,1.25,1.5,1.75,2] [--time N] [--freeze-perf]

  --build     the CMake output folder: Vigil.exe (the Rust launcher), Vigil.dll, VigilLauncherProbe.exe,
              VigilTestRuntime*.dll
  --rust-dir  cargo's `launcher` profile folder: vigil-launcher-harness.exe
  --cpp-dir   optional: the output folder of a build that still has the C++ launcher (1.0-dev.31, commit
              882a1ce: VigilLauncherCpp.exe, VigilLauncherHarness.exe and that build's probe, test
              runtimes and Vigil.dll). Every instrument then also compares the C++ launcher with the Rust
              one, each side with its own build's runtimes, version and build ID
  --freeze    write the references from the C++ launcher (needs --cpp-dir; an intended, reviewed change only).
              catalog.txt is never written by a run: it is the C++ launcher's strings, changed by hand where a text was changed on purpose
  --record    after an intended change of the window's look or words: write render.json, pages.txt, probes.txt and flows.txt from this run
  --time N    also run perf: N frames of every scene, best of 5 runs
  --freeze-perf  record the C++ launcher's frame cost on this machine into perf.json (needs --cpp-dir)

Instruments (the Rust launcher against the references; with --cpp-dir also against the C++ launcher, byte
for byte, tolerance 0):
  about      the harness's "<version> <build>" and the executable's --version output agree; the executable is
             described "Vigil <version>.exe", which Windows shortens to "Vigil <version>" for a taskbar pin
  selfcheck  --self-check on intact and damaged copies of the executable (resources rewritten with
             UpdateResourceW): exit codes and reports; references masked (version, build, hashes)
  render     every scene of tests/launcher/scenes.json and every page that asks something, at every scale: raw pixels
             and probes (buttons, wrapped lines). The frames are drawn in memory, the same on every computer, and equal the
             references (render.json); where there is a graphics card its frames must be close to them
  menu       the window of the menu beside the clock, opened 200 times outside of the screen: what the mouse and the keys choose,
             and that it gives its memory and Windows' objects back
  flows      every scenario of tests/launcher/flows.json: steps, outcome, files, log lines, shortcuts
  background the Vigil that waits beside the clock, with probes as games: each supported game is connected to once, one
             after the other, also when two are open; another version is left alone; a failure is told once; the window
             and the waiting Vigil never load into the same game twice; a second waiting Vigil ends, and `--stop` ends the first
  update     a server on this computer offers versions: only one that is newer, signed with the right key, complete and able to
             run takes the program's place; after everything else the old program is there, unchanged; the waiting Vigil
             looks every few hours, only if the player wants it, and tells of a version once. Without a key it tells of one all the
             same and installs nothing
  score      the game-window score of every line of tests/launcher/score_corpus.txt
  catalog    every user-visible string of the C++ launcher (catalog.txt) appears in the Rust sources
  perf       the Rust launcher's frame cost over every scene may be at most 1.10x the C++ launcher's: the
             one frozen for this machine (perf.json, keyed by renderer and CPU) and, with --cpp-dir, the
             one measured in the same run. On another machine without --cpp-dir it is reported only

Exit status 0 when every instrument passes.
"""
from __future__ import annotations

import argparse
import ctypes
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import sign_update

REPO = Path(__file__).resolve().parents[2]
SCENES = REPO / "tests" / "launcher" / "scenes.json"
FLOWS = REPO / "tests" / "launcher" / "flows.json"
CORPUS = REPO / "tests" / "launcher" / "score_corpus.txt"
# The launcher, and what it shares with Vigil.dll.
RUST_SOURCES = sorted(p for crate in ("vigil-launcher", "vigil-handshake")
                      for p in (REPO / "rust" / "crates" / crate / "src").rglob("*.rs"))

failures: list[str] = []


def fail(msg: str) -> None:
    failures.append(msg)
    print("  FAIL " + msg)


def sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def run(cmd: list[str], timeout: float = 120, **kw) -> subprocess.CompletedProcess:
    return subprocess.run([str(c) for c in cmd], capture_output=True, timeout=timeout, **kw)


def write_ref(refs: Path, name: str, data: bytes) -> None:
    refs.mkdir(parents=True, exist_ok=True)
    (refs / name).write_bytes(data)
    print(f"  froze {name} ({len(data)} bytes)")


def check_ref(refs: Path, name: str, data: bytes, what: str) -> None:
    p = refs / name
    if not p.exists():
        fail(f"{what}: no reference {p}")
        return
    ref = p.read_bytes().replace(b"\r\n", b"\n")
    if ref != data:
        a, b = ref.decode("utf-8", "replace").splitlines(), data.decode("utf-8", "replace").splitlines()
        first = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
        fail(f"{what}: differs from {name} at line {first + 1}: "
             f"ref {a[first] if first < len(a) else '<end>'!r} | now {b[first] if first < len(b) else '<end>'!r}")
    else:
        print(f"  {what}: equal to the reference {name}")


class Side:
    """One launcher and the build it came from: its executable, harness, probe, test runtimes and DLL."""

    def __init__(self, name: str, build: Path, exe: str, harness: Path):
        self.name = name
        self.exe = build / exe
        self.harness = harness
        self.probe = build / "VigilLauncherProbe.exe"
        self.runtimes = {"runtime": build / "VigilTestRuntime.dll", "bare": build / "VigilTestRuntimeBare.dll",
                         "old": build / "VigilTestRuntimeOld.dll", "other-build": build / "VigilTestRuntimeOtherBuild.dll"}
        self.dll = build / "Vigil.dll"
        self.cmd = [str(harness)]
        missing = [str(p) for p in [self.exe, self.harness, self.probe, self.dll, *self.runtimes.values()] if not p.exists()]
        if missing:
            sys.exit("missing: " + ", ".join(missing))
        self._about: tuple[str, str] | None = None

    def about(self) -> tuple[str, str]:
        if self._about is None:
            v = run([self.harness, "--about"]).stdout.decode().split()
            self._about = (v[0], v[1])
        return self._about


class Tools:
    def __init__(self, a: argparse.Namespace):
        b = Path(a.build).resolve()
        self.rust = Side("rust", b, "Vigil.exe", Path(a.rust_dir).resolve() / "vigil-launcher-harness.exe")
        self.cpp: Side | None = None
        if a.cpp_dir:
            c = Path(a.cpp_dir).resolve()
            self.cpp = Side("cpp", c, "VigilLauncherCpp.exe", c / "VigilLauncherHarness.exe")
        self.refs = Path(a.refs).resolve()
        self.scratch = Path(a.scratch).resolve()  # the flows write absolute <work> paths

    def sides(self) -> list[Side]:
        return ([self.cpp] if self.cpp else []) + [self.rust]

    def recorded(self, a) -> Side:
        """The side whose output becomes the reference with --freeze."""
        return self.cpp if a.freeze and self.cpp else self.rust


# ── about ───────────────────────────────────────────────────────────────────────────────────

def file_description(exe: Path) -> str:
    """The description in the executable's version information."""
    v = ctypes.WinDLL("version")
    block = ctypes.create_string_buffer(v.GetFileVersionInfoSizeW(str(exe), None))
    text, n = ctypes.c_wchar_p(), wintypes.UINT()
    if not v.GetFileVersionInfoW(str(exe), 0, len(block), block) or not v.VerQueryValueW(
            block, "\\StringFileInfo\\040904b0\\FileDescription", ctypes.byref(text), ctypes.byref(n)):
        return ""
    return text.value or ""


def inst_about(t: Tools, a) -> None:
    print("about")
    for side in t.sides():
        out = t.scratch / f"version-{side.name}.txt"
        r = run([side.exe, "--version", out])
        got = (r.returncode, out.read_bytes() if out.exists() else b"")
        v, bld = side.about()
        if got != (0, f"{v} {bld}\n".encode()):
            fail(f"{side.exe.name} --version is {got!r}, its harness says {v} {bld}")
        else:
            print(f"  {side.name}: {v} {bld}: harness and executable agree")
        if side is not t.rust:
            continue  # the C++ launcher's description ended with the version
        shown = file_description(side.exe)
        # As Windows names a new pin: the spaces at the end go first, then what looks like an extension.
        cut = ctypes.create_unicode_buffer(shown.rstrip(), 260)
        ctypes.WinDLL("shlwapi").PathRemoveExtensionW(cut)
        if cut.value != f"Vigil {v}":
            fail(f"{side.exe.name} is described {shown!r}, which a taskbar pin shows as {cut.value!r}")
        else:
            print(f"  {side.name}: a taskbar pin shows {cut.value!r}")


# ── selfcheck ───────────────────────────────────────────────────────────────────────────────

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.BeginUpdateResourceW.restype = wintypes.HANDLE
k32.BeginUpdateResourceW.argtypes = [wintypes.LPCWSTR, wintypes.BOOL]
k32.UpdateResourceW.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, wintypes.WORD, ctypes.c_void_p, wintypes.DWORD]
k32.EndUpdateResourceW.argtypes = [wintypes.HANDLE, wintypes.BOOL]
k32.LoadLibraryExW.restype = wintypes.HMODULE
k32.LoadLibraryExW.argtypes = [wintypes.LPCWSTR, wintypes.HANDLE, wintypes.DWORD]
k32.FreeLibrary.argtypes = [wintypes.HMODULE]
ENUMLANG = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMODULE, ctypes.c_void_p, ctypes.c_void_p, wintypes.WORD, ctypes.c_void_p)
k32.EnumResourceLanguagesW.argtypes = [wintypes.HMODULE, ctypes.c_void_p, ctypes.c_void_p, ENUMLANG, ctypes.c_void_p]
RT_RCDATA, RT_VERSION = 10, 16


def resource_langs(path: Path, rtype: int, rid: int) -> list[int]:
    h = k32.LoadLibraryExW(str(path), None, 0x2)  # LOAD_LIBRARY_AS_DATAFILE
    langs: list[int] = []
    cb = ENUMLANG(lambda m, t_, n, lang, p: langs.append(lang) or True)
    k32.EnumResourceLanguagesW(h, rtype, rid, cb, None)
    k32.FreeLibrary(h)
    return langs


def set_resource(path: Path, rtype: int, rid: int, data: bytes | None) -> None:
    langs = resource_langs(path, rtype, rid) or [1033]
    h = k32.BeginUpdateResourceW(str(path), False)
    if not h:
        raise OSError(ctypes.get_last_error(), "BeginUpdateResourceW")
    buf = ctypes.create_string_buffer(data or b"", len(data or b""))
    for lang in langs:
        if not k32.UpdateResourceW(h, rtype, rid, lang, buf if data else None, len(data or b"")):
            raise OSError(ctypes.get_last_error(), "UpdateResourceW")
    if not k32.EndUpdateResourceW(h, False):
        raise OSError(ctypes.get_last_error(), "EndUpdateResourceW")


def selfcheck_side(t: Tools, side: Side) -> tuple[list[tuple[int, str]], list[str]]:
    """Every case on copies of one side's executable, with its own build's blobs: (exit, masked report)."""
    dll = side.dll.read_bytes()
    blobs = {"vigil-dll": dll, "test-runtime": side.runtimes["runtime"].read_bytes(), "bare": side.runtimes["bare"].read_bytes(),
             "old": side.runtimes["old"].read_bytes(), "other-build": side.runtimes["other-build"].read_bytes(),
             "truncated": dll[:0x180], "header-only": dll[:0x400], "an-exe": side.probe.read_bytes()}
    cases: list[tuple[str, int, int, bytes | None]] = [("intact", 0, 0, b"")]
    cases.append(("no-runtime", RT_RCDATA, 301, None))
    for k in ("test-runtime", "bare", "old", "other-build", "truncated", "header-only", "an-exe"):
        cases.append((f"runtime-{k}", RT_RCDATA, 301, blobs[k]))
    cases.append(("no-version-resource", RT_VERSION, 1, None))
    v, bld = side.about()
    masks = [(sha(b), f"<sha:{k}>") for k, b in blobs.items()] + [(bld, "<build>"), (v, "<version>")]
    sizes = {len(b): k for k, b in blobs.items()}
    out = []
    for case, rtype, rid, data in cases:
        d = t.scratch / "selfcheck" / side.name / case
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
        copy = d / "Vigil.exe"
        shutil.copyfile(side.exe, copy)
        if rtype:
            set_resource(copy, rtype, rid, data)
        report = d / "report.json"
        r = run([copy, "--self-check", report])
        text = (report.read_bytes() if report.exists() else b"<no report>").decode("utf-8", "replace")
        for s_, m in masks:
            text = text.replace(s_, m)
        text = re.sub(r'"runtimeSize": (\d+)', lambda m_: f'"runtimeSize": "<size:{sizes.get(int(m_.group(1)), m_.group(1))}>"', text)
        text = re.sub(r'"detail": "(\d+) bytes"', lambda m_: f'"detail": "<size:{sizes.get(int(m_.group(1)), m_.group(1))}> bytes"', text)
        out.append((r.returncode, text))
    return out, [c[0] for c in cases]


def inst_selfcheck(t: Tools, a) -> None:
    print("selfcheck")
    results = {}
    names: list[str] = []
    for side in t.sides():
        results[side.name], names = selfcheck_side(t, side)
    frozen = []
    for i, case in enumerate(names):
        if t.cpp and results["cpp"][i] != results["rust"][i]:
            fail(f"self-check {case}: C++ exit {results['cpp'][i][0]}, Rust exit {results['rust'][i][0]}; reports "
                 f"{'equal' if results['cpp'][i][1] == results['rust'][i][1] else 'differ'} (masked)")
        code, text = results[t.recorded(a).name][i]
        expect_ok = case in ("intact", "runtime-test-runtime")
        if (code == 0) != expect_ok:
            fail(f"self-check {case}: exit {code}, expected {'0' if expect_ok else '1'}")
        frozen.append(f"== {case} exit {code}\n{text}\n")
        print(f"  {case}: exit {code}" + (" (C++ and Rust identical)" if t.cpp and results["cpp"][i] == results["rust"][i] else ""))
    data = "".join(frozen).encode()
    if a.freeze:
        write_ref(t.refs, "selfcheck.txt", data)
    else:
        check_ref(t.refs, "selfcheck.txt", data, "self-check")


# ── render ──────────────────────────────────────────────────────────────────────────────────

def render_with(cmd: list[str], out: Path, t: "Tools", scales: str, *more: str) -> tuple[int, str]:
    shutil.rmtree(out, ignore_errors=True)
    # The Rust harness draws with the fonts Vigil.exe carries (its RCDATA, read by the product's reader);
    # the C++ harness with its own resources (it ignores the option).
    args = cmd + ["--render", str(SCENES), "--out", str(out), "--scales", scales, "--fonts-exe", str(t.rust.exe), *more]
    r = run(args, timeout=1800)
    line = r.stdout.decode("utf-8", "replace").strip().splitlines()
    renderer = line[0][len("renderer "):] if line and line[0].startswith("renderer ") else "?"
    if r.returncode not in (0, 77):
        fail(f"render {cmd[0]}: exit {r.returncode}: {r.stderr.decode(errors='replace')}")
    return r.returncode, renderer


def inst_render(t: Tools, a) -> None:
    print("render")
    out = t.scratch / "render"
    code, renderer = render_with(t.rust.cmd, out, t, a.scales, "--both")
    if code == 77:
        print("  no graphics card with OpenGL framebuffers here: drawn in memory only")
        code, renderer = render_with(t.rust.cmd, out, t, a.scales, "--soft")
    else:
        print(f"  the frames of {renderer} are {'close' if code == 0 else 'NOT close'} to those drawn in memory")
    digests = {p.stem: sha(p.read_bytes()) for p in sorted(out.glob("*.rgba")) if not p.stem.endswith(".card")}
    probes, pages = (out / "probes.txt").read_bytes(), (out / "pages.txt").read_bytes()
    if code == 0:
        shutil.rmtree(out, ignore_errors=True)  # the captures are large; their digests are kept
    if a.freeze or a.record:
        write_ref(t.refs, "probes.txt", probes)
    else:
        check_ref(t.refs, "probes.txt", probes, "render probes")
    if a.record:
        write_ref(t.refs, "pages.txt", pages)
    else:
        check_ref(t.refs, "pages.txt", pages, "buttons of the pages")
    if a.record:
        doc = {"scales": a.scales, "captures": digests}
        write_ref(t.refs, "render.json", (json.dumps(doc, indent=1, sort_keys=True) + "\n").encode())
    ref = json.loads((t.refs / "render.json").read_text(encoding="utf-8"))
    want = {k: v for k, v in ref["captures"].items() if k.rsplit("@", 1)[1] in a.scales.split(",")}
    diff = sorted(k for k in want.keys() | digests.keys() if want.get(k) != digests.get(k))
    if diff:
        fail(f"render: {len(diff)} of {len(want)} captures differ from the references: {diff[:8]}")
    else:
        print(f"  {len(want)} captures equal to the references")


def inst_menu(t: Tools, a) -> None:
    """The window of the menu beside the clock: opened again and again, outside of the screen."""
    print("menu")
    r = run([t.rust.harness, "--menu-window", "200", "--fonts-exe", t.rust.exe], timeout=300)
    for line in r.stdout.decode("utf-8", "replace").strip().splitlines():
        print(f"  {line.strip()}")
    if r.returncode != 0:
        fail(f"menu: exit {r.returncode}: {r.stderr.decode(errors='replace')}")


def machine_key(renderer: str) -> str:
    """The renderer and the CPU: a frozen frame cost is comparable only on the machine it was measured on."""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as k:
            cpu = str(winreg.QueryValueEx(k, "ProcessorNameString")[0]).strip()
    except OSError:
        cpu = "?"
    return f"{renderer} | {cpu}"


def inst_perf(t: Tools, a) -> None:
    print("perf")
    n = a.time or 100
    best: dict[str, dict[str, float]] = {}
    renderer = "?"
    for _ in range(5):
        for side in t.sides():
            out = t.scratch / "perf" / side.name
            code, renderer = render_with(side.cmd, out, t, "1", "--time", str(n))
            if code == 77:
                print("  no OpenGL framebuffers here: perf skipped")
                return
            for line in (out / "timing.txt").read_text().splitlines():
                scene, us = line.rsplit(" ", 1)
                best.setdefault(side.name, {})[scene] = min(best.get(side.name, {}).get(scene, 1e18), float(us))
            shutil.rmtree(out, ignore_errors=True)
    (t.scratch / "perf.json").write_text(json.dumps(best, indent=1))
    rust = best["rust"]
    r = sum(rust.values())
    key = machine_key(renderer)
    path = t.refs / "perf.json"
    doc = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {"machines": {}}

    def compare(label: str, cpp: dict[str, float]) -> None:
        c = sum(cpp[s] for s in rust)
        worst = max(rust, key=lambda s: rust[s] / max(cpp[s], 1e-9))
        print(f"  mean frame: C++ ({label}) {c / len(rust):.1f} us, Rust {r / len(rust):.1f} us "
              f"(Rust/C++ {r / c:.3f}); worst scene {worst} {rust[worst] / cpp[worst]:.3f}")
        if r > c * 1.10:
            fail(f"perf: the Rust launcher's frames cost {r / c:.3f}x the C++ launcher's ({label}; budget 1.10)")

    if t.cpp:
        compare("measured now", best["cpp"])
        if a.freeze_perf:
            doc["machines"][key] = {"frames": n, "runs": 5, "scenes_us": best["cpp"]}
            write_ref(t.refs, "perf.json", (json.dumps(doc, indent=1, sort_keys=True) + "\n").encode())
    frozen = doc["machines"].get(key)
    if frozen is None:
        print(f"  no frozen C++ frame cost for {key!r}: Rust {r / len(rust):.1f} us per frame (reported only)")
    elif set(frozen["scenes_us"]) != set(rust):
        fail("perf: the scenes differ from the ones perf.json was frozen with")
    else:
        compare("frozen for this machine", frozen["scenes_us"])


# ── flows ───────────────────────────────────────────────────────────────────────────────────

def make_link(t: Tools, lnk: Path, target: str, desc: str) -> None:
    lnk.parent.mkdir(parents=True, exist_ok=True)
    r = run([t.rust.harness, "--make-link", lnk, target, desc])
    if r.returncode != 0 or not lnk.exists():
        raise RuntimeError(f"could not make {lnk}")


def run_scenario(t: Tools, side: Side, sc: dict, work: Path) -> bytes:
    """One scenario with one side's harness, probe and test runtimes (its own build's version and build)."""
    v, bld = side.about()
    cmd = side.cmd
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    dll = f"Vigil-{v}.dll"

    def fill(s: str) -> str:
        return s.replace("<work>", str(work)).replace("<dll>", dll).replace("<version>", v).replace("<build>", bld)

    for item in sc.get("seed", []):
        p = work / fill(item["path"])
        p.parent.mkdir(parents=True, exist_ok=True)
        data = side.runtimes[item["copy"]].read_bytes() if "copy" in item else item["text"].encode()
        p.write_bytes(data + item.get("append", "").encode())
    for link in sc.get("links", []):
        make_link(t, work / fill(link["path"]), fill(link["target"]), fill(link["description"]))
    probe = None
    pid = sc.get("pid", 0)
    try:
        if "probe" in sc:
            signal = work.parent / (work.name + ".pid")
            signal.unlink(missing_ok=True)
            probe = subprocess.Popen([str(side.probe), "--signal", str(signal), *[fill(x) for x in sc["probe"]]],
                                     stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            deadline = time.time() + 15
            while time.time() < deadline and not (signal.exists() and signal.read_text().strip()):
                if probe.poll() is not None:
                    raise RuntimeError(f"probe exited {probe.returncode}: {probe.stderr.read().decode(errors='replace')}")
                time.sleep(0.02)
            pid = int(signal.read_text().strip())
        embedded = "none" if sc["embedded"] == "none" else str(side.runtimes[sc["embedded"]])
        transcript = work.parent / (work.name + ".txt")
        args = cmd + ["--flow", "--work", str(work), "--embedded", embedded, "--pid", str(pid),
                      "--inject-timeout", str(sc.get("inject_timeout", 20000)),
                      "--online-timeout", str(sc.get("online_timeout", 120000)),
                      "--quit-after", str(sc.get("quit_after", 0)), "--out", str(transcript)]
        started = time.monotonic()
        r = run(args, timeout=90)
        took = time.monotonic() - started
        if r.returncode != 0:
            raise RuntimeError(f"harness exit {r.returncode}: {r.stderr.decode(errors='replace')}")
        # Transcripts carry no times: a scenario that must end by a timeout states how long it may take.
        if "max_seconds" in sc and took > sc["max_seconds"]:
            raise RuntimeError(f"took {took:.1f} s, more than {sc['max_seconds']} s")
        if "min_seconds" in sc and took < sc["min_seconds"]:
            raise RuntimeError(f"took {took:.1f} s, less than {sc['min_seconds']} s")
        out = transcript.read_bytes()
    finally:
        if probe is not None:
            probe.kill()
            probe.wait()
    # The test runtimes are rebuilt by every build: name them instead of their hashes.
    for k, p in side.runtimes.items():
        out = out.replace(sha(p.read_bytes()).encode(), f"<{k}>".encode())
        out = out.replace(sha(p.read_bytes() + b"trailing bytes").encode(), f"<{k}+trailing>".encode())
    return out


def inst_flows(t: Tools, a) -> None:
    print("flows")
    scenarios = json.loads(FLOWS.read_text(encoding="utf-8"))["scenarios"]
    if a.flow:
        scenarios = [s for s in scenarios if s["name"] in a.flow.split(",")]
    frozen = []
    for sc in scenarios:
        outs = {}
        for side in t.sides():
            name = side.name
            try:
                outs[name] = run_scenario(t, side, sc, t.scratch / "flows" / name / sc["name"])
            except Exception as e:  # noqa: BLE001 - reported as the scenario's failure
                outs[name] = f"<error: {e}>".encode()
                fail(f"flow {sc['name']} ({name}): {e}")
        if t.cpp and outs["cpp"] != outs["rust"]:
            a_, b_ = outs["cpp"].decode(errors="replace").splitlines(), outs["rust"].decode(errors="replace").splitlines()
            first = next((i for i in range(min(len(a_), len(b_))) if a_[i] != b_[i]), min(len(a_), len(b_)))
            fail(f"flow {sc['name']}: C++ and Rust differ at line {first + 1}: "
                 f"{a_[first] if first < len(a_) else '<end>'!r} | {b_[first] if first < len(b_) else '<end>'!r}")
        res = outs["rust"].decode("utf-8", "replace")
        headline = next((ln[9:] for ln in res.splitlines() if ln.startswith("headline ")), "?")
        print(f"  {sc['name']}: {headline}" + (" (C++ and Rust identical)" if t.cpp and outs['cpp'] == outs['rust'] else ""))
        frozen.append(f"== {sc['name']}\n".encode() + outs[t.recorded(a).name])
    data = b"".join(frozen)
    if a.flow:
        return
    if a.freeze or a.record:
        write_ref(t.refs, "flows.txt", data)
    else:
        check_ref(t.refs, "flows.txt", data, "flows")


# ── background ──────────────────────────────────────────────────────────────────────────────

class Waiting:
    """The waiting Vigil in a folder of its own, its games, and what it says."""

    def __init__(self, t: Tools, name: str, more: list[str] | None = None, memory: dict | None = None,
                 asks: bool = False):
        self.side = t.rust
        self.more, self.note = more or [], "as expected"
        self.work = t.scratch / "background" / name
        shutil.rmtree(self.work, ignore_errors=True)
        self.work.mkdir(parents=True)
        self.name = f"Vigil-Background-test-{os.getpid()}-{name}"
        self.pids, self.out, self.games = self.work / "pids.txt", self.work / "said.txt", []
        self.dll = f"Vigil-{self.side.about()[0]}.dll"
        self.answer = self.work / "answer.txt"
        if asks:
            self.more += ["--answer", str(self.answer)]
        if memory is not None:
            (self.work / "data").mkdir()
            (self.work / "data" / "launcher.json").write_text(json.dumps(memory), encoding="utf-8")
        self.process = subprocess.Popen(self.command())

    def command(self) -> list[str]:
        return [*self.side.cmd, "--background", self.name, *self.more, "--work", str(self.work), "--embedded",
                str(self.side.runtimes["runtime"]), "--pids", str(self.pids), "--out", str(self.out)]

    def game(self, *args: str) -> subprocess.Popen:
        signal = self.work / f"game{len(self.games)}.pid"
        if "--on-load" in args:
            args = ("--watch", self.dll, *args)
        p = subprocess.Popen([str(self.side.probe), "--signal", str(signal), *args], stdout=subprocess.DEVNULL)
        self.games.append(p)
        self.wait_for(lambda: signal.exists() and signal.read_text().strip(), "the probe's window")
        return p

    def show(self, *games: subprocess.Popen) -> None:
        """The windows of these games are what the waiting Vigil sees."""
        new = self.pids.with_suffix(".new")
        new.write_text(" ".join(str(g.pid) for g in games))
        for _ in range(100):  # it may be reading the old list
            try:
                return void(os.replace(new, self.pids))
            except PermissionError:
                time.sleep(0.02)
        raise RuntimeError("the list of games cannot be replaced")

    def said(self) -> list[str]:
        return self.out.read_text(encoding="utf-8").splitlines() if self.out.exists() else []

    def starts(self) -> int:
        log = self.work / "data" / "logs" / "launcher.log"
        return sum(ln.rstrip().endswith(" starting") for ln in log.read_text(encoding="utf-8").splitlines()) if log.exists() else 0

    @staticmethod
    def wait_for(done, what: str, seconds: float = 20) -> None:
        end = time.monotonic() + seconds
        while not done():
            if time.monotonic() > end:
                raise RuntimeError(f"waited in vain for {what}")
            time.sleep(0.02)

    def expect(self, *lines: str) -> None:
        """Exactly these lines so far, and none more for as long as ten looks take."""
        try:
            self.wait_for(lambda: len(self.said()) >= len(lines), "its lines")
            time.sleep(1.2)
        except RuntimeError:
            pass
        if self.said() != list(lines):
            raise RuntimeError(f"said {self.said()}, expected {list(lines)}")

    def close(self) -> None:
        try:
            if self.process.poll() is None:
                r = run([*self.side.cmd, "--stop", self.name], timeout=20)
                if r.returncode != 0 or self.process.wait(5) != 0:
                    raise RuntimeError(f"--stop: exit {r.returncode}, the waiting Vigil: {self.process.poll()}")
        finally:
            for p in [*self.games, self.process]:
                if p.poll() is None:
                    p.kill()
                    p.wait()


def void(_: object) -> None:
    return None


WAITS, CONNECTS, RUNS = "status Waiting for Minecraft 1.8.9, 1.21.11 or 26.1.2 to 26.4.1", "status Connecting to the game", "status Running in the game"


def bg_one_after_the_other(w: Waiting) -> None:
    w.expect(WAITS)
    a = w.game("--on-load", "ready")
    w.show(a)
    w.expect(WAITS, CONNECTS, RUNS)
    a.kill()
    a.wait()
    w.expect(WAITS, CONNECTS, RUNS, WAITS)
    a = w.game("--on-load", "ready", "--title", "Minecraft 1.8.9")  # Vanilla's, or Forge's
    w.show(a)
    w.expect(WAITS, CONNECTS, RUNS, WAITS, CONNECTS, RUNS)
    a.kill()
    a.wait()
    w.expect(WAITS, CONNECTS, RUNS, WAITS, CONNECTS, RUNS, WAITS)
    a = w.game("--on-load", "ready", "--class", "GLFW30", "--title", "Minecraft* 1.21.11")  # Fabric's
    w.show(a)
    w.expect(*[WAITS, CONNECTS, RUNS] * 3)
    a.kill()
    a.wait()
    w.expect(*[WAITS, CONNECTS, RUNS] * 3, WAITS)
    w.show(w.game("--on-load", "ready", "--class", "SDL_app", "--title", "Minecraft 26.4.1"))
    w.expect(*[WAITS, CONNECTS, RUNS] * 4)
    if w.starts() != 4:
        raise RuntimeError(f"{w.starts()} starts for four games")


def bg_two_at_once(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--on-load", "ready"), w.game("--on-load", "ready"))
    w.wait_for(lambda: w.starts() == 2 and w.said()[-1] == RUNS, "both games")
    time.sleep(1.2)
    if w.starts() != 2 or any(ln.startswith("note") for ln in w.said()):
        raise RuntimeError(f"{w.starts()} starts; said {w.said()}")


def bg_failure_told_once(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--on-load", "fail-reason:No Java here."))
    w.expect(WAITS, CONNECTS, "note Vigil did not come online | No Java here.", "status Vigil did not come online")
    if w.starts() != 1:
        raise RuntimeError(f"{w.starts()} starts")


def bg_old_vigil_in_the_game(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--claim", "1.0-dev.8|abc"))
    w.expect(WAITS, CONNECTS, "note Restart the game to update | Vigil 1.0-dev.8 is running in this game. "
             "Close the game and start it again. Vigil then connects by itself.", "status Restart the game to update")
    # Another game with the same trouble: the menu says it, but no notification a second time.
    w.games[-1].kill()
    w.games[-1].wait()
    w.wait_for(lambda: w.said()[-1] == WAITS, "the end of the first game")
    before = len(w.said())
    w.show(w.game("--claim", "1.0-dev.8|abc"))
    w.wait_for(lambda: w.starts() == 2 and w.said()[-1] == "status Restart the game to update", "the second game")
    if any(ln.startswith("note") for ln in w.said()[before:]):
        raise RuntimeError(f"told twice: {w.said()}")


def bg_newer_vigil_in_the_game(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--claim", "999.0-dev.1|abc"))
    w.expect(WAITS, CONNECTS, RUNS)


def bg_the_mod_in_the_game(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--claim", "1.0-dev.99|abc", "--claim-by-mod"))
    w.expect(WAITS, CONNECTS, RUNS)
    time.sleep(1.2)
    if any(ln.startswith("note") for ln in w.said()):
        raise RuntimeError(f"said {w.said()}")


def bg_closed_while_connecting(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--on-load", "exit"))
    w.expect(WAITS, CONNECTS, WAITS)


def bg_other_programs(w: Waiting) -> None:
    w.expect(WAITS)
    # Without a version nobody can say that it is the right one; a page about the game is not the game.
    w.show(w.game("--title", "Lunar Client"), w.game("--class", "Chrome_WidgetWin_1"), w.game("--class", "GLFW30", "--title", "A game"))
    w.expect(WAITS)
    w.show(w.game("--class", "GLFW30", "--title", "Minecraft 1.20.4"))
    other = "status Minecraft {} is open. Vigil is for 1.8.9, 1.21.11 or 26.1.2 to 26.4.1"
    w.expect(WAITS, other.format("1.20.4"))
    w.show(w.game("--class", "SDL_app", "--title", "Minecraft 26.5"))
    w.expect(WAITS, other.format("1.20.4"), other.format("26.5"))
    if w.starts():
        raise RuntimeError(f"{w.starts()} starts")


def bg_window_at_the_same_time(w: Waiting) -> None:
    w.expect(WAITS)
    game = w.game("--on-load", "ready")
    out = w.work / "window.txt"
    window = subprocess.Popen([*w.side.cmd, "--flow", "--work", str(w.work), "--embedded", str(w.side.runtimes["runtime"]),
                               "--pid", str(game.pid), "--out", str(out)])
    w.show(game)
    w.expect(WAITS, CONNECTS, RUNS)
    window.wait(20)
    log = (w.work / "data" / "logs" / "launcher.log").read_text(encoding="utf-8")
    if "success 1" not in out.read_text(encoding="utf-8") or log.count("already loaded") != 1:
        raise RuntimeError(f"the window: {out.read_text(encoding='utf-8')}\n{log}")


def bg_only_one(w: Waiting) -> None:
    w.expect(WAITS)
    second = run([*w.command()[:-1], str(w.work / "second.txt")], timeout=20)
    if second.returncode != 3:
        raise RuntimeError(f"a second one: exit {second.returncode}")
    w.expect(WAITS)


def asked(title: str) -> list[str]:
    return [f"note {title} is open | Click to decide whether Vigil connects.", "status Asks whether to connect"]


NOT_CONNECTED = "status Not connected to this game"


def bg_asks_first(w: Waiting) -> None:
    first, second = asked("Minecraft 26.4.1"), asked("Lunar Client 1.8.9")
    a = w.game("--on-load", "ready", "--class", "SDL_app", "--title", "Minecraft 26.4.1 - Singleplayer")
    w.expect(WAITS)
    w.show(a)
    w.expect(WAITS, *first)
    w.pids.with_suffix(".click").touch()  # on the notification
    w.wait_for(w.answer.with_suffix(".front").exists, "the question in front")
    w.expect(WAITS, *first)
    w.answer.write_text("yes")
    w.expect(WAITS, *first, RUNS)
    a.kill()
    a.wait()
    w.answer.write_text("")
    w.expect(WAITS, *first, RUNS, WAITS)
    a = w.game("--on-load", "ready", "--title", "Lunar Client 1.8.9 (x)")
    w.show(a)
    w.expect(WAITS, *first, RUNS, WAITS, *second)
    w.answer.write_text("no")  # holds for this game
    w.expect(WAITS, *first, RUNS, WAITS, *second, NOT_CONNECTED)
    w.answer.write_text("")
    a.kill()
    a.wait()
    w.expect(WAITS, *first, RUNS, WAITS, *second, NOT_CONNECTED, WAITS)


def bg_closed_while_asking(w: Waiting) -> None:
    w.expect(WAITS)
    a = w.game("--on-load", "ready", "--title", "Minecraft 1.8.9")
    w.show(a)
    w.expect(WAITS, *asked("Minecraft 1.8.9"))
    a.kill()
    a.wait()
    w.answer.write_text("no")  # the window sees by itself that the game has ended; this question has no window
    w.expect(WAITS, *asked("Minecraft 1.8.9"), WAITS)


def bg_asks_about_two(w: Waiting) -> None:
    w.expect(WAITS)
    a, b = (w.game("--on-load", "ready", "--title", f"Minecraft {v}") for v in ("1.8.9", "26.3"))
    w.show(a, b)
    w.wait_for(lambda: len(w.said()) == 3, "the first question")
    time.sleep(1.2)
    if len(w.said()) != 3:
        raise RuntimeError(f"two questions at once: {w.said()}")
    w.answer.write_text("yes")
    w.wait_for(lambda: w.starts() == 2 and w.said()[-1] == RUNS, "both games")
    if {ln for ln in w.said() if ln.startswith("note")} != {asked("Minecraft 1.8.9")[0], asked("Minecraft 26.3")[0]}:
        raise RuntimeError(f"said {w.said()}")


def bg_nothing_to_ask(w: Waiting) -> None:
    w.expect(WAITS)
    w.show(w.game("--claim", "1.0-dev.99|abc", "--claim-by-mod"))
    w.expect(WAITS, CONNECTS, RUNS)


for _case in (bg_asks_first, bg_closed_while_asking, bg_asks_about_two, bg_nothing_to_ask):
    _case.memory = {"asksFirst": True}


def used(p: subprocess.Popen) -> tuple[float, int]:
    """Seconds of processor time and private bytes of a process of ours."""
    times = [wintypes.FILETIME() for _ in range(4)]
    ctypes.windll.kernel32.GetProcessTimes(wintypes.HANDLE(int(p._handle)), *map(ctypes.byref, times))
    size_t = ctypes.c_size_t

    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD), *((n, size_t) for n in "abcdefgh"), ("private", size_t)]

    c = Counters()
    c.cb = ctypes.sizeof(c)
    ctypes.windll.psapi.GetProcessMemoryInfo(wintypes.HANDLE(int(p._handle)), ctypes.byref(c), c.cb)
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in times[2:]), c.private


def bg_cost(w: Waiting) -> None:
    """Without a game: what a look costs, and that thousands of them leave nothing behind."""
    w.expect(WAITS)
    w.process.kill()
    w.process.wait()
    w.process = subprocess.Popen([*w.command(), "--tick", "2"])
    time.sleep(3)
    cpu0, mem0 = used(w.process)
    time.sleep(12)
    cpu1, mem1 = used(w.process)
    looks = 12 / 0.018  # a sleep takes up to 16 ms: this is fewer than there were
    ms = (cpu1 - cpu0) / looks * 1000
    w.note = f"at most {ms:.2f} ms a look (one every 2 s), {mem1 / 1e6:.1f} MB, {(mem1 - mem0) / 1024:+.0f} KB after about {looks:.0f} looks"
    if ms > 5 or mem1 > 20e6 or mem1 - mem0 > 300e3:
        raise RuntimeError(w.note)


def inst_background(t: Tools, a) -> None:
    print("background")
    cases = [bg_one_after_the_other, bg_two_at_once, bg_failure_told_once, bg_old_vigil_in_the_game, bg_newer_vigil_in_the_game,
             bg_the_mod_in_the_game,
             bg_asks_first, bg_closed_while_asking, bg_asks_about_two, bg_nothing_to_ask,
             bg_closed_while_connecting, bg_other_programs, bg_window_at_the_same_time, bg_only_one, bg_cost]

    def one(case) -> tuple[str, str]:
        name = case.__name__[3:]
        memory = getattr(case, "memory", None)
        w = Waiting(t, name, memory=memory, asks=memory is not None)
        try:
            case(w)
            w.close()
            return w.note, ""
        except Exception as e:  # noqa: BLE001 - reported as the case's failure
            return w.note, f"background {name}: {e}"
        finally:
            for p in [*w.games, w.process]:
                if p.poll() is None:
                    p.kill()
                    p.wait()

    with ThreadPoolExecutor(4) as pool:
        for case, (note, error) in zip(cases, pool.map(one, cases)):
            print(f"  {case.__name__[3:].replace('_', ' ')}: {'failed' if error else note}")
            if error:
                fail(error)


# ── update ──────────────────────────────────────────────────────────────────────────────────

class Releases:
    """The release page, on this computer: `files` by address, and what was asked for. Like GitHub it sends every request on to another
    address and wants to leave a cookie. `said` is what the requests told about the one who asks."""

    def __init__(self):
        self.files: dict[str, bytes] = {}
        self.asked: list[str] = []
        self.said: set[tuple[str, str]] = set()
        self.cut = 0
        page = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self) -> None:
                page.said |= {(k, v) for k, v in self.headers.items() if k != "Host"}
                if not self.path.startswith("/files/"):
                    page.asked.append(self.path)
                    self.send_response(302)
                    self.send_header("Location", f"/files{self.path}")
                    self.send_header("Set-Cookie", "who=you; Path=/")
                    self.send_header("Content-Length", "0")
                    return self.end_headers()
                data = page.files.get(self.path.removeprefix("/files"))
                if data is None:
                    return self.send_error(404)
                self.send_response(200)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data[:len(data) - page.cut] if self.path.endswith(".exe") else data)
                self.close_connection = True

            def log_message(self, *_args) -> None:
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.address = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def offer(self, version: str, exe: bytes, file: bytes) -> None:
        sums = f"{hashlib.sha256(exe).hexdigest()}  Vigil-Inject-{version}-windows.exe\n".encode()
        self.files = {"/latest/download/Vigil.update": file, "/latest/download/SHA256SUMS": sums, f"/download/{version}/Vigil-Inject-{version}-windows.exe": exe}


def inst_update(t: Tools, a) -> None:
    print("update")
    if sign_update.find_openssl() is None:
        fail("update: openssl is needed to sign the offers")
        return
    work = t.scratch / "update"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    keys = [work / "key.pem", work / "another.pem"]
    for k in keys:
        sign_update.new_key(k)
    version, _ = t.rust.about()
    exe = t.rust.exe.read_bytes()
    news = ["One thing", "Another \u00fc"]
    text = keys[0].read_text(encoding="ascii")
    lines = text.split("\n")
    for name, as_pasted in {"as it is": text, "in one line": text.replace("\n", " "), "with what a terminal shows": "$ cat private.pem\r\n" + text.replace("\n", "\r\n") + "$ ", "indented": "\n".join("   " + x for x in lines), "without line ends": text.replace("\n", ""), "with written ones": text.replace("\n", "\\n"),
                             "without BEGIN and END": "\n".join(lines[1:-2]), "without END": "\n".join(lines[:-2]), "without BEGIN": "$ " + "\n".join(lines[1:])}.items():
        if sign_update.pasted(as_pasted) != text:
            fail(f"update: the key pasted {name} is not the key")
    for no_key in ("", "abc", sign_update.openssl("ec", "-in", str(keys[0]), "-pubout").decode(), "\n".join(lines[:2]), "\n".join(lines[2:]), text[:40] + "?" + text[41:-60], "0f" * 64):
        try:
            sign_update.pasted(no_key)
            fail("update: what is no private key was taken for one")
        except ValueError as e:
            if any(x in str(e) for x in lines[1:-2]):
                fail("update: the key is in the message")
    good = sign_update.offer_line(exe, version, news)
    damaged = exe[:-1000] + bytes(1000)
    no_program = b"MZ" + bytes(5000)
    crashes = bytearray(exe)
    pe = int.from_bytes(exe[60:64], "little")
    entry, sections = int.from_bytes(exe[pe + 40:pe + 44], "little"), pe + 24 + int.from_bytes(exe[pe + 20:pe + 22], "little")
    for s in range(sections, sections + 40 * int.from_bytes(exe[pe + 6:pe + 8], "little"), 40):
        size, at, _, raw = (int.from_bytes(exe[i:i + 4], "little") for i in range(s + 8, s + 24, 4))
        if at <= entry < at + size:
            crashes[raw + entry - at:raw + entry - at + 2] = b"\x0f\x0b"  # no such instruction
    assert crashes != exe
    crashes = bytes(crashes)
    page = Releases()
    bad_key, bad_download, bad_program = ("The offered version is not signed by Vigil's owner.",
                                          "The download is not the version that was signed.",
                                          "The new version does not work on this computer.")

    def signed(line: bytes, key: int = 0) -> bytes:
        return sign_update.signed(line, keys[key])

    def offer_of(program: bytes, v: str = version) -> bytes:
        return signed(sign_update.offer_line(program, v, news))

    # Name, this Vigil's version, the program and the offer that are served, how much of the download is missing, exit code, what is said.
    cases = [
        ("a newer one", "1.0-dev.1", exe, signed(good), 0, 0, f"updated to {version}: One thing / Another \u00fc"),
        ("the same version", version, exe, signed(good), 0, 3, "nothing newer"),
        ("an older one, signed too", "99.0", exe, signed(good), 0, 3, "nothing newer"),
        ("signed with another key", "1.0-dev.1", exe, signed(good, 1), 0, 1, bad_key),
        ("changed after it was signed", "1.0-dev.1", exe, signed(good).replace(b"One thing", b"One thinG"), 0, 1, bad_key),
        ("without a signature", "1.0-dev.1", exe, good + b"\n", 0, 1, bad_key),
        ("a page instead of an offer", "1.0-dev.1", exe, b"<html>Sign in to the wireless network</html>", 0, 1, bad_key),
        ("no offer at all", "1.0-dev.1", exe, None, 0, 1, "GitHub could not be asked: the server answered 404."),
        ("another program than signed", "1.0-dev.1", damaged, signed(good), 0, 1, bad_download),
        ("a longer program than signed", "1.0-dev.1", exe + b"x", signed(good), 0, 1, "The download failed: more than was announced."),
        ("a download that breaks off", "1.0-dev.1", exe, signed(good), 5000, 1, None),
        ("signed, but no program", "1.0-dev.1", no_program, offer_of(no_program), 0, 1, bad_program),
        ("signed, but it crashes", "1.0-dev.1", crashes, offer_of(crashes), 0, 1, bad_program),
        ("signed, but another version inside", "1.0-dev.1", exe, offer_of(exe, "2.0"), 0, 1, bad_program),
        ("an address in the version", "1.0-dev.1", exe, offer_of(exe, "2.0/../../x"), 0, 1, "The offered version cannot be read by this Vigil."),
    ]
    old = b"the Vigil before"
    for name, mine, program, file, cut, code, says in cases:
        v = json.loads(file.split(b"\n")[0])["version"] if file and file.startswith(b"{") else version
        page.offer(v, program, file or b"")
        if file is None:
            page.files.clear()
        page.cut = cut
        place = work / name.replace(" ", "-").replace(",", "")
        place.mkdir()
        (place / "Vigil.exe").write_bytes(old)
        r = run([*t.rust.cmd, "--update", page.address, "--key", sign_update.public_key(keys[0]), "--version", mine, "--program", str(place)], timeout=90,
                creationflags=0x04000000)  # Windows' message boxes are on (CREATE_DEFAULT_ERROR_MODE): none may appear and wait for a click.
        said = r.stdout.decode().strip()
        now = (place / "Vigil.exe").read_bytes()
        wrong = []
        if r.returncode != code or (says is not None and said != says):
            wrong.append(f"exit {r.returncode}, said {said!r}")
        if now != (exe if code == 0 else old):
            wrong.append("another program is in its place")
        kept = place / "Vigil.previous.exe"
        if kept.exists() != (code == 0) or (code == 0 and kept.read_bytes() != old):
            wrong.append("the previous program")
        if (place / "Vigil.new.exe").exists():
            wrong.append("the new file was left behind")
        print(f"  {name}: {said if not wrong else 'failed'}")
        for w in wrong:
            fail(f"update, {name}: {w}")
    page.cut = 0

    # A Vigil without a key asks for the version's name alone, and never installs anything.
    for name, offered, sums, code, says in [
        ("a newer one", "99.0", None, 1, "Without a key, Vigil installs no new version by itself."),
        ("an older one", "0.1", None, 3, "nothing newer"),
        ("a page instead of an answer", "99.0", b"<html>Sign in to the wireless network</html>", 1, "GitHub's answer does not name a version."),
    ]:
        page.offer(offered, exe, offer_of(exe, offered))
        if sums:
            page.files["/latest/download/SHA256SUMS"] = sums
        page.asked.clear()
        place = work / f"no-key-{offered}-{code}-{bool(sums)}"
        place.mkdir()
        (place / "Vigil.exe").write_bytes(old)
        r = run([*t.rust.cmd, "--update", page.address, "--key", "none", "--version", version, "--program", str(place)], timeout=90)
        said = r.stdout.decode().strip()
        good_end = (r.returncode, said, page.asked) == (code, says, ["/latest/download/SHA256SUMS"]) and [p.name for p in place.iterdir()] == ["Vigil.exe"]
        print(f"  without a key, {name}: {said if good_end else 'failed'}")
        if not good_end or (place / "Vigil.exe").read_bytes() != old:
            fail(f"update, without a key, {name}: exit {r.returncode}, said {said!r}, asked for {page.asked}, left {[p.name for p in place.iterdir()]}")

    # The waiting Vigil.
    page.offer("99.0", exe, offer_of(exe, "99.0"))
    key = sign_update.public_key(keys[0])
    told = "note Vigil 99.0 is available | Click to see what is new."
    hours = 4 * 3600
    for name, memory, asks, tells in [
        ("wanted, hours ago", {"looksForUpdates": True, "lookedAt": time.time() - hours - 60}, True, True),
        ("without a key, hours ago", {"looksForUpdates": True, "lookedAt": time.time() - hours - 60}, True, True),
        ("wanted, an hour ago", {"looksForUpdates": True, "lookedAt": time.time() - 3600}, False, False),
        ("wanted, told already", {"looksForUpdates": True, "lookedAt": 0, "told": "99.0"}, True, False),
        ("not wanted", {"looksForUpdates": False, "lookedAt": 0}, False, False),
        ("never asked", None, False, False),
    ]:
        page.asked.clear()
        mine = "none" if name.startswith("without") else key
        w = Waiting(t, "look-" + name.replace(" ", "-").replace(",", ""), ["--releases", page.address, "--key", mine], memory)
        try:
            w.expect(*([WAITS, told] if tells else [WAITS]))
            w.close()
            if page.asked != ([f"/latest/download/{'SHA256SUMS' if mine == 'none' else 'Vigil.update'}"] if asks else []):
                raise RuntimeError(f"asked for {page.asked}")
            kept = json.loads((w.work / "data" / "launcher.json").read_text(encoding="utf-8")) if memory else {}
            if asks and (time.time() - kept["lookedAt"] > 60 or kept["told"] != "99.0" or not kept["looksForUpdates"]):
                raise RuntimeError(f"remembers {kept}")
            print(f"  waiting, {name}: {'tells of it once' if tells else 'says nothing'}{'' if asks else ', asks nobody'}")
        except Exception as e:  # noqa: BLE001 - reported as the case's failure
            fail(f"update, waiting, {name}: {e}")
        finally:
            if w.process.poll() is None:
                w.process.kill()
                w.process.wait()
    page.server.shutdown()
    # docs/PRIVACY.md: the requests say nothing about the player.
    if tells := {f"{k}: {v}" for k, v in page.said} - {"User-Agent: Vigil", "Connection: Keep-Alive"}:
        fail(f"update: the requests also say {sorted(tells)}")
    else:
        print("  the requests say nothing but \"Vigil\"")


# ── score ───────────────────────────────────────────────────────────────────────────────────

def inst_score(t: Tools, a) -> None:
    print("score")
    outs = {}
    for side in t.sides():
        out = t.scratch / f"score-{side.name}.txt"
        r = run(side.cmd + ["--score", str(CORPUS), "--out", str(out)])
        outs[side.name] = out.read_bytes() if r.returncode == 0 else b"<failed>"
    if t.cpp and outs["cpp"] != outs["rust"]:
        fail("score: C++ and Rust differ")
    print(f"  {len(outs['rust'].splitlines())} windows scored" + (" (C++ and Rust identical)" if t.cpp else ""))
    if a.freeze:
        write_ref(t.refs, "score.txt", outs[t.recorded(a).name])
    else:
        check_ref(t.refs, "score.txt", outs["rust"], "score")


# ── catalog ─────────────────────────────────────────────────────────────────────────────────

def rust_text() -> str:
    t = "\n".join(p.read_text(encoding="utf-8") for p in RUST_SOURCES)
    return re.sub(r"\\\n\s*", "", t)  # string continuation lines


def inst_catalog(t: Tools, a) -> None:
    """catalog.txt holds the C++ launcher's user-visible strings (frozen at the P8 switch from its sources,
    removed at the completion): every one must still appear in the Rust launcher's sources."""
    print("catalog")
    ref = t.refs / "catalog.txt"
    if not ref.exists():
        fail("catalog: no reference catalog.txt")
        return
    entries = [json.loads(ln) for ln in ref.read_text(encoding="utf-8").splitlines() if ln.strip()]
    rust = rust_text()
    missing = []
    for e in entries:
        frags = [f for f in re.split(r"%[-0-9.]*l?[sduxX]|%08lx", e) if f.strip()]
        for f in frags:
            if f not in rust:
                missing.append(f)
    if missing:
        fail(f"catalog: {len(missing)} strings of the C++ launcher are not in the Rust launcher: {missing[:6]}")
    else:
        print(f"  {len(entries)} user-visible strings, every one in the Rust launcher")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--build", required=True)
    ap.add_argument("--rust-dir", required=True)
    ap.add_argument("--refs", default=str(REPO / "tests" / "fixtures" / "launcher-reference"))
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--only", default="about,selfcheck,render,menu,flows,background,update,score,catalog")
    ap.add_argument("--flow", default="", help="run only these flow scenarios (no reference check)")
    ap.add_argument("--cpp-dir", default="", help="a build with the C++ launcher (1.0-dev.31) to compare with")
    ap.add_argument("--freeze", action="store_true")
    ap.add_argument("--freeze-perf", action="store_true")
    ap.add_argument("--record", action="store_true", help="write render.json from this run (an intended change of the look)")
    ap.add_argument("--scales", default="1,1.25,1.5,1.75,2")
    ap.add_argument("--time", type=int, default=0)
    a = ap.parse_args()
    if (a.freeze or a.freeze_perf) and not a.cpp_dir:
        sys.exit("--freeze and --freeze-perf record the C++ launcher: they need --cpp-dir")
    t = Tools(a)
    t.scratch.mkdir(parents=True, exist_ok=True)
    only = a.only.split(",") + (["perf"] if (a.time or a.freeze_perf) and "perf" not in a.only else [])
    for name, fn in [("about", inst_about), ("selfcheck", inst_selfcheck), ("render", inst_render), ("menu", inst_menu), ("flows", inst_flows),
                     ("background", inst_background), ("update", inst_update), ("score", inst_score), ("catalog", inst_catalog), ("perf", inst_perf)]:
        if name in only:
            fn(t, a)
    if failures:
        print(f"\n{len(failures)} failure(s)")
        return 1
    print("\nlauncher parity: every instrument passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())

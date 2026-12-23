#!/usr/bin/env python3
"""The launcher instruments (RUST_PLAN.md P8; P8_PLAN.md §4, P8_COMPLETION_PLAN.md §4): the Rust launcher
against the frozen references in tests/fixtures/launcher-reference, recorded from the C++ launcher it
replaced (removed at the P8 completion; its last build is 1.0-dev.31, commit 882a1ce).

    launcher_parity.py --build <dir> --rust-dir <dir> --scratch <dir> [--refs <dir>] [--cpp-dir <dir>]
                       [--only about,selfcheck,render,flows,score,catalog,perf] [--freeze] [--anchor]
                       [--scales 1,1.25,1.5,1.75,2] [--time N] [--freeze-perf]

  --build     the CMake output folder: Vigil.exe (the Rust launcher), Vigil.dll, VigilLauncherProbe.exe,
              VigilTestRuntime*.dll
  --rust-dir  cargo's `launcher` profile folder: vigil-launcher-harness.exe
  --cpp-dir   optional: the output folder of a build that still has the C++ launcher (1.0-dev.31, commit
              882a1ce: VigilLauncherCpp.exe, VigilLauncherHarness.exe and that build's probe, test
              runtimes and Vigil.dll). Every instrument then also compares the C++ launcher with the Rust
              one, each side with its own build's runtimes, version and build ID
  --freeze    write the references from the C++ launcher (needs --cpp-dir; an intended, reviewed change only).
              catalog.txt is never rewritten: it is the C++ launcher's strings, frozen for good
  --anchor    on a renderer render.json does not know, record its frame digests (every probe must match)
  --time N    also run perf: N frames of every scene, best of 5 runs
  --freeze-perf  record the C++ launcher's frame cost on this machine into perf.json (needs --cpp-dir)

Instruments (the Rust launcher against the references; with --cpp-dir also against the C++ launcher, byte
for byte, tolerance 0):
  about      the harness's "<version> <build>" and the executable's --version output agree; the executable is
             described "Vigil <version>.exe", which Windows shortens to "Vigil <version>" for a taskbar pin
  selfcheck  --self-check on intact and damaged copies of the executable (resources rewritten with
             UpdateResourceW): exit codes and reports; references masked (version, build, hashes)
  render     every scene of tests/launcher/scenes.json at every scale: raw pixels and probes (buttons,
             wrapped lines); pixel digests are compared on every renderer render.json holds
             (docs/VALIDATION.md §16), probes everywhere
  flows      every scenario of tests/launcher/flows.json: steps, outcome, files, log lines, shortcuts
  score      the game-window score of every line of tests/launcher/score_corpus.txt
  catalog    every user-visible string of the C++ launcher (catalog.txt) appears in the Rust sources
  perf       the Rust launcher's frame cost over every scene may be at most 1.10x the C++ launcher's: the
             one frozen for this machine (perf.json, keyed by renderer and CPU) and, with --cpp-dir, the
             one measured in the same run. On another machine without --cpp-dir it is reported only

Exit status 0 when every instrument passes; 77 when the render instrument has no OpenGL framebuffers and
nothing else ran.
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
import time
from ctypes import wintypes
from pathlib import Path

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

def render_with(cmd: list[str], out: Path, t: "Tools", scales: str, time_n: int = 0) -> tuple[int, str]:
    shutil.rmtree(out, ignore_errors=True)
    # The Rust harness draws with the fonts Vigil.exe carries (its RCDATA, read by the product's reader);
    # the C++ harness with its own resources (it ignores the option).
    args = cmd + ["--render", str(SCENES), "--out", str(out), "--scales", scales, "--fonts-exe", str(t.rust.exe)]
    if time_n:
        args += ["--time", str(time_n)]
    r = run(args, timeout=1800)
    line = r.stdout.decode("utf-8", "replace").strip().splitlines()
    renderer = line[0][len("renderer "):] if line and line[0].startswith("renderer ") else "?"
    if r.returncode not in (0, 77):
        fail(f"render {cmd[0]}: exit {r.returncode}: {r.stderr.decode(errors='replace')}")
    return r.returncode, renderer


def inst_render(t: Tools, a) -> bool:
    print("render")
    digests: dict[str, dict[str, str]] = {}
    probes: dict[str, bytes] = {}
    renderer = "?"
    for side in t.sides():
        name = side.name
        out = t.scratch / "render" / name
        code, renderer = render_with(side.cmd, out, t, a.scales)
        if code == 77:
            print("  no OpenGL framebuffers here: render skipped")
            return False
        digests[name] = {p.stem: sha(p.read_bytes()) for p in sorted(out.glob("*.rgba"))}
        probes[name] = (out / "probes.txt").read_bytes()
        shutil.rmtree(out, ignore_errors=True)  # the captures are large; their digests are kept
    print(f"  renderer {renderer}: {len(digests['rust'])} captures")
    if t.cpp:
        diff = [k for k in digests["cpp"] if digests["cpp"][k] != digests["rust"].get(k)]
        if diff or set(digests["cpp"]) != set(digests["rust"]):
            fail(f"render: {len(diff)} of {len(digests['cpp'])} captures differ between C++ and Rust: {diff[:8]}")
        else:
            print(f"  C++ and Rust: {len(digests['cpp'])} captures identical (tolerance 0)")
        if probes["cpp"] != probes["rust"]:
            fail("render: probes differ between C++ and Rust")
        else:
            print("  C++ and Rust: probes identical")
    src = t.recorded(a).name
    entry = {"scales": a.scales, "captures": digests[src]}
    ref_path = t.refs / "render.json"

    def save(doc: dict) -> None:
        write_ref(t.refs, "render.json", (json.dumps(doc, indent=1, sort_keys=True) + "\n").encode())

    if a.freeze:
        save({"renderers": {renderer: entry}})
        write_ref(t.refs, "probes.txt", probes[src])
        return True
    before = len(failures)
    check_ref(t.refs, "probes.txt", probes["rust"], "render probes")
    if not ref_path.exists():
        fail("render: no render.json reference")
        return True
    doc = json.loads(ref_path.read_text(encoding="utf-8"))
    ref = doc["renderers"].get(renderer)
    if ref is None:
        known = ", ".join(repr(k) for k in doc["renderers"])
        if a.anchor and not failures and len(failures) == before:
            # A renderer the references do not know: its digests are recorded from this run, provided every
            # probe matched (and, with --cpp-dir, the C++ launcher drew the same pixels) — VALIDATION §16.
            doc["renderers"][renderer] = entry
            save(doc)
            print(f"  anchored {renderer!r}: {len(entry['captures'])} captures")
        else:
            print(f"  pixel references are frozen on {known}, not this renderer: pixels not compared"
                  " (--anchor records this renderer)")
        return True
    if ref.get("scales") != a.scales:
        print(f"  pixel references were frozen at scales {ref.get('scales')}; comparing the captures both have")
    common = [k for k in ref["captures"] if k in digests["rust"]]
    diff = [k for k in common if ref["captures"][k] != digests["rust"][k]]
    if diff:
        fail(f"render: {len(diff)} of {len(common)} captures differ from the frozen references: {diff[:8]}")
    else:
        print(f"  {len(common)} captures equal to the frozen references (same renderer)")
    return True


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
            code, renderer = render_with(side.cmd, out, t, "1", n)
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
    if a.freeze:
        write_ref(t.refs, "flows.txt", data)
    else:
        check_ref(t.refs, "flows.txt", data, "flows")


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
    ap.add_argument("--only", default="about,selfcheck,render,flows,score,catalog")
    ap.add_argument("--flow", default="", help="run only these flow scenarios (no reference check)")
    ap.add_argument("--cpp-dir", default="", help="a build with the C++ launcher (1.0-dev.31) to compare with")
    ap.add_argument("--freeze", action="store_true")
    ap.add_argument("--freeze-perf", action="store_true")
    ap.add_argument("--anchor", action="store_true", help="record the frame digests of a renderer render.json does not know")
    ap.add_argument("--scales", default="1,1.25,1.5,1.75,2")
    ap.add_argument("--time", type=int, default=0)
    a = ap.parse_args()
    if (a.freeze or a.freeze_perf) and not a.cpp_dir:
        sys.exit("--freeze and --freeze-perf record the C++ launcher: they need --cpp-dir")
    t = Tools(a)
    t.scratch.mkdir(parents=True, exist_ok=True)
    only = a.only.split(",") + (["perf"] if (a.time or a.freeze_perf) and "perf" not in a.only else [])
    rendered = True
    for name, fn in [("about", inst_about), ("selfcheck", inst_selfcheck), ("render", inst_render), ("flows", inst_flows),
                     ("score", inst_score), ("catalog", inst_catalog), ("perf", inst_perf)]:
        if name in only:
            r = fn(t, a)
            if name == "render":
                rendered = r
    if failures:
        print(f"\n{len(failures)} failure(s)")
        return 1
    if not rendered and only == ["render"]:
        return 77
    print("\nlauncher parity: every instrument passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())

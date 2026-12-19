#!/usr/bin/env python3
"""The launcher instruments (RUST_PLAN.md P8, P8_PLAN.md §4): the Rust launcher against the C++ launcher it
replaces and against the frozen references in tests/fixtures/launcher-reference.

    launcher_parity.py --build <dir> --rust-dir <dir> --scratch <dir> [--refs <dir>]
                       [--only about,selfcheck,render,flows,score,catalog,perf] [--freeze] [--anchor] [--no-cpp]
                       [--scales 1,1.25,1.5,1.75,2] [--time N]

  --build     the CMake output folder of the C++ side: VigilLauncherCpp.exe, VigilLauncherHarness.exe,
              VigilLauncherProbe.exe, VigilTestRuntime*.dll, Vigil.exe (the Rust launcher, copied there)
  --rust-dir  cargo's `launcher` profile folder: vigil-launcher-harness.exe
  --freeze    write the references from the C++ launcher (the P8 freeze; refused without the C++ side)
  --no-cpp    compare the Rust launcher with the frozen references only (after the C++ launcher is gone)
  --anchor    on a renderer render.json does not know, record its frame digests (every probe must match)

Instruments (each compares C++ with Rust byte for byte, tolerance 0, then with the references):
  about      the harnesses' "<version> <build>" and both executables' --version output
  selfcheck  --self-check on intact and damaged copies of both executables (resources rewritten with
             UpdateResourceW): exit codes and reports; references masked (version, build, hashes)
  render     every scene of tests/launcher/scenes.json at every scale: raw pixels and probes (buttons,
             wrapped lines); pixel digests are compared with the references only on the renderer they
             were frozen on (docs/VALIDATION.md §14), probes everywhere
  flows      every scenario of tests/launcher/flows.json: steps, outcome, files, log lines, shortcuts
  score      the game-window score of every line of tests/launcher/score_corpus.txt
  catalog    every user-visible string of the C++ launcher appears in the Rust launcher's sources
  perf       --time N frames of every scene, C++ and Rust: the Rust launcher's frame may cost at most
             10% more (P8_PLAN.md §4, V10)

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
CPP_SOURCES = [REPO / "src" / "platform" / n for n in ("launcher_core.cpp", "launcher_view.cpp", "launcher.cpp")]
RUST_SOURCES = sorted((REPO / "rust" / "crates" / "vigil-launcher" / "src").rglob("*.rs"))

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
        fail(f"{what}: no reference {p} (run with --freeze from the C++ launcher)")
        return
    ref = p.read_bytes().replace(b"\r\n", b"\n")
    if ref != data:
        a, b = ref.decode("utf-8", "replace").splitlines(), data.decode("utf-8", "replace").splitlines()
        first = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
        fail(f"{what}: differs from {name} at line {first + 1}: "
             f"ref {a[first] if first < len(a) else '<end>'!r} | now {b[first] if first < len(b) else '<end>'!r}")
    else:
        print(f"  {what}: equal to the reference {name}")


class Tools:
    def __init__(self, a: argparse.Namespace):
        b = Path(a.build).resolve()
        self.cpp = not a.no_cpp
        self.cpp_exe = b / "VigilLauncherCpp.exe"
        self.cpp_harness = b / "VigilLauncherHarness.exe"
        self.rust_exe = b / "Vigil.exe"
        self.rust_harness = Path(a.rust_dir).resolve() / "vigil-launcher-harness.exe"
        self.probe = b / "VigilLauncherProbe.exe"
        self.runtimes = {"runtime": b / "VigilTestRuntime.dll", "bare": b / "VigilTestRuntimeBare.dll",
                         "old": b / "VigilTestRuntimeOld.dll", "other-build": b / "VigilTestRuntimeOtherBuild.dll"}
        self.dll = b / "Vigil.dll"
        self.refs = Path(a.refs).resolve()
        self.scratch = Path(a.scratch).resolve()  # the flows write absolute <work> paths
        need = [self.rust_exe, self.rust_harness, self.probe, *self.runtimes.values()]
        if self.cpp:
            need += [self.cpp_exe, self.cpp_harness]
        missing = [str(p) for p in need if not p.exists()]
        if missing:
            sys.exit("missing: " + ", ".join(missing))

    def harnesses(self) -> list[tuple[str, list[str]]]:
        out = [("rust", [str(self.rust_harness)])]
        if self.cpp:
            out.insert(0, ("cpp", [str(self.cpp_harness)]))
        return out

    def about(self) -> tuple[str, str]:
        v = run([self.rust_harness, "--about"]).stdout.decode().split()
        return v[0], v[1]


# ── about ───────────────────────────────────────────────────────────────────────────────────

def inst_about(t: Tools, a) -> None:
    print("about")
    # The C++ harness prints in text mode (CRLF): the harnesses' line ends are not the launcher's output.
    outs = {name: run(cmd + ["--about"]).stdout.replace(b"\r\n", b"\n") for name, cmd in t.harnesses()}
    if len(set(outs.values())) != 1:
        fail(f"harness --about differs: {outs}")
    exes = [("rust", t.rust_exe)] + ([("cpp", t.cpp_exe)] if t.cpp else [])
    vers = {}
    for name, exe in exes:
        out = t.scratch / f"version-{name}.txt"
        r = run([exe, "--version", out])
        vers[name] = (r.returncode, out.read_bytes() if out.exists() else b"")
    if len(set(vers.values())) != 1:
        fail(f"--version differs: {vers}")
    v, bld = t.about()
    if vers["rust"] != (0, f"{v} {bld}\n".encode()):
        fail(f"Vigil.exe --version is {vers['rust']!r}, the build is {v} {bld}")
    print(f"  {v} {bld}: harnesses and executables agree")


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


def inst_selfcheck(t: Tools, a) -> None:
    print("selfcheck")
    dll = t.dll.read_bytes()
    blobs = {"vigil-dll": dll, "test-runtime": t.runtimes["runtime"].read_bytes(), "bare": t.runtimes["bare"].read_bytes(),
             "old": t.runtimes["old"].read_bytes(), "other-build": t.runtimes["other-build"].read_bytes(), "truncated": dll[:0x180], "header-only": dll[:0x400],
             "an-exe": t.probe.read_bytes()}
    cases: list[tuple[str, int, int, bytes | None]] = [("intact", 0, 0, b"")]
    cases.append(("no-runtime", RT_RCDATA, 301, None))
    for k in ("test-runtime", "bare", "old", "other-build", "truncated", "header-only", "an-exe"):
        cases.append((f"runtime-{k}", RT_RCDATA, 301, blobs[k]))
    cases.append(("no-version-resource", RT_VERSION, 1, None))
    v, bld = t.about()
    masks = [(sha(b), f"<sha:{k}>") for k, b in blobs.items()] + [(bld, "<build>"), (v, "<version>")]
    sizes = {len(b): k for k, b in blobs.items()}
    exes = [("rust", t.rust_exe)] + ([("cpp", t.cpp_exe)] if t.cpp else [])
    frozen = []
    for case, rtype, rid, data in cases:
        results = {}
        for name, exe in exes:
            d = t.scratch / "selfcheck" / name / case
            shutil.rmtree(d, ignore_errors=True)
            d.mkdir(parents=True)
            copy = d / "Vigil.exe"
            shutil.copyfile(exe, copy)
            if rtype:
                set_resource(copy, rtype, rid, data)
            report = d / "report.json"
            r = run([copy, "--self-check", report])
            results[name] = (r.returncode, report.read_bytes() if report.exists() else b"<no report>")
        if t.cpp and results["cpp"] != results["rust"]:
            fail(f"self-check {case}: C++ exit {results['cpp'][0]}, Rust exit {results['rust'][0]}; reports "
                 f"{'equal' if results['cpp'][1] == results['rust'][1] else 'differ'}")
        code, rep = results["cpp" if a.freeze else "rust"]
        text = rep.decode("utf-8", "replace")
        for s_, m in masks:
            text = text.replace(s_, m)
        text = re.sub(r'"runtimeSize": (\d+)', lambda m_: f'"runtimeSize": "<size:{sizes.get(int(m_.group(1)), m_.group(1))}>"', text)
        text = re.sub(r'"detail": "(\d+) bytes"', lambda m_: f'"detail": "<size:{sizes.get(int(m_.group(1)), m_.group(1))}> bytes"', text)
        expect_ok = case in ("intact", "runtime-test-runtime")
        if (code == 0) != expect_ok:
            fail(f"self-check {case}: exit {code}, expected {'0' if expect_ok else '1'}")
        frozen.append(f"== {case} exit {code}\n{text}\n")
        print(f"  {case}: exit {code}" + (" (C++ and Rust identical)" if t.cpp else ""))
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
    args = cmd + ["--render", str(SCENES), "--out", str(out), "--scales", scales, "--fonts-exe", str(t.rust_exe)]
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
    for name, cmd in t.harnesses():
        out = t.scratch / "render" / name
        code, renderer = render_with(cmd, out, t, a.scales)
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
    src = "cpp" if a.freeze else "rust"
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
            # probe matched (and, while it exists, the C++ launcher drew the same pixels) — VALIDATION §16.
            doc["renderers"][renderer] = entry
            save(doc)
            print(f"  anchored {renderer!r}: {len(entry['captures'])} captures")
        else:
            print(f"  pixel references are frozen on {known}, not this renderer: pixels compared C++ to Rust only"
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


def inst_perf(t: Tools, a) -> None:
    print("perf")
    if not t.cpp:
        print("  no C++ launcher: skipped")
        return
    best: dict[str, dict[str, float]] = {"cpp": {}, "rust": {}}
    for _ in range(3):
        for name, cmd in t.harnesses():
            out = t.scratch / "perf" / name
            code, _ = render_with(cmd, out, t, "1", a.time)
            if code == 77:
                print("  no OpenGL framebuffers here: perf skipped")
                return
            for line in (out / "timing.txt").read_text().splitlines():
                scene, us = line.rsplit(" ", 1)
                best[name][scene] = min(best[name].get(scene, 1e18), float(us))
            shutil.rmtree(out, ignore_errors=True)
    c, r = sum(best["cpp"].values()), sum(best["rust"].values())
    worst = max(best["rust"], key=lambda s: best["rust"][s] / max(best["cpp"][s], 1e-9))
    print(f"  mean frame: C++ {c / len(best['cpp']):.1f} us, Rust {r / len(best['rust']):.1f} us "
          f"(Rust/C++ {r / c:.3f}); worst scene {worst} {best['rust'][worst] / best['cpp'][worst]:.3f}")
    (t.scratch / "perf.json").write_text(json.dumps(best, indent=1))
    if r > c * 1.10:
        fail(f"perf: the Rust launcher's frames cost {r / c:.3f}x the C++ launcher's (budget 1.10)")


# ── flows ───────────────────────────────────────────────────────────────────────────────────

def make_link(t: Tools, lnk: Path, target: str, desc: str) -> None:
    lnk.parent.mkdir(parents=True, exist_ok=True)
    tool = t.cpp_harness if t.cpp else t.rust_harness
    r = run([tool, "--make-link", lnk, target, desc])
    if r.returncode != 0 or not lnk.exists():
        raise RuntimeError(f"could not make {lnk}")


def run_scenario(t: Tools, cmd: list[str], sc: dict, work: Path, v: str, bld: str) -> bytes:
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    dll = f"Vigil-{v}.dll"

    def fill(s: str) -> str:
        return s.replace("<work>", str(work)).replace("<dll>", dll).replace("<version>", v).replace("<build>", bld)

    for item in sc.get("seed", []):
        p = work / fill(item["path"])
        p.parent.mkdir(parents=True, exist_ok=True)
        data = t.runtimes[item["copy"]].read_bytes() if "copy" in item else item["text"].encode()
        p.write_bytes(data + item.get("append", "").encode())
    for link in sc.get("links", []):
        make_link(t, work / fill(link["path"]), fill(link["target"]), fill(link["description"]))
    probe = None
    pid = sc.get("pid", 0)
    try:
        if "probe" in sc:
            signal = work.parent / (work.name + ".pid")
            signal.unlink(missing_ok=True)
            probe = subprocess.Popen([str(t.probe), "--signal", str(signal), *[fill(x) for x in sc["probe"]]],
                                     stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            deadline = time.time() + 15
            while time.time() < deadline and not (signal.exists() and signal.read_text().strip()):
                if probe.poll() is not None:
                    raise RuntimeError(f"probe exited {probe.returncode}: {probe.stderr.read().decode(errors='replace')}")
                time.sleep(0.02)
            pid = int(signal.read_text().strip())
        embedded = "none" if sc["embedded"] == "none" else str(t.runtimes[sc["embedded"]])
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
    for k, p in t.runtimes.items():
        out = out.replace(sha(p.read_bytes()).encode(), f"<{k}>".encode())
        out = out.replace(sha(p.read_bytes() + b"trailing bytes").encode(), f"<{k}+trailing>".encode())
    return out


def inst_flows(t: Tools, a) -> None:
    print("flows")
    v, bld = t.about()
    scenarios = json.loads(FLOWS.read_text(encoding="utf-8"))["scenarios"]
    if a.flow:
        scenarios = [s for s in scenarios if s["name"] in a.flow.split(",")]
    frozen = []
    for sc in scenarios:
        outs = {}
        for name, cmd in t.harnesses():
            try:
                outs[name] = run_scenario(t, cmd, sc, t.scratch / "flows" / name / sc["name"], v, bld)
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
        frozen.append(f"== {sc['name']}\n".encode() + outs["cpp" if a.freeze else "rust"])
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
    for name, cmd in t.harnesses():
        out = t.scratch / f"score-{name}.txt"
        r = run(cmd + ["--score", str(CORPUS), "--out", str(out)])
        outs[name] = out.read_bytes() if r.returncode == 0 else b"<failed>"
    if t.cpp and outs["cpp"] != outs["rust"]:
        fail("score: C++ and Rust differ")
    print(f"  {len(outs['rust'].splitlines())} windows scored" + (" (C++ and Rust identical)" if t.cpp else ""))
    if a.freeze:
        write_ref(t.refs, "score.txt", outs["cpp"])
    else:
        check_ref(t.refs, "score.txt", outs["rust"], "score")


# ── catalog ─────────────────────────────────────────────────────────────────────────────────

CPP_ESC = {"n": "\n", "t": "\t", "\\": "\\", '"': '"', "'": "'", "0": "\0", "r": "\r"}


def cpp_literals(text: str) -> list[str]:
    """The string literals of a C++ source, adjacent literals joined, escapes decoded."""
    text = re.sub(r"^\s*#.*$", "", text, flags=re.M)  # preprocessor lines
    text = re.sub(r"//[^\n]*", "", text)
    out: list[str] = []
    cur: str | None = None
    prev_end = 0
    for m in re.finditer(r'(?<![A-Za-z0-9_])L?"((?:[^"\\\n]|\\.)*)"', text):
        val = re.sub(r"\\(.)", lambda e: CPP_ESC.get(e.group(1), e.group(1)), m.group(1))
        if cur is not None and text[prev_end:m.start()].strip() == "":
            cur += val
        else:
            if cur is not None:
                out.append(cur)
            cur = val
        prev_end = m.end()
    if cur is not None:
        out.append(cur)
    return out


def user_visible(s: str) -> bool:
    if "\\" in s or s.startswith(("Local", "--")) or s.endswith((".json", ".log", ".dll", ".lnk")):
        return False
    return (" " in s.strip() and any(c.isalpha() for c in s)) or (len(s) >= 4 and s[0].isupper() and s.isalpha())


def catalog_now() -> list[str]:
    seen: list[str] = []
    for p in CPP_SOURCES:
        for s in cpp_literals(p.read_text(encoding="utf-8")):
            if user_visible(s) and s not in seen:
                seen.append(s)
    return sorted(seen)


def rust_text() -> str:
    t = "\n".join(p.read_text(encoding="utf-8") for p in RUST_SOURCES)
    return re.sub(r"\\\n\s*", "", t)  # string continuation lines


def inst_catalog(t: Tools, a) -> None:
    print("catalog")
    ref = t.refs / "catalog.txt"
    if a.freeze or (t.cpp and not ref.exists()):
        entries = catalog_now()
        if a.freeze:
            write_ref(t.refs, "catalog.txt", ("".join(json.dumps(e, ensure_ascii=False) + "\n" for e in entries)).encode())
    else:
        entries = [json.loads(ln) for ln in ref.read_text(encoding="utf-8").splitlines() if ln.strip()]
        if t.cpp and catalog_now() != entries:
            fail("catalog: the C++ launcher's strings changed since the freeze")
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
    ap.add_argument("--freeze", action="store_true")
    ap.add_argument("--anchor", action="store_true", help="record the frame digests of a renderer render.json does not know")
    ap.add_argument("--no-cpp", action="store_true")
    ap.add_argument("--scales", default="1,1.25,1.5,1.75,2")
    ap.add_argument("--time", type=int, default=0)
    a = ap.parse_args()
    if a.freeze and a.no_cpp:
        sys.exit("--freeze records the C++ launcher: it cannot run with --no-cpp")
    t = Tools(a)
    t.scratch.mkdir(parents=True, exist_ok=True)
    only = a.only.split(",") + (["perf"] if a.time and "perf" not in a.only else [])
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

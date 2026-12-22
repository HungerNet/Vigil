#!/usr/bin/env python3
"""The Rust session generator against the C++ one (P9_COMPLETION_PLAN.md A1, X1).

`vigil-testgen` writes the sessions every parity instrument replays. Until the C++ tools are removed they
write the same sessions, and this script requires every byte to be equal:

  host       VigilShadow --plans: the trace, the corpus and N generated engine-host sessions
  corpus     VigilParity --export: the corpus' traces and 416 configurations x 7 scenarios
  generated  VigilParity --generate: N engine scenarios with their marks and history files
  marks      VigilParity --marks: M marks scripts and their initial files
  services   VigilServices --plans: N utility sessions and N/2 quiescent identity sessions, results
             included. The other N/2 identity sessions race their worker, so no two runs of either tool
             agree: their actions must be equal, in order, without the clock values.

  python tools/ci/testgen_parity.py --testgen rust/target/release/vigil-testgen.exe --cpp build/Release \\
      --work testgen-work [--count 1000] [--marks-count 300] [--mode host ...]

Exit 0 identical, 1 different, 2 a tool failed.
"""

import argparse
import concurrent.futures
import filecmp
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

SEED, MARKS_SEED, SERVICES_SEED = "20261127", "20261128", "20261130"
TRACE = "tests/traces/golden-arena.vtrace"
CHUNK = 1 << 20
ACTIONS = (b"id.observe ", b"id.request ", b"id.chat ", b"id.reset", b"id.take", b"id.stop")
CLOCK = re.compile(rb" (x[0-9a-f]{16}|-)$")


class ToolFailed(Exception):
    pass


def tool(cmd, **kw):
    r = subprocess.run([str(c) for c in cmd], stdin=subprocess.DEVNULL, capture_output=True, **kw)
    if r.returncode != 0:
        raise ToolFailed(f"{Path(str(cmd[0])).name} {cmd[1]}: exit {r.returncode:#x} {r.stderr[-300:]!r}")
    return r.stdout


def host(args, _part):
    """Both outputs are compared as they are written (about 800 MB for 1000 sessions)."""
    tail = ["--count", args.count, "--seed", SEED, "--trace", TRACE]
    cmds = [[args.cpp / "VigilShadow.exe", "--plans", *tail], [args.testgen, "host", *tail]]
    runs = [subprocess.Popen([str(c) for c in cmd], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) for cmd in cmds]
    at, line, sessions, different = 0, 1, 0, None
    while different is None:
        a, b = (p.stdout.read(CHUNK) for p in runs)
        if a != b:
            k = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            line += a[:k].count(b"\n")
            different = f"byte {at + k}, line {line}: C++ {a[max(0, k - 60):k + 60]!r}, Rust {b[max(0, k - 60):k + 60]!r}"
        elif not a:
            break
        at, line, sessions = at + len(a), line + a.count(b"\n"), sessions + a.count(b"\nframes ")
    for p in runs:
        p.stdout.close()
        if p.wait() != 0 and different is None:
            raise ToolFailed(f"host: exit {p.returncode:#x}")
    if different is None and sessions != int(args.count) + 8:
        different = f"{sessions} sessions instead of {int(args.count) + 8}"
    return different, f"{sessions} sessions, {at} bytes"


def folders(cpp, rust, skip):
    """The files of two folders, byte for byte; `skip` are the C++ tool's own results."""
    names = [{p.relative_to(d).as_posix() for p in d.rglob("*") if p.is_file()} for d in (cpp, rust)]
    names[0] = {n for n in names[0] if n.split("/")[0] not in skip}
    if names[0] != names[1]:
        return f"only one side has {sorted(names[0] ^ names[1])[:5]}", ""
    bad = sorted(n for n in names[0] if not filecmp.cmp(cpp / n, rust / n, shallow=False))
    size = sum((cpp / n).stat().st_size for n in names[0])
    return (f"{len(bad)} files differ: {bad[:5]}" if bad else None), f"{len(names[0])} files, {size} bytes"


def plan(mode, cpp_args, rust_args, skip=()):
    def run(args, _part):
        dirs = [args.work / f"{mode}-{side}" for side in ("cpp", "rust")]
        for d in dirs:
            shutil.rmtree(d, ignore_errors=True)
        with concurrent.futures.ThreadPoolExecutor() as ex:
            jobs = [ex.submit(tool, [args.cpp / "VigilParity.exe", *cpp_args(args, dirs[0])]),
                    ex.submit(tool, [args.testgen, mode, dirs[1], *rust_args(args)])]
            for j in jobs:
                j.result()
        different, what = folders(*dirs, skip)
        runs = (dirs[1] / "plan.jsonl").read_bytes().count(b"\n") - 1
        if different is None:
            for d in dirs:
                shutil.rmtree(d, ignore_errors=True)
        return different, f"{runs} runs, {what}"
    return run


def sessions_of(text):
    out, lines = {}, iter(text.split(b"\n"))
    for head in lines:
        if head:
            kind, i, n = head.split(b" ")
            out[kind.decode() + " " + i.decode()] = [next(lines) for _ in range(int(n))]
    return out


def services(args, part):
    tail = ["--count", args.count, "--seed", SERVICES_SEED, "--part", part, "--parts", args.parts]
    with concurrent.futures.ThreadPoolExecutor() as ex:
        cpp, rust = ex.map(tool, [[args.cpp / "VigilServices.exe", "--plans", *tail], [args.testgen, "services", *tail]])
    cpp, rust = sessions_of(cpp), sessions_of(rust)
    if list(cpp) != list(rust):
        return "not the same sessions", ""
    exact = 0
    for name, a in cpp.items():
        b = rust[name]
        if name[0] == "i" and int(name[2:]) % 2:
            a, b = ([CLOCK.sub(b"", x.split(b"\t")[0]) for x in s if x.startswith(ACTIONS)] for s in (a, b))
        else:
            exact += 1
        if a != b:
            k = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            return f"session {name}, line {k + 1}: C++ {a[k:k + 1]!r}, Rust {b[k:k + 1]!r}", ""
    return None, f"{exact} sessions identical, {len(cpp) - exact} free-running with the same actions"


MODES = {
    "host": host,
    "corpus": plan("corpus", lambda a, d: [a.work / "corpus.txt", "--export", d], lambda a: []),
    "generated": plan("generated", lambda a, d: ["--generate", d, "--count", a.count, "--seed", SEED],
                      lambda a: ["--count", a.count, "--seed", SEED], ("expected.txt", "work")),
    "marks": plan("marks", lambda a, d: ["--marks", d, "--count", a.marks_count, "--seed", MARKS_SEED],
                  lambda a: ["--count", a.marks_count, "--seed", MARKS_SEED]),
    "services": services,
}


def job(args, mode, part):
    t = time.time()
    try:
        different, what = MODES[mode](args, part)
    except ToolFailed as e:
        return 2, f"FAIL {mode}: {e}"
    if different:
        return 1, f"FAIL {mode}: {different}"
    name = f"{mode} {part + 1}/{args.parts}" if mode == "services" else mode
    return 0, f"ok {name}: {what} ({time.time() - t:.0f} s)"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("--testgen", "--cpp", "--work"):
        ap.add_argument(a, type=Path, required=True)
    ap.add_argument("--count", default="1000")
    ap.add_argument("--marks-count", default="300")
    ap.add_argument("--parts", type=int, default=4, help="services: how many parts run at once")
    ap.add_argument("--mode", action="append", choices=list(MODES))
    args = ap.parse_args()
    args.testgen, args.cpp = args.testgen.resolve(), args.cpp.resolve()
    args.work.mkdir(parents=True, exist_ok=True)
    jobs = [(m, p) for m in args.mode or MODES for p in range(args.parts if m == "services" else 1)]
    worst = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(jobs)) as ex:
        for f in concurrent.futures.as_completed([ex.submit(job, args, *j) for j in jobs]):
            rc, text = f.result()
            print(text, flush=True)
            worst = max(worst, rc)
    return worst


if __name__ == "__main__":
    sys.exit(main())

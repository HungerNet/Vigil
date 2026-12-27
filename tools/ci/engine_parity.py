#!/usr/bin/env python3
"""The engine judges as it was recorded to (docs/VALIDATION.md, "The engine's reference").

vigil-testgen writes the inputs, the same for the same seed, vigil-parity runs the engine on them, and the results must be
those in tests/fixtures/engine-reference, byte for byte:

  corpus     fixed scenes, as 1.8.9 with every parameter moved up and down on its own and settings changed while they run,
             and as a newer version: a digest of the engine's whole state for each run, the declaration and full default dumps
  generated  generated sessions for both: a digest, a summary, the files the engine writes (journal, history, log, marks,
             profiles; clock times masked) and digests of what it told after every frame
  marks      random action scripts over the user's marks: the state after every action

On a difference it names the first line and run, and writes the engine's full state of that run. After a change that was meant,
--record writes the references anew: look at what changed, and say why in the commit.

  python tools/ci/engine_parity.py --testgen rust/target/release/vigil-testgen.exe \
      --rust rust/target/release/vigil-parity.exe --reference tests/fixtures/engine-reference --work parity-work [--record]

Exit 0 identical, 1 different, 2 a tool failed.
"""

import argparse
import gzip
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

MODERN = "1.21.11"
# name of the reference, what vigil-testgen writes for it
PLANS = [
    ("corpus-1.8.9", ["corpus", "--game", "1.8.9"]),
    ("corpus-modern", ["corpus", "--game", MODERN]),
    ("generated-1.8.9", ["generated", "--game", "1.8.9", "--count", "1000", "--seed", "20261127"]),
    ("generated-modern", ["generated", "--game", MODERN, "--count", "400", "--seed", "20261227"]),
    ("marks", ["marks", "--count", "100", "--seed", "20261128"]),
]


def run(cmd):
    print("$ " + " ".join(str(c) for c in cmd), flush=True)
    r = subprocess.run([str(c) for c in cmd])
    if r.returncode != 0:
        print(f"command failed with exit code {r.returncode}")
        os._exit(2)  # (from a thread as well)


def read(path):
    with open(path, "rb") as f:
        return f.read().replace(b"\r\n", b"\n")


def reference(args, kind):
    path = os.path.join(args.reference, kind + ".txt.gz")
    if not os.path.exists(path):
        print(f"the reference {path} is missing")
        sys.exit(2)
    with gzip.open(path, "rb") as f:
        return f.read()


def first_difference(a, b):
    la, lb = a.split(b"\n"), b.split(b"\n")
    for i, (x, y) in enumerate(zip(la, lb)):
        if x != y:
            return i, x, y
    return min(len(la), len(lb)), b"<end>", b"<end>"


def explain(args, kind, plan_dir, expected, actual):
    """The first differing line of `actual` against `expected`, and the engine's full dump of that run."""
    line, x, y = first_difference(expected, actual)
    print(f"{kind}: the engine differs from the reference from line {line + 1}")
    print("  expected: " + x.decode("utf-8", "replace")[:300])
    print("  engine:   " + y.decode("utf-8", "replace")[:300])
    words = (x or y).decode("utf-8", "replace").split()
    target = None
    if len(words) >= 3 and words[0] == "variant":
        target = (words[1], words[2])
    elif len(words) >= 2 and words[0] in ("summary", "sinks", "shadow"):
        target = ("generated", words[1])
    elif len(words) >= 2 and words[0] == "marks":
        target = ("marks", words[1])
    if target:
        dump = os.path.join(args.work, f"{kind}-full.txt")
        subprocess.run([str(c) for c in [args.rust, plan_dir, os.path.join(args.work, f"{kind}-again.txt"),
                                         "--full", *target, dump]])
        if os.path.exists(dump):
            print(f"  full state of {' / '.join(target)}: {dump}")


def one(args, kind, what):
    """One plan: its inputs, the engine's results, and whether they are the recorded ones (0) or not (1)."""
    plan, out = os.path.join(args.work, kind), os.path.join(args.work, f"{kind}-out.txt")
    shutil.rmtree(plan, ignore_errors=True)
    run([args.testgen, what[0], plan, *what[1:]])
    run([args.rust, plan, out])
    now = read(out)
    if args.record:
        with open(os.path.join(args.reference, kind + ".txt.gz"), "wb") as f:
            f.write(gzip.compress(now, 9, mtime=0))
        print(f"{kind}: recorded")
        return 0
    recorded = reference(args, kind)
    if now != recorded:
        explain(args, kind, plan, recorded, now)
        return 1
    runs = sum(line.startswith((b"variant ", b"marks ")) for line in now.splitlines())
    print(f"{kind}: as recorded ({runs} runs)")
    return 0


def coverage(expected_path):
    """What the generated scenarios exercised, from the summary lines."""
    scen = 0
    counts = {k: 0 for k in ["evidence", "detections", "combat", "stalls", "filtered", "pruned", "suffixed", "exempt"]}
    multi_scene = 0
    indicators = None
    totals = None
    for line in read(expected_path).decode("utf-8", "replace").splitlines():
        if not line.startswith("summary "):
            continue
        scen += 1
        fields = dict(f.split("=", 1) for f in line.split()[2:] if "=" in f)
        for k in counts:
            if int(fields.get(k, "0")) > 0:
                counts[k] += 1
        if int(fields.get("scene", "0")) > 1:
            multi_scene += 1
        ind = [[int(n) for n in c.split(",")] if c else [] for c in fields["ind"].split(";")]
        if indicators is None:
            indicators = [[0] * len(c) for c in ind]
            totals = [[0] * len(c) for c in ind]
        for ci, c in enumerate(ind):
            for ii, n in enumerate(c):
                totals[ci][ii] += n
                if n > 0:
                    indicators[ci][ii] += 1
    print(f"coverage of {scen} generated scenarios (scenarios in which it happened):")
    for k, v in counts.items():
        print(f"  {k:<11} {v}")
    print(f"  >1 scene    {multi_scene}")
    fired = sum(1 for c in indicators or [] for n in c if n > 0)
    every = sum(len(c) for c in indicators or [])
    print(f"  indicators  {fired} of {every} fired; per check (scenarios / observations):")
    for ci, c in enumerate(indicators or []):
        print("    check %2d: %s" % (ci, "  ".join(f"{n}/{t}" for n, t in zip(c, totals[ci]))))
    sinks_coverage(expected_path)
    return fired, every


EMPTY_FNV = "14650fb0739d0383"   # the digest of no bytes


def sinks_coverage(expected_path, quiet=False):
    """What the generated scenarios' sinks held, from the "sinks" lines."""
    n, journal, lines, history, log, marks, profiles, prior, bad = 0, 0, 0, 0, 0, 0, 0, 0, 0
    for line in read(expected_path).decode("utf-8", "replace").splitlines():
        if not line.startswith("sinks "):
            continue
        n += 1
        f = dict(x.split("=", 1) for x in line.split()[2:] if "=" in x)
        j = f["journal"].split(":")
        if int(j[1]) > 0:
            journal += 1
            lines += int(j[1])
        if int(f["history"].split(":")[1]) > 0:
            history += 1
        if int(f["log"].split(":")[1]) > 0:
            log += 1
        if f["marks"] != EMPTY_FNV:
            marks += 1
        p = f["profiles"].split(":")
        profiles += int(p[1])
        bad += int(p[2])
        if int(f["prior"].split(":")[1]) > 0:
            prior += 1
    if n and not quiet:
        print(f"  sinks of {n} scenarios: journal {journal} ({lines} lines), log lines {log}, "
              f"marks files {marks}, with records that had a history {prior}, profiles captured {profiles} "
              f"({bad} failed their round trip)")
    return bad


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--testgen", required=True, help="vigil-testgen (the inputs)")
    p.add_argument("--rust", required=True, help="vigil-parity (the engine)")
    p.add_argument("--reference", required=True, help="tests/fixtures/engine-reference")
    p.add_argument("--work", required=True, help="working directory (traces are large)")
    p.add_argument("--record", action="store_true", help="write the references instead of comparing with them")
    args = p.parse_args()
    os.makedirs(args.work, exist_ok=True)
    with ThreadPoolExecutor(len(PLANS)) as pool:
        problems = sum(pool.map(lambda plan: one(args, *plan), PLANS))
    for kind, _ in PLANS:
        if kind.startswith("generated"):
            print(f"{kind}:")
            out = os.path.join(args.work, f"{kind}-out.txt")
            coverage(out)
            if sinks_coverage(out, quiet=True):
                problems += 1
                print(f"{kind}: a captured profile did not survive its own round trip")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

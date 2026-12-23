#!/usr/bin/env python3
"""Engine parity (RUST_PLAN P3A/P3B/P5, P3A_PLAN.md §2, P3B_PLAN.md §3.6, docs/VALIDATION.md §9).

vigil-testgen writes the inputs (byte for byte what the C++ generator wrote, P9_COMPLETION_PLAN.md A1),
vigil-parity runs the engine on them, and the results must be byte-identical to what the C++ engine
produced on the same inputs before it was removed (the frozen reference, tests/fixtures/engine-reference):

  corpus     the scenario corpus under every configuration (416 x 7 runs): the registry declaration
             and full default dumps included
  generated  N generated scenarios: one full-state digest, one summary line,
             one "sinks" line per scenario — the session journal, the history file after every
             flush, the "detections" log, the marks file, captured profiles and the records'
             history fields, with wall-clock values masked — and one "shadow" line:
             the shadow digests (vigil-detection digest.rs) after every
             frame, of every configuration and of every sweep slot at the end
  marks      M random action scripts over the whole marks state machine: the state after every action,
             the marks file included; a second run of the same plan must be identical

The engine behind the runtime's host is host_parity.py's.

The reference covers the default inputs (the corpus, 1000 generated scenarios of seed 20261127,
300 marks scripts of seed 20261128); other counts up to those, with the same seeds, compare with
the reference's first scenarios; other seeds only require two runs to be identical.

On a difference it names the first differing line and run, and writes the engine's full state of that run. It
also reports what the generated set exercised (indicators fired, filtered entities, stalls, pruning, binding,
collisions, sinks...).

  python tools/ci/engine_parity.py --testgen rust/target/release/vigil-testgen.exe \
      --rust rust/target/release/vigil-parity.exe --reference tests/fixtures/engine-reference \
      --work parity-work [--count 1000] [--seed S] [--marks-count 300] [--skip-corpus]

Exit 0 identical, 1 different, 2 a tool failed.
"""

import argparse
import gzip
import os
import shutil
import subprocess
import sys

REF_GENERATED = ("generated-1000-20261127.txt.gz", 1000, 20261127)
REF_MARKS = ("marks-300-20261128.txt.gz", 300, 20261128)


def run(cmd):
    print("$ " + " ".join(str(c) for c in cmd), flush=True)
    r = subprocess.run([str(c) for c in cmd])
    if r.returncode != 0:
        print(f"command failed with exit code {r.returncode}")
        sys.exit(2)


def read(path):
    with open(path, "rb") as f:
        return f.read().replace(b"\r\n", b"\n")


def reference(args, name):
    path = os.path.join(args.reference, name)
    if not os.path.exists(path):
        print(f"the reference {path} is missing")
        sys.exit(2)
    with gzip.open(path, "rb") as f:
        return f.read().replace(b"\r\n", b"\n")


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


def engine(args, kind, plan, ref):
    """Runs the engine on the plan. The results must be the reference's; without one, a second run's. Returns the
    results' path and the problem count."""
    out = os.path.join(args.work, f"{kind}-rust.txt")
    run([args.rust, plan, out])
    if ref is not None:
        if read(out) == ref:
            return out, 0
        explain(args, kind, plan, ref, read(out))
        return out, 1
    again = os.path.join(args.work, f"{kind}-rust-again.txt")
    run([args.rust, plan, again])
    if read(out) == read(again):
        return out, 0
    print(f"{kind}: NOT DETERMINISTIC - two runs of the same plan differ")
    return out, 1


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
    """What the generated scenarios' sinks held (P3B), from the "sinks" lines."""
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


def prefix(ref, count, per):
    """The reference's header and its first `count` runs of `per` lines each."""
    lines = ref.split(b"\n")
    return b"\n".join(lines[: 1 + per * count]) + b"\n"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--testgen", required=True, help="vigil-testgen executable (the inputs)")
    p.add_argument("--rust", required=True, help="vigil-parity executable")
    p.add_argument("--reference", required=True, help="tests/fixtures/engine-reference (the C++ engine's outputs)")
    p.add_argument("--work", required=True, help="working directory (traces are large)")
    p.add_argument("--count", type=int, default=1000, help="generated scenarios (RUST_PLAN P3: at least 1000); 0 skips them")
    p.add_argument("--seed", type=int, default=20261127)
    p.add_argument("--marks-count", type=int, default=300, help="marks action scripts (P3B); 0 skips them")
    p.add_argument("--marks-seed", type=int, default=20261128)
    p.add_argument("--skip-corpus", action="store_true")
    args = p.parse_args()
    os.makedirs(args.work, exist_ok=True)
    problems = 0

    if not args.skip_corpus:
        plan = os.path.join(args.work, "corpus")
        shutil.rmtree(plan, ignore_errors=True)
        run([args.testgen, "corpus", plan])
        out, n = engine(args, "corpus", plan, reference(args, "corpus.txt.gz"))
        problems += n
        if not n:
            runs = sum(1 for l in read(out).splitlines() if l.startswith(b"variant "))
            print(f"corpus: IDENTICAL to the C++ engine's reference ({runs} full-state digests, registry declaration "
                  "and default dumps)")

    if args.count > 0:
        plan, again = (os.path.join(args.work, d) for d in ("generated", "generated-again"))
        for d in (plan, again):
            shutil.rmtree(d, ignore_errors=True)
            run([args.testgen, "generated", d, "--count", args.count, "--seed", args.seed])
        # The generated set must be a function of its seed.
        if read(os.path.join(plan, "plan.jsonl")) != read(os.path.join(again, "plan.jsonl")):
            problems += 1
            print("generated: NOT DETERMINISTIC - two generations of the same seed differ")
        shutil.rmtree(again, ignore_errors=True)
        name, ref_count, ref_seed = REF_GENERATED
        known = args.seed == ref_seed and args.count <= ref_count
        out, n = engine(args, "generated", plan, prefix(reference(args, name), args.count, 4) if known else None)
        problems += n
        if not n:
            shadow = [l for l in read(out).splitlines() if l.startswith(b"shadow ")]
            frames = sum(int(f.split(b"=")[1]) for l in shadow for f in l.split() if f.startswith(b"frames="))
            print(f"generated: IDENTICAL{' to the C++ engine' + chr(39) + 's reference' if known else ' (two runs)'} "
                  f"({args.count} scenarios, seed {args.seed}; full state, summaries, sinks and shadow digests of {frames} frames)")
            if len(shadow) != args.count:
                problems += 1
                print(f"generated: {len(shadow)} shadow lines for {args.count} scenarios")
        coverage(out)
        if sinks_coverage(out, quiet=True):
            problems += 1
            print("generated: a captured profile did not survive its own round trip")

    if args.marks_count > 0:
        plan = os.path.join(args.work, "marks")
        shutil.rmtree(plan, ignore_errors=True)
        run([args.testgen, "marks", plan, "--count", args.marks_count, "--seed", args.marks_seed])
        name, ref_count, ref_seed = REF_MARKS
        known = args.marks_seed == ref_seed and args.marks_count <= ref_count
        # The state after every action is a function of the plan (times are injected per action).
        out, n = engine(args, "marks", plan, prefix(reference(args, name), args.marks_count, 1) if known else None)
        problems += n
        if not n:
            scripts = [l for l in read(out).splitlines() if l.startswith(b"marks ")]
            ro = sum(1 for l in scripts if b" ro=1" in l)
            if len(scripts) != args.marks_count:
                problems += 1
                print(f"marks: {len(scripts)} script results for {args.marks_count} scripts")
            print(f"marks: IDENTICAL{' to the C++ store' + chr(39) + 's frozen results' if known else ' (two runs)'} "
                  f"({len(scripts)} scripts, seed {args.marks_seed}; the state after every action, {ro} read-only)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

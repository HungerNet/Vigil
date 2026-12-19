#!/usr/bin/env python3
"""Engine parity (RUST_PLAN P3A/P3B/P5, P3A_PLAN.md §2, P3B_PLAN.md §3.6, docs/VALIDATION.md §9).

Runs the engine twice on the same inputs — VigilParity (the Rust engine as Vigil.dll runs it,
behind the engine host, its state read through the C ABI: since the P7D completion no C++ copy of it
exists) and vigil-parity (the Rust engine on its own) — and requires both results to be byte-identical
to each other and to what the C++ engine produced on the same inputs before it was removed (the
frozen reference, tests/fixtures/engine-reference):

  corpus     the scenario corpus under every configuration VigilParity knows (416 x 7 runs):
             the whole VigilParity output, registry declaration and full default dumps included
  generated  N generated scenarios (tests/generator.h): one full-state digest, one summary line,
             one "sinks" line per scenario — the session journal, the history file after every
             flush, the "detections" log, the marks file, captured profiles and the records'
             history fields, with wall-clock values masked on both sides — and one "shadow" line:
             the shadow digests (vigil-detection digest.rs, read through the C ABI) after every
             frame, of every configuration and of every sweep slot at the end
  marks      M random action scripts over the whole marks state machine: VigilParity writes the
             plan, the Rust engine runs it (vigil-parity), and the state after every action, the
             marks file included, must equal the C++ store's frozen results (the store was removed
             at the P7D completion); a second run of the same plan must be identical

The reference covers the default inputs (the corpus, 1000 generated scenarios of seed 20261127,
300 marks scripts of seed 20261128); other counts up to those, with the same seeds, compare with
the reference's first scenarios; other seeds compare the two runs with each other only (the marks
scripts: two runs of the Rust engine).

On a difference it names the first differing line and run, and writes the full state of that run
from both tools, so the first differing line is visible. It also reports what the generated set
exercised (indicators fired, filtered entities, stalls, pruning, binding, collisions, sinks...).

  python tools/ci/engine_parity.py --cpp build/Release/VigilParity.exe \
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


def explain(args, kind, plan_dir, expected, actual, who, base_cmd):
    """The first differing line of `actual` (who produced it) against `expected`, and the full
    dumps of that run from both tools."""
    line, x, y = first_difference(expected, actual)
    print(f"{kind}: {who} differs from line {line + 1}")
    print("  expected: " + x.decode("utf-8", "replace")[:300])
    print(f"  {who}: " + y.decode("utf-8", "replace")[:300])
    words = (x or y).decode("utf-8", "replace").split()
    target = None
    if len(words) >= 3 and words[0] == "variant":
        target = (words[1], words[2], "")
    elif len(words) >= 2 and words[0] in ("summary", "sinks", "shadow"):
        target = ("generated", words[1], ".sinks.txt" if words[0] == "sinks" else "")
    elif len(words) >= 2 and words[0] == "marks":
        target = ("marks", words[1], "")
    if target:
        variant, scenario, suffix = target
        host_dump = os.path.join(args.work, f"{kind}-host-full.txt")
        rust_dump = os.path.join(args.work, f"{kind}-rust-full.txt")
        subprocess.run([str(c) for c in base_cmd + ["--full", variant, scenario, host_dump]])
        subprocess.run([str(c) for c in [args.rust, plan_dir, os.path.join(args.work, f"{kind}-rust-again.txt"),
                                         "--full", variant, scenario, rust_dump]])
        if os.path.exists(host_dump + suffix) and os.path.exists(rust_dump + suffix):
            l2, x2, y2 = first_difference(read(host_dump + suffix), read(rust_dump + suffix))
            print(f"  full {'sinks of' if suffix else 'state of'} {variant} / {scenario}, host vs Rust, first difference at line {l2 + 1}:")
            print("    host: " + x2.decode("utf-8", "replace")[:300])
            print("    Rust: " + y2.decode("utf-8", "replace")[:300])
            print(f"  full dumps: {host_dump}{suffix} {rust_dump}{suffix}")


def compare3(args, kind, plan, host_out, rust_out, ref, base_cmd):
    """Host = reference and Rust = reference (hence host = Rust). Returns the problem count."""
    problems = 0
    host, rust = read(host_out), read(rust_out)
    if ref is not None and host != ref:
        problems += 1
        explain(args, kind, plan, ref, host, "the engine host", base_cmd)
    if ref is not None and rust != ref:
        problems += 1
        explain(args, kind, plan, ref, rust, "the Rust engine", base_cmd)
    if host != rust:
        if ref is None or not problems:
            problems += 1
            explain(args, kind, plan, host, rust, "the Rust engine (vs the host)", base_cmd)
    return problems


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
    p.add_argument("--cpp", required=True, help="VigilParity executable (the engine through the engine host)")
    p.add_argument("--rust", required=True, help="vigil-parity executable")
    p.add_argument("--reference", required=True, help="tests/fixtures/engine-reference (the C++ engine's outputs)")
    p.add_argument("--work", required=True, help="working directory (traces are large)")
    p.add_argument("--count", type=int, default=1000, help="generated scenarios (RUST_PLAN P3: at least 1000)")
    p.add_argument("--seed", type=int, default=20261127)
    p.add_argument("--marks-count", type=int, default=300, help="marks action scripts (P3B); 0 skips them")
    p.add_argument("--marks-seed", type=int, default=20261128)
    p.add_argument("--skip-corpus", action="store_true")
    args = p.parse_args()
    os.makedirs(args.work, exist_ok=True)
    problems = 0

    if not args.skip_corpus:
        plan = os.path.join(args.work, "corpus")
        host_out = os.path.join(args.work, "corpus-host.txt")
        rust_out = os.path.join(args.work, "corpus-rust.txt")
        base = [args.cpp, host_out, "--export", plan]
        run(base)
        run([args.rust, plan, rust_out])
        n = compare3(args, "corpus", plan, host_out, rust_out, reference(args, "corpus.txt.gz"), base)
        problems += n
        if not n:
            runs = sum(1 for l in read(host_out).splitlines() if l.startswith(b"variant "))
            print(f"corpus: IDENTICAL to the C++ engine's reference, through the engine host and natively "
                  f"({runs} full-state digests, registry declaration and default dumps)")

    plan = os.path.join(args.work, "generated")
    base = [args.cpp, "--generate", plan, "--count", str(args.count), "--seed", str(args.seed)]
    run(base)
    expected = os.path.join(plan, "expected.txt")
    # The generated set must be a function of its seed (a generator reading undefined memory would
    # hand the engines different worlds on different runs).
    again = os.path.join(args.work, "generated-again")
    run([args.cpp, "--generate", again, "--count", str(args.count), "--seed", str(args.seed)])
    if read(expected) != read(os.path.join(again, "expected.txt")) or read(os.path.join(plan, "plan.jsonl")) != read(os.path.join(again, "plan.jsonl")):
        problems += 1
        print("generated: NOT DETERMINISTIC - two generations of the same seed differ")
    else:
        print("generated: deterministic (two generations of the same seed are identical, plan and results)")
    shutil.rmtree(again, ignore_errors=True)
    rust_out = os.path.join(args.work, "generated-rust.txt")
    run([args.rust, plan, rust_out])
    name, ref_count, ref_seed = REF_GENERATED
    ref = None
    if args.seed == ref_seed and args.count <= ref_count:
        ref = prefix(reference(args, name), args.count, 4)
    else:
        print(f"generated: no C++ reference for {args.count} scenarios of seed {args.seed}: the host and the Rust engine compared only")
    n = compare3(args, "generated", plan, expected, rust_out, ref, base)
    problems += n
    if not n:
        shadow = [l for l in read(expected).splitlines() if l.startswith(b"shadow ")]
        frames = sum(int(f.split(b"=")[1]) for l in shadow for f in l.split() if f.startswith(b"frames="))
        print(f"generated: IDENTICAL{' to the C++ engine' + chr(39) + 's reference' if ref is not None else ''}, through the engine host "
              f"and natively ({args.count} scenarios, seed {args.seed}; full state, summaries, sinks and shadow digests of {frames} frames)")
        if len(shadow) != args.count:
            problems += 1
            print(f"generated: {len(shadow)} shadow lines for {args.count} scenarios")
    coverage(expected)
    if sinks_coverage(expected, quiet=True):
        problems += 1
        print("generated: a captured profile did not survive its own round trip")

    if args.marks_count > 0:
        plan = os.path.join(args.work, "marks")
        shutil.rmtree(plan, ignore_errors=True)
        base = [args.cpp, "--marks", plan, "--count", str(args.marks_count), "--seed", str(args.marks_seed)]
        run(base)
        rust_out = os.path.join(args.work, "marks-rust.txt")
        run([args.rust, plan, rust_out])
        # The C++ store was removed at the P7D completion: the Rust engine's results against the store's
        # frozen ones, and against a second run of the same plan (the state after every action is a
        # function of the plan; times are injected per action).
        again = os.path.join(args.work, "marks-rust-again.txt")
        run([args.rust, plan, again])
        name, ref_count, ref_seed = REF_MARKS
        ref = prefix(reference(args, name), args.marks_count, 1) if args.marks_seed == ref_seed and args.marks_count <= ref_count else None
        n = 0
        rust = read(rust_out)
        if ref is not None and rust != ref:
            n += 1
            explain(args, "marks", plan, ref, rust, "the Rust engine", base)
        if rust != read(again):
            n += 1
            print("marks: NOT DETERMINISTIC - two runs of the same plan differ")
        problems += n
        if not n:
            scripts = [l for l in rust.splitlines() if l.startswith(b"marks ")]
            ro = sum(1 for l in scripts if b" ro=1" in l)
            if len(scripts) != args.marks_count:
                problems += 1
                print(f"marks: {len(scripts)} script results for {args.marks_count} scripts")
            print(f"marks: IDENTICAL{' to the C++ store' + chr(39) + 's frozen results' if ref is not None else ' (two runs)'}, the Rust engine "
                  f"({len(scripts)} scripts, seed {args.marks_seed}; the state after every action, {ro} read-only)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

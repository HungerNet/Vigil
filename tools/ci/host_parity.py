#!/usr/bin/env python3
"""The Rust runtime's engine host and decisions against the frozen references (P9_PLAN.md §4.5, V10, V11).

  host_parity.py --shadow <VigilShadow.exe> --harness <vigil-runtime-harness.exe>
                 --reference tests/fixtures/engine-reference --trace tests/traces/golden-arena.vtrace
                 --work <dir> [--count 1000] [--seed 20261127]

`VigilShadow --plans` writes every session `VigilShadow --primary` and `--runtime` run (the trace, the
corpus and the generated sessions with their host events, marks, history and settings; the C++
generator stays their one source) and pipes them into `vigil-runtime-harness host`, then `runtime`:
every session's line must equal host-sessions.txt's (what the engine concluded after every frame, at
the end and in its files) and runtime-outputs.txt's (the runtime's chat alerts, briefings, highlight
styles and triggers, /vigil lookups on the engine's answers).
"""
import argparse
import subprocess
import sys
from pathlib import Path


DLL_INIT_FAILED = 0xC0000142  # a process could not start (desktop resources): retried


def run(args, mode, reference):
    for _ in range(3):
        rc, plans_rc, out = run_once(args, mode, reference)
        if DLL_INIT_FAILED not in (rc & 0xFFFFFFFF, plans_rc & 0xFFFFFFFF):
            break
    sys.stdout.write(out)
    if rc:
        return 1  # the harness stops reading after its fifth differing session: the plans' pipe then breaks
    if plans_rc != 0:
        print(f"FAIL {mode}: VigilShadow --plans exited {plans_rc:#x}")
        return 1
    return 0


def run_once(args, mode, reference):
    plans = subprocess.Popen([str(args.shadow), "--plans", "--count", str(args.count), "--seed", str(args.seed),
                              "--trace", str(args.trace)], stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
    harness = subprocess.run([str(args.harness), mode, "-", "--expect", str(reference), "--work",
                              str(args.work / mode)], stdin=plans.stdout, capture_output=True, text=True,
                             encoding="utf-8", errors="replace")
    plans.stdout.close()
    plans.wait()
    return harness.returncode, plans.returncode, harness.stdout + harness.stderr


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("--shadow", "--harness", "--reference", "--trace", "--work"):
        ap.add_argument(a, type=Path, required=True)
    ap.add_argument("--count", type=int, default=1000)
    ap.add_argument("--seed", type=int, default=20261127)
    ap.add_argument("--mode", action="append", choices=["host", "runtime"])
    args = ap.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    modes = args.mode or ["host", "runtime"]
    failed = sum(run(args, m, args.reference / ("host-sessions.txt" if m == "host" else "runtime-outputs.txt"))
                 for m in modes)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

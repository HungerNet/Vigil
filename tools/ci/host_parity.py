#!/usr/bin/env python3
"""The Rust runtime's engine host, decisions and services against the frozen references (P9_PLAN.md §4.5,
V10, V11).

  host_parity.py --shadow <VigilShadow.exe> --harness <vigil-runtime-harness.exe>
                 --reference tests/fixtures/engine-reference --trace tests/traces/golden-arena.vtrace
                 --work <dir> [--count 1000]
  host_parity.py --mode services --services <VigilServices.exe> --harness <vigil-runtime-harness.exe>
                 --reference tests/fixtures/services-reference --work <dir> [--count 1000]

`VigilShadow --plans` writes every session `VigilShadow --primary` and `--runtime` run (the trace, the
corpus and the generated sessions with their host events, marks, history and settings; the C++
generator stays their one source) and pipes them into `vigil-runtime-harness host`, then `runtime`:
every session's line must equal host-sessions.txt's (what the engine concluded after every frame, at
the end and in its files) and runtime-outputs.txt's (the runtime's chat alerts, briefings, highlight
styles and triggers, /vigil lookups on the engine's answers).

`services`: `VigilServices --plans` runs its generated sessions as Vigil.dll's C++ side does and pipes every
event and result into `vigil-runtime-harness services`, which makes the same calls through the Rust
runtime's utility clients and services driver: the same events, results and answers, and the lines of
sessions-1000-20261130.txt (the C++ services' frozen results). The sessions are independent and mostly wait
for their worker, so --parts of them run at once; every frozen line must be met.
"""
import argparse
import concurrent.futures
import re
import subprocess
import sys
from pathlib import Path


DLL_INIT_FAILED = 0xC0000142  # a process could not start (desktop resources): retried
REFERENCES = {"host": "host-sessions.txt", "runtime": "runtime-outputs.txt", "services": "sessions-1000-20261130.txt"}


def run(args, mode, part=0):
    for _ in range(3):
        rc, plans_rc, out = run_once(args, mode, part)
        if DLL_INIT_FAILED not in (rc & 0xFFFFFFFF, plans_rc & 0xFFFFFFFF):
            break
    return rc, plans_rc, out


def verdict(mode, rc, plans_rc, out):
    sys.stdout.write(out)
    if rc:
        return 1  # the harness stops reading after its fifth differing session: the plans' pipe then breaks
    if plans_rc != 0:
        print(f"FAIL {mode}: the plans exited {plans_rc:#x}")
        return 1
    return 0


def run_once(args, mode, part):
    source, extra = [args.shadow, "--seed", "20261127", "--trace", args.trace], ["--work", args.work / mode]
    if mode == "services":
        source, extra = [args.services, "--seed", "20261130", "--part", part, "--parts", args.parts], []
    plans = subprocess.Popen([str(a) for a in [*source, "--plans", "--count", args.count]], stdout=subprocess.PIPE,
                             stdin=subprocess.DEVNULL)
    harness = subprocess.run([str(a) for a in [args.harness, mode, "-", "--expect", args.reference / REFERENCES[mode],
                                               *extra]], stdin=plans.stdout, capture_output=True, text=True,
                             encoding="utf-8", errors="replace")
    plans.stdout.close()
    plans.wait()
    return harness.returncode, plans.returncode, harness.stdout + harness.stderr


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("--harness", "--reference", "--work"):
        ap.add_argument(a, type=Path, required=True)
    for a in ("--shadow", "--trace", "--services"):
        ap.add_argument(a, type=Path)
    ap.add_argument("--count", type=int, default=1000)
    ap.add_argument("--parts", type=int, default=8, help="services: how many parts run at once")
    ap.add_argument("--mode", action="append", choices=list(REFERENCES))
    args = ap.parse_args()
    modes = args.mode or ["host", "runtime"]
    if (args.services is None and "services" in modes) or (None in (args.shadow, args.trace) and set(modes) - {"services"}):
        ap.error("host and runtime need --shadow and --trace; services needs --services")
    args.work.mkdir(parents=True, exist_ok=True)
    jobs = [(m, part) for m in modes for part in range(args.parts if m == "services" else 1)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(jobs)) as ex:
        results = list(ex.map(lambda j: run(args, *j), jobs))
    failed = sum(verdict(m, *r) for (m, _), r in zip(jobs, results))
    if "services" in modes and args.count == 1000:
        frozen = sum(1 for line in open(args.reference / REFERENCES["services"], encoding="utf-8") if line[:2] in ("u ", "i "))
        met = sum(int(n) for (m, _), r in zip(jobs, results) if m == "services"
                  for n in re.findall(r"frozen reference: (\d+) sessions identical", r[2]))
        print(f"{'ok' if met == frozen else 'FAIL'}: services: {met} of the {frozen} frozen sessions met and identical")
        failed += met != frozen
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

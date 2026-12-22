#!/usr/bin/env python3
"""The runtime's frozen fixtures (P9_PLAN.md §4.5): V10's text helpers, V12's registry scripts and log lines.

  runtime_fixtures.py --recorder <runtime_text.exe> --harness <vigil-runtime-harness.exe>
                      --fixtures tests/fixtures/runtime --work <dir>

The C++ recorder (tests/runtime/runtime_text.cpp, built from Vigil.dll's own sources) must still write
the frozen files byte for byte (text.txt, config-scripts.txt, log.txt), and the Rust runtime must give every
output in them: `vigil-runtime-harness text` recomputes each helper's output from the file's inputs,
`config-scripts` runs the same registry scripts and compares every config.json, `log` repeats the writes and
compares every line.
"""
import argparse
import shutil
import subprocess
import sys
from pathlib import Path

DLL_INIT_FAILED = 0xC0000142  # a process could not start (desktop resources): retried


def run(cmd):
    for _ in range(3):
        p = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                           encoding="utf-8", errors="replace", timeout=600)
        if p.returncode & 0xFFFFFFFF != DLL_INIT_FAILED:
            break
    return p.returncode, p.stdout + p.stderr


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("--recorder", "--harness", "--fixtures", "--work"):
        ap.add_argument(a, type=Path, required=True)
    args = ap.parse_args()
    if args.work.exists():
        shutil.rmtree(args.work)
    args.work.mkdir(parents=True)
    failed = 0
    rc, out = run([args.recorder, args.work / "text.txt", args.work / "config-scripts.txt", args.work / "registry"])
    if rc != 0:
        print(f"FAIL the C++ recorder exited {rc:#x}: {out.strip()[:400]}")
        return 1
    rc, out = run([args.recorder, "--log", args.work / "log.txt", args.work / "log"])
    if rc != 0:
        print(f"FAIL the C++ log recorder exited {rc:#x}: {out.strip()[:400]}")
        return 1
    for name in ("text.txt", "config-scripts.txt", "log.txt"):
        if (args.work / name).read_bytes() != (args.fixtures / name).read_bytes():
            print(f"FAIL {name}: the C++ runtime no longer writes the frozen fixture (an intended change: review "
                  f"and copy {args.work / name})")
            failed += 1
        else:
            print(f"ok   {name}: the C++ runtime writes the frozen fixture")
    for cmd in (["text", args.fixtures / "text.txt"],
                ["config-scripts", args.fixtures / "config-scripts.txt", "--work", args.work / "rust-registry"],
                ["log", args.fixtures / "log.txt", "--work", args.work / "rust-log"]):
        rc, out = run([args.harness, *cmd])
        sys.stdout.write(out)
        failed += 1 if rc else 0
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

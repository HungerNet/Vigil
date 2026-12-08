#!/usr/bin/env python3
"""The interface switch (RUST_PLAN P7C, P7C_PLAN.md V5, V9): which interface draws, and what happens
when the Rust interface fails.

Through the driver, as Vigil.dll runs it (`VigilPreview --ui rust|cpp`):

  default        the Rust UI draws ("interface: Rust")
  fallback       diagnostics.cppUi: the C++ UI draws ("C++ · fallback")
  take-over      a panic injected in the Rust UI's frame, input or command: the C++ UI draws the next
                 frame and for the rest of the run, the open menu stays open, the log says why, and the
                 GL state after the failed frame equals the state before it (matrix and attribute stack
                 depths, bound texture, program and framebuffer, viewport, blend, scissor, depth)
  marks failure  a panic while the Rust UI's marks edits are applied: the engine is restarted by the
                 host (its edit is lost with it), the Rust UI keeps drawing, the GL state is unchanged
  B1             a Rust engine restart: both interfaces take the fresh engine's alerts (the alert count
                 grows after the restart), and draw the same HUD (compare mode, 0 differing pixels)

  python tools/ci/ui_switch.py --preview build/VigilPreview.exe --work ui-switch

Exit 0 all hold, 1 one does not, 77 no OpenGL framebuffer objects (CTest skips).
"""

import argparse
import os
import re
import shutil
import subprocess
import sys


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace").replace("\r", "")


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    failures = []

    def preview(name, extra):
        d = os.path.join(args.work, name)
        os.makedirs(d)
        rc, out = run([args.preview, "--fixed-clock", "--require-fbo", "--data", os.path.join(d, "data"), "--shot", os.path.join(d, "shot.png")] + extra)
        with open(os.path.join(d, "out.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(out)
        if rc == 77:
            print("ui switch: skipped - no framebuffer objects")
            sys.exit(77)
        log = read(os.path.join(d, "data", "runtime.log")) + read(os.path.join(d, "data", "vigil.log"))
        return rc, out, log, os.path.join(d, "data")

    def check(name, cond, what):
        print(f"ui switch: {name}: {'ok' if cond else 'FAILED'} - {what}")
        if not cond:
            failures.append(name)

    rc, out, log, _ = preview("default", ["--ui", "rust", "--page", "overview", "--frames", "20"])
    check("default", rc == 0 and "interface: Rust\n" in out and "interface: the Rust UI draws" in log, "the Rust UI draws")
    rc, out, log, _ = preview("fallback", ["--ui", "cpp", "--page", "overview", "--frames", "20"])
    check("fallback", rc == 0 and "interface: C++ · fallback" in out, "diagnostics.cppUi: the C++ UI draws")

    places = {1: "frame", 2: "input", 3: "command", 4: "marks"}
    # The log names the failure the take-over answered: the panic of that very call, not a later
    # call refused because the handle was poisoned.
    cause = {1: "self-test panic inside a frame", 2: "self-test panic in input", 3: "self-test panic in a command"}
    for place, what in places.items():
        rc, out, log, data = preview(f"fail-{what}", ["--ui", "rust", "--page", "players", "--player", "Morrow", "--frames", "60",
                                                      "--fail-at", f"30:{place}", "--trace", "state"])
        gl = "glstate equal yes" in out
        state = re.search(r"^open (\d) ", out, re.M)
        if place < 4:
            check(f"take-over in the {what}", rc == 0 and gl and "interface: C++ · took over from Rust" in out
                  and state is not None and state.group(1) == "1"
                  and "the C++ UI takes over for this game start" in log and cause[place] in log
                  and (place != 2 or re.search(r"^open 1 page 2 ", out, re.M) is not None),
                  "the C++ UI draws from that call on, the menu stays open, the GL state is unchanged, the log says why"
                  + (" and the failing input (Ctrl+3) reached the C++ UI" if place == 2 else ""))
        else:
            marks = read(os.path.join(data, "marks.json"))
            kept = re.search(r'"name": "Morrow",\s+"uuid": "[^"]+",\s+"watch": true', marks) is not None
            check("marks failure", rc == 0 and gl and "interface: Rust\n" in out and "a fresh Rust engine takes over" in log and kept,
                  "the engine restarts (the edit lost with it), the Rust UI keeps drawing, the GL state is unchanged")

    script = os.path.join(args.work, "b1.script")
    with open(script, "w", encoding="utf-8", newline="\n") as f:
        f.write("28 trace state\n1490 trace state\n")
    for mode in ("compare", "cpp", "rust"):
        rc, out, log, _ = preview(f"b1-{mode}", ["--ui", mode, "--hud", "--frames", "1500", "--restart-at", "30", "--script", script])
        counts = {}
        for side, n in re.findall(r"^trace (\w+) state\n.* alerts (\d+)$", out, re.M):
            counts.setdefault(side, []).append(int(n))
        grew = bool(counts) and all(len(v) == 2 and v[1] > v[0] for v in counts.values())
        same = mode != "compare" or "compare: 0 differing pixels" in out
        check(f"B1 {mode}", rc == 0 and "a fresh Rust engine takes over" in log and grew and same,
              f"after an engine restart the fresh engine's alerts are taken ({counts})")

    print(f"ui switch: {len(failures)} of the checks failed" if failures else "ui switch: every check holds")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

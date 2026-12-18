#!/usr/bin/env python3
"""The interface's failure handling (RUST_PLAN P7C-1, P7C_COMPLETION_PLAN.md §3.3, V5, V9).

Since P7C-1 there is no fallback interface: when the Rust interface fails (a caught panic or a
refusal) the UI driver replaces it once with a fresh one, and stops it if it fails again. Through the
driver, as Vigil.dll runs it (`VigilPreview`):

  default        the Rust UI draws ("interface: Rust")
  no C++ UI      --ui cpp and --ui compare are refused (exit 2): the C++ interface was removed
  restart        a panic injected in the Rust UI's frame, input or command: a fresh interface draws
                 the same frame ("Rust · restarted"), the open menu is open again on Overview (the
                 failing input, Ctrl+3 to Records, is not replayed), the log says why, and the GL state
                 after the failed frame equals the state before it (matrix and attribute stack depths,
                 bound texture, program and framebuffer, viewport, blend, scissor, depth)
  no re-announce after a restart the fresh interface does not take the alerts the failed one had
                 already taken (command 17, resume): at most the frame's new ones
  stopped        a second panic: no interface for the rest of the run ("Stopped"), no menu, the log
                 says why, the GL state is unchanged both times, detection continues (the engine host
                 keeps running)
  unavailable    the interface's start refused: "Unavailable", no menu, the run completes
  marks failure  a panic while the Rust UI's marks edits are applied: the engine is restarted by the
                 host (its edit is lost with it), the Rust UI keeps drawing, the GL state is unchanged
  B1             a Rust engine restart: the interface takes the fresh engine's alerts (the alert count
                 grows after the restart)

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

    def preview(name, extra, shot=True):
        d = os.path.join(args.work, name)
        os.makedirs(d)
        cmd = [args.preview, "--fixed-clock", "--require-fbo", "--data", os.path.join(d, "data")]
        if shot:
            cmd += ["--shot", os.path.join(d, "shot.png")]
        rc, out = run(cmd + extra)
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

    def states(out):
        return re.findall(r"^trace rust state\n(open \d page \d+ .*)$", out, re.M)

    def alerts(state_line):
        m = re.search(r" alerts (\d+)$", state_line)
        return int(m.group(1)) if m else -1

    rc, out, log, _ = preview("default", ["--page", "overview", "--frames", "20"])
    check("default", rc == 0 and "interface: Rust\n" in out and "interface: the Rust UI draws" in log, "the Rust UI draws")
    for mode in ("cpp", "compare"):
        rc, out, _, _ = preview(f"no-{mode}", ["--ui", mode, "--frames", "5"])
        check(f"no --ui {mode}", rc == 2 and "removed in P7C-1" in out, "the C++ interface's modes are refused")

    places = {1: "frame", 2: "input", 3: "command", 4: "marks"}
    # The log names the failure the restart answered: the panic of that very call, not a later call
    # refused because the handle was poisoned.
    cause = {1: "self-test panic inside a frame", 2: "self-test panic in input", 3: "self-test panic in a command"}
    for place, what in places.items():
        rc, out, log, data = preview(f"fail-{what}", ["--page", "players", "--player", "Morrow", "--frames", "60",
                                                      "--fail-at", f"30:{place}", "--trace", "state"])
        gl = out.count("glstate equal yes") == 1
        st = states(out)
        if place < 4:
            check(f"restart in the {what}", rc == 0 and gl and "interface: Rust · restarted\n" in out
                  and "interface open: yes" in out and len(st) == 1 and st[0].startswith("open 1 page 0 ")
                  and "a fresh one took over" in log and cause[place] in log and "stopped" not in log,
                  "a fresh interface draws from that frame on, the menu is open again on Overview, the GL state is "
                  "unchanged, the log says why" + (" (the failing Ctrl+3 is not replayed)" if place == 2 else ""))
        else:
            marks = read(os.path.join(data, "marks.json"))
            kept = re.search(r'"name": "Morrow",\s+"uuid": "[^"]+",\s+"watch": true', marks) is not None
            check("marks failure", rc == 0 and gl and "interface: Rust\n" in out and "a fresh Rust engine takes over" in log and kept,
                  "the engine restarts (the edit lost with it), the Rust UI keeps drawing, the GL state is unchanged")

    # No re-announced alerts: the HUD (menu closed) takes the engine's alerts; the fresh interface,
    # resumed, starts after the last one the failed interface took.
    script = os.path.join(args.work, "resume.script")
    with open(script, "w", encoding="utf-8", newline="\n") as f:
        f.write("29 trace state\n31 trace state\n")
    rc, out, log, _ = preview("resume", ["--hud", "--frames", "40", "--fail-at", "30:1", "--script", script])
    st = states(out)
    before, after = (alerts(st[0]), alerts(st[1])) if len(st) == 2 else (-1, -1)
    check("no re-announce", rc == 0 and "interface: Rust · restarted\n" in out and before > 1 and 0 <= after <= 1,
          f"the failed interface had taken {before} alerts; the fresh one {after} (only the frame's new ones)")

    rc, out, log, _ = preview("stopped", ["--page", "players", "--player", "Morrow", "--frames", "60",
                                          "--fail-at", "30,40:1", "--trace", "state", "--restart-at", "50"])
    check("stopped", rc == 0 and out.count("glstate equal yes") == 2 and "interface: Stopped\n" in out
          and "interface open: no" in out and not states(out) and "a fresh one took over" in log
          and "the Rust UI stopped (failed again after a restart" in log
          and "a fresh Rust engine takes over" in log,
          "a second failure stops the interface (no menu, the log says why), the GL state is unchanged both times, "
          "the engine keeps running (and is still restarted by its host)")

    rc, out, log, _ = preview("unavailable", ["--page", "overview", "--frames", "20", "--unavailable", "--trace", "state"])
    check("unavailable", rc == 0 and "interface: Unavailable\n" in out and "interface open: no" in out and not states(out)
          and "could not start" in log and "no menu or HUD this game start" in log,
          "a refused start leaves no interface; the run (and detection) completes")

    script = os.path.join(args.work, "b1.script")
    with open(script, "w", encoding="utf-8", newline="\n") as f:
        f.write("28 trace state\n1490 trace state\n")
    rc, out, log, _ = preview("b1", ["--hud", "--frames", "1500", "--restart-at", "30", "--script", script])
    counts = [alerts(s) for s in states(out)]
    grew = len(counts) == 2 and counts[1] > counts[0]
    check("B1", rc == 0 and "a fresh Rust engine takes over" in log and grew,
          f"after an engine restart the fresh engine's alerts are taken ({counts})")

    print(f"ui switch: {len(failures)} of the checks failed" if failures else "ui switch: every check holds")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

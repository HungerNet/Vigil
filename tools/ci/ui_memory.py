#!/usr/bin/env python3
"""The interface's memory does not grow with the number of frames (docs/plans/DRAWING.md, D8).

Every page is drawn for 300 and for 1500 frames by vigil-app-preview, one program at a time. The most memory it had at any
time may differ by at most --growth MB and stay under --limit MB. The preview gives itself a hard limit first
(sys::limit_memory), so a leak ends the program, not the computer.

    python tools/ci/ui_memory.py --preview build/cargo/release/vigil-app-preview.exe --work build/ui-memory

Exit 0 flat, 1 a page grows or fails, 77 no OpenGL framebuffer objects (CTest skips).
"""

import argparse
import os
import re
import shutil
import subprocess
import sys


def peak(preview, work, page, frames, core):
    d = os.path.join(work, f"{page}-{frames}")
    os.makedirs(d)
    cmd = [preview, "--reference", "--fixed-clock", "--shot", os.path.join(d, "out.png"), "--data", os.path.join(d, "data"),
           "--size", "1280x720", "--page", page, "--frames", str(frames), *(["--core", core] if core else [])]
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=300)
    m = re.search(r"^memory (\d+) MB at most", r.stdout, re.M)
    return r.returncode, int(m.group(1)) if m else None, (r.stdout + r.stderr)[-600:]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True, help="vigil-app-preview.exe")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--pages", default="overview,players,checks,settings")
    ap.add_argument("--frames", default="300,1500")
    ap.add_argument("--core", default="", help="draw with modern OpenGL of this version: 32 for 3.2")
    ap.add_argument("--growth", type=int, default=40)
    ap.add_argument("--limit", type=int, default=500)
    a = ap.parse_args()
    shutil.rmtree(a.work, ignore_errors=True)
    few, many = (int(n) for n in a.frames.split(","))
    failed = False
    for page in a.pages.split(","):
        got = []
        for frames in (few, many):
            rc, mb, text = peak(a.preview, a.work, page, frames, a.core)
            if rc == 77:
                print("ui_memory: skipped: no OpenGL framebuffer objects")
                return 77
            if rc != 0 or mb is None:
                print(f"FAIL {page}, {frames} frames: exit {rc}\n{text}")
                return 1
            got.append(mb)
        bad = got[1] - got[0] > a.growth or max(got) > a.limit
        failed |= bad
        print(f"{'FAIL' if bad else 'ok'} {page}: {got[0]} MB for {few} frames, {got[1]} MB for {many}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

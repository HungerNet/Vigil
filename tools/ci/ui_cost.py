#!/usr/bin/env python3
"""Interface cost (RUST_PLAN P7C §8 "UI frame time ≤ C++", P7C_PLAN.md V11).

`VigilPreview --ui compare` draws every frame with both interfaces, from the same state, and counts
each one's CPU cycles on the render thread (QueryThreadCycleTime: other processes do not disturb it),
alternating which draws first from frame to frame, over the steady frames (after the first 60, which
build font atlases and blur targets). Separate processes were tried first and rejected: their
run-to-run noise (up to 176 % between two C++ runs) hid everything.

Per view the median Rust/C++ ratio of `--rounds` runs must stay within `--limit` (default 1.03: Rust
no slower than C++, plus the spread of the ratio between runs of one view, measured at up to 3 %).

  python tools/ci/ui_cost.py --preview build/VigilPreview.exe --work ui-cost
"""

import argparse
import os
import re
import shutil
import statistics
import subprocess
import sys

VIEWS = [
    ("overview", ["--page", "overview"]),
    ("players", ["--page", "players", "--player", "Kestrel"]),
    ("evidence", ["--page", "players", "--player", "Kestrel", "--tab", "evidence"]),
    ("behavior", ["--page", "players", "--player", "Kestrel", "--tab", "behavior"]),
    ("records", ["--page", "records"]),
    ("checks", ["--page", "checks"]),
    ("utilities", ["--page", "utilities"]),
    ("settings", ["--page", "settings", "--section", "general"]),
    ("appearance", ["--page", "settings", "--section", "appearance"]),
    ("status", ["--page", "status"]),
    ("search", ["--page", "overview", "--search", "kes"]),
    ("onboarding", ["--onboarding", "2"]),
    ("hud (menu closed)", ["--hud"]),
]


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--frames", type=int, default=300)
    ap.add_argument("--limit", type=float, default=1.03)
    args = ap.parse_args()
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    print(f"{'view':<20} {'C++':>10} {'Rust':>10} {'ratio':>6}   (k cycles per frame, medians of {args.rounds} runs)")
    worst = 0.0
    for name, extra in VIEWS:
        cpp, rust, ratios = [], [], []
        for k in range(args.rounds):
            d = os.path.join(args.work, f"{name.split()[0]}-{k}")
            rc, out = run([args.preview, "--ui", "compare", "--fixed-clock", "--require-fbo", "--data", os.path.join(d, "data"), "--frames",
                           str(args.frames), "--shot", os.path.join(d, "shot.png")] + extra)
            if rc == 77:
                print("ui cost: skipped - no framebuffer objects")
                return 77
            m = re.search(r"compare cycles: cpp avg ([\d.]+), rust avg ([\d.]+) over (\d+) frames", out)
            if rc != 0 or not m:
                print(f"ui cost: {name}: the preview failed (exit {rc}):\n{out[-1200:]}")
                return 2
            c, r = float(m.group(1)), float(m.group(2))
            cpp.append(c)
            rust.append(r)
            ratios.append(r / max(c, 1.0))
            shutil.rmtree(d, ignore_errors=True)
        ratio = statistics.median(ratios)
        worst = max(worst, ratio)
        print(f"{name:<20} {statistics.median(cpp) / 1e3:>10.0f} {statistics.median(rust) / 1e3:>10.0f} {ratio:>6.2f}"
              f"   (runs {', '.join(f'{x:.2f}' for x in ratios)})")
    print(f"ui cost: worst Rust/C++ ratio {worst:.2f} (limit {args.limit:.2f})")
    return 0 if worst <= args.limit else 1


if __name__ == "__main__":
    sys.exit(main())

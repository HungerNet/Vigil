#!/usr/bin/env python3
"""The texts of the interface that do not fit where they are drawn and end in "…" (FUTURE_ROADMAP.md, section 6).

  python tools/ci/ui_cuts.py --preview build/cargo/release/vigil-app-preview.exe [--only NAME …] [--fail]

Every view of page_parity.py, in a small and in a usual window, at three sizes of the text. In the menu a tooltip shows such a text in
full, whoever draws it (vigil-ui's Ui::show_cut_text). The notices on the game's screen have no mouse: with --fail, one of those is a failure.
"""
import argparse
import collections
import concurrent.futures
import os
import sys
import tempfile

import page_parity

WINDOWS = [("1280x800", "1"), ("1280x800", "1.4"), ("1280x800", "0.8"), ("854x480", "1"), ("1920x1080", "1.4")]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True)
    ap.add_argument("--only", nargs="+", default=[])
    ap.add_argument("--fail", action="store_true")
    a = ap.parse_args()
    found, broken = collections.defaultdict(set), 0
    with tempfile.TemporaryDirectory() as work, concurrent.futures.ThreadPoolExecutor(max(1, (os.cpu_count() or 2) // 2)) as pool:
        jobs = {pool.submit(page_parity.capture, a.preview, os.path.join(work, f"{size}-{scale}"), name, args + ([] if "--size" in args else ["--size", size]),
                            script, 0, scale, ["cuts"], False, None, True): (name, f"{size} x{scale}")
                for name, args, script in page_parity.VIEWS if not a.only or any(o in name for o in a.only) for size, scale in WINDOWS}
        for job, (name, window) in jobs.items():
            r = job.result()
            if r["rc"]:
                broken += 1
                print(f"{name} ({window}): the preview failed (exit {r['rc']}): {r['text'][-300:]}")
            for _, _, body in r["probes"]:
                for line in body.splitlines():
                    place, _, text = line.partition("|")
                    if place.split(" ")[0] != "Behind":
                        found[name.split("-")[0], text].add(window)
    for (page, text), windows in sorted(found.items()):
        print(f"{page}: {text[:150]!r} in {', '.join(sorted(windows))}")
    notices = [text for page, text in found if page == "hud"]
    print(f"{len(found)} texts do not fit somewhere, {len(notices)} of them notices without a mouse; {broken} failed runs")
    return 1 if broken or (a.fail and notices) else 0


if __name__ == "__main__":
    sys.exit(main())

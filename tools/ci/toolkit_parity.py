#!/usr/bin/env python3
"""Toolkit parity (RUST_PLAN P7B): the Rust UI toolkit draws what the C++ toolkit draws, byte for byte.

Every gallery scene (tests/fixtures/ui/gallery/*.scene, the language in rust/crates/vigil-ui/src/gallery.rs)
is rendered by both interpreters — `VigilPreview --gallery` with the C++ toolkit and `vigil-preview
--gallery` with the vigil-ui crate — under every theme and at each scale, into an offscreen framebuffer
of the same machine and driver. The raw RGBA of every capture must be identical: same bytes, zero
differing pixels. There is no tolerance; a difference is a failure (P7B_PLAN.md §2.2, V1). First, every
hostile scene of tests/fixtures/ui/hostile-scenes.txt must be refused by both interpreters: exit 1 with
a message and nothing written (V7).

  python tools/ci/toolkit_parity.py --cpp build/Release/VigilPreview.exe \\
      --rust rust/target/release/vigil-preview.exe --scenes tests/fixtures/ui/gallery --work toolkit-parity

--themes (default 0-8) and --scales (default 1,1.5) choose the matrix; --png also writes both
renderings as PNGs next to the raw files for review. Exit 0 identical, 1 a difference, 2 a tool or
scene failed, 77 no OpenGL framebuffer objects on this machine (CTest skips).
"""

import argparse
import glob
import os
import shutil
import subprocess
import sys


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace").strip()


def themes(spec):
    out = []
    for part in spec.split(","):
        if "-" in part:
            a, b = part.split("-", 1)
            out.extend(range(int(a), int(b) + 1))
        else:
            out.append(int(part))
    return out


def hostile_scenes(path):
    """The scenes of tests/fixtures/ui/hostile-scenes.txt (split on ===== lines; #> lines are notes)."""
    out = [""]
    with open(path, encoding="utf-8") as f:
        for line in f.read().replace("\r", "").split("\n"):
            if line == "=====":
                out.append("")
            elif not line.startswith("#>"):
                out[-1] += line + "\n"
    return out[1:]  # out[0] is the notes before the first separator


def compare(a, b):
    """(differing pixels, largest channel difference, pixels) of two RGBA buffers of equal length."""
    pixels = len(a) // 4
    if a == b:
        return 0, 0, pixels
    differing = 0
    largest = 0
    for i in range(0, len(a), 4):
        if a[i : i + 4] != b[i : i + 4]:
            differing += 1
            largest = max(largest, *(abs(a[i + k] - b[i + k]) for k in range(4)))
    return differing, largest, pixels


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cpp", required=True, help="VigilPreview.exe (C++ toolkit)")
    ap.add_argument("--rust", required=True, help="vigil-preview.exe (Rust toolkit)")
    ap.add_argument("--scenes", required=True, help="directory of *.scene files")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--themes", default="0-8")
    ap.add_argument("--scales", default="1,1.5")
    ap.add_argument("--png", action="store_true", help="also write PNGs for review")
    args = ap.parse_args()

    scenes = sorted(glob.glob(os.path.join(args.scenes, "*.scene")))
    if not scenes:
        print(f"toolkit parity: no scenes in {args.scenes}")
        return 2
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)

    # V7: every hostile scene is refused by both interpreters — exit 1 with a message, nothing written.
    hostile = hostile_scenes(os.path.join(os.path.dirname(os.path.normpath(args.scenes)), "hostile-scenes.txt"))
    hdir = os.path.join(args.work, "hostile")
    os.makedirs(hdir)
    for k, text in enumerate(hostile):
        path = os.path.join(hdir, f"{k:02d}.scene")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        for side, exe in (("cpp", args.cpp), ("rust", args.rust)):
            raw = os.path.join(hdir, f"{k:02d}-{side}.rgba")
            rc, msg = run([exe, "--gallery", path, "--raw", raw])
            if rc == 77:
                print(f"toolkit parity: skipped — {side}: {msg or 'no framebuffer objects'}")
                return 77
            if rc != 1 or not msg or glob.glob(raw[: -len(".rgba")] + "*"):
                print(f"toolkit parity: hostile scene {k:02d} not refused by {side} (exit {rc}, {msg!r}):\n{text}")
                return 1
    print(f"toolkit parity: {len(hostile)} hostile scenes refused with a message by both interpreters")

    cases = differences = captures = 0
    total_pixels = 0
    for scene in scenes:
        name = os.path.splitext(os.path.basename(scene))[0]
        for theme in themes(args.themes):
            for scale in [s.strip() for s in args.scales.split(",")]:
                case = f"{name}-t{theme}-s{scale}"
                outs = {}
                for side, exe, png_flag in (("cpp", args.cpp, "--shot"), ("rust", args.rust, "--png")):
                    d = os.path.join(args.work, case, side)
                    os.makedirs(d)
                    cmd = [exe, "--gallery", scene, "--theme", str(theme), "--scale", scale,
                           "--raw", os.path.join(d, "out.rgba")]
                    if args.png:
                        cmd += [png_flag, os.path.join(d, "out.png")]
                    rc, text = run(cmd)
                    if rc == 77:
                        print(f"toolkit parity: skipped — {side}: {text or 'no framebuffer objects'}")
                        return 77
                    if rc != 0:
                        print(f"toolkit parity: {case}: {side} failed (exit {rc}): {text}")
                        return 2
                    outs[side] = d
                files = {
                    side: sorted(f for f in os.listdir(d) if f.endswith(".rgba")) for side, d in outs.items()
                }
                cases += 1
                if files["cpp"] != files["rust"] or not files["cpp"]:
                    print(f"toolkit parity: {case}: captures differ: cpp {files['cpp']} rust {files['rust']}")
                    differences += 1
                    continue
                for f in files["cpp"]:
                    with open(os.path.join(outs["cpp"], f), "rb") as h:
                        a = h.read()
                    with open(os.path.join(outs["rust"], f), "rb") as h:
                        b = h.read()
                    captures += 1
                    if len(a) != len(b):
                        print(f"toolkit parity: {case} {f}: sizes differ ({len(a)} / {len(b)} bytes)")
                        differences += 1
                        continue
                    differing, largest, pixels = compare(a, b)
                    total_pixels += pixels
                    if differing:
                        print(f"toolkit parity: {case} {f}: {differing} of {pixels} pixels differ, "
                              f"largest channel difference {largest}")
                        differences += 1

    print(f"toolkit parity: {len(scenes)} scenes, {cases} scene x theme x scale cases, {captures} captures, "
          f"{total_pixels} pixels compared; {differences} differences")
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

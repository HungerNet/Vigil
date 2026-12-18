#!/usr/bin/env python3
"""Toolkit references (RUST_PLAN P7B, P7C completion; P7C_COMPLETION_PLAN.md §4.2): the Rust UI toolkit
draws what the C++ toolkit drew, byte for byte.

Every gallery scene (tests/fixtures/ui/gallery/*.scene, the language in rust/crates/vigil-ui/src/gallery.rs)
is rendered by `vigil-preview --gallery` with the vigil-ui crate under every theme and at each scale into
an offscreen framebuffer, and the SHA-1 of every raw RGBA capture must equal the frozen one in
tests/fixtures/ui-reference/gallery.json. Until 1.0-dev.28 the C++ toolkit's gallery interpreter
(`VigilPreview --gallery`) rendered every case beside it; P7C-1 removed that interpreter with the C++
widgets, and before it did, every C++ capture was frozen (each identical to the Rust one). There is no
tolerance; a difference is a failure (P7B_PLAN.md §2.2, V1). First, every hostile scene of
tests/fixtures/ui/hostile-scenes.txt must be refused: exit 1 with a message and nothing written (V7).

Digests are exact only on the renderer they were frozen on (the references name it). On another
renderer the captures are only checked to exist with the frozen sizes, and --anchor records that
renderer's digests (P7C_COMPLETION_PLAN.md §4.3).

  python tools/ci/toolkit_parity.py --rust rust/target/release/vigil-preview.exe \\
      --scenes tests/fixtures/ui/gallery --work toolkit-parity

--freeze --cpp <VigilPreview.exe of 1.0-dev.28> made the references. --themes (default 0-8) and
--scales (default 1,1.5) choose the matrix; --png also writes the renderings as PNGs for review. Exit 0
identical, 1 a difference, 2 a tool or scene failed, 77 no OpenGL framebuffer objects (CTest skips).
"""

import argparse
import glob
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_REFERENCE = os.path.join(HERE, "..", "..", "tests", "fixtures", "ui-reference", "gallery.json")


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


def renderer_of(text):
    m = re.search(r"^renderer (.*?)\s*$", text, re.M)
    return m.group(1) if m else None


def render(exe, png_flag, scene, theme, scale, d, png):
    os.makedirs(d)
    cmd = [exe, "--gallery", scene, "--theme", str(theme), "--scale", scale, "--raw", os.path.join(d, "out.rgba")]
    if png:
        cmd += [png_flag, os.path.join(d, "out.png")]
    rc, text = run(cmd)
    caps = {}
    if rc == 0:
        for f in sorted(x for x in os.listdir(d) if x.endswith(".rgba")):
            with open(os.path.join(d, f), "rb") as h:
                b = h.read()
            caps[f] = (hashlib.sha1(b).hexdigest(), len(b))
    return rc, text, caps


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rust", required=True, help="vigil-preview.exe (Rust toolkit)")
    ap.add_argument("--cpp", help="with --freeze: VigilPreview.exe of 1.0-dev.28 (C++ toolkit)")
    ap.add_argument("--scenes", required=True, help="directory of *.scene files")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE)
    ap.add_argument("--freeze", action="store_true")
    ap.add_argument("--anchor", action="store_true", help="record this renderer's digests")
    ap.add_argument("--themes", default="0-8")
    ap.add_argument("--scales", default="1,1.5")
    ap.add_argument("--png", action="store_true", help="also write PNGs for review")
    args = ap.parse_args()
    if args.freeze and not args.cpp:
        print("toolkit parity: --freeze needs --cpp")
        return 2

    scenes = sorted(glob.glob(os.path.join(args.scenes, "*.scene")))
    if not scenes:
        print(f"toolkit parity: no scenes in {args.scenes}")
        return 2
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    sides = [("rust", args.rust, "--png")] + ([("cpp", args.cpp, "--shot")] if args.freeze else [])

    # V7: every hostile scene is refused — exit 1 with a message, nothing written.
    hostile = hostile_scenes(os.path.join(os.path.dirname(os.path.normpath(args.scenes)), "hostile-scenes.txt"))
    hdir = os.path.join(args.work, "hostile")
    os.makedirs(hdir)
    for k, text in enumerate(hostile):
        path = os.path.join(hdir, f"{k:02d}.scene")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        for side, exe, _ in sides:
            raw = os.path.join(hdir, f"{k:02d}-{side}.rgba")
            rc, msg = run([exe, "--gallery", path, "--raw", raw])
            if rc == 77:
                print(f"toolkit parity: skipped — {side}: {msg or 'no framebuffer objects'}")
                return 77
            if rc != 1 or not msg or glob.glob(raw[: -len(".rgba")] + "*"):
                print(f"toolkit parity: hostile scene {k:02d} not refused by {side} (exit {rc}, {msg!r}):\n{text}")
                return 1
    print(f"toolkit parity: {len(hostile)} hostile scenes refused with a message")

    ref = None
    if not args.freeze:
        with open(args.reference, encoding="utf-8") as f:
            ref = json.load(f)
    results, renderer = {}, None
    differences = 0
    for scene in scenes:
        name = os.path.splitext(os.path.basename(scene))[0]
        for theme in themes(args.themes):
            for scale in [s.strip() for s in args.scales.split(",")]:
                case = f"{name}-t{theme}-s{scale}"
                caps = {}
                for side, exe, png_flag in sides:
                    rc, text, c = render(exe, png_flag, scene, theme, scale, os.path.join(args.work, case, side), args.png)
                    if rc == 77:
                        print(f"toolkit parity: skipped — {side}: {text or 'no framebuffer objects'}")
                        return 77
                    if rc != 0 or not c:
                        print(f"toolkit parity: {case}: {side} failed (exit {rc}): {text}")
                        return 2
                    if side == "rust":
                        renderer = renderer or renderer_of(text)
                    caps[side] = c
                if args.freeze and caps["cpp"] != caps["rust"]:
                    print(f"toolkit parity: {case}: the C++ and Rust toolkits differ: cpp {caps['cpp']} rust {caps['rust']}")
                    differences += 1
                for f, (digest, size) in caps["rust"].items():
                    results[f"{case}/{f}"] = (digest, size)
    renderer = renderer or "?"

    if args.freeze:
        if differences:
            print(f"toolkit parity: not frozen: {differences} differences")
            return 1
        out = {
            "comment": "Frozen by tools/ci/toolkit_parity.py --freeze from 1.0-dev.28 (P7C_COMPLETION_PLAN.md §4.2): the SHA-1 "
                       "and size of every gallery capture; the C++ and Rust toolkits produced identical bytes in every one.",
            "sizes": {k: v[1] for k, v in sorted(results.items())},
            "renderers": {renderer: {k: v[0] for k, v in sorted(results.items())}},
        }
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(out, f, indent=1)
            f.write("\n")
        print(f"toolkit parity: froze {len(results)} captures on {renderer}")
        return 0

    digests = ref["renderers"].get(renderer)
    for key, (digest, size) in sorted(results.items()):
        if key not in ref["sizes"]:
            print(f"toolkit parity: {key}: not in the references")
            differences += 1
        elif ref["sizes"][key] != size:
            print(f"toolkit parity: {key}: {size} bytes instead of {ref['sizes'][key]}")
            differences += 1
        elif digests is not None and digests.get(key) != digest:
            print(f"toolkit parity: {key}: the capture differs from the frozen C++ capture")
            differences += 1
    full = args.themes == "0-8" and args.scales == "1,1.5"
    missing = sorted(set(ref["sizes"]) - set(results)) if full else []
    for key in missing:
        print(f"toolkit parity: {key}: frozen but not rendered")
    differences += len(missing)
    print(f"toolkit parity: {len(scenes)} scenes, {len(results)} captures on {renderer}"
          + ("" if digests is not None else " (no frozen digests for this renderer: sizes only)")
          + f"; {differences} differences")
    if args.anchor:
        if differences:
            print("toolkit parity: not anchored")
            return 1
        ref["renderers"][renderer] = {k: v[0] for k, v in sorted(results.items())}
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(ref, f, indent=1)
            f.write("\n")
        print(f"toolkit parity: anchored {len(results)} digests for {renderer}")
        return 0
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

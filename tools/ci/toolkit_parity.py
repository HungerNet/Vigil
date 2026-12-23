#!/usr/bin/env python3
"""Toolkit references (RUST_PLAN P7B, P7C completion; P7C_COMPLETION_PLAN.md §4.2): the Rust UI toolkit
draws what it drew when the references were recorded, byte for byte.

Every gallery scene (tests/fixtures/ui/gallery/*.scene, the language in rust/crates/vigil-ui/src/gallery.rs)
is rendered by `vigil-preview --gallery` with the vigil-ui crate under every theme and at each scale. The
captures are drawn in memory (vigil_ui::soft), the same on every computer, and the SHA-1 of each must equal
the one in tests/fixtures/ui-reference/gallery.json. Where there is a graphics card (--both, the default) its
captures must also be close to them; it draws while OpenGL is as a game may leave it (shaders, buffers, clip planes on ...),
and every value must be as before afterwards (`--busy`, docs/plans/DRAWING.md D2). The preview checks both. Hosted runners
have no graphics card (--soft). --core 32,46 draws with modern OpenGL instead, in contexts of these versions that have only
that (D7); without a graphics card that has them: exit 77. First, every hostile scene of
tests/fixtures/ui/hostile-scenes.txt must be refused: exit 1 with a message and nothing written (V7).

  python tools/ci/toolkit_parity.py --rust build/cargo/release/vigil-preview.exe \\
      --scenes tests/fixtures/ui/gallery --work toolkit-parity

--themes (default 0-8) and --scales (default 1,1.5) choose the matrix; --png also writes the renderings as PNGs for review. Exit 0
identical, 1 a difference, 2 a tool or scene failed. --record writes the references: after an intended change of
the look, once the pictures (--png) were looked at.
"""

import argparse
import concurrent.futures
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


def render(exe, scene, theme, scale, d, png, options):
    os.makedirs(d)
    cmd = [exe, "--gallery", scene, "--theme", str(theme), "--scale", scale, "--raw", os.path.join(d, "out.rgba")] + options
    if png:
        cmd += ["--png", os.path.join(d, "out.png")]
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
    ap.add_argument("--rust", required=True, help="vigil-preview.exe")
    ap.add_argument("--scenes", required=True, help="directory of *.scene files")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE)
    ap.add_argument("--record", action="store_true", help="write the references from this run")
    ap.add_argument("--themes", default="0-8")
    ap.add_argument("--scales", default="1,1.5")
    ap.add_argument("--soft", action="store_true", help="in memory only, without the graphics card")
    ap.add_argument("--core", default="", help="versions of modern OpenGL to draw with: 32 for 3.2")
    ap.add_argument("--png", action="store_true", help="also write PNGs for review")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 4))
    args = ap.parse_args()
    if args.core:
        for version in args.core.split(","):
            rc = check(args, ["--core", version])
            if rc != 0:
                if rc == 77:
                    print(f"toolkit parity: skipped: no modern OpenGL {int(version) / 10} here")
                return rc
        return 0
    if not args.soft:
        rc = check(args)
        if rc != 77:
            return rc
        print("toolkit parity: no graphics card with OpenGL framebuffers here: drawn in memory only")
        args.soft = True
    return check(args)


def check(args, core=()):
    scenes = sorted(glob.glob(os.path.join(args.scenes, "*.scene")))
    if not scenes:
        print(f"toolkit parity: no scenes in {args.scenes}")
        return 2
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)

    options = ["--soft"] if args.soft else ["--both", "--busy", *core]

    # V7: every hostile scene is refused — exit 1 with a message, nothing written.
    hostile = hostile_scenes(os.path.join(os.path.dirname(os.path.normpath(args.scenes)), "hostile-scenes.txt"))
    hdir = os.path.join(args.work, "hostile")
    os.makedirs(hdir)
    for k, text in enumerate(hostile):
        path = os.path.join(hdir, f"{k:02d}.scene")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        raw = os.path.join(hdir, f"{k:02d}-out.rgba")
        rc, msg = run([args.rust, "--gallery", path, "--raw", raw] + options)
        if rc == 77:
            return 77
        if rc != 1 or not msg or glob.glob(raw[: -len(".rgba")] + "*"):
            print(f"toolkit parity: hostile scene {k:02d} not refused (exit {rc}, {msg!r}):\n{text}")
            return 1
    print(f"toolkit parity: {len(hostile)} hostile scenes refused with a message")

    with open(args.reference, encoding="utf-8") as f:
        ref = json.load(f)
    cases = [(scene, theme, scale) for scene in scenes for theme in themes(args.themes)
             for scale in [s.strip() for s in args.scales.split(",")]]

    def one(case):
        scene, theme, scale = case
        name = f"{os.path.splitext(os.path.basename(scene))[0]}-t{theme}-s{scale}"
        return name, *render(args.rust, scene, theme, scale, os.path.join(args.work, name), args.png, options)

    results, differences = {}, 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for name, rc, text, caps in ex.map(one, cases):
            if rc != 0 or not caps:
                ex.shutdown(cancel_futures=True)
                if rc == 77 and not args.soft:
                    return 77
                print(f"toolkit parity: {name}: failed (exit {rc}): {text}")
                return 2
            for f, capture in caps.items():
                results[f"{name}/{f}"] = capture
    if args.record:
        for key, (digest, size) in results.items():
            ref["captures"][key], ref["sizes"][key] = digest, size
        for part in ("captures", "sizes"):
            ref[part] = dict(sorted(ref[part].items()))
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(ref, f, indent=1)
            f.write("\n")
        print(f"toolkit parity: recorded {len(results)} captures")

    for key, (digest, size) in sorted(results.items()):
        if key not in ref["sizes"]:
            print(f"toolkit parity: {key}: not in the references")
            differences += 1
        elif ref["sizes"][key] != size:
            print(f"toolkit parity: {key}: {size} bytes instead of {ref['sizes'][key]}")
            differences += 1
        elif ref["captures"].get(key) != digest:
            print(f"toolkit parity: {key}: the capture differs from the frozen one")
            differences += 1
    full = args.themes == "0-8" and args.scales == "1,1.5"
    missing = sorted(set(ref["sizes"]) - set(results)) if full else []
    for key in missing:
        print(f"toolkit parity: {key}: frozen but not rendered")
    differences += len(missing)
    print(f"toolkit parity: {len(scenes)} scenes, {len(results)} captures "
          f"{'in memory only' if args.soft else ' '.join(['in memory and on the graphics card', *core])}; {differences} differences")
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

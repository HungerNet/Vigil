#!/usr/bin/env python3
"""Make Vigil Inject for macOS: the application Vigil.app, and the disk image that carries it. Only on a Mac.

  python3 tools/make_mac_app.py --inject vigil-inject --mod Vigil-Mod.jar --out Vigil-Inject-<version>-macos.dmg [--app Vigil.app]

`--inject` is the program for both processors, which says its own version and build; `--mod` the mod's file (tools/make_mod.py), of which only the
library for macOS is needed. Nobody at Apple has signed the application: macOS says so at its first start (README.md).
"""

from __future__ import annotations

import argparse
import pathlib
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
ICON = ROOT / "assets" / "brand" / "vigil-app-icon.png"
# In rust/crates/vigil-launcher/src/unix/mac/bundle.rs too, but for the last.
PROGRAM, NAME, OLDEST = "vigil-inject", "io.github.hungernet.vigil", "11.0"


def do(*command: object) -> str:
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True, check=False)
    if done.returncode:
        sys.exit(f"{' '.join(map(str, command))}: {done.stdout}{done.stderr}")
    return done.stdout


BEFORE = ("dev", "alpha", "beta", "rc")


def numbers(version: str) -> str:
    """macOS wants three numbers: 1.0.61 for 1.0-dev.61, 1.0.1002 for 1.0-alpha.2, and more than any of those for 1.0."""
    found = re.fullmatch(rf"(\d+)\.(\d+)(?:-({'|'.join(BEFORE)})\.(\d+))?", version)
    if not found:
        sys.exit(f"{version} is not a version of Vigil's")
    last = 1000 * BEFORE.index(found[3]) + int(found[4]) if found[3] else 9999
    return f"{found[1]}.{found[2]}.{last}"


def icon(out: pathlib.Path, work: pathlib.Path) -> None:
    """All sizes that macOS asks for; there is no picture larger than 512."""
    folder = work / "Vigil.iconset"
    folder.mkdir()
    for size in (16, 32, 128, 256, 512):
        do("sips", "-z", size, size, ICON, "--out", folder / f"icon_{size}x{size}.png")
        if size > 16:
            shutil.copy(folder / f"icon_{size}x{size}.png", folder / f"icon_{size // 2}x{size // 2}@2x.png")
    do("iconutil", "-c", "icns", folder, "-o", out)


def application(app: pathlib.Path, inject: pathlib.Path, mod: pathlib.Path, work: pathlib.Path) -> str:
    said = do(inject, "--version")
    found = re.fullmatch(r"Vigil Inject (\S+) \(build (\S+)\)\s*", said)
    if not found:
        sys.exit(f"{inject} says {said!r}")
    version, build = found.groups()
    shutil.rmtree(app, ignore_errors=True)
    for folder in ("MacOS", "Resources"):
        (app / "Contents" / folder).mkdir(parents=True)
    program = app / "Contents" / "MacOS" / PROGRAM
    shutil.copy(inject, program)
    program.chmod(0o755)
    shutil.copy(mod, app / "Contents" / "Resources" / f"Vigil-Mod-{version}.jar")
    for text in ("LICENSE", "ADDITIONAL_PERMISSION.md"):
        shutil.copy(ROOT / text, app / "Contents" / "Resources" / text)
    icon(app / "Contents" / "Resources" / "Vigil.icns", work)
    with (app / "Contents" / "Info.plist").open("wb") as f:
        plistlib.dump({
            "CFBundleDevelopmentRegion": "en",
            "CFBundleDisplayName": "Vigil",
            "CFBundleExecutable": PROGRAM,
            "CFBundleIconFile": "Vigil",
            "CFBundleIdentifier": NAME,
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleName": "Vigil",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": numbers(version),
            "CFBundleVersion": numbers(version),
            "LSApplicationCategoryType": "public.app-category.utilities",
            "LSMinimumSystemVersion": OLDEST,
            # Its place is the menu bar; while its window is open it also has one in the Dock.
            "LSUIElement": True,
            "NSHighResolutionCapable": True,
            "NSHumanReadableCopyright": "GPL-3.0",
            "VigilBuild": build,
            "VigilVersion": version,
        }, f)
    do("codesign", "--force", "--sign", "-", app)
    do("codesign", "--verify", "--deep", "--strict", app)
    return version


def image(app: pathlib.Path, out: pathlib.Path, work: pathlib.Path) -> None:
    """What opens when it is clicked: the application, and the folder to which it can be pulled."""
    folder = work / "image"
    folder.mkdir()
    do("ditto", app, folder / "Vigil.app")
    (folder / "Applications").symlink_to("/Applications")
    out.unlink(missing_ok=True)
    command = ["hdiutil", "create", "-volname", "Vigil", "-srcfolder", str(folder), "-fs", "HFS+", "-format", "UDZO", "-imagekey", "zlib-level=9", str(out)]
    for turn in range(5):
        done = subprocess.run(command, capture_output=True, text=True, check=False)
        if done.returncode == 0:
            return
        print(f"hdiutil ({turn + 1}): {done.stderr.strip()}", file=sys.stderr)
        time.sleep(5)  # ("Resource busy": something of the system's still looks at the last one.)
    sys.exit("the disk image was not made")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--inject", type=pathlib.Path, required=True)
    ap.add_argument("--mod", type=pathlib.Path, required=True)
    ap.add_argument("--out", type=pathlib.Path, required=True)
    ap.add_argument("--app", type=pathlib.Path, help="also keep the application here")
    a = ap.parse_args()
    with tempfile.TemporaryDirectory() as t:
        work = pathlib.Path(t)
        app = work / "Vigil.app"
        version = application(app, a.inject.resolve(), a.mod, work)
        image(app, a.out, work)
        if a.app:
            shutil.rmtree(a.app, ignore_errors=True)
            do("ditto", app, a.app)
    print(f"{a.out}: Vigil {version}, {a.out.stat().st_size / 1e6:.1f} MB")
    return 0


if __name__ == "__main__":
    sys.exit(main())

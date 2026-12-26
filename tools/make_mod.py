#!/usr/bin/env python3
"""Make the Vigil mod: one file for Fabric, NeoForge and Forge (docs/plans/MOD.md).

  python tools/make_mod.py --dll build/Release/Vigil.dll [--so libvigil_dll.so] [--dylib libvigil.dylib]
                           --out build/Release/Vigil-mod.jar

In it: the library Vigil.dll, the one that Vigil.exe carries too, and those for Linux and macOS
(one for both of its processors) if they are given; the few classes that load it (java/mod/classes); each loader's
description of the mod (java/mod/meta), with the version of version.yaml and the versions of Minecraft that vigil-handshake
names. The same input always gives the same file.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
MOD = ROOT / "java" / "mod"
FORGE = "1.8.9"
DESCRIPTION = "Cheat detection and player analysis: watches the players around you and shows the evidence for what it reports."
# The libraries' names in the mod's file (java/mod/src/vigil/mod/Library.java).
WINDOWS, LINUX, MAC = "vigil/windows-x64/Vigil.dll", "vigil/linux-x64/libvigil.so", "vigil/macos/libvigil.dylib"
# Each description's name in the mod's file.
META = {"fabric.mod.json": "fabric.mod.json", "neoforge.mods.toml": "META-INF/neoforge.mods.toml",
        "mods.toml": "META-INF/mods.toml", "mcmod.info": "mcmod.info",
        # Without it Forge leaves out the resources of all mods in a world, its own too: then blocks drop nothing.
        "pack.mcmeta": "pack.mcmeta"}


def vigils_version() -> str:
    found = re.search(r"^version:\s*'?([^'\s]+)'?", (ROOT / "version.yaml").read_text(encoding="utf-8"), re.M)
    if not found:
        sys.exit("version.yaml names no version")
    return found.group(1)


def minecrafts() -> list[str]:
    """The versions that Vigil works in, in the order of vigil-handshake's list."""
    source = (ROOT / "rust/crates/vigil-handshake/src/score.rs").read_text(encoding="utf-8")
    found = re.search(r"pub const SUPPORTED: \[&str; \d+\] =\s*\[([^\]]*)\];", source)
    versions = re.findall(r'"([^"]+)"', found.group(1)) if found else []
    if FORGE not in versions or len(versions) < 2:
        sys.exit("vigil-handshake's score.rs names no versions of Minecraft (SUPPORTED)")
    return versions


def allowed(versions: list[str]) -> tuple[list[str], str]:
    """The versions of Minecraft in which a mod loader may load the file: Fabric's list, and the range of the two others. From the first 26 on
    all of them: a newer Vigil, which this file starts, may know one that this one does not, and until then Vigil says so and does nothing."""
    before = [v for v in versions if v.startswith("1.")]
    since = versions[len(before)]
    return [*before, f">={since}"], ",".join([*(f"[{v}]" for v in before if v != FORGE), f"[{since},)"])


def entries(libraries: dict[str, bytes], version: str, versions: list[str]) -> dict[str, bytes]:
    """`libraries`: by their names in the file."""
    fabric, forge = allowed(versions)
    words = {
        "@VERSION@": version,
        "@DESCRIPTION@": DESCRIPTION,
        "@FABRIC_MINECRAFT@": "[" + ", ".join(f'"{v}"' for v in fabric) + "]",  # (1.8.9: Legacy Fabric)
        **dict.fromkeys(("@NEOFORGE_MINECRAFT@", "@FORGE_MINECRAFT@"), forge),
    }
    files = {"META-INF/MANIFEST.MF":
             f"Manifest-Version: 1.0\r\nImplementation-Title: Vigil\r\nImplementation-Version: {version}\r\n"
             # (Java's own two starts of it, without a mod loader: docs/plans/INJECT_LINUX_MACOS.md.)
             "Premain-Class: vigil.mod.Agent\r\nAgent-Class: vigil.mod.Agent\r\n\r\n".encode()}
    for source, name in META.items():
        text = (MOD / "meta" / source).read_text(encoding="utf-8")
        for word, value in words.items():
            text = text.replace(word, value)
        if left := re.search(r"@[A-Z_]+@", text):
            sys.exit(f"{source}: nothing to put in place of {left.group()}")
        files[name] = text.encode()
    for path in sorted((MOD / "classes").rglob("*.class")):
        files[path.relative_to(MOD / "classes").as_posix()] = path.read_bytes()
    for name in ("LICENSE", "ADDITIONAL_PERMISSION.md"):
        files[name] = (ROOT / name).read_bytes().replace(b"\r\n", b"\n")
    files["vigil/version"] = version.encode()
    files["vigil/icon.png"] = (ROOT / "assets/brand/vigil-app-icon.png").read_bytes()
    return files | libraries


def write(files: dict[str, bytes], out: pathlib.Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as jar:
        for name, data in files.items():
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 0
            info.external_attr = 0
            jar.writestr(info, data)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--dll", type=pathlib.Path, help="for Windows")
    parser.add_argument("--so", type=pathlib.Path, help="for Linux")
    parser.add_argument("--dylib", type=pathlib.Path, help="for macOS")
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    version, versions = vigils_version(), minecrafts()
    libraries = {name: path.read_bytes() for name, path in ((WINDOWS, args.dll), (LINUX, args.so), (MAC, args.dylib)) if path}
    if not libraries:
        parser.error("no library: --dll, --so, --dylib or several")
    files = entries(libraries, version, versions)
    write(files, args.out)
    print(f"{args.out}: Vigil {version} for Minecraft {', '.join(versions)}; {len(files)} files, {args.out.stat().st_size} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())

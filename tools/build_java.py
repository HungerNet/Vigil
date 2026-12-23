#!/usr/bin/env python3
"""Compile Vigil's Java classes.

Usage: python tools/build_java.py [--javac PATH]

  java/src      the classes that Vigil defines in the game, which vigil-runtime embeds
  java/mod/src  the Vigil mod's (docs/plans/MOD.md), which tools/make_mod.py puts into its file

Each set is compiled against the stubs beside it (Java 8 bytecode, which every supported game loads) into the
folder `classes` there. They are committed so that a build does not need a JDK.
"""

from __future__ import annotations

import argparse
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SETS = [ROOT / "java", ROOT / "java" / "mod"]


def find_javac(explicit: str | None) -> str:
    if explicit:
        return explicit
    home = os.environ.get("JAVA_HOME")
    if home:
        candidate = pathlib.Path(home) / "bin" / ("javac.exe" if os.name == "nt" else "javac")
        if candidate.exists():
            return str(candidate)
    found = shutil.which("javac")
    if not found:
        sys.exit("javac not found: pass --javac or set JAVA_HOME")
    return found


def build(javac: str, folder: pathlib.Path) -> None:
    sources = sorted((folder / "src").rglob("*.java"))
    stubs = sorted((folder / "stubs").rglob("*.java"))
    classes = folder / "classes"
    with tempfile.TemporaryDirectory() as tmp:
        stub_out = pathlib.Path(tmp) / "stubs"
        cls_out = pathlib.Path(tmp) / "classes"
        stub_out.mkdir()
        cls_out.mkdir()
        subprocess.run([javac, "--release", "8", "-nowarn", "-d", str(stub_out), *map(str, stubs)], check=True)
        subprocess.run([javac, "--release", "8", "-g:none", "-cp", str(stub_out), "-d", str(cls_out), *map(str, sources)],
                       check=True)
        for built in sorted(cls_out.rglob("*.class")):
            name = built.relative_to(cls_out)
            (classes / name).parent.mkdir(parents=True, exist_ok=True)
            (classes / name).write_bytes(built.read_bytes())
            print(f"{name.with_suffix('').as_posix()}: {built.stat().st_size} bytes")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--javac")
    args = parser.parse_args()
    javac = find_javac(args.javac)

    for folder in SETS:
        build(javac, folder)


if __name__ == "__main__":
    main()

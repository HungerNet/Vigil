#!/usr/bin/env python3
"""Compile Vigil's Java shim classes.

Usage: python tools/build_java.py [--javac PATH]

Compiles java/src/*.java against java/stubs (Java 8 bytecode, the version Lunar 1.8.9 loads) and
writes java/classes/<Class>.class, which vigil-runtime embeds. They are committed so that the native build
does not need a JDK.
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
SRC = ROOT / "java" / "src"
STUBS = ROOT / "java" / "stubs"
CLASSES = ROOT / "java" / "classes"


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


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--javac")
    args = parser.parse_args()
    javac = find_javac(args.javac)

    sources = sorted(SRC.glob("*.java"))
    stubs = sorted(STUBS.rglob("*.java"))
    with tempfile.TemporaryDirectory() as tmp:
        stub_out = pathlib.Path(tmp) / "stubs"
        cls_out = pathlib.Path(tmp) / "classes"
        stub_out.mkdir()
        cls_out.mkdir()
        subprocess.run([javac, "--release", "8", "-nowarn", "-d", str(stub_out), *map(str, stubs)], check=True)
        subprocess.run([javac, "--release", "8", "-g:none", "-cp", str(stub_out), "-d", str(cls_out), *map(str, sources)],
                       check=True)
        for src in sources:
            name = src.stem
            data = (cls_out / f"{name}.class").read_bytes()
            CLASSES.mkdir(parents=True, exist_ok=True)
            (CLASSES / f"{name}.class").write_bytes(data)
            print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()

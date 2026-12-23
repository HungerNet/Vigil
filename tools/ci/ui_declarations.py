#!/usr/bin/env python3
"""The interface's settings declarations against their frozen reference (P7C_COMPLETION_PLAN.md V4).

`vigil-app-preview --declarations` writes the declaration of every setting of the engine and of the interface
(vigil-runtime/src/declarations.rs) in registry order: key, type, label, group, flags, default, range,
choices, tooltip, warning. tests/fixtures/ui-reference/settings-declarations.txt is that output of the
1.0-dev.28 preview, before the C++ interface was removed, with one intended change since: the skin denicker
is off by default (1.0-dev.37). Any difference is a failure: a changed declaration is a change to the
settings file format and to the Settings page.

    python tools/ci/ui_declarations.py --preview build/cargo/release/vigil-app-preview.exe --work build/ui-declarations
"""

import argparse
import difflib
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_REFERENCE = os.path.normpath(os.path.join(HERE, "..", "..", "tests", "fixtures", "ui-reference",
                                                  "settings-declarations.txt"))


def read_lines(path):
    with open(path, "rb") as f:
        return f.read().decode("utf-8").replace("\r\n", "\n").split("\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True, help="vigil-app-preview.exe")
    ap.add_argument("--work", required=True, help="output directory")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE)
    a = ap.parse_args()

    os.makedirs(a.work, exist_ok=True)
    out = os.path.join(a.work, "settings-declarations.txt")
    if os.path.exists(out):
        os.remove(out)
    data = os.path.join(a.work, "data")
    os.makedirs(data, exist_ok=True)
    r = subprocess.run([a.preview, "--declarations", out, "--data", data], capture_output=True, text=True, timeout=120)
    if r.returncode != 0 or not os.path.exists(out):
        print("FAIL: vigil-app-preview --declarations exited %d\n%s%s" % (r.returncode, r.stdout, r.stderr))
        return 1
    got, want = read_lines(out), read_lines(a.reference)
    keys = sum(1 for line in want if line and not line.startswith("\t"))
    if got == want:
        print("ui_declarations: %d settings declared exactly as the frozen reference" % keys)
        return 0
    diff = list(difflib.unified_diff(want, got, "reference", "vigil-app-preview", lineterm="", n=1))
    print("FAIL: the settings declarations differ from %s (%d diff lines):" % (a.reference, len(diff)))
    for line in diff[:80]:
        print("  " + line)
    return 1


if __name__ == "__main__":
    sys.exit(main())

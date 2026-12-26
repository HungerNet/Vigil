#!/usr/bin/env python3
"""tells.py COMMAND…: runs it as it is, and names what failed in the summary of the run on GitHub, whose full log only shows to who is signed in."""

import os
import re
import subprocess
import sys

SAYS = re.compile(r"^(test .* FAILED|error(\[E\d+\])?: .*|thread '.*' .*panicked at .*|.*\(signal: .*)$")


def main() -> int:
    run = subprocess.Popen(sys.argv[1:], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    said, follows = [], 0
    for line in run.stdout:
        print(line, end="", flush=True)
        line = line.rstrip()
        if SAYS.match(line):
            said.append(line)
            follows = 3 if "panicked at" in line else 0
        elif follows:
            said[-1] += " | " + line
            follows -= 1
    code = run.wait()
    if code and os.environ.get("GITHUB_ACTIONS"):
        # (GitHub keeps ten of them for a step.)
        for line in said[:9] or [f"exit {code}, and nothing that says why"]:
            print("::error::" + line[:600].replace("%", "%25"), flush=True)
    return 1 if code < 0 else code


if __name__ == "__main__":
    sys.exit(main())

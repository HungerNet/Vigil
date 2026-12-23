#!/usr/bin/env python3
"""Names the failed CTests of a GitHub Actions run as annotations, with the end of their output: a run's annotations
can be read without signing in, its log cannot. Prints nothing where every test passed.

  ctest_annotations.py <build>/Testing/Temporary/LastTest.log
  ctest_annotations.py --output <title> <file>    an instrument's own output: its FAIL and SKIP lines
"""
import re
import sys
from pathlib import Path

MOST = 9        # annotations of one step that GitHub keeps: ten
LENGTH = 3500   # characters of one annotation


def failed(log):
    """(name, output) of each test in CTest's log that did not pass (a skipped one did)."""
    for block in re.split(r"^(?=\d+/\d+ Testing: )", log, flags=re.M)[1:]:
        name = re.match(r"\d+/\d+ Testing: (\S+)", block).group(1)
        if not re.search(r"^Test (Passed|Skipped)\.", block, flags=re.M):
            output = re.search(r"^Output:\n-+\n(.*?)^<end of output>", block, flags=re.M | re.S)
            yield name, (output.group(1) if output else block).strip()


def of_output(title, text):
    lines = [l[:400] for l in text.splitlines() if l.startswith(("FAIL", "SKIP", "Traceback"))]
    if lines:
        told = "\n".join(lines)[:LENGTH].replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error title={title}: {len(lines)} lines::{told}")


def main():
    if sys.argv[1] == "--output":
        of_output(sys.argv[2], Path(sys.argv[3]).read_text(encoding="utf-8", errors="replace"))
        return 0
    tests = list(failed(Path(sys.argv[1]).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")))
    for name, output in tests[:MOST]:
        lines = output.splitlines()
        told = [l for l in lines if re.search(r"FAIL|panicked|Error|error|differs", l)][:12]
        text = "\n".join([*(l[:300] for l in told), "...", output])
        text = text[:1200] + "\n...\n" + text[-(LENGTH - 1200):] if len(text) > LENGTH else text
        text = text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::error title=CTest {name}::{text}")
    if len(tests) > MOST:
        print(f"::error title=CTest::and {len(tests) - MOST} more: {', '.join(n for n, _ in tests[MOST:])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

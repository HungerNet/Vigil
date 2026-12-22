#!/usr/bin/env python3
"""Test parity matrix: what stands for every C++ test Vigil had (RUST_PLAN P3B, P3B_PLAN.md §3.2; P9).

Vigil's C++ engine, services, interface and runtime were removed one after the other, and their test suites with them.
tests/test-parity.json keeps each test's last C++ run (--counts). For the suites with a mirror in Rust (detection,
validation, records, features, ui_logic: rust/crates/<crate>/tests/<suite>.rs, run with --nocapture) this script
requires of every C++ test

  * a Rust test that prints the same name (`Expect::new("<C++ name>")`) and passes;
  * the same number of expectations, minus the host-only ones its line lists (they tested C++ host code);
  * the same frames: the digest of every frame the test fed to engines (FrameWorld::frame) is identical, so the
    Rust test drove the engine with exactly the input the C++ test did;

and no Rust test in those suites without its C++ name.

The "removed" block has the suites and comparisons that had no mirror (they left with the C++ runtime): one line per
test names what stands for it (its "class"): a "twin" (the Rust tests in "rust", each "<crate> <lib, or the file in
tests/> <test>"), an "instrument" (the CTests in "instruments"), or "nothing left" (only a reason). Every Rust test
a line names must exist and pass, and every instrument must be a CTest that CMakeLists.txt adds by that name.

  python tools/ci/test_parity.py --rust-dir rust [--cargo cargo] [--markdown matrix.md]

Exit 0 complete and green, 1 a difference.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

# A count line, at the start of a line or (cargo --nocapture) after the harness's "test <fn> ... ".
LINE = re.compile(r"(?:^|\.\.\. )(expectations|frames|failed) (.*)$")
JOBS = 4  # test programs at once
PROOFS = {"twin": "rust", "instrument": "instruments", "nothing left": "why"}


def parse(output):
    """{name: {"expectations": n, "frames": (digest, count), "failed": n}} from --counts output."""
    tests = {}
    for raw in output.splitlines():
        m = LINE.search(raw.strip("\r"))
        if not m:
            continue
        kind, rest = m.group(1), m.group(2)
        if kind == "frames":
            digest, count, name = rest.split(" ", 2)
            tests.setdefault(name, {})["frames"] = (digest, int(count))
        else:
            n, name = rest.split(" ", 1)
            tests.setdefault(name, {})[kind] = int(n)
    return tests


def build_tests(args):
    """Builds every test of the workspace: {(crate, "lib" or the file in tests/): executable}, or None. The whole
    workspace at once, as `cargo test` and `cargo build --bins` have it: a crate alone gets other features, and cargo
    would replace programs in target/release that other CTests run at that moment."""
    r = subprocess.run([args.cargo, "test", "--release", "--no-run", "--message-format=json-render-diagnostics"],
                       cwd=args.rust_dir, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode != 0:
        print(f"cargo test --no-run failed (exit {r.returncode})\n{r.stderr.decode('utf-8', 'replace')[-4000:]}")
        return None
    tests = {}
    for line in r.stdout.decode("utf-8", "replace").splitlines():
        m = json.loads(line) if line.startswith("{") else {}
        if m.get("executable") and m["profile"]["test"] and "bin" not in m["target"]["kind"]:
            target = m["target"]["name"] if m["target"]["kind"] == ["test"] else "lib"
            tests[os.path.basename(os.path.dirname(m["manifest_path"])), target] = m["executable"]
    return tests


def run_tests(args, crate, target, *rest):
    """Runs one test program in its crate's folder, as cargo does, with a temporary folder of its own (the suites use
    fixed folder names below it, and several run at once, here and under CTest); returns (exit code, output)."""
    exe = args.tests.get((crate, target))
    if exe is None:
        print(f"{crate} has no test target {target}")
        return 1, ""
    folder = os.path.abspath(os.path.join(args.rust_dir, "crates", crate))
    with tempfile.TemporaryDirectory(prefix="vigil-test-parity-", ignore_cleanup_errors=True) as temp:
        r = subprocess.run([exe, *rest], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           env={**os.environ, "TEMP": temp, "TMP": temp, "CARGO_MANIFEST_DIR": folder})
    out = r.stdout.decode("utf-8", "replace")
    if r.returncode != 0:
        print(f"{crate}'s tests ({target}) failed (exit {r.returncode})\n{out[-4000:]}")
    return r.returncode, out


def check_mirrored(args, config, problems):
    """The suites mirrored by name; returns the matrix's rows."""
    rows = []
    with ThreadPoolExecutor(max_workers=JOBS) as pool:
        ran = pool.map(lambda w: run_tests(args, w["crate"], w["rust"], "--nocapture", "--test-threads", "1"),
                       config["suites"].values())
    for (suite, where), (code, out) in zip(config["suites"].items(), ran):
        if code != 0:
            problems.append(f"{suite}: the tests in {where['crate']}/tests/{where['rust']}.rs failed (exit {code})")
        rust = parse(out)
        records = {t["name"]: t for t in config["tests"] if t["suite"] == suite}
        if not records:
            problems.append(f"{suite}: no recorded C++ test")
        for name, t in records.items():
            host, expected = int(t.get("host", 0)), t["cpp"]["expectations"]
            frames = (t["cpp"]["frames"][0], t["cpp"]["frames"][1])
            r = rust.get(name)
            row = lambda n, same, status: rows.append((suite, name, t["class"], expected, n, host, same, status))
            if t["class"] == "host":
                if r is not None:
                    problems.append(f"{suite} / {name}: listed as host-only but a Rust test exists")
                row("-", "-", "ok" if r is None else "unexpected Rust test")
                continue
            if r is None:
                problems.append(f"{suite} / {name}: no Rust counterpart")
                row("missing", "-", "MISSING")
                continue
            status = "ok"
            if r.get("failed"):
                problems.append(f"{suite} / {name}: {r['failed']} Rust expectations failed")
                status = "FAILED"
            if r.get("expectations", -1) + host != expected:
                problems.append(f"{suite} / {name}: {r.get('expectations')} Rust + {host} host-only expectations, C++ had {expected}")
                status = "COUNT"
            same = r.get("frames") == frames
            if not same:
                problems.append(f"{suite} / {name}: frames differ (C++ {frames}, Rust {r.get('frames')})")
                status = "FRAMES"
            row(r.get("expectations", 0), f"{frames[1]} {'=' if same else '!='}", status)
        for name in sorted(set(rust) - set(records)):
            problems.append(f"{suite} / {name}: a Rust test with no C++ test of that name")
    return rows


def check_removed(args, removed, problems):
    """The "removed" block: what stands for each test of the suites without a mirror."""
    with open(args.cmake, encoding="utf-8") as f:
        ctests = set(re.findall(r"add_test\(NAME ([\w${}]+)\s", f.read()))
    lines, wanted = {}, {}
    for t in removed["tests"]:
        label = f"{t['suite']} / {t['name']}"
        if (t["suite"], t["name"]) in lines:
            problems.append(f"{label}: two lines")
        lines[t["suite"], t["name"]] = t
        if not t.get("why") or not t.get(PROOFS.get(t["class"])):
            problems.append(f"{label}: class \"{t['class']}\" without its proof or its reason")
        for r in t.get("rust", []):
            parts = r.split(" ")
            if len(parts) != 3:
                problems.append(f"{label}: \"{r}\" is not \"<crate> <lib or test file> <test>\"")
                continue
            wanted.setdefault((parts[0], parts[1]), set()).add(parts[2])
        problems += [f"{label}: no CTest \"{i}\"" for i in t.get("instruments", []) if i not in ctests]
    results = {}
    with ThreadPoolExecutor(max_workers=JOBS) as pool:
        ran = pool.map(lambda w: run_tests(args, *w[0], "--exact", *sorted(w[1])), sorted(wanted.items()))
    for (crate, target), (_, out) in zip(sorted(wanted), ran):
        results.update({(crate, target, name): status
                        for name, status in re.findall(r"^test (\S+) \.\.\. (\w+)", out, re.MULTILINE)})
    for t in lines.values():
        for r in t.get("rust", []):
            status = results.get(tuple(r.split(" ")), "missing")
            if status != "ok":
                problems.append(f"{t['suite']} / {t['name']}: the Rust test \"{r}\" is {status}")
    by_class = ", ".join(f"{sum(t['class'] == c for t in lines.values())} {c}" for c in PROOFS)
    print(f"\nremoved without a mirror: {len(lines)} C++ tests and comparisons: {by_class}; "
          f"{sum(map(len, wanted.values()))} Rust tests named, {sum(s == 'ok' for s in results.values())} pass")


def main():
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
    p = argparse.ArgumentParser()
    p.add_argument("--rust-dir", required=True, help="the Cargo workspace (rust/)")
    p.add_argument("--config", default=os.path.join(root, "tests", "test-parity.json"))
    p.add_argument("--cmake", default=os.path.join(root, "CMakeLists.txt"))
    p.add_argument("--cargo", default="cargo")
    p.add_argument("--markdown", help="also write the matrix as a Markdown table")
    args = p.parse_args()
    with open(args.config, encoding="utf-8") as f:
        config = json.load(f)
    problems = [f"{t['suite']} / {t['name']}: no such suite" for t in config["tests"] if t["suite"] not in config["suites"]]
    args.tests = build_tests(args)
    if args.tests is None:
        return 1
    rows = check_mirrored(args, config, problems)

    width = max(len(r[1]) for r in rows)
    print(f"{'suite':<11} {'test':<{width}} {'class':<9} {'C++':>4} {'Rust':>4} {'host':>4} {'frames':>9}  status")
    for r in rows:
        print(f"{r[0]:<11} {r[1]:<{width}} {r[2]:<9} {r[3]:>4} {str(r[4]):>4} {r[5]:>4} {r[6]:>9}  {r[7]}")
    mirrored = [r for r in rows if isinstance(r[4], int)]
    print(f"\n{len(rows)} C++ tests, {len(mirrored)} mirrored; expectations: C++ {sum(r[3] for r in rows)}, "
          f"Rust {sum(r[4] for r in mirrored)}, host-only {sum(r[5] for r in rows)}")
    check_removed(args, config["removed"], problems)
    if args.markdown:
        with open(args.markdown, "w", encoding="utf-8") as f:
            f.write("| Suite | Test | Class | C++ | Rust | Host-only | Frames | Status |\n|---|---|---|---|---|---|---|---|\n")
            for r in rows:
                f.write("| " + " | ".join(str(x) for x in r) + " |\n")
    if problems:
        print(f"\nTEST PARITY: {len(problems)} problem(s)")
        for pr in problems:
            print("  " + pr)
        return 1
    print("TEST PARITY: complete (every C++ test's last run is matched by name, expectations and frames, or by what stands for it)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

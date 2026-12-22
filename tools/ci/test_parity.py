#!/usr/bin/env python3
"""Test parity matrix: every C++ engine test has a Rust counterpart (RUST_PLAN P3B, P3B_PLAN.md §3.2).

For the three engine-level C++ suites (detection, validation, records) — and since P6 the services
suite (features, in rust/crates/vigil-services; a suite's "crate" in tests/test-parity.json) — it runs
the C++ executable with --counts and the Rust suite of the same name (rust/crates/<crate>/tests/<suite>.rs)
with --nocapture, and requires for every C++ test:

  * a Rust test that prints the same name (`Expect::new("<C++ name>")`) and passes;
  * the same number of expectations — minus the host-only expectations listed in
    tests/test-parity.json for tests that exercise the C++ settings registry;
  * the same frames: the digest of every frame the test fed to engines (tests/sim.h
    `FrameWorld::frame`, tests/common/sim.rs) is identical, so the Rust test drove the engine with
    exactly the input the C++ test did.

Since the C++ engine was removed (RUST_PLAN P5) the C++ suites drive the Rust engine through the
DLL's engine host (src/shadow/host.h). The C++ tests of removed units are listed with class
"retired" and the counts of their last C++ run: their Rust twin must still match that record, and
the C++ suite must no longer contain them. A suite whose C++ executable was removed with its units
(ui_logic, with the C++ interface: P7C-1; detection, validation and records, with the C++ engine model:
the P7D completion) is marked "retired" itself: all its tests are records. A record keeps its test's
class: a partial test's host-only expectations, a host-only test with no Rust twin (their C++ side runs
in the C++ host suite, tests/host_tests.cpp, outside this matrix).

The C++ code that is left leaves with RUST_PLAN P9, and its suites with it. The "retiring" block of
tests/test-parity.json says, for every test of those suites and every comparison with a C++ writer, what
stands for it (its "class"): a "twin" (the Rust tests in "rust", each "<crate> <lib, or the file in
tests/> <test>"), an "instrument" (the CTests in "instruments"), or "nothing left" (only a reason). This
script requires, while those suites still run:

  * exactly one line per test the C++ suite runs, with the counts of that run, and no line without a test;
  * every Rust test a line names exists and passes, and what its class promises is there;
  * every instrument a line names is a CTest that CMakeLists.txt adds by that name, and stays (it is not
    in "leaving").

A retiring suite marked "retired" is checked as above: its executable must be gone; its lines are records.

  python tools/ci/test_parity.py --cpp-dir build/Release --rust-dir rust [--markdown matrix.md]

Exit 0 complete and green, 1 a difference, 2 a tool failed.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile

# A count line, at the start of a line or (cargo --nocapture) after the harness's "test <fn> ... ".
LINE = re.compile(r"(?:^|\.\.\. )(expectations|frames|failed) (.*)$")


def parse(output):
    """{name: {"expectations": n, "frames": (digest, count), "failed": n}} from --counts output."""
    tests = {}
    for raw in output.splitlines():
        line = raw.strip("\r")
        m = LINE.search(line)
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


def run(cmd, cwd=None, env=None):
    r = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


def rust_tests(args, wanted):
    """Runs the named tests, {(crate, target): {test}}; returns {(crate, target, test): "ok", "FAILED", ...}."""
    results = {}
    for (crate, target), names in sorted(wanted.items()):
        which = ["--lib"] if target == "lib" else ["--test", target]
        code, out = run([args.cargo, "test", "--release", "-p", crate, *which, "--", "--exact", *sorted(names)],
                        cwd=args.rust_dir)
        found = re.findall(r"^test (\S+) \.\.\. (\w+)", out, re.MULTILINE)
        results.update({(crate, target, name): status for name, status in found})
        if code != 0:
            print(f"cargo test -p {crate} {' '.join(which)} failed (exit {code})\n{out[-4000:]}")
    return results


def check_retiring(args, retiring, cpp_suite, problems):
    """The "retiring" block: what stands for each test of the C++ suites that leave with P9."""
    lines, proofs, wanted = {}, {"twin": "rust", "instrument": "instruments", "nothing left": "why"}, {}
    with open(args.cmake, encoding="utf-8") as f:
        cmake = f.read()
    ctests = set(re.findall(r"add_test\(NAME (\w+)\s", cmake))
    programs = set(re.findall(r"add_executable\((\w+)\s", cmake))
    for t in retiring["tests"] + [dict(c, suite="comparison") for c in retiring["comparisons"]]:
        label = f"{t['suite']} / {t['name']}"
        if (t["suite"], t["name"]) in lines:
            problems.append(f"{label}: two lines")
        lines[t["suite"], t["name"]] = t
        if t["suite"] != "comparison" and t["suite"] not in retiring["suites"]:
            problems.append(f"{label}: no such suite")
        if t["suite"] == "comparison" and (t["name"] in programs) == bool(t.get("retired")):
            problems.append(f"{label}: {'retired but still built' if t.get('retired') else 'no such program'}")
        if not t.get("why") or not t.get(proofs.get(t["class"])):
            problems.append(f"{label}: class \"{t['class']}\" without its proof or its reason")
        for r in t.get("rust", []):
            parts = r.split(" ")
            if len(parts) != 3:
                problems.append(f"{label}: \"{r}\" is not \"<crate> <lib or test file> <test>\"")
                continue
            wanted.setdefault((parts[0], parts[1]), set()).add(parts[2])
        for i in t.get("instruments", []):
            if i not in ctests:
                problems.append(f"{label}: no CTest \"{i}\"")
            elif i in retiring["leaving"]:
                problems.append(f"{label}: the CTest \"{i}\" leaves too")
    counts = {"tests": 0, "expectations": 0}
    for suite, names in retiring["suites"].items():
        cpp = cpp_suite(suite, names)
        if cpp is None:
            return None
        for name, c in cpp.items():
            t = lines.get((suite, name))
            if t is None:
                problems.append(f"{suite} / {name}: the C++ test has no line in \"retiring\"")
                continue
            counts["tests"] += 1
            counts["expectations"] += c["expectations"]
            record = (t["cpp"]["expectations"], tuple(t["cpp"]["frames"]))
            if record != (c["expectations"], c["frames"]):
                problems.append(f"{suite} / {name}: the line records {record}, C++ has {(c['expectations'], c['frames'])}")
            if c.get("failed"):
                problems.append(f"{suite} / {name}: the C++ test fails")
        if not names.get("retired"):
            for s_suite, s_name in lines:
                if s_suite == suite and s_name not in cpp:
                    problems.append(f"{suite} / {s_name}: a line for a test the C++ suite does not have")
    results = rust_tests(args, wanted)
    for t in lines.values():
        for r in t.get("rust", []):
            status = results.get(tuple(r.split(" ")), "missing")
            if status != "ok":
                problems.append(f"{t['suite']} / {t['name']}: the Rust test \"{r}\" is {status}")
    by_class = ", ".join(f"{sum(t['class'] == c for t in lines.values())} {c}" for c in proofs)
    print(f"\nretiring with P9: {counts['tests']} C++ tests ({counts['expectations']} expectations) and "
          f"{len(retiring['comparisons'])} comparisons: {by_class}; {sum(map(len, wanted.values()))} Rust tests named, "
          f"{sum(status == 'ok' for status in results.values())} pass")
    return lines


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--cpp-dir", required=True, help="directory with the C++ suites that still run (feature_tests.exe, ...)")
    p.add_argument("--rust-dir", required=True, help="the Cargo workspace (rust/)")
    p.add_argument("--config", default=os.path.join(os.path.dirname(__file__), "..", "..", "tests", "test-parity.json"))
    p.add_argument("--cmake", default=os.path.join(os.path.dirname(__file__), "..", "..", "CMakeLists.txt"))
    p.add_argument("--cargo", default="cargo")
    p.add_argument("--markdown", help="also write the matrix as a Markdown table")
    args = p.parse_args()

    with open(args.config, encoding="utf-8") as f:
        config = json.load(f)
    special = {(t["suite"], t["name"]): t for t in config["tests"]}
    problems, rows = [], []
    totals = {"cpp_tests": 0, "rust_tests": 0, "cpp_exp": 0, "rust_exp": 0, "host_exp": 0}

    ran = {}

    def cpp_suite(suite, names):
        """The C++ suite's counts ({} for a retired one, whose executable must be gone); None: it did not run."""
        exe = os.path.join(args.cpp_dir, names["cpp"] + (".exe" if os.name == "nt" else ""))
        if names.get("retired"):
            # A whole suite retired (ui_logic, P7C-1): its executable must be gone; every test is a record.
            if os.path.exists(exe):
                problems.append(f"{suite}: the suite is retired but {os.path.basename(exe)} still exists")
            return {}
        if exe not in ran:
            code, out = run([exe, "--counts"])
            if code not in (0, 1):
                print(f"{exe} failed to run (exit {code})")
                return None
            if code != 0:
                problems.append(f"{suite}: the C++ suite itself fails")
            ran[exe] = parse(out)
        return dict(ran[exe])

    for suite, names in config["suites"].items():
        cpp = cpp_suite(suite, names)
        if cpp is None:
            return 2
        # Retired tests (and every test of a retired suite): the C++ side is their recorded last run.
        for (s_suite, s_name), s in special.items():
            if s_suite != suite or (s["class"] != "retired" and not names.get("retired")):
                continue
            if "cpp" not in s:
                problems.append(f"{suite} / {s_name}: the suite is retired but the test has no recorded C++ run")
                continue
            if s_name in cpp:
                problems.append(f"{suite} / {s_name}: listed as retired but the C++ suite still runs it")
                continue
            rec = s["cpp"]
            cpp[s_name] = {"expectations": int(rec["expectations"]), "frames": (rec["frames"][0], int(rec["frames"][1])), "failed": 0}
        code, out = run([args.cargo, "test", "--release", "-p", names.get("crate", "vigil-detection"), "--test", names["rust"], "--",
                         "--nocapture", "--test-threads", "1"], cwd=args.rust_dir)
        rust = parse(out)
        if code != 0:
            problems.append(f"{suite}: cargo test --test {names['rust']} failed (exit {code})")
            if not rust:
                print(out[-4000:])
        for name, c in cpp.items():
            totals["cpp_tests"] += 1
            totals["cpp_exp"] += c.get("expectations", 0)
            s = special.get((suite, name), {"class": "full", "host": 0})
            host = int(s.get("host", 0))
            totals["host_exp"] += host
            r = rust.get(name)
            status = "ok"
            if s["class"] == "host":
                if r is not None:
                    problems.append(f"{suite} / {name}: listed as host-only but a Rust test exists")
                    status = "unexpected Rust test"
                rows.append((suite, name, s["class"], c.get("expectations", 0), "-", host, "-", status))
                continue
            if r is None:
                problems.append(f"{suite} / {name}: no Rust counterpart")
                rows.append((suite, name, s["class"], c.get("expectations", 0), "missing", host, "-", "MISSING"))
                continue
            totals["rust_tests"] += 1
            totals["rust_exp"] += r.get("expectations", 0)
            if r.get("failed"):
                problems.append(f"{suite} / {name}: {r['failed']} Rust expectations failed")
                status = "FAILED"
            if c.get("failed"):
                problems.append(f"{suite} / {name}: the C++ test fails")
                status = "C++ FAILED"
            if r.get("expectations", -1) + host != c.get("expectations", 0):
                problems.append(f"{suite} / {name}: {r.get('expectations')} Rust + {host} host-only expectations, C++ has {c.get('expectations')}")
                status = "COUNT"
            same_frames = r.get("frames") == c.get("frames")
            if not same_frames:
                problems.append(f"{suite} / {name}: frames differ (C++ {c.get('frames')}, Rust {r.get('frames')})")
                status = "FRAMES"
            frames = c.get("frames", ("", 0))
            rows.append((suite, name, s["class"], c.get("expectations", 0), r.get("expectations", 0), host,
                         f"{frames[1]} {'=' if same_frames else '!='}", status))
        for name in rust:
            if name not in cpp:
                problems.append(f"{suite} / {name}: a Rust test with no C++ test of that name")

    width = max(len(r[1]) for r in rows)
    print(f"{'suite':<11} {'test':<{width}} {'class':<9} {'C++':>4} {'Rust':>4} {'host':>4} {'frames':>9}  status")
    for r in rows:
        print(f"{r[0]:<11} {r[1]:<{width}} {r[2]:<9} {r[3]:>4} {str(r[4]):>4} {r[5]:>4} {r[6]:>9}  {r[7]}")
    print(f"\n{totals['cpp_tests']} C++ tests, {totals['rust_tests']} mirrored; expectations: C++ {totals['cpp_exp']}, "
          f"Rust {totals['rust_exp']}, host-only {totals['host_exp']}")
    if check_retiring(args, config["retiring"], cpp_suite, problems) is None:
        return 2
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
    recorded = sum(1 for t in config["tests"] if "cpp" in t)
    print(f"TEST PARITY: complete (every C++ engine and services test mirrored by name, same expectations, same frames; "
          f"{recorded} retired with the C++ engine, model and interface, matched against their last C++ run)")
    return 0


if __name__ == "__main__":
    # The suites use fixed folder names below %TEMP%, and CTest runs the same programs as tests of their own, possibly
    # at the same moment: here they get a folder of their own.
    with tempfile.TemporaryDirectory(prefix="vigil-test-parity-", ignore_cleanup_errors=True) as temp:
        os.environ["TEMP"] = os.environ["TMP"] = temp
        sys.exit(main())

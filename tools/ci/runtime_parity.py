#!/usr/bin/env python3
"""Runtime parity instruments (RUST_PLAN.md P9, P9_PLAN.md §4.4-§4.5).

  probe   the probe game (tests/probe-game): the product Vigil.dll in a real JVM over Java stand-ins,
          its runtime tape recorded, then strictly replayed through the Rust runtime
          (vigil-runtime-harness replay).

  runtime_parity.py probe --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                          --work <dir> [--script NAME ...] [--runtime cpp|rust]

Every run has its own data folder under --work, named by VIGIL_DATA_DIR (G8): nothing reads or writes
the real %LOCALAPPDATA%\\Vigil. Identity lookups are off in the probe's configuration, and a tape that
holds a network request fails the run. Without a JDK (javac and java) the instrument exits 77.
"""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROBE = ROOT / "tests" / "probe-game"
EXPECTED = PROBE / "expected"  # <script>.events.txt: what reaches the game, whichever runtime drives (V3)
SKIP = 77
SCRIPTS = ["idle", "bedwars"]
RUNTIME_SWITCH = {"cpp": 1, "rust": 2}


def jdk_tool(name):
    home = os.environ.get("JAVA_HOME")
    if home:
        p = Path(home) / "bin" / (name + ".exe")
        if p.exists():
            return str(p)
    return shutil.which(name)


def compile_probe(work):
    javac = jdk_tool("javac")
    if not javac:
        return None
    classes = work / "classes"
    if classes.exists():
        shutil.rmtree(classes)
    classes.mkdir(parents=True)
    sources = sorted(str(p) for p in (PROBE / "java").rglob("*.java"))
    subprocess.run([javac, "--release", "8", "-nowarn", "-encoding", "UTF-8", "-d", str(classes), *sources],
                   check=True, stdin=subprocess.DEVNULL)
    return classes


def probe_config(runtime):
    return {"settings": {
        "diagnostics.recordTape": True,
        "diagnostics.runtime": RUNTIME_SWITCH[runtime],
        "identity.skinDenick": False,
        # Features off by default, on so the probe reaches their bindings (the shop, /who, parties).
        "utilities.fastBuy": True,
        "utilities.autoWho": True,
        "utilities.partyChat": True,
    }}


def probe_uuid(name):
    """The probe's UUID for a player name: Java's UUID.nameUUIDFromBytes("probe:" + name), as Worlds.uuid."""
    b = bytearray(hashlib.md5(("probe:" + name).encode("utf-8")).digest())
    b[6] = (b[6] & 0x0F) | 0x30
    b[8] = (b[8] & 0x3F) | 0x80
    h = b.hex()
    return f"{h[:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:]}"


def probe_marks():
    """history/marks.json: ProbeBlue confirmed, so the world highlight (the RenderGlobal hook) is needed."""
    u = probe_uuid("ProbeBlue")
    return {"format": 2, "players": {u: {
        "name": "ProbeBlue", "uuid": u, "watch": False, "confirmed": True, "exempt": False,
        "added": 1766275200000.0, "confirmedAt": 1766275200000.0, "updated": 1766275200000.0,
        "reasons": ["KillAura"], "note": "", "confidenceAtConfirm": -1.0, "origin": "probe"}}}


def run_probe(args, classes, script):
    """Runs one script; returns (exit code, events, tape path or None, data folder)."""
    run_dir = args.work / f"{script}-{args.runtime}"
    if run_dir.exists():
        shutil.rmtree(run_dir)
    data = run_dir / "data"
    data.mkdir(parents=True)
    (data / "config.json").write_text(json.dumps(probe_config(args.runtime), indent=2), encoding="utf-8")
    (data / "history").mkdir()
    (data / "history" / "marks.json").write_text(json.dumps(probe_marks(), indent=2), encoding="utf-8")
    out = run_dir / "events.txt"
    env = dict(os.environ)
    env["VIGIL_DATA_DIR"] = str(data)
    java = jdk_tool("java")
    cmd = [java, "-Xcheck:jni", "-cp", str(classes), "vigilprobe.Probe",
           str(args.host), str(args.dll), script, str(out)]
    try:
        p = subprocess.run(cmd, env=env, cwd=str(run_dir), capture_output=True, text=True, timeout=180,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        code, stdout, stderr = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        code, stdout, stderr = -1, e.stdout or "", e.stderr or ""
    (run_dir / "java.out.txt").write_text(f"{stdout}\n--- stderr ---\n{stderr}", encoding="utf-8", errors="replace")
    events = out.read_text(encoding="utf-8").splitlines() if out.exists() else []
    tapes = sorted((data / "tapes").glob("*.vtape")) if (data / "tapes").exists() else []
    return code, events, (tapes[-1] if tapes else None), data


DLL_INIT_FAILED = 0xC0000142  # the process could not start (desktop resources): retried


def harness(args, *rest):
    for _ in range(3):
        p = subprocess.run([str(args.harness), *map(str, rest)], capture_output=True, text=True, timeout=600,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        if p.returncode & 0xFFFFFFFF != DLL_INIT_FAILED:
            break
    return p.returncode, p.stdout + p.stderr


def cmd_probe(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in (args.dll, args.host, args.harness):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)
    failures = 0
    for script in args.script or SCRIPTS:
        code, events, tape, data = run_probe(args, classes, script)
        if code == SKIP:
            print(f"SKIP {script}: no GL window")
            return SKIP
        tag = f"{script} ({args.runtime})"
        if code != 0:
            print(f"FAIL {tag}: the probe exited {code}; events: {events[-3:]}")
            failures += 1
            continue
        expected_file = EXPECTED / f"{script}.events.txt"
        if args.update_events:
            EXPECTED.mkdir(exist_ok=True)
            expected_file.write_text("".join(e + "\n" for e in events), encoding="utf-8", newline="\n")
        expected = expected_file.read_text(encoding="utf-8").splitlines() if expected_file.exists() else None
        if expected is None:
            print(f"FAIL {tag}: {expected_file} is missing (write it with --update-events)")
            failures += 1
            continue
        if events != expected:
            first = next((i for i, (a, b) in enumerate(zip(events, expected)) if a != b), min(len(events), len(expected)))
            got = events[first] if first < len(events) else "(no more events)"
            want = expected[first] if first < len(expected) else "(no more events)"
            print(f"FAIL {tag}: event {first + 1} differs: expected {want!r}, got {got!r}")
            failures += 1
            continue
        if not tape:
            print(f"FAIL {tag}: no tape was recorded")
            failures += 1
            continue
        rc, dump = harness(args, "dump", tape)
        if rc != 0:
            print(f"FAIL {tag}: the tape does not read (exit {rc:#x}): {dump.strip()[:400]}")
            failures += 1
            continue
        (tape.parent / (tape.stem + ".txt")).write_text(dump, encoding="utf-8")
        if "httpGet" in dump:
            print(f"FAIL {tag}: the probe made a network request")
            failures += 1
            continue
        rc, report = harness(args, "replay", tape, "--work", tape.parent.parent.parent / "replay")
        (tape.parent.parent.parent / "replay.txt").write_text(report, encoding="utf-8")
        brief = report.split("last 200 tape records")[0].strip().replace("\n", "; ")
        print(f"{'ok  ' if rc == 0 else 'FAIL'} {tag}: {len(events)} events; {brief}")
        failures += rc != 0
    return 1 if failures else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("probe")
    p.add_argument("--dll", type=Path, required=True)
    p.add_argument("--host", type=Path, required=True)
    p.add_argument("--harness", type=Path, required=True)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--script", action="append")
    p.add_argument("--runtime", choices=sorted(RUNTIME_SWITCH), default="cpp")
    p.add_argument("--update-events", action="store_true",
                   help="write each script's events to tests/probe-game/expected (review the change)")
    args = ap.parse_args()
    args.work = args.work.resolve()
    return cmd_probe(args)


if __name__ == "__main__":
    sys.exit(main())

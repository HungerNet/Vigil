#!/usr/bin/env python3
"""Runtime parity instruments (RUST_PLAN.md P9, P9_PLAN.md §4.4-§4.5).

  probe   the probe game (tests/probe-game): the product Vigil.dll in a real JVM over Java stand-ins,
          its runtime tape recorded, then strictly replayed through the Rust runtime
          (vigil-runtime-harness replay).

  shadow  the probe game with the C++ runtime driving and the live JNI shadow on (§4.3, V7 in the
          probe): no tape (the shadow does not run while one records); the events must equal the
          C++ runtime's expected events (the shadow never writes), and the shadow must neither
          stop, suspend nor write a difference file.

  runtime_parity.py probe --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                          --work <dir> [--script NAME ...] [--variant NAME ...] [--runtime cpp|rust]

Every script runs under every variant (§4.4): mcp (the real names), obfuscated (the confirmed
fallback names, tools/ci/probe_classes.py), missing-<member class>, and fault-<point> (a Java
exception or null at a chosen read or write; the idle script reaches none of them, so it skips
them). Each script and variant has its expected events in tests/probe-game/expected.

Every run has its own data folder under --work, named by VIGIL_DATA_DIR (G8): nothing reads or writes
the real %LOCALAPPDATA%\\Vigil. Identity lookups are off in the probe's configuration, and a tape that
holds a network request fails the run. Without a JDK (javac and java) the instrument exits 77.
"""
import argparse
import probe_classes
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
FAULTS = ["health-throws", "nethandler-null", "chat-throws", "scoreboard-null", "click-throws"]
VARIANTS = (["mcp", "obfuscated"] + [f"missing-{m}" for m in probe_classes.MISSING]
            + [f"fault-{f}" for f in FAULTS])
OBFUSCATION_MAP = ROOT / "docs" / "reference" / "mcp-obfuscation-map.json"
RUNTIME_SWITCH = {"cpp": 1, "rust": 2, "shadow": 1}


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


def variant_classes(work, classes, variant):
    """The compiled stand-ins for a variant: a renamed copy for obfuscated and missing-*."""
    if variant == "mcp" or variant.startswith("fault-"):
        return classes, []
    out = work / f"classes-{variant}"
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(classes, out)
    return out, probe_classes.apply_variant(out, variant, OBFUSCATION_MAP)


def probe_config(runtime):
    return {"settings": {
        "diagnostics.recordTape": runtime != "shadow",
        "diagnostics.jniShadow": runtime == "shadow",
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


def run_probe(args, classes, script, variant):
    """Runs one script; returns (exit code, events, tape path or None, data folder)."""
    run_dir = args.work / f"{script}.{variant}-{args.runtime}"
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
    fault = [f"-Dvigil.probe.fault={variant[len('fault-'):]}"] if variant.startswith("fault-") else []
    cmd = [java, "-Xcheck:jni", *fault, "-cp", str(classes), "vigilprobe.Probe",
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


def check_shadow(tag, data, n_events):
    """The live JNI shadow's verdict from what it leaves in the data folder (§4.3)."""
    log = (data / "logs" / "runtime.log").read_text(encoding="utf-8", errors="replace") \
        if (data / "logs" / "runtime.log").exists() else ""
    lines = [l.split("  ", 1)[-1] for l in log.splitlines() if "JNI shadow" in l]
    if not any("reads beside the C++ runtime" in l for l in lines):
        print(f"FAIL {tag}: the JNI shadow did not start")
        return 1
    bad = [l for l in lines if "stopped" in l or "suspended" in l or "could not start" in l]
    files = sorted((data / "shadow").glob("jni-difference-*.txt")) if (data / "shadow").exists() else []
    if bad or files:
        where = f"; {files[0]}" if files else ""
        print(f"FAIL {tag}: {bad[0] if bad else 'a difference'}{where}")
        return 1
    print(f"ok   {tag}: {n_events} events; the JNI shadow ran without a difference")
    return 0


def run_one(args, classes, script, variant):
    """Runs one script under one variant and checks it; returns 0, 1 (failed) or SKIP."""
    code, events, tape, data = run_probe(args, classes, script, variant)
    if code == SKIP:
        print(f"SKIP {script}: no GL window")
        return SKIP
    tag = f"{script} {variant} ({args.runtime})"
    if code != 0:
        print(f"FAIL {tag}: the probe exited {code}; events: {events[-3:]}")
        return 1
    if variant.startswith("fault-") and f"fault {variant[len('fault-'):]} fired" not in events:
        print(f"FAIL {tag}: the fault never fired")
        return 1
    name = f"{script}.events.txt" if variant == "mcp" else f"{script}.{variant}.events.txt"
    expected_file = EXPECTED / name
    if args.update_events:
        EXPECTED.mkdir(exist_ok=True)
        if args.runtime == "shadow":
            print(f"FAIL {tag}: expected events are written from the C++ runtime (probe --runtime cpp)")
            return 1
        expected_file.write_text("".join(e + "\n" for e in events), encoding="utf-8", newline="\n")
    expected = expected_file.read_text(encoding="utf-8").splitlines() if expected_file.exists() else None
    if expected is None:
        print(f"FAIL {tag}: {expected_file} is missing (write it with --update-events)")
        return 1
    if events != expected:
        first = next((i for i, (a, b) in enumerate(zip(events, expected)) if a != b), min(len(events), len(expected)))
        got = events[first] if first < len(events) else "(no more events)"
        want = expected[first] if first < len(expected) else "(no more events)"
        print(f"FAIL {tag}: event {first + 1} differs: expected {want!r}, got {got!r}")
        return 1
    if args.runtime == "shadow":
        return check_shadow(tag, data, len(events))
    if not tape:
        print(f"FAIL {tag}: no tape was recorded")
        return 1
    rc, dump = harness(args, "dump", tape)
    if rc != 0:
        print(f"FAIL {tag}: the tape does not read (exit {rc:#x}): {dump.strip()[:400]}")
        return 1
    (tape.parent / (tape.stem + ".txt")).write_text(dump, encoding="utf-8")
    if "httpGet" in dump:
        print(f"FAIL {tag}: the probe made a network request")
        return 1
    rc, report = harness(args, "replay", tape, "--work", tape.parent.parent.parent / "replay")
    (tape.parent.parent.parent / "replay.txt").write_text(report, encoding="utf-8")
    brief = report.split("last 200 tape records")[0].strip().replace("\n", "; ")
    print(f"{'ok  ' if rc == 0 else 'FAIL'} {tag}: {len(events)} events; {brief}")
    return 1 if rc else 0


def cmd_probe(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in (args.dll, args.host) + ((args.harness,) if args.harness else ()):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)
    failures = 0
    for variant in args.variant or VARIANTS:
        variant_dir, notes = variant_classes(args.work, classes, variant)
        for note in notes:
            print(f"     {variant}: {note}")
        for script in args.script or SCRIPTS:
            if variant.startswith("fault-") and script == "idle":
                continue
            result = run_one(args, variant_dir, script, variant)
            if result == SKIP:
                return SKIP
            failures += result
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
    p.add_argument("--variant", action="append", choices=VARIANTS)
    p.add_argument("--runtime", choices=sorted(RUNTIME_SWITCH), default="cpp")
    p.add_argument("--update-events", action="store_true",
                   help="write each script's events to tests/probe-game/expected (review the change)")
    s = sub.add_parser("shadow")
    for a in ("--dll", "--host", "--work"):
        s.add_argument(a, type=Path, required=True)
    s.add_argument("--script", action="append")
    s.add_argument("--variant", action="append", choices=VARIANTS)
    args = ap.parse_args()
    args.work = args.work.resolve()
    if args.cmd == "shadow":
        args.runtime, args.harness, args.update_events = "shadow", None, False
    return cmd_probe(args)


if __name__ == "__main__":
    sys.exit(main())

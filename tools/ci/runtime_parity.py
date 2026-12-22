#!/usr/bin/env python3
"""Runtime parity instruments (RUST_PLAN.md P9, P9_PLAN.md §4.4-§4.5).

  probe   the probe game (tests/probe-game): the product Vigil.dll in a real JVM over Java stand-ins,
          its runtime tape recorded, then strictly replayed through the Rust runtime
          (vigil-runtime-harness replay).

  shadow  the probe game with the C++ runtime driving and the live JNI shadow on (§4.3, V7 in the
          probe): no tape (the shadow does not run while one records); the events must equal the
          C++ runtime's expected events (the shadow never writes), and the shadow must neither
          stop, suspend nor write a difference file. Without CheckJNI: the shadow's cost budget
          (2 ms per pump) is a real game's.

  runtime_parity.py probe --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                          --work <dir> [--script NAME ...] [--variant NAME ...] [--runtime cpp|rust]

  failure the D11 failure policy (V14): the bedwars script with a panic planted in one runtime entry
          at a time (VIGIL_PROBE_PANIC) under the Rust runtime, then in the live JNI shadow (a refused
          write, a panic) under the C++ runtime. The game must run to its end every time; the runtime
          restarts once (exactly), stops at the second failure (an entry the script reaches every frame
          must stop), and then passes every window message to the game;
          the shadow stops alone and the game's events are the C++ runtime's. A panic in the start or the
          initialization of the Rust runtime (start, initialize) hands over to the C++ one, with its events.

  runtime_parity.py failure --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--entry NAME ...]

  perf    V15: the bedwars script's frame cost and world-pass cost, the C++ runtime against the Rust
          runtime (no recorder, no shadow, no CheckJNI), best of 5 each, alternating; the Rust runtime
          must be at most 1.10 x the C++ one, and at most 1.10 x the C++ cost frozen for this machine
          (tests/fixtures/runtime/perf.json, by renderer and processor; on another machine the cost is
          only reported). --frozen runs the Rust runtime alone; --freeze records the C++ cost of this
          machine. Reports Vigil.dll's size, imports and exports.

  runtime_parity.py perf --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--runs N]
                         [--frozen | --freeze]

  gl      V13: the world pass's GL drawing. The bedwars script with each frame's world pass drawn into a
          framebuffer object (a fixed camera and state, VigilProbeHost.dll): the pixels' digest, the
          digest of the GL state the pass left, and the pixels drawn. The Rust runtime's frames must
          equal the C++ runtime's in the same run; on the renderer the frozen fixture
          (tests/fixtures/runtime/highlight-gl.txt) was taken on, both must also equal it. Without
          framebuffer objects (GDI's GL 1.1) it exits 77.

  runtime_parity.py gl --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--update]

  replay  V5 without a JVM or a window: the frozen C++ tapes (tests/fixtures/runtime-reference), each
          refused unless its SHA-256 and size are tapes.txt's, then checked and strictly replayed; the
          entries and calls compared must be the manifest's. A file without a line, or a line without a
          file, fails.

  runtime_parity.py replay --harness <vigil-runtime-harness.exe> --work <dir> [--reference DIR]

  freeze  writes that reference from a probe --runtime cpp run's --work folder (every tape there has
          passed): the named runs, their header's command line (the recording machine's paths) blanked.
          Only from the commit the reference names; never to make replay pass.

  runtime_parity.py freeze --harness <vigil-runtime-harness.exe> --work <dir> --tapes <probe work dir>
                           --run SCRIPT.VARIANT [...] [--reference DIR]

  live    V6 and V8, on tapes of the real game (docs/LIVE_VALIDATION.md §6.11): --tapes holds one folder per
          Lunar Client build. Each tape is checked and strictly replayed (a tape of the Rust runtime twice,
          with the same outcome), and the members both builds and both runtimes found are compared. Then it
          lists what no tape of a build reached. It prints no name, chat or address; the details go to
          --work, which is as private as the tapes: never inside the repository.

  runtime_parity.py live --harness <vigil-runtime-harness.exe> --work <dir> --tapes <dir>

Every script runs under every variant (§4.4): mcp (the real names), obfuscated (the confirmed
fallback names, tools/ci/probe_classes.py) and missing-<member class>; fault-<point> (a Java
exception or null at a chosen read or write) runs the scripts that reach the point (FAULTS);
jni-<seed> (asked for by name) lets calls into Java fail all over the runtime, chosen by the seed
(vigil-jni/src/plant.rs): what reaches the game then depends on the failures, so only the strict replay
is compared. Each
script has its expected events in tests/probe-game/expected, and a variant its own where they differ;
likewise the C++ runtime's CheckJNI warning kinds (V9: no other runtime may add a kind). The runs
share nothing (each has its own process, window, handshake names and data folder), so --jobs of
them go at once; the shadow's go one at a time, for its cost budget. Every tape is checked by
`vigil-runtime-harness check` (its structure and JNI hygiene, §4.2) before its strict replay.
--runtime plain runs the C++ runtime without the recorder: its events must be the recording run's
(V3, the recorder's transparency).

Every run has its own data folder under --work, named by VIGIL_DATA_DIR (G8): nothing reads or writes
the real %LOCALAPPDATA%\\Vigil. Identity lookups are off in the probe's configuration, and a tape that
holds a network request fails the run. Without a JDK (javac and java) the instrument exits 77.
"""
import argparse
import probe_classes
import hashlib
import json
import lzma
import os
import re
import shutil
import struct
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROBE = ROOT / "tests" / "probe-game"
EXPECTED = PROBE / "expected"  # <script>.events.txt: what reaches the game, whichever runtime drives (V3)
SKIP = 77
SCRIPTS = ["idle", "bedwars", "lobby", "queue", "commands", "match"]
# Each fault, and the scripts that reach its point.
FAULTS = {"health-throws": ["bedwars", "match"], "nethandler-null": ["bedwars", "match"],
          "chat-throws": ["bedwars", "commands", "match"], "scoreboard-null": ["bedwars", "queue"],
          "click-throws": ["bedwars"], "send-throws": ["bedwars"], "screen-throws": ["commands"],
          "json-throws": ["match"], "sound-throws": ["match"]}
VARIANTS = (["mcp", "obfuscated"] + [f"missing-{m}" for m in probe_classes.MISSING]
            + [f"fault-{f}" for f in FAULTS])
OBFUSCATION_MAP = ROOT / "docs" / "reference" / "mcp-obfuscation-map.json"
# cpp and rust record a tape; plain is the C++ runtime with neither the recorder nor the shadow (V3: its
# events must equal the recording run's); shadow is the probe's shadow subcommand.
# diagnostics.runtime of each: None leaves it out, as a new install does; 0, 2 and no setting are the Rust runtime.
RUNTIME_SWITCH = {"cpp": 1, "rust": None, "plain": 1, "shadow": 1, "failure": 0, "takeover": None,
                  "perf-cpp": 1, "perf-rust": 2, "gl-cpp": 1, "gl-rust": 2}
# What vigil.log says of the runtime that drives (platform/dllmain.cpp).
RUST_DRIVES = "the Rust runtime drives"
CPP_DRIVES = "the C++ runtime drives"
PERF_LIMIT = 1.10  # V15: Rust at most 1.10 x C++
JOBS = max(1, min(8, (os.cpu_count() or 2) // 2))  # a probe run is a JVM drawing 60 frames a second, then a replay
# The runtime entries (game/failure.rs), and the shadow's own planted failures (the C++ runtime drives).
ENTRIES = ["pump", "render-entities", "install-render-global", "swap-buffers", "window-message",
           "client-pump", "schedule-pump"]
# The Rust runtime fails before it drives: the C++ one takes over (V14), and vigil.log says why.
TAKEOVERS = {"start": "the Rust runtime could not be installed", "initialize": "the Rust runtime could not initialize"}
SHADOW_PLANTS = {"shadow-write": "refused", "shadow-panic": "a panic in"}
# V14: the entries the script reaches every frame: a panic planted there fails again, so the runtime stops.
EVERY_FRAME = {"pump", "render-entities", "swap-buffers", "window-message", "schedule-pump"}
REFERENCE = ROOT / "tests" / "fixtures" / "runtime-reference"  # the C++ runtime's tapes and tapes.txt
HIGHLIGHT_GL = ROOT / "tests" / "fixtures" / "runtime" / "highlight-gl.txt"  # V13, recorded from C++
PERF = ROOT / "tests" / "fixtures" / "runtime" / "perf.json"  # V15, the C++ runtime's cost by machine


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
    if variant == "mcp" or variant.startswith(("fault-", "jni-")):
        return classes, []
    out = work / f"classes-{variant}"
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(classes, out)
    return out, probe_classes.apply_variant(out, variant, OBFUSCATION_MAP)


# The scripts after bedwars reach what is off by default: every utility and its shortcut (F6 to F9), and the
# match briefing in chat; without the first-run introduction, which covers the menu in bedwars.
MORE_SETTINGS = {"utilities.partyQueue": True, "utilities.autoWho.key": 0x75, "utilities.fastBuy.key": 0x76,
                 "utilities.partyChat.key": 0x77, "utilities.partyQueue.key": 0x78, "alerts.briefing": 2,
                 "ui.onboarded": True}


def probe_config(runtime, script):
    return {"settings": {
        "diagnostics.recordTape": runtime in ("cpp", "rust"),  # failure: the Rust runtime, no recorder
        "diagnostics.jniShadow": runtime == "shadow",
        **({} if RUNTIME_SWITCH[runtime] is None else {"diagnostics.runtime": RUNTIME_SWITCH[runtime]}),
        "identity.skinDenick": False,
        # Features off by default, on so the probe reaches their bindings (the shop, /who, parties).
        "utilities.fastBuy": True,
        "utilities.autoWho": True,
        "utilities.partyChat": True,
        **(MORE_SETTINGS if script not in ("idle", "bedwars") else {}),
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


def check_driver(data, runtime):
    """Raises when another runtime drove than the run is of: the C++ one takes over from a Rust runtime that
    cannot start, and gives the same events."""
    log = data / "logs" / "vigil.log"
    if not log.exists():
        return  # the game did not get that far; the caller sees it
    said = [m for m in (RUST_DRIVES, CPP_DRIVES) if m in log.read_text(encoding="utf-8", errors="replace")]
    if runtime == "takeover":  # "initialize" fails after "the Rust runtime drives"
        said = said[-1:]
    if said != [CPP_DRIVES if RUNTIME_SWITCH[runtime] == 1 or runtime == "takeover" else RUST_DRIVES]:
        raise RuntimeError(f"{runtime}: another runtime drove ({said}); see {log}")


def run_probe(args, classes, script, variant, panic=None):
    """Runs one script; returns (exit code, events, tape path or None, data folder)."""
    attempt = getattr(args, "attempt", 1)  # a repeated run keeps the stalled one's files
    run_dir = args.work / (f"{script}.{variant}-{args.runtime}{'.' + panic if panic else ''}"
                           f"{f'.attempt-{attempt}' if attempt > 1 else ''}")
    if run_dir.exists():
        shutil.rmtree(run_dir)
    data = run_dir / "data"
    data.mkdir(parents=True)
    (data / "config.json").write_text(json.dumps(probe_config(args.runtime, script), indent=2), encoding="utf-8")
    (data / "history").mkdir()
    (data / "history" / "marks.json").write_text(json.dumps(probe_marks(), indent=2), encoding="utf-8")
    out = run_dir / "events.txt"
    env = dict(os.environ)
    env["VIGIL_DATA_DIR"] = str(data)
    env.pop("VIGIL_PROBE_PANIC", None)
    if panic:
        env["VIGIL_PROBE_PANIC"] = panic
    env.pop("VIGIL_PROBE_JNI_FAULTS", None)
    if variant.startswith("jni-"):
        env["VIGIL_PROBE_JNI_FAULTS"] = variant[len("jni-"):]
    java = jdk_tool("java")
    fault = [f"-Dvigil.probe.fault={variant[len('fault-'):]}"] if variant.startswith("fault-") else []
    # The shadow's 2 ms budget is a real game's: no CheckJNI, which slows every JNI call (V9 is the
    # recording and plain runs').
    timed = args.runtime.startswith("perf-")
    gl = args.runtime.startswith("gl-")
    checkjni = [] if args.runtime == "shadow" or timed or gl else ["-Xcheck:jni"]
    if getattr(args, "frame_ms", None):
        fault = fault + [f"-Dvigil.probe.frameMs={args.frame_ms}"]
    if getattr(args, "stall", None) and attempt == 1:
        fault = fault + ["-Dvigil.probe.stallTick={}".format(args.stall[0]), "-Dvigil.probe.stallMs={}".format(args.stall[1])]
    if timed:
        fault = fault + [f"-Dvigil.probe.timing={run_dir / 'timing.txt'}"]
    if gl:
        fault = fault + [f"-Dvigil.probe.gl={run_dir / 'gl.txt'}"]
    # A runtime stopped before it signals ready (V14) leaves the game running: the script goes on.
    if args.runtime == "failure" or variant.startswith("jni-"):
        fault += ["-Dvigil.probe.readyWait=15", "-Dvigil.probe.goOn=true"]
    cmd = [java, *checkjni, *fault, "-cp", str(classes), "vigilprobe.Probe",
           str(args.host), str(args.dll), script, str(out)]
    try:
        p = subprocess.run(cmd, env=env, cwd=str(run_dir), capture_output=True, text=True, timeout=180,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        code, stdout, stderr = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        code, stdout, stderr = -1, e.stdout or "", e.stderr or ""
    (run_dir / "java.out.txt").write_text(f"{stdout}\n--- stderr ---\n{stderr}", encoding="utf-8", errors="replace")
    events = out.read_text(encoding="utf-8").splitlines() if out.exists() else []
    events = comparable(events)
    check_driver(data, args.runtime)
    tapes = sorted((data / "tapes").glob("*.vtape")) if (data / "tapes").exists() else []
    return code, events, (tapes[-1] if tapes else None), data


# Every script and variant gives its events at --frame-ms 150. Vigil's timers count real time, so after a longer
# pause than this between two frames the events prove nothing: such a run is repeated alone (cmd_probe).
SLOW_MS = 200
RETRY = 75
ATTEMPTS = 3
LONGEST = re.compile(r"^longest frame (\d+) ms", re.M)


def longest_frame(run_dir):
    m = LONGEST.search((run_dir / "java.out.txt").read_text(encoding="utf-8", errors="replace"))
    return int(m.group(1)) if m else 0


BRIEFING = "chat [Vigil] Match briefing"  # the one line on a wall-clock timer
ALERT = re.compile(r"chat \[Vigil\] [\u25c6\u26a0] ")  # an alert's line; its click and its sound follow it


def comparable(events):
    """The events without what the machine's speed decides (runs must agree at any --frame-ms); the strict
    replay compares each number and place exactly. An alert's confidence decays with the time between its
    ticks; the briefing comes 3 s of real time into a game, wherever the script is by then, and counts the
    players seen until then (it goes last here); alerts of two checks one right after the other are sorted."""
    events = [re.sub(r"\b\d+%", "N%", re.sub(r"\b\d+ players:", "N players:", e)) for e in events]
    briefings = [e for e in events if e.startswith(BRIEFING)]
    out, alerts = [], []
    for e in [e for e in events if not e.startswith(BRIEFING)] + [None]:
        if e is not None and ALERT.match(e):
            alerts.append([e])
        elif e is not None and alerts and e.startswith(("chat-click ", "sound ")):
            alerts[-1].append(e)
        else:
            out += [line for block in sorted(alerts) for line in block]
            alerts = []
            if e is not None:
                out.append(e)
    return out + briefings
DLL_INIT_FAILED = 0xC0000142  # the process could not start (desktop resources): retried


def harness(args, *rest):
    for _ in range(3):
        p = subprocess.run([str(args.harness), *map(str, rest)], capture_output=True, text=True, timeout=600,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        if p.returncode & 0xFFFFFFFF != DLL_INIT_FAILED:
            break
    return p.returncode, p.stdout + p.stderr


CHECKJNI = re.compile(r"^(WARNING|FATAL ERROR) in native method: (.*)$")


def checkjni_kinds(java_out):
    """The CheckJNI warning kinds of a run (V9): the message, with the JNI function's V/A/plain
    variant folded (the C++ runtime calls CallIntMethodV where the Rust one calls CallIntMethodA)."""
    kinds = set()
    for line in java_out.splitlines():
        m = CHECKJNI.match(line.strip())
        if m:
            kinds.add(re.sub(r"\b(\w+Method)[VA]\b", r"\1", re.sub(r"0x[0-9a-fA-F]+", "0x?", m.group(0))))
    return kinds


def expected_lines(script, variant, kind):
    """The expected lines (kind: events or checkjni) of a script under a variant: the variant's own file
    where it has one, else the script's. None: neither exists."""
    for name in (f"{script}.{variant}.{kind}.txt", f"{script}.{kind}.txt"):
        if (EXPECTED / name).exists():
            lines = (EXPECTED / name).read_text(encoding="utf-8").splitlines()
            return comparable(lines) if kind == "events" else lines
    return None


def update_expected(script, variant, kind, lines):
    """Records the expected lines: the script's from mcp, a variant's only where they differ from those."""
    EXPECTED.mkdir(exist_ok=True)
    base = EXPECTED / f"{script}.{kind}.txt"
    f = base if variant == "mcp" else EXPECTED / f"{script}.{variant}.{kind}.txt"
    if variant != "mcp" and base.exists() and base.read_text(encoding="utf-8").splitlines() == lines:
        f.unlink(missing_ok=True)
        return
    f.write_text("".join(l + "\n" for l in lines), encoding="utf-8", newline="\n")


def check_checkjni(args, say, tag, run_dir, script, variant):
    """No CheckJNI warning kind that the C++ runtime's run of the same script and variant has not."""
    java_out = (run_dir / "java.out.txt").read_text(encoding="utf-8", errors="replace")
    kinds = checkjni_kinds(java_out)
    if args.update_events:
        update_expected(script, variant, "checkjni", sorted(kinds))
    baseline = expected_lines(script, variant, "checkjni")
    if baseline is None:
        say(f"FAIL {tag}: no {script}.checkjni.txt (write it with probe --runtime cpp --update-events)")
        return 1
    new = sorted(kinds - set(baseline))
    if new:
        say(f"FAIL {tag}: a CheckJNI warning kind the C++ runtime does not have: {new[0]}")
        return 1
    return 0


def check_shadow(say, tag, data, n_events):
    """The live JNI shadow's verdict from what it leaves in the data folder (§4.3)."""
    log = (data / "logs" / "runtime.log").read_text(encoding="utf-8", errors="replace") \
        if (data / "logs" / "runtime.log").exists() else ""
    lines = [l.split("  ", 1)[-1] for l in log.splitlines() if "JNI shadow" in l]
    if not any("reads beside the C++ runtime" in l for l in lines):
        say(f"FAIL {tag}: the JNI shadow did not start")
        return 1
    bad = [l for l in lines if "stopped" in l or "suspended" in l or "could not start" in l]
    files = sorted((data / "shadow").glob("jni-difference-*.txt")) if (data / "shadow").exists() else []
    if bad or files:
        where = f"; {files[0]}" if files else ""
        say(f"FAIL {tag}: {bad[0] if bad else 'a difference'}{where}")
        return 1
    # V15: the shadow's cost beside the C++ runtime's reads, the same pumps (logged once, at pump 100).
    cost = [l for l in lines if l.startswith("JNI shadow cost:")]
    m = re.search(r"Rust/C\+\+ ([0-9.]+)\)", cost[0]) if cost else None
    if not m:
        say(f"FAIL {tag}: the JNI shadow logged no cost (V15)")
        return 1
    ratio = float(m.group(1))
    if ratio > PERF_LIMIT:
        say(f"FAIL {tag}: {cost[0]} (at most {PERF_LIMIT:.2f}, V15)")
        return 1
    say(f"ok   {tag}: {n_events} events; the JNI shadow ran without a difference; Rust/C++ read cost {ratio:.2f}")
    return 0


def check_jni_faults(args, say, tag, tape, run_dir):
    """A run with planted JNI failures: the runtime saw some, and its tape replays strictly."""
    if not tape:
        say(f"FAIL {tag}: no tape was recorded")
        return 1
    _, hygiene = harness(args, "check", tape)
    (run_dir / "check.txt").write_text(hygiene, encoding="utf-8")
    m = re.search(r"(\d+) exceptions", hygiene)
    if not m or int(m.group(1)) == 0:
        say(f"FAIL {tag}: no planted failure was seen: {hygiene.strip()[:300]}")
        return 1
    untidy = sum(1 for l in hygiene.splitlines() if l.startswith("FAIL"))
    rc, report = harness(args, "replay", tape, "--work", run_dir / "replay")
    (run_dir / "replay.txt").write_text(report, encoding="utf-8")
    brief = report.split("last 200 tape records")[0].strip().replace("\n", "; ")
    say(f"{'ok  ' if rc == 0 else 'FAIL'} {tag}: {m.group(1)} planted exceptions seen"
        f"{f', {untidy} calls with one pending' if untidy else ''}; {brief}")
    return 1 if rc else 0


def run_one(args, say, classes, script, variant):
    """Runs one script under one variant and checks it; returns 0, 1 (failed) or SKIP. say takes its lines."""
    code, events, tape, data = run_probe(args, classes, script, variant)
    if code == SKIP:
        say(f"SKIP {script}: no GL window")
        return SKIP
    tag = f"{script} {variant} ({args.runtime})"
    if code != 0:
        say(f"FAIL {tag}: the probe exited {code}; events: {events[-3:]}")
        return 1
    if variant.startswith("fault-") and f"fault {variant[len('fault-'):]} fired" not in events:
        say(f"FAIL {tag}: the fault never fired")
        return 1
    if variant.startswith("jni-"):
        return check_jni_faults(args, say, tag, tape, data.parent)
    if args.update_events:
        if args.runtime != "cpp":
            say(f"FAIL {tag}: expected events are written from the C++ runtime (probe --runtime cpp)")
            return 1
        update_expected(script, variant, "events", events)
    expected = expected_lines(script, variant, "events")
    if expected is None:
        say(f"FAIL {tag}: no {script}.events.txt (write it with --update-events)")
        return 1
    if events != expected:
        first = next((i for i, (a, b) in enumerate(zip(events, expected)) if a != b), min(len(events), len(expected)))
        got = events[first] if first < len(events) else "(no more events)"
        want = expected[first] if first < len(expected) else "(no more events)"
        slow = longest_frame(data.parent)
        if slow > SLOW_MS and args.attempt < ATTEMPTS:
            # Slow or not, the Rust runtime must do what this tape says.
            rc, report = harness(args, "replay", tape, "--work", data.parent / "replay") if tape else (0, "")
            if rc == 0:
                say(f"     {tag}: the machine stalled for {slow} ms and event {first + 1} differs "
                    f"({got!r}); {'its tape replays; ' if tape else ''}repeated alone")
                return RETRY
            (data.parent / "replay.txt").write_text(report, encoding="utf-8")
            say(f"FAIL {tag}: {report.split('last 200 tape records')[0].strip()[:600]}")
            return 1
        say(f"FAIL {tag}: event {first + 1} differs: expected {want!r}, got {got!r}"
            f"{f' (after a {slow} ms stall, {args.attempt} times)' if slow > SLOW_MS else ''}")
        return 1
    if args.runtime != "shadow" and check_checkjni(args, say, tag, data.parent, script, variant):
        return 1
    if args.runtime == "shadow":
        return check_shadow(say, tag, data, len(events))
    if args.runtime == "plain":
        say(f"ok   {tag}: {len(events)} events, as with the recorder on (V3)")
        return 0
    if not tape:
        say(f"FAIL {tag}: no tape was recorded")
        return 1
    rc, dump = harness(args, "dump", tape)
    if rc != 0:
        say(f"FAIL {tag}: the tape does not read (exit {rc:#x}): {dump.strip()[:400]}")
        return 1
    (tape.parent / (tape.stem + ".txt")).write_text(dump, encoding="utf-8")
    if "httpGet" in dump:
        say(f"FAIL {tag}: the probe made a network request")
        return 1
    rc, hygiene = harness(args, "check", tape)
    if rc != 0:
        bad = [l for l in hygiene.splitlines() if l.startswith("FAIL")]
        say(f"FAIL {tag}: {bad[0] if bad else hygiene.strip()[:400]}")
        return 1
    rc, report = harness(args, "replay", tape, "--work", tape.parent.parent.parent / "replay")
    (tape.parent.parent.parent / "replay.txt").write_text(report, encoding="utf-8")
    brief = report.split("last 200 tape records")[0].strip().replace("\n", "; ")
    say(f"{'ok  ' if rc == 0 else 'FAIL'} {tag}: {len(events)} events; {brief}")
    return 1 if rc else 0


def probe_variant(name):
    if name in VARIANTS or re.fullmatch(r"jni-\d+", name):
        return name
    raise argparse.ArgumentTypeError(f"no variant {name!r}")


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
    runs = []
    for variant in args.variant or VARIANTS:
        variant_dir, notes = variant_classes(args.work, classes, variant)
        for note in notes:
            print(f"     {variant}: {note}")
        reached = FAULTS[variant[len("fault-"):]] if variant.startswith("fault-") else SCRIPTS
        runs += [(variant_dir, script, variant) for script in args.script or SCRIPTS if script in reached]

    def one(run):
        lines = []
        return run_one(args, lines.append, *run), lines

    results = []
    again = []
    args.attempt = 1
    # Updating writes a script's own lines (mcp) before the variants compare theirs with them.
    first = [r for r in runs if args.update_events and r[2] == "mcp"]
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for batch in (first, [r for r in runs if r not in first]):
            for run, (result, lines) in zip(batch, pool.map(one, batch)):
                print("\n".join(lines), flush=True)
                if result == RETRY:
                    again.append(run)
                else:
                    results.append(result)
    while again:
        args.attempt += 1
        repeat, again = again, []
        for run in repeat:
            result, lines = one(run)
            print("\n".join(lines), flush=True)
            if result == RETRY:
                again.append(run)
            else:
                results.append(result)
    if SKIP in results:
        return SKIP
    return 1 if any(results) else 0


MANIFEST = "tapes.txt"
TAPE_MAGIC = b"VTAPE1\r\n"
REPLAYED = re.compile(r"^(\w+) tape: (\d+) entries, (\d+) outward calls compared", re.M)


def replay_tape(args, name, raw):
    """Checks and strictly replays one tape (bytes); returns (runtime, entries, calls), or the failure's text."""
    work = args.work / name
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    tape = work / f"{name}.vtape"
    tape.write_bytes(raw)
    rc, out = harness(args, "check", tape)
    if rc != 0:
        return next((l for l in out.splitlines() if l.startswith("FAIL")), out.strip()[:400])
    rc, out = harness(args, "replay", tape, "--work", work / "replay")
    if rc != 0:
        (work / "replay.txt").write_text(out, encoding="utf-8")
        return f"{out.split('last 200 tape records')[0].strip()[:600]}\n     (all of it: {work / 'replay.txt'})"
    m = REPLAYED.search(out)
    shutil.rmtree(work)
    return (m.group(1), int(m.group(2)), int(m.group(3))) if m else f"no counts in: {out.strip()[:200]}"


def read_manifest(reference):
    """tapes.txt: {name: (sha256, bytes, entries, calls)}; '#' lines are comments."""
    tapes = {}
    for line in (reference / MANIFEST).read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            name, sha, size, entries, calls = line.split()
            tapes[name] = (sha, int(size), int(entries), int(calls))
    return tapes


def cmd_replay(args):
    manifest = read_manifest(args.reference)
    files = {f.name[:-len(".vtape.xz")] for f in args.reference.glob("*.vtape.xz")}
    odd = [f"{n}: in {MANIFEST} without its tape" for n in sorted(set(manifest) - files)]
    odd += [f"{n}: a tape without its line in {MANIFEST}" for n in sorted(files - set(manifest))]
    if odd or not manifest:
        print("\n".join(f"FAIL {o}" for o in odd) or f"FAIL {MANIFEST} names no tape")
        return 1

    def one(name):
        sha, size, entries, calls = manifest[name]
        try:
            raw = lzma.decompress((args.reference / f"{name}.vtape.xz").read_bytes())
        except lzma.LZMAError as e:
            return f"FAIL {name}: refused: {e}", 0
        if len(raw) != size or hashlib.sha256(raw).hexdigest() != sha:
            return f"FAIL {name}: refused: not the recorded tape (its SHA-256 or size is not {MANIFEST}'s)", 0
        r = replay_tape(args, name, raw)
        if isinstance(r, str):
            return f"FAIL {name}: {r}", 0
        if r != ("cpp", entries, calls):
            return f"FAIL {name}: compared {r[1]} entries and {r[2]} calls of a {r[0]} tape, not {entries} and {calls}", 0
        return f"ok   {name}: {entries} entries, {calls} calls equal to the C++ runtime's", calls

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(one, sorted(manifest)))
    print("\n".join(r[0] for r in results))
    failed = sum(1 for r in results if not r[1])
    print(f"{'FAIL' if failed else 'ok'}: {len(results) - failed} of {len(results)} frozen C++ tapes replayed; "
          f"{sum(r[1] for r in results)} calls compared")
    return 1 if failed else 0


def cmd_freeze(args):
    lines = []

    def one(run):
        tapes = sorted((args.tapes / f"{run}-cpp" / "data" / "tapes").glob("*.vtape"))
        if len(tapes) != 1:
            return f"FAIL {run}: {len(tapes)} tapes in {args.tapes}", None
        raw = tapes[0].read_bytes()
        size = struct.unpack_from("<I", raw, len(TAPE_MAGIC))[0] if raw.startswith(TAPE_MAGIC) else 0
        at = len(TAPE_MAGIC) + 4
        header = raw[at:at + size].decode("utf-8")
        blank, n = re.subn(r'"commandLine":"(?:[^"\\]|\\.)*"', '"commandLine":""', header)
        if n != 1 or '"runtime":"cpp"' not in header:
            return f"FAIL {run}: not a C++ runtime tape's header", None
        head = blank.encode("utf-8")
        raw = TAPE_MAGIC + struct.pack("<I", len(head)) + head + raw[at + size:]
        home = os.environ.get("USERPROFILE", "")
        spellings = {home, home.replace("\\", "/"), home.replace("\\", "\\\\")} if home else set()
        if any(s.lower().encode(e) in raw.lower() for s in spellings for e in ("utf-8", "utf-16-le")):
            return f"FAIL {run}: the tape holds this machine's user folder", None
        r = replay_tape(args, run, raw)
        if isinstance(r, str):
            return f"FAIL {run}: {r}", None
        packed = lzma.compress(raw, preset=9 | lzma.PRESET_EXTREME)
        return (f"ok   {run}: {len(raw)} bytes, {len(packed)} packed",
                (run, packed, f"{run} {hashlib.sha256(raw).hexdigest()} {len(raw)} {r[1]} {r[2]}", blank))

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(one, sorted(set(args.run))))
    print("\n".join(r[0] for r in results))
    if any(r[1] is None for r in results):
        return 1
    builds = {re.search(r'"vigil":"([^"]*)","build":"([^"]*)"', r[1][3]).groups() for r in results}
    if len(builds) != 1:
        print(f"FAIL the tapes are from {len(builds)} builds: {sorted(builds)}")
        return 1
    args.reference.mkdir(parents=True, exist_ok=True)
    for f in args.reference.glob("*.vtape.xz"):
        f.unlink()
    for _, (run, packed, line, _) in results:
        (args.reference / f"{run}.vtape.xz").write_bytes(packed)
        lines.append(line)
    version, build = builds.pop()
    text = (f"# The C++ runtime's tapes: Vigil {version}, build {build} (README.md)\n"
            "# run, SHA-256 of the tape, bytes, entries, outward calls compared\n" + "".join(l + "\n" for l in lines))
    (args.reference / MANIFEST).write_text(text, encoding="utf-8", newline="\n")
    print(f"ok: {len(lines)} tapes frozen in {args.reference}")
    return 0


def live_tape(args, tape):
    """One tape of the real game: its lines to print, its summary's facts and whether it passed."""
    build = tape.relative_to(args.tapes).parts[0] if tape.parent != args.tapes else "-"
    work = args.work / build / tape.stem
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    problems = []

    def step(name, *cmd):
        rc, out = harness(args, *cmd)
        (work / f"{name}.txt").write_text(out, encoding="utf-8")
        if rc != 0:
            problems.append(f"{name} (private: {work / name}.txt)")
        return out

    step("check", "check", tape)
    facts = [tuple(l.split("\t")) for l in step("summary", "summary", tape).splitlines()]
    runtime, version = next((f[1:3] for f in facts if f[0] == "tape"), ("?", "?"))
    span = next((f"{f[1]} s, {f[2]}" for f in facts if f[0] == "span"), "?")
    m = REPLAYED.search(step("replay", "replay", tape, "--work", work / "replay"))
    if runtime == "rust":
        step("replay-again", "replay", tape, "--work", work / "replay-again")
        same = (work / "replay.txt").read_bytes() == (work / "replay-again.txt").read_bytes()
        if not same or tree_digests(work / "replay") != tree_digests(work / "replay-again"):
            problems.append(f"two replays differ (private: {work})")
    counts = f"{m.group(2)} entries, {m.group(3)} calls compared" if m else "nothing compared"
    line = f"{'FAIL' if problems else 'ok  '} {build} {tape.stem} ({runtime}, {version}, {span}): {counts}"
    return [line] + [f"       {p}" for p in problems], (build, runtime), facts, not problems


def tree_digests(root):
    return {f.relative_to(root).as_posix(): hashlib.sha256(f.read_bytes()).hexdigest()
            for f in root.rglob("*") if f.is_file()}


def cmd_live(args):
    args.tapes = args.tapes.resolve()
    tapes = sorted(args.tapes.rglob("*.vtape"))
    if not tapes:
        print(f"FAIL no tape in {args.tapes}")
        return 1
    if ROOT in (args.work, *args.work.parents):
        print("FAIL --work is inside the repository: its files would hold names and chat")
        return 1
    failed, members, reached, runtimes = 0, {}, {}, {}
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for lines, (build, runtime), facts, ok in pool.map(lambda t: live_tape(args, t), tapes):
            print("\n".join(lines), flush=True)
            failed += not ok
            runtimes.setdefault(build, set()).add(runtime)
            for kind, *f in facts:
                if kind == "member":
                    found = members.setdefault(tuple(f[:-1]), {})
                    found[(build, runtime)] = found.get((build, runtime), False) or f[-1] == "found"
                elif kind == "reached":
                    seen = reached.setdefault(build, {})
                    seen[f[0]] = seen.get(f[0], 0) + int(f[1])
    odd = {m: found for m, found in members.items() if len(set(found.values())) > 1}
    for m, found in sorted(odd.items()):
        where = ", ".join(f"{b} {r}: {'found' if ok else 'missing'}" for (b, r), ok in sorted(found.items()))
        print(f"FAIL member {' '.join(x for x in m if x)}: {where}")
    print(f"{'FAIL' if odd else 'ok  '} {len(members)} members looked up, {len(odd)} found in one place and not in another")
    for build, seen in sorted(reached.items()):
        never = [label for label, n in sorted(seen.items()) if n == 0]
        print(f"note {build} ({', '.join(sorted(runtimes[build]))}): on no tape: {'; '.join(never) or 'nothing is missing'}")
    print(f"{'FAIL' if failed or odd else 'ok'}: {len(tapes) - failed} of {len(tapes)} tapes pass, "
          f"from {len(runtimes)} build folder{'s' if len(runtimes) != 1 else ''}")
    return 1 if failed or odd else 0


def run_takeover(args, print, classes, panic):
    """A failure before the Rust runtime drives (V14); returns 0, 1 or SKIP. print takes its lines."""
    args = argparse.Namespace(**{**vars(args), "runtime": "takeover"})
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp", panic)
    tag = f"bedwars {panic} (rust, then cpp)"
    if code == SKIP:
        print(f"SKIP {tag}: no GL window")
        return SKIP
    log = (data / "logs" / "vigil.log").read_text(encoding="utf-8", errors="replace").splitlines()
    why = [l for l in log if CPP_DRIVES in l]
    if len(why) != 1 or TAKEOVERS[panic] not in why[0] or sum(" loaded from " in l for l in log) != 1:
        print(f"FAIL {tag}: vigil.log does not say once that the C++ runtime took over: {log}")
        return 1
    if code != 0 or events != expected_lines("bedwars", "mcp", "events"):
        print(f"FAIL {tag}: exit {code}; the game's events are not the C++ runtime's; last: {events[-3:]}")
        return 1
    print(f"ok   {tag}: the C++ runtime took over; {len(events)} events, its own")
    return 0


def run_failure(args, print, classes, panic):
    """One planted failure (V14); returns 0, 1 or SKIP. print takes its lines."""
    if panic in TAKEOVERS:
        return run_takeover(args, print, classes, panic)
    shadow = panic in SHADOW_PLANTS
    args = argparse.Namespace(**{**vars(args), "runtime": "shadow" if shadow else "failure"})
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp", panic)
    tag = f"bedwars {panic} ({'cpp, the JNI shadow' if shadow else 'rust'})"
    if code == SKIP:
        print(f"SKIP {tag}: no GL window")
        return SKIP
    if code != 0 or "done" not in events:
        print(f"FAIL {tag}: the game did not run to its end (exit {code}); events: {events[-3:]}")
        return 1
    log = (data / "logs" / "runtime.log").read_text(encoding="utf-8", errors="replace") \
        if (data / "logs" / "runtime.log").exists() else ""
    if shadow:
        expected = expected_lines("bedwars", "mcp", "events")
        stops = [l for l in log.splitlines() if "JNI shadow stopped" in l]
        if not stops or SHADOW_PLANTS[panic] not in stops[0]:
            print(f"FAIL {tag}: the shadow did not stop on its failure: {stops[:1]}")
            return 1
        if "the runtime failed" in log:
            print(f"FAIL {tag}: the shadow's failure reached the runtime")
            return 1
        if events != expected:
            print(f"FAIL {tag}: the game's events are not the C++ runtime's")
            return 1
        print(f"ok   {tag}: the shadow stopped alone ({stops[0].split('JNI shadow stopped: ')[-1]}); "
              f"{len(events)} events, the C++ runtime's")
        return 0
    restarts = log.count("the runtime failed in ")
    stops = log.count("the runtime failed again in ")
    restarted = f"the runtime failed in {panic} " in log
    stopped = stops > 0
    if not restarted:
        print(f"FAIL {tag}: no restart in the log (was the entry reached?)")
        return 1
    # D11: one restart, then a stop at the next failure (every frame's entries fail again).
    if restarts != 1 or stops > 1 or (panic in EVERY_FRAME and not stopped):
        print(f"FAIL {tag}: {restarts} restarts and {stops} stops in the log; the policy is one restart, then a stop"
              f"{' (the entry runs every frame)' if panic in EVERY_FRAME else ''}")
        return 1
    passed = [e for e in events if e.startswith("input ")]
    # Stopped before the script's Right Shift: the key down the menu would take reaches the game.
    if stopped and "input 256 16" not in passed:
        print(f"FAIL {tag}: stopped, yet a window message did not reach the game: {passed}")
        return 1
    if "ready" not in events:
        tag += " (stopped before it signalled ready)"
    print(f"ok   {tag}: restarted once{', then stopped' if stopped else ''}; the game ran to its end "
          f"({len(events)} events{'; every window message passed: ' + ' '.join(p[6:] for p in passed) if stopped else ''})")
    return 0


def cmd_failure(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in (args.dll, args.host):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)
    args.update_events = False

    def one(panic):
        lines = []
        return run_failure(args, lines.append, classes, panic), lines

    results = []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for result, lines in pool.map(one, args.entry or ENTRIES + list(TAKEOVERS) + list(SHADOW_PLANTS)):
            print("\n".join(lines), flush=True)
            results.append(result)
    if SKIP in results:
        return SKIP
    return 1 if any(results) else 0


def pe_summary(path):
    """Vigil.dll's imported DLLs and exported names, from its PE headers."""
    b = path.read_bytes()
    u16 = lambda o: int.from_bytes(b[o:o + 2], "little")
    u32 = lambda o: int.from_bytes(b[o:o + 4], "little")
    pe = u32(0x3C)
    nsec, opt_size = u16(pe + 6), u16(pe + 20)
    opt = pe + 24
    dirs = opt + (112 if u16(opt) == 0x20B else 96)
    secs = [(u32(s + 12), u32(s + 8), u32(s + 20)) for s in (opt + opt_size + 40 * i for i in range(nsec))]

    def off(rva):
        for va, size, raw in secs:
            if va <= rva < va + max(size, 1):
                return rva - va + raw
        raise ValueError(f"rva {rva:#x} outside the sections")

    def cstr(o):
        return b[o:b.index(b"\0", o)].decode("ascii", "replace")

    exports = []
    if u32(dirs):
        e = off(u32(dirs))
        names, count = off(u32(e + 32)), u32(e + 24)
        exports = [cstr(off(u32(names + 4 * i))) for i in range(count)]
    imports = []
    if u32(dirs + 8):
        d = off(u32(dirs + 8))
        while u32(d + 12):
            imports.append(cstr(off(u32(d + 12))))
            d += 20
    return imports, exports


def machine_key(renderer):
    """The renderer and the processor: a frozen cost says something only about the machine it was measured on."""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as k:
            cpu = str(winreg.QueryValueEx(k, "ProcessorNameString")[0]).strip()
    except OSError:
        cpu = "?"
    return f"{renderer} | {cpu}"


def cmd_perf(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in (args.dll, args.host):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    imports, exports = pe_summary(args.dll)
    print(f"     Vigil.dll: {args.dll.stat().st_size} bytes; {len(exports)} exports ({', '.join(exports)}); "
          f"imports {', '.join(sorted(imports, key=str.lower))}")
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)
    args.update_events = False
    best, renderer = {}, "?"
    for i in range(args.runs):
        for runtime in ("perf-rust",) if args.frozen else ("perf-cpp", "perf-rust"):
            args.runtime = runtime
            code, events, _, data = run_probe(args, classes, "bedwars", "mcp")
            if code == SKIP:
                print("SKIP: no GL window")
                return SKIP
            timing = data.parent / "timing.txt"
            if code != 0 or "done" not in events or not timing.exists():
                print(f"FAIL bedwars ({runtime}, run {i + 1}): exit {code}; events: {events[-3:]}")
                return 1
            costs, gl = timing.read_text(encoding="utf-8").splitlines()
            f, renderer = costs.split(), gl.removeprefix("renderer ")
            frames, frame_ns, world_ns = int(f[1]), int(f[3]), int(f[5])
            cost = (frame_ns / frames / 1e6, world_ns / frames / 1e6)
            old = best.get(runtime)
            best[runtime] = cost if old is None else (min(old[0], cost[0]), min(old[1], cost[1]))
    rust, machine = best["perf-rust"], machine_key(renderer)
    doc = json.loads(PERF.read_text(encoding="utf-8")) if PERF.exists() else {"machines": {}}
    frozen = doc["machines"].get(machine)
    against = []
    if not args.frozen:
        against.append(("C++", best["perf-cpp"]))
    if frozen and not args.freeze:
        against.append(("frozen C++", (frozen["frame_ms"], frozen["world_pass_ms"])))
    failures = 0
    for side, cpp in against:
        for what, c, r in (("frame", cpp[0], rust[0]), ("world pass", cpp[1], rust[1])):
            ratio = r / c if c else 1.0
            ok = ratio <= PERF_LIMIT
            failures += not ok
            print(f"{'ok  ' if ok else 'FAIL'} bedwars {what} cost, best of {args.runs}: {side} {c:.3f} ms, "
                  f"Rust {r:.3f} ms ({ratio:.2f} x; at most {PERF_LIMIT:.2f})")
    if args.freeze and not failures:
        c = best["perf-cpp"]
        doc["machines"][machine] = {"runs": args.runs, "frame_ms": round(c[0], 4), "world_pass_ms": round(c[1], 4)}
        PERF.write_bytes((json.dumps(doc, indent=1, sort_keys=True) + "\n").encode("utf-8"))
        print(f"     wrote {PERF.relative_to(ROOT)}: {machine}")
    elif not frozen:
        print(f"note {PERF.name} has no cost for this machine ({machine}); Rust: frame {rust[0]:.3f} ms, "
              f"world pass {rust[1]:.3f} ms")
    return 1 if failures else 0


def cmd_gl(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in (args.dll, args.host):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)
    args.update_events = False
    got = {}
    for runtime in ("gl-cpp", "gl-rust"):
        args.runtime = runtime
        code, events, _, data = run_probe(args, classes, "bedwars", "mcp")
        if code == SKIP:
            print("SKIP: no GL window")
            return SKIP
        gl = data.parent / "gl.txt"
        if code != 0 or "done" not in events or not gl.exists():
            print(f"FAIL bedwars ({runtime}): exit {code}; events: {events[-3:]}")
            return 1
        if events != expected_lines("bedwars", "mcp", "events"):
            print(f"FAIL bedwars ({runtime}): the events differ from bedwars.events.txt")
            return 1
        got[runtime] = gl.read_text(encoding="utf-8").splitlines()
    cpp, rust = got["gl-cpp"], got["gl-rust"]
    if cpp and cpp[0] == "no framebuffer objects":
        print("SKIP: no framebuffer objects (GDI's GL 1.1)")
        return SKIP
    frames = cpp[1:]
    drawn = sum(1 for l in frames if not l.endswith(" drawn=0"))
    if not frames or not drawn:
        print(f"FAIL: {len(frames)} frames, {drawn} with pixels drawn: the world pass drew nothing to compare")
        return 1
    if rust != cpp:
        diff = next((i for i, (a, b) in enumerate(zip(cpp, rust)) if a != b), min(len(cpp), len(rust)))
        a = cpp[diff] if diff < len(cpp) else "<end>"
        b = rust[diff] if diff < len(rust) else "<end>"
        print(f"FAIL world-pass GL: the Rust runtime differs from C++ at line {diff + 1}:\n  C++  {a}\n  Rust {b}")
        return 1
    renderer = cpp[0]
    print(f"ok   world-pass GL, C++ against Rust: {len(frames)} frames ({drawn} drawing) identical in pixels and "
          f"GL state; {renderer}")
    if args.update:
        HIGHLIGHT_GL.write_bytes(("\n".join(cpp) + "\n").encode("utf-8"))
        print(f"     wrote {HIGHLIGHT_GL.relative_to(ROOT)}")
        return 0
    if not HIGHLIGHT_GL.exists():
        print(f"FAIL: {HIGHLIGHT_GL.relative_to(ROOT)} does not exist (--update records it)")
        return 1
    frozen = HIGHLIGHT_GL.read_text(encoding="utf-8").splitlines()
    if not frozen or frozen[0] != renderer:
        print(f"note the frozen fixture was taken on another renderer ({frozen[0] if frozen else 'empty'}): "
              f"the live C++ comparison stands alone")
        return 0
    if frozen != cpp:
        diff = next((i for i, (a, b) in enumerate(zip(frozen, cpp)) if a != b), min(len(frozen), len(cpp)))
        print(f"FAIL world-pass GL: the runtimes differ from the frozen fixture at line {diff + 1}")
        return 1
    print(f"ok   world-pass GL equals the frozen fixture ({HIGHLIGHT_GL.relative_to(ROOT)})")
    return 0


def main():
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(errors="backslashreplace")  # events hold characters a console may lack
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("probe")
    p.add_argument("--dll", type=Path, required=True)
    p.add_argument("--host", type=Path, required=True)
    p.add_argument("--harness", type=Path, required=True)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--script", action="append")
    p.add_argument("--variant", action="append", type=probe_variant,
                   help=f"one of {', '.join(VARIANTS)}, or jni-<seed>")
    p.add_argument("--runtime", choices=sorted(RUNTIME_SWITCH), default="cpp")
    p.add_argument("--update-events", action="store_true",
                   help="write each script's events to tests/probe-game/expected (review the change)")
    p.add_argument("--jobs", type=int, default=JOBS, help="runs at once (default %(default)s)")
    p.add_argument("--frame-ms", type=int, help="pause after each frame (default 16): a slow machine, on which "
                                                "every script must still give its events")
    p.add_argument("--stall", nargs=2, type=int, metavar=("TICK", "MS"),
                   help="one pause at a tick, in the first attempt only: a stalled run is repeated")
    s = sub.add_parser("shadow")
    for a in ("--dll", "--host", "--work"):
        s.add_argument(a, type=Path, required=True)
    s.add_argument("--script", action="append")
    s.add_argument("--variant", action="append", choices=VARIANTS)
    f = sub.add_parser("failure")
    for a in ("--dll", "--host", "--work"):
        f.add_argument(a, type=Path, required=True)
    f.add_argument("--entry", action="append", choices=ENTRIES + list(TAKEOVERS) + list(SHADOW_PLANTS))
    f.add_argument("--jobs", type=int, default=JOBS, help="runs at once (default %(default)s)")
    q = sub.add_parser("perf")
    for a in ("--dll", "--host", "--work"):
        q.add_argument(a, type=Path, required=True)
    q.add_argument("--runs", type=int, default=5)
    side = q.add_mutually_exclusive_group()
    side.add_argument("--frozen", action="store_true", help="the Rust runtime alone, against perf.json")
    side.add_argument("--freeze", action="store_true", help="record the C++ runtime's cost of this machine in perf.json")
    g = sub.add_parser("gl")
    for a in ("--dll", "--host", "--work"):
        g.add_argument(a, type=Path, required=True)
    g.add_argument("--update", action="store_true",
                   help="record tests/fixtures/runtime/highlight-gl.txt from this run (review the change)")
    r = sub.add_parser("replay")
    z = sub.add_parser("freeze")
    for x in (r, z):
        for a in ("--harness", "--work"):
            x.add_argument(a, type=Path, required=True)
        x.add_argument("--reference", type=Path, default=REFERENCE)
        x.add_argument("--jobs", type=int, default=JOBS, help="tapes at once (default %(default)s)")
    z.add_argument("--tapes", type=Path, required=True)
    z.add_argument("--run", nargs="+", required=True, metavar="SCRIPT.VARIANT")
    v = sub.add_parser("live")
    for a in ("--harness", "--work", "--tapes"):
        v.add_argument(a, type=Path, required=True)
    v.add_argument("--jobs", type=int, default=2, help="tapes at once (default %(default)s; a tape has up to 256 MB)")
    args = ap.parse_args()
    args.work = args.work.resolve()
    if args.cmd in ("replay", "freeze", "live"):
        args.harness = args.harness.resolve()
        return {"replay": cmd_replay, "freeze": cmd_freeze, "live": cmd_live}[args.cmd](args)
    if args.cmd == "gl":
        return cmd_gl(args)
    if args.cmd == "perf":
        return cmd_perf(args)
    if args.cmd == "failure":
        return cmd_failure(args)
    if args.cmd == "shadow":
        args.runtime, args.harness, args.update_events, args.jobs = "shadow", None, False, 1
    return cmd_probe(args)


if __name__ == "__main__":
    sys.exit(main())

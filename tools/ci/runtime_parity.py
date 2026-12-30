#!/usr/bin/env python3
"""Runtime parity instruments. The C++ runtime these compare with was
removed in 1.0-dev.35: what it did is frozen in tests/probe-game/expected and tests/fixtures.

  probe   the probe game (tests/probe-game): the product Vigil.dll in a real JVM over Java stand-ins. What
          reaches the game must be what the C++ runtime gave it; the run's tape is then strictly replayed
          through the runtime (vigil-runtime-harness replay).

  runtime_parity.py probe --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                          --work <dir> [--script NAME ...] [--variant NAME ...]

  failure the failure policy: the bedwars script with a panic planted in one runtime entry
          at a time (VIGIL_PROBE_PANIC). The game must run to its end every time; the runtime restarts
          once (exactly), stops at the second failure (an entry the script reaches every frame must
          stop), and then passes every window message to the game. After one panic in the middle of
          the pump (inside-pump) the game gets what it gets without one. A panic in the start or the
          initialization (start, initialize) is a refused start: the launcher is told, vigil.log says
          why, and the game goes on without Vigil.

  runtime_parity.py failure --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--entry NAME ...]

  perf    the bedwars script's frame cost and world-pass cost (no recorder, no CheckJNI), best of 5:
          at most 1.10 x the C++ runtime's, frozen for this machine (tests/fixtures/runtime/perf.json, by
          renderer and processor; on another machine the cost is only reported). Reports Vigil.dll's
          size, imports and exports.

  runtime_parity.py perf --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--runs N]

  gl      the world pass's GL drawing. The bedwars script with each frame's world pass drawn into a
          framebuffer object (a fixed camera and state, VigilProbeHost.dll): the pixels' digest, the
          digest of the GL state the pass left, and the pixels drawn. On the renderer the C++ runtime's
          were frozen on (tests/fixtures/runtime/highlight-gl.txt) every line must equal them; on another
          the run only has to draw. Without framebuffer objects (GDI's GL 1.1) it exits 77. The same again under the
          names of Vanilla and Forge.

  runtime_parity.py gl --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir>

  endure  by hand: a script again and again for --minutes; what the process holds (memory, handles,
          threads, GDI and USER objects) must not grow after the first quarter.

  runtime_parity.py endure --dll <Vigil.dll> --host <VigilProbeHost.dll> --work <dir> [--minutes 30] [--script match]

  ends    the match script, then a setting changed in the last frame and the game's end in each
          way (ENDS): what must be on the disk, what vigil.log says, how long the process lives on (at most 2 s
          longer than without Vigil's shutdown hook), CheckJNI, and the tape's check and strict replay.

  runtime_parity.py ends --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                         --work <dir> [--end WAY]

  record  the tapes in tests/fixtures/runtime-reference anew (TAPES), after a change of what Vigil asks the game for or tells
          it (vigil-runtime's replay.rs, BEHAVIOUR). Each run has to give its expected events and to replay first.

  runtime_parity.py record --dll <Vigil.dll> --host <VigilProbeHost.dll> --harness <vigil-runtime-harness.exe>
                           --work <dir>

  replay  those tapes, without a JVM or a window: each
          refused unless its SHA-256 and size are tapes.txt's, then checked and strictly replayed; the
          entries and calls compared must be the manifest's. A file without a line, or a line without a
          file, fails.

  runtime_parity.py replay --harness <vigil-runtime-harness.exe> --work <dir> [--reference DIR]

  live    on tapes of the real game (docs/LIVE_VALIDATION.md): --tapes holds one folder per
          Lunar Client build. Each tape is checked and strictly replayed (a tape of the Rust runtime twice,
          with the same outcome), and the members both builds and both runtimes found are compared. Then it
          lists what no tape of a build reached. It prints no name, chat or address; the details go to
          --work, which is as private as the tapes: never inside the repository.

  runtime_parity.py live --harness <vigil-runtime-harness.exe> --work <dir> --tapes <dir>

Every script runs under every variant: mcp (the real names), obfuscated (the confirmed
fallback names, tools/ci/probe_classes.py), vanilla, forge and fabric (every name as those games have it) and missing-<member class>; fault-<point> (a Java
exception or null at a chosen read or write) runs the scripts that reach the point (FAULTS);
jni-<seed> (asked for by name) lets calls into Java fail all over the runtime, chosen by the seed
(vigil-jni/src/plant.rs): what reaches the game then depends on the failures, so only the strict replay is
compared; overlay-<how>-<when> (with --overlay) has another overlay in the game (tests/probe-game/overlay), which
must see every frame and every message once, while the game's events stay the same. Each script has its expected events in tests/probe-game/expected, and a variant its own where they
differ; likewise the CheckJNI warning kinds (no kind that the C++ runtime did not have). Where the
runtime needed its RenderGlobal hook, its log must say that the hook is installed (the game sees no
difference). The runs share nothing (each has its own process, window, handshake names and data folder), so
--jobs of them go at once. Every tape is checked by `vigil-runtime-harness check` (its structure and JNI
hygiene) before its strict replay.

Every run has its own data folder under --work, named by VIGIL_DATA_DIR (G8): nothing reads or writes
the real %LOCALAPPDATA%\\Vigil. Identity lookups are off in the probe's configuration, and a tape that
holds a network request fails the run. Without a JDK (javac and java) the instrument exits 77.
"""
import argparse
import ctypes
import functools
import probe_classes
import hashlib
import json
import lzma
import os
import re
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROBE = ROOT / "tests" / "probe-game"
EXPECTED = PROBE / "expected"  # <script>.events.txt: what reaches the game, whichever runtime drives
SKIP = 77
SCRIPTS = ["idle", "bedwars", "lobby", "queue", "commands", "match"]
# Each fault, and the scripts that reach its point.
FAULTS = {"health-throws": ["bedwars", "match"], "nethandler-null": ["bedwars", "match"],
          "chat-throws": ["bedwars", "commands", "match"], "scoreboard-null": ["bedwars", "queue"],
          "click-throws": ["bedwars"], "send-throws": ["bedwars"], "screen-throws": ["commands"],
          "json-throws": ["match"], "sound-throws": ["match"]}
VARIANTS = (["mcp", "obfuscated", *probe_classes.GAMES] + [f"missing-{m}" for m in probe_classes.MISSING]
            + [f"fault-{f}" for f in FAULTS])
# Another overlay in the game: how it hooks, and whether before or after Vigil and leaving halfway.
OVERLAYS = {f"overlay-{how}-{when}": ["commands", "match"] if how == "all" else ["commands"]
            for how in ("inline", "import", "window", "all")
            for when in ("before", "after", "before-leaves", "after-leaves")}
OBFUSCATION_MAP = ROOT / "docs" / "reference" / "mcp-obfuscation-map.json"
PERF_LIMIT = 1.10  # at most 1.10 x what was recorded
JOBS = max(1, min(8, (os.cpu_count() or 2) // 2))  # a probe run is a JVM drawing 60 frames a second, then a replay
# The runtime entries (game/failure.rs).
ENTRIES = ["pump", "render-entities", "install-render-global", "swap-buffers", "window-message",
           "client-pump", "schedule-pump"]
# The runtime fails before it drives: the start is refused, and vigil.log says why.
REFUSED_STARTS = {"start": "startup failed: the runtime could not be started",
                  "initialize": "startup failed: the runtime could not initialize"}
# One panic in the middle of an entry's work (`-n`: the nth time it gets there). The restart must bring everything
# back: the game gets what it gets without a panic (GitHub issue 5).
INSIDE = ["inside-pump", "inside-pump-60",
          "inside-swap-buffers",  # in the first frame, before the launcher is told that Vigil is ready
          "inside-swap-buffers-60", "inside-window-message", "inside-client-pump"]
# A window message in whose handling Vigil fails goes to the game: here the first click of the shop's two, which Fast
# Buy would have taken.
INSIDE_INSTEAD = {"inside-window-message": ("click window=3 slot=19 button=2 mode=3", ["input 513 1", "input 514 0"])}
INSIDE_HIGHLIGHT = "inside-render-entities-30"  # the same in the highlight's drawing (gl)
# A program Vigil cannot run in (Starts.java): what vigil.log says. Vigil waits 45 s first.
IMPOSSIBLE_STARTS = {"no-window": "startup failed: game window was not found after retries",
                     "not-minecraft": "startup failed: Minecraft class was not found after retries"}
# The entries the script reaches every frame: a panic planted there fails again, so the runtime stops.
EVERY_FRAME = {"pump", "render-entities", "swap-buffers", "window-message", "schedule-pump"}
REFERENCE = ROOT / "tests" / "fixtures" / "runtime-reference"  # the C++ runtime's tapes and tapes.txt
HIGHLIGHT_GL = ROOT / "tests" / "fixtures" / "runtime" / "highlight-gl.txt"  # recorded from C++
PERF = ROOT / "tests" / "fixtures" / "runtime" / "perf.json"  # what it costs, by machine


@functools.cache
def jdk_tool(name):
    """The JDK's own program: the java on the PATH may only start another one (Oracle's javapath), and what is
    measured or ended here is the process that was started."""
    home = os.environ.get("JAVA_HOME")
    if not home and (java := shutil.which("java")):
        p = subprocess.run([java, "-XshowSettings:properties", "-version"], capture_output=True, text=True,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        m = re.search(r"^\s*java\.home = (.+?)\s*$", p.stderr + p.stdout, re.M)
        home = m and m.group(1)
    if home:
        p = Path(home) / "bin" / (name + ".exe")
        if p.exists():
            return str(p)
    return shutil.which(name)


def overall(results):
    """What several games together return: a failure counts more than a skip, which would hide it from CTest."""
    if any(r not in (0, SKIP) for r in results):
        return 1
    return SKIP if SKIP in results else 0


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
    if variant == "mcp" or variant.startswith(("fault-", "jni-", "overlay-")):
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
                 "utilities.autoGlhf": True, "utilities.autoGlhf.delay": 0, "utilities.autoGg": True, "utilities.autoGg.delay": 0, "utilities.reportReminder": True,
                 "utilities.matchSummary": True,
                 "ui.onboarded": True, "ui.discordSeen": True}


# Settings of earlier versions that are gone: a config.json that still has them changes nothing, and loses them.
OLD_SWITCHES = {"diagnostics.runtime": 1, "diagnostics.jniShadow": True}


# A key and a sign-in token that no tape may hold, whatever the scripts do in the menu.
PLANTED_KEY, PLANTED_TOKEN = "pl4nted-b0rdic-key", "pl4nted-t0ken"


def told_secret(tape):
    """Which planted secret is on the tape, if any."""
    data = tape.read_bytes()
    return next((s for s in (PLANTED_KEY, PLANTED_TOKEN) if s.encode() in data or s.encode("utf-16-le") in data), None)


def probe_config(mode, script):
    return {"settings": {
        "diagnostics.recordTape": mode in ("record", "ends"),
        **(OLD_SWITCHES if script == "idle" else {}),
        "identity.skinDenick": False,
        "identity.bordicKey": PLANTED_KEY,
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


def prepare_probe(args, classes, script, variant, panic=None):
    """One script's run (args.mode: record, failure, perf, gl, endure or ends): its folder made new, its command and environment."""
    attempt = getattr(args, "attempt", 1)  # a repeated run keeps the stalled one's files
    run_dir = args.work / (f"{script}.{variant}-{args.mode}{'.' + panic if panic else ''}"
                           f"{f'.attempt-{attempt}' if attempt > 1 else ''}")
    if run_dir.exists():
        shutil.rmtree(run_dir)
    data = run_dir / "data"
    data.mkdir(parents=True)
    (data / "config.json").write_text(json.dumps(probe_config(args.mode, script), indent=2), encoding="utf-8")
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
    checkjni = ["-Xcheck:jni"] if args.mode in ("record", "failure", "ends") else []
    if variant.startswith("overlay-"):
        fault = ["-Dvigil.probe.overlay={}|{}|{}".format(args.overlay, *variant[len("overlay-"):].split("-", 1))]
    if getattr(args, "frame_ms", None):
        fault = fault + [f"-Dvigil.probe.frameMs={args.frame_ms}"]
    if getattr(args, "stall", None) and attempt == 1:
        fault = fault + ["-Dvigil.probe.stallTick={}".format(args.stall[0]), "-Dvigil.probe.stallMs={}".format(args.stall[1])]
    if args.mode == "perf":
        fault = fault + [f"-Dvigil.probe.timing={run_dir / 'timing.txt'}"]
    if args.mode == "gl":
        fault = fault + [f"-Dvigil.probe.gl={run_dir / 'gl.txt'}"]
        if variant != "mcp":
            fault.append("-Dvigil.probe.cameraMoves=true")
    # A runtime stopped before it signals ready leaves the game running: the script goes on.
    if args.mode == "failure" or variant.startswith("jni-"):
        fault += ["-Dvigil.probe.readyWait=15", "-Dvigil.probe.goOn=true"]
    if args.mode == "endure":  # Java's own memory and threads all there from the start: what grows is not Java's
        fault += [f"-Dvigil.probe.minutes={args.minutes}", "-Xms256m", "-Xmx256m", "-XX:+AlwaysPreTouch",
                  "-XX:+UseSerialGC", "-XX:-UseDynamicNumberOfCompilerThreads"]
    cmd = [java, *checkjni, *fault, "-cp", str(classes), "vigilprobe.Probe",
           str(args.host), str(args.dll), script, str(out), "--accessToken", PLANTED_TOKEN]
    return run_dir, cmd, env


def run_probe(args, classes, script, variant, panic=None):
    """Runs one script; returns (exit code, events, tape path or None, data folder)."""
    run_dir, cmd, env = prepare_probe(args, classes, script, variant, panic)
    data, out = run_dir / "data", run_dir / "events.txt"
    try:
        p = subprocess.run(cmd, env=env, cwd=str(run_dir), capture_output=True, text=True, timeout=180,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        code, stdout, stderr = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        code, stdout, stderr = -1, e.stdout or "", e.stderr or ""
    (run_dir / "java.out.txt").write_text(f"{stdout}\n--- stderr ---\n{stderr}", encoding="utf-8", errors="replace")
    events = out.read_text(encoding="utf-8").splitlines() if out.exists() else []
    if variant in probe_classes.RENAMES_CLASSES:  # the stand-in says which screen it was given by its class's name
        readable = {short.replace("/", "."): c.replace("/", ".") for c, short in probe_classes.read_names(variant)[0].items()}
        events = [f"screen {readable.get(e[7:], e[7:])}" if e.startswith("screen ") else e for e in events]
    events = comparable(events)
    tapes = sorted((data / "developer recordings").glob("*.vdev")) if (data / "developer recordings").exists() else []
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


BRIEFING = "chat [Vigil] Match briefing"  # on a wall-clock timer, as the reminder after a match: its heading, and a line with a click
REMINDER = re.compile(r"chat \[Vigil\] (\d+ players? you confirmed|.*\[Report\]$)")
ALERT = re.compile(r"chat \[Vigil\] [\u25c6\u26a0] ")  # an alert's line; its click and its sound follow it


def comparable(events):
    """The events without what the machine's speed decides (runs must agree at any --frame-ms); the strict
    replay compares each number and place exactly. An alert's confidence decays with the time between its
    ticks; the briefing comes 3 s of real time into a game, wherever the script is by then, and counts the
    players seen until then (it goes last here, and after it the reminder, 2 s after the end); alerts of two checks one right after the other are sorted."""
    events = [re.sub(r"\b\d+%", "N%", re.sub(r"\b\d+ players:", "N players:", e)) for e in events]
    briefings, reminder, others = [], [], []
    for e in events:
        if e.startswith(BRIEFING):
            briefings.append(e)
        elif REMINDER.match(e) or (e.startswith("chat-click ") and reminder and reminder[-1].endswith("[Report]")):
            reminder.append(e)
        else:
            others.append(e)
    out, alerts = [], []
    for e in others + [None]:
        if e is not None and ALERT.match(e):
            alerts.append([e])
        elif e is not None and alerts and e.startswith(("chat-click ", "sound ")):
            alerts[-1].append(e)
        else:
            out += [line for block in sorted(alerts) for line in block]
            alerts = []
            if e is not None:
                out.append(e)
    return out + briefings + reminder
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
    """The CheckJNI warning kinds of a run: the message, with the JNI function's V/A/plain
    variant folded (the C++ runtime called CallIntMethodV where this one calls CallIntMethodA)."""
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
    """No CheckJNI warning kind that the C++ runtime's run of the same script and variant had not."""
    java_out = (run_dir / "java.out.txt").read_text(encoding="utf-8", errors="replace")
    kinds = checkjni_kinds(java_out)
    if args.update_events:
        update_expected(script, variant, "checkjni", sorted(kinds))
    baseline = expected_lines(script, variant, "checkjni")
    if baseline is None:
        say(f"FAIL {tag}: no {script}.checkjni.txt (write it with --update-events)")
        return 1
    new = sorted(kinds - set(baseline))
    if new:
        say(f"FAIL {tag}: a CheckJNI warning kind that is not in {script}.checkjni.txt: {new[0]}")
        return 1
    return 0


def check_render_hook(say, tag, data):
    """The world hook, where the runtime asked for it, was installed: without it only the outlines are missing."""
    path = data / "logs" / "runtime.log"
    log = path.read_text(encoding="utf-8", errors="replace") if path.exists() else ""
    if "installing the RenderGlobal hook" in log and "[OK] RenderGlobal hook installed" not in log:
        say(f"FAIL {tag}: the runtime needed the RenderGlobal hook and it was not installed")
        return 1
    return 0


def check_overlay(say, tag, variant, java_out):
    """The other overlay saw every frame once, and every message once: the sent ones on top of Vigil, below it those that
    Vigil let through. A hook nested in itself is a circle; Windows sends some messages while another is handled."""
    m = re.search(r"^overlay \[(.*)\]", java_out.read_text(encoding="utf-8", errors="replace"), re.M)
    how, when = variant[len("overlay-"):].split("-", 1)
    if not m:
        say(f"FAIL {tag}: the overlay did not report")
        return 1
    frames, sent, got, inline, by_import, messages, deepest = map(int, m[1].split(", "))
    want = [frames if how in ("inline", "all") else 0, frames if how in ("import", "all") else 0,
            0 if how not in ("window", "all") else got if when.startswith("before") else sent]
    if [inline, by_import, messages] != want or not frames or (tag.startswith("commands") and not sent) or deepest > 3:
        say(f"FAIL {tag}: the overlay saw {[inline, by_import, messages]} (frames inline, by import, messages), expected "
            f"{want}; {deepest} deep")
        return 1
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
    tag = f"{script} {variant}"
    if code != 0:
        say(f"FAIL {tag}: the probe exited {code}; events: {events[-3:]}")
        return 1
    if tape and (secret := told_secret(tape)):
        say(f"FAIL {tag}: the tape holds {secret}")
        return 1
    if variant.startswith("fault-") and f"fault {variant[len('fault-'):]} fired" not in events:
        say(f"FAIL {tag}: the fault never fired")
        return 1
    if variant.startswith("jni-"):
        return check_jni_faults(args, say, tag, tape, data.parent)
    if args.update_events:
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
            # Slow or not, the replay must do what this tape says.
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
    if check_checkjni(args, say, tag, data.parent, script, variant) or check_render_hook(say, tag, data):
        return 1
    if variant.startswith("overlay-") and check_overlay(say, tag, variant, data.parent / "java.out.txt"):
        return 1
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
    if name in VARIANTS or name in OVERLAYS or re.fullmatch(r"jni-\d+", name):
        return name
    raise argparse.ArgumentTypeError(f"no variant {name!r}")


def cmd_probe(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    for f in filter(None, (args.dll, args.host, args.harness, args.overlay)):
        if not f.exists():
            print(f"FAIL: {f} does not exist")
            return 1
    args.work.mkdir(parents=True, exist_ok=True)
    args.mode = "record"
    classes = compile_probe(args.work)
    runs = []
    for variant in args.variant or (OVERLAYS if args.overlay else VARIANTS):
        variant_dir, notes = variant_classes(args.work, classes, variant)
        for note in notes:
            print(f"     {variant}: {note}")
        reached = FAULTS[variant[len("fault-"):]] if variant.startswith("fault-") else OVERLAYS.get(variant, SCRIPTS)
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
    return overall(results)


MANIFEST = "tapes.txt"
REPLAYED = re.compile(r"^(\w+) tape: (\d+) entries, (\d+) outward calls compared", re.M)


# The tapes that are kept: every script, the names of every kind of 1.8.9, and what goes wrong at different places.
TAPES = ["idle.mcp", "bedwars.vanilla", "lobby.forge", "queue.fabric", "commands.mcp", "match.mcp", "bedwars.obfuscated",
         "bedwars.missing-container", "lobby.missing-entity", "bedwars.missing-render", "bedwars.fault-scoreboard-null",
         "commands.fault-screen-throws", "bedwars.jni-1", "lobby.jni-3", "match.jni-2"]


def without_command_line(raw):
    """A tape's bytes without the recording computer's paths."""
    size = int.from_bytes(raw[8:12], "little")
    header = json.loads(raw[12:12 + size])
    header["commandLine"] = ""
    header = json.dumps(header, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    return raw[:8] + len(header).to_bytes(4, "little") + header + raw[12 + size:]


def cmd_record(args):
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    args.mode, args.attempt, args.update_events = "record", ATTEMPTS, False
    args.overlay = args.frame_ms = args.stall = None
    args.work.mkdir(parents=True, exist_ok=True)
    classes = compile_probe(args.work)

    def one(name):
        script, variant = name.split(".", 1)
        lines = []
        folder, _ = variant_classes(args.work, classes, variant)
        if run_one(args, lines.append, folder, script, variant) != 0:
            return name, None, lines
        tape = max((args.work / f"{script}.{variant}-record.attempt-{ATTEMPTS}" / "data" / "developer recordings").glob("*.vdev"))
        raw = without_command_line(tape.read_bytes())
        counts = replay_tape(args, name, raw)
        return (name, None, [*lines, counts]) if isinstance(counts, str) else (name, (raw, *counts[1:]), lines)

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(one, TAPES))
    print("\n".join(line for r in results for line in r[2]))
    if any(r[1] is None for r in results):
        return 1
    for old in args.reference.glob("*.vtape.xz"):
        old.unlink()
    manifest = ["# run, SHA-256 of the tape, bytes, entries, outward calls compared"]
    for name, (raw, entries, calls), _ in results:
        (args.reference / f"{name}.vtape.xz").write_bytes(lzma.compress(raw, preset=9 | lzma.PRESET_EXTREME))
        manifest.append(f"{name} {hashlib.sha256(raw).hexdigest()} {len(raw)} {entries} {calls}")
    (args.reference / MANIFEST).write_text("\n".join(manifest) + "\n", encoding="utf-8", newline="\n")
    print(f"ok: {len(results)} tapes recorded")
    return 0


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
        if r[1:] != (entries, calls):
            return f"FAIL {name}: compared {r[1]} entries and {r[2]} calls, not {entries} and {calls}", 0
        return f"ok   {name}: {entries} entries, {calls} calls as recorded", calls

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(one, sorted(manifest)))
    print("\n".join(r[0] for r in results))
    failed = sum(1 for r in results if not r[1])
    print(f"{'FAIL' if failed else 'ok'}: {len(results) - failed} of {len(results)} tapes replayed; "
          f"{sum(r[1] for r in results)} calls compared")
    return 1 if failed else 0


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
    tapes = sorted([*args.tapes.rglob("*.vdev"), *args.tapes.rglob("*.vtape")])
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


def run_refused_start(args, print, classes, panic):
    """A failure before the runtime drives; returns 0, 1 or SKIP. print takes its lines."""
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp", panic)
    tag = f"bedwars {panic}"
    if code == SKIP:
        print(f"SKIP {tag}: no GL window")
        return SKIP
    log = (data / "logs" / "vigil.log").read_text(encoding="utf-8", errors="replace").splitlines()
    if sum(REFUSED_STARTS[panic] in l for l in log) != 1 or any("runtime initialized" in l for l in log):
        print(f"FAIL {tag}: vigil.log does not say once that the start failed: {log}")
        return 1
    if sum(f"the runtime failed in {panic} (planted by the probe)" in l for l in log) != 1:
        print(f"FAIL {tag}: vigil.log does not say why the start failed: {log}")
        return 1
    if code != 0 or not any(e.startswith("startup failed") for e in events) or "done" not in events or "ready" in events:
        print(f"FAIL {tag}: exit {code}; the launcher was not told, or the game did not go on: {events[-3:]}")
        return 1
    # Without Vigil the menu's key reaches the game, and nothing of Vigil's does.
    vigils = [e for e in events if "[Vigil]" in e or e.startswith("send ")]
    if "input 256 16" not in events or vigils:
        print(f"FAIL {tag}: the game is not alone: {vigils[:3] or 'a window message is missing'}")
        return 1
    print(f"ok   {tag}: refused, the launcher told; the game ran to its end alone ({len(events)} events)")
    return 0


def run_impossible_start(args, print, classes, start):
    """A program without a game window, or that is not Minecraft: Vigil says why, unloads, and the program ends."""
    work = args.work / start
    shutil.rmtree(work, ignore_errors=True)
    (work / "data").mkdir(parents=True)
    if start == "not-minecraft":
        for name in ("Starts", "Host"):
            (work / "classes" / "vigilprobe").mkdir(parents=True, exist_ok=True)
            shutil.copy(classes / "vigilprobe" / f"{name}.class", work / "classes" / "vigilprobe")
        classes = work / "classes"
    env = dict(os.environ, VIGIL_DATA_DIR=str(work / "data"))
    env.pop("VIGIL_PROBE_PANIC", None)
    try:
        p = subprocess.run([jdk_tool("java"), "-Xcheck:jni", "-cp", str(classes), "vigilprobe.Starts", str(args.host),
                            str(args.dll)], env=env, cwd=str(work), capture_output=True, text=True, timeout=150,
                           stdin=subprocess.DEVNULL, encoding="utf-8", errors="replace")
        code, out = p.returncode, p.stdout + p.stderr
    except subprocess.TimeoutExpired as e:
        code, out = "never", (e.stdout or b"").decode("utf-8", "replace")
    (work / "java.out.txt").write_text(out, encoding="utf-8")
    log = (work / "data" / "logs" / "vigil.log").read_text(encoding="utf-8", errors="replace")
    if code != 0 or "signals 2:" not in out or "Vigil.dll is gone" not in out or log.count(IMPOSSIBLE_STARTS[start]) != 1:
        print(f"FAIL {start}: exit {code}; {out.strip()[-300:]!r}; vigil.log: {log.strip().splitlines()[-2:]}")
        return 1
    args.update_events = False
    if check_checkjni(args, print, start, work, "starts", "mcp"):
        return 1
    print(f"ok   {start}: the launcher told, Vigil.dll unloaded, the program ended by itself")
    return 0


def run_failure(args, print, classes, panic):
    """One planted failure; returns 0, 1 or SKIP. print takes its lines."""
    if panic in REFUSED_STARTS:
        return run_refused_start(args, print, classes, panic)
    if panic in IMPOSSIBLE_STARTS:
        return run_impossible_start(args, print, classes, panic)
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp", panic)
    tag = f"bedwars {panic}"
    if code == SKIP:
        print(f"SKIP {tag}: no GL window")
        return SKIP
    if code != 0 or "done" not in events:
        print(f"FAIL {tag}: the game did not run to its end (exit {code}); events: {events[-3:]}")
        return 1
    log = (data / "logs" / "runtime.log").read_text(encoding="utf-8", errors="replace") \
        if (data / "logs" / "runtime.log").exists() else ""
    restarts = log.count("the runtime failed in ")
    stops = log.count("the runtime failed again in ")
    if panic in INSIDE:
        expected = expected_lines("bedwars", "mcp", "events")
        if panic in INSIDE_INSTEAD:
            taken, passed = INSIDE_INSTEAD[panic]
            i = expected.index(taken)
            expected[i:i + 1] = passed
        if (restarts, stops) != (1, 0) or events != expected:
            print(f"FAIL {tag}: {restarts} restarts and {stops} stops, not one and none; events: {events}")
            return 1
        print(f"ok   {tag}: restarted once; the game got what it should ({len(events)} events)")
        return 0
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
    args.mode = "failure"

    def one(panic):
        lines = []
        return run_failure(args, lines.append, classes, panic), lines

    results = []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for result, lines in pool.map(one, args.entry or [*IMPOSSIBLE_STARTS, *INSIDE, *ENTRIES, *REFUSED_STARTS]):
            print("\n".join(lines), flush=True)
            results.append(result)
    return overall(results)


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
    args.mode = "perf"
    best, renderer = None, "?"
    for i in range(args.runs):
        code, events, _, data = run_probe(args, classes, "bedwars", "mcp")
        if code == SKIP:
            print("SKIP: no GL window")
            return SKIP
        timing = data.parent / "timing.txt"
        if code != 0 or "done" not in events or not timing.exists():
            print(f"FAIL bedwars (run {i + 1}): exit {code}; events: {events[-3:]}")
            return 1
        costs, gl = timing.read_text(encoding="utf-8").splitlines()
        f, renderer = costs.split(), gl.removeprefix("renderer ")
        frames, frame_ns, world_ns = int(f[1]), int(f[3]), int(f[5])
        cost = (frame_ns / frames / 1e6, world_ns / frames / 1e6)
        best = cost if best is None else (min(best[0], cost[0]), min(best[1], cost[1]))
    machine = machine_key(renderer)
    frozen = json.loads(PERF.read_text(encoding="utf-8"))["machines"].get(machine)
    if not frozen:
        print(f"note {PERF.name} has no cost for this machine ({machine}): frame {best[0]:.3f} ms, "
              f"world pass {best[1]:.3f} ms")
        return 0
    failures = 0
    for what, c, r in (("frame", frozen["frame_ms"], best[0]), ("world pass", frozen["world_pass_ms"], best[1])):
        ok = r / c <= PERF_LIMIT
        failures += not ok
        print(f"{'ok  ' if ok else 'FAIL'} bedwars {what} cost, best of {args.runs}: {r:.3f} ms, the C++ runtime's "
              f"{c:.3f} ms ({r / c:.2f} x; at most {PERF_LIMIT:.2f})")
    return 1 if failures else 0


STOPPED = "Vigil stopped"
# How the game ends: whether the setting and the players must be on the disk, and what vigil.log must say.
ENDS = {
    "quit": (True, STOPPED),  # as Minecraft ends: the window closed and destroyed, then System.exit
    "quit-off": (True, "shutdown hook off"),  # the same without the hook: how long the end takes then
    "exit": (True, STOPPED),  # System.exit with the window still there
    "other": (True, STOPPED),  # System.exit in another thread: the game draws on, and Vigil must do nothing more
    "return": (True, STOPPED),  # every thread of the game's returns
    "halt": (True, None),  # the window destroyed, then Runtime.halt: Java tells nobody
    "kill": (False, None),  # from outside: what was on the disk stays whole
    "inside": (False, "the game closed before Vigil had saved everything"),  # System.exit in a call of Vigil's
    "panic": (False, "Vigil could not stop cleanly when the game closed"),  # planted in the stop itself
}
END_LIMIT = 2.5  # seconds longer than quit-off: the hook's 2, and the machine's own differences


def end_game(args, classes, way):
    """Ends one game; returns (what is wrong, how many seconds the process lived on, its folder)."""
    how = "exit" if way == "panic" else way.removesuffix("-off")
    args = argparse.Namespace(**{**vars(args), "work": args.work / way})
    run_dir, cmd, env = prepare_probe(args, classes, "match", "mcp", "shutdown" if way == "panic" else None)
    if way == "quit-off":
        config = run_dir / "data" / "config.json"
        text = json.loads(config.read_text(encoding="utf-8"))
        text["settings"]["diagnostics.shutdownHook"] = False
        config.write_text(json.dumps(text, indent=2), encoding="utf-8")
    out, begun = run_dir / "java.out.txt", None
    with open(out, "wb") as f:
        p = subprocess.Popen([cmd[0], f"-Dvigil.probe.end={how}", *cmd[1:]], env=env, cwd=str(run_dir), stdout=f,
                             stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        deadline = time.time() + 180
        while time.time() < deadline and p.poll() is None:
            if begun is None:
                m = re.search(r"^ending (\d+)\r?$", out.read_text(encoding="utf-8", errors="replace"), re.M)
                if m:
                    begun, deadline = int(m.group(1)) / 1000, time.time() + 30
                    if how == "kill":
                        p.kill()
            time.sleep(0.01)
        ended = time.time()
        if p.poll() is None:
            p.kill()
            return [f"the process did not end{'' if begun else ' (nor its script)'}"], 0, run_dir
    if p.returncode == SKIP:
        return SKIP, 0, run_dir
    if begun is None:
        m = re.search(r"^ending (\d+)\r?$", out.read_text(encoding="utf-8", errors="replace"), re.M)
        if not m:
            return [f"the script did not end (exit {p.returncode}; java.out.txt)"], 0, run_dir
        begun = int(m.group(1)) / 1000
    bad = []
    if p.returncode != (1 if how == "kill" else 0) or list(run_dir.glob("hs_err*")):
        bad.append(f"the process ended with {p.returncode:#x}")
    kept, said = ENDS[way]
    try:
        before, after = (json.loads(f.read_text(encoding="utf-8"))["settings"]["utilities.partyChat"]
                         for f in (run_dir / "config.before.json", run_dir / "data" / "config.json"))
        if kept and before == after:
            bad.append("the changed setting is lost")
    except (OSError, ValueError, KeyError) as e:
        bad.append(f"config.json is damaged: {e!r}")
    players = run_dir / "data" / "history" / "players.json"
    try:
        if kept and not (players.exists() and json.loads(players.read_text(encoding="utf-8")).get("players")):
            bad.append("the match's players are lost")
        elif players.exists():
            json.loads(players.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        bad.append(f"players.json is damaged: {e!r}")
    log = (run_dir / "data" / "logs" / "vigil.log").read_text(encoding="utf-8", errors="replace")
    if said and said not in log:
        bad.append(f"vigil.log does not say {said!r}")
    if log.count(STOPPED) != (said == STOPPED) or said == STOPPED and STOPPED not in log.splitlines()[-1]:
        bad.append(f"{STOPPED!r} is not vigil.log's last line, or there more than once")
    if way != "panic" and "failed" in log + (run_dir / "data" / "logs" / "runtime.log").read_text(encoding="utf-8"):
        bad.append("the runtime failed (vigil.log, runtime.log)")
    return bad, ended - begun, run_dir


def check_end(args, classes, way):
    """end_game, then its CheckJNI warnings and its tape."""
    bad, seconds, run_dir = end_game(args, classes, way)
    if bad == SKIP:
        return bad, seconds
    check_checkjni(args, bad.append, way, run_dir, "match", "mcp")
    tapes = sorted((run_dir / "data" / "developer recordings").glob("*.vdev"))
    if not tapes:
        return [*bad, "no tape was recorded"], seconds
    if (ENDS[way][1] == STOPPED or way == "panic") and b"the game closed" not in tapes[-1].read_bytes()[-64:]:
        bad.append("its tape was not closed")
    rc, report = harness(args, "check", tapes[-1])
    if rc == 0:
        rc, report = harness(args, "replay", tapes[-1], "--work", run_dir / "replay")
    (run_dir / "replay.txt").write_text(report, encoding="utf-8")
    if rc:
        bad.append(f"its tape: {report.split('last 200 tape records')[0].strip()[:400]}")
    return bad, seconds


def cmd_ends(args):
    """Every way a game ends."""
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    args.work.mkdir(parents=True, exist_ok=True)
    args.mode, args.update_events = "ends", False
    classes = compile_probe(args.work)
    ways = list(dict.fromkeys(["quit-off", *(args.end or ENDS)]))
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        ended = dict(zip(ways, pool.map(lambda way: check_end(args, classes, way), ways)))
    without, results = ended["quit-off"][1], []
    for way, (bad, seconds) in ended.items():
        if bad == SKIP:
            print(f"SKIP {way}: no GL window")
            results.append(SKIP)
            continue
        if without and seconds > without + END_LIMIT and way != "other":  # there a hook of the game's own takes 2.5 s
            bad.append(f"its end took {seconds - without:.1f} s longer than without the hook")
        results.append(1 if bad else 0)
        print(f"{'FAIL' if bad else 'ok  '} {way}: {seconds * 1000:.0f} ms{''.join('; ' + b for b in bad)}", flush=True)
    return overall(results)


class Resources:
    """What a running process holds: its own memory in KB, handles, threads, GDI and USER objects."""
    NAMES = ("memory (KB)", "handles", "threads", "GDI objects", "USER objects")

    class Memory(ctypes.Structure):
        _fields_ = [("size", ctypes.c_uint32), ("faults", ctypes.c_uint32), ("sizes", ctypes.c_size_t * 8),
                    ("private", ctypes.c_size_t)]

    class Thread(ctypes.Structure):
        _fields_ = [("size", ctypes.c_uint32), ("usage", ctypes.c_uint32), ("id", ctypes.c_uint32),
                    ("owner", ctypes.c_uint32), ("rest", ctypes.c_uint32 * 3)]

    def __init__(self, pid):
        self.k, self.u = ctypes.WinDLL("kernel32"), ctypes.WinDLL("user32")
        for f in (self.k.OpenProcess, self.k.CreateToolhelp32Snapshot):
            f.restype = ctypes.c_void_p
        self.pid, self.process = pid, ctypes.c_void_p(self.k.OpenProcess(0x1410, False, pid))

    def read(self):
        m, handles, t, threads = self.Memory(), ctypes.c_uint32(), self.Thread(), 0
        m.size, t.size = ctypes.sizeof(m), ctypes.sizeof(t)
        if not self.k.K32GetProcessMemoryInfo(self.process, ctypes.byref(m), m.size):
            return None
        self.k.GetProcessHandleCount(self.process, ctypes.byref(handles))
        snapshot = ctypes.c_void_p(self.k.CreateToolhelp32Snapshot(4, 0))
        more = self.k.Thread32First(snapshot, ctypes.byref(t))
        while more:
            threads += t.owner == self.pid
            more = self.k.Thread32Next(snapshot, ctypes.byref(t))
        self.k.CloseHandle(snapshot)
        return (m.private // 1024, handles.value, threads, self.u.GetGuiResources(self.process, 0),
                self.u.GetGuiResources(self.process, 1))


# What may be added between the second and the last quarter of a run, whatever its length.
GROWTH = (4096, 10, 3, 3, 3)


def cmd_endure(args):
    """A script again and again; what the process holds does not grow after the first quarter."""
    if not jdk_tool("java") or not jdk_tool("javac"):
        print("SKIP: no JDK (javac and java)")
        return SKIP
    args.work.mkdir(parents=True, exist_ok=True)
    args.mode = "endure"
    run_dir, cmd, env = prepare_probe(args, compile_probe(args.work), args.script, "mcp")
    samples, lines = [], []
    with open(run_dir / "java.out.txt", "wb") as out:
        p = subprocess.Popen(cmd, env=env, cwd=str(run_dir), stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        resources, start = Resources(p.pid), time.time()
        while p.poll() is None:
            if (now := resources.read()) and time.time() - start < args.minutes * 60:
                samples.append(now)
                lines.append(f"{time.time() - start:.0f} " + " ".join(map(str, now)))
                (run_dir / "samples.txt").write_text("\n".join(["s " + ", ".join(Resources.NAMES), *lines]), encoding="utf-8")
            time.sleep(2)
    if p.returncode == SKIP:
        print("SKIP: no GL window")
        return SKIP
    if p.returncode or len(samples) < 40:
        print(f"FAIL: the game ended with {p.returncode} after {len(samples)} samples (java.out.txt)")
        return 1
    quarter, bad = len(samples) // 4, 0
    print(f"{args.script} for {args.minutes} minutes, {len(samples)} samples; the median of each quarter:")
    for i, name in enumerate(Resources.NAMES):
        q = [sorted(s[i] for s in samples[k * quarter:(k + 1) * quarter])[quarter // 2] for k in range(4)]
        grew = q[3] - q[1]
        bad += grew > GROWTH[i]
        print(f"  {name}: {', '.join(map(str, q))}{'   GREW' if grew > GROWTH[i] else ''}")
    log = (run_dir / "data" / "logs" / "runtime.log").read_text(encoding="utf-8", errors="replace")
    if "failed" in log or "stopped" in log.replace("the Rust engine stopped with the game", ""):
        print("FAIL: the runtime failed (runtime.log)")
        return 1
    return 1 if bad else 0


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
    args.mode = "gl"
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp")
    if code == SKIP:
        print("SKIP: no GL window")
        return SKIP
    gl = data.parent / "gl.txt"
    if code != 0 or "done" not in events or not gl.exists():
        print(f"FAIL bedwars: exit {code}; events: {events[-3:]}")
        return 1
    if events != expected_lines("bedwars", "mcp", "events"):
        print("FAIL bedwars: the events differ from bedwars.events.txt")
        return 1
    got = gl.read_text(encoding="utf-8").splitlines()
    if got and got[0] == "no framebuffer objects":
        print("SKIP: no framebuffer objects (GDI's GL 1.1)")
        return SKIP
    frames = got[1:]
    drawn = sum(1 for l in frames if not l.endswith(" drawn=0"))
    if not frames or not drawn:
        print(f"FAIL: {len(frames)} frames, {drawn} with pixels drawn: the world pass drew nothing to compare")
        return 1
    frozen = HIGHLIGHT_GL.read_text(encoding="utf-8").splitlines()
    if frozen[0] != got[0]:
        if len(got) != len(frozen):
            print(f"FAIL world-pass GL: {len(frames)} frames, the C++ runtime drew {len(frozen) - 1}")
            return 1
        print(f"note the C++ runtime's frames were taken on another renderer ({frozen[0]}), not on {got[0]}: "
              f"{len(frames)} frames, {drawn} drawing, their pixels not compared")
        return 0
    if got != frozen:
        diff = next((i for i, (a, b) in enumerate(zip(frozen, got)) if a != b), min(len(frozen), len(got)))
        a, b = (l[diff] if diff < len(l) else "<end>" for l in (frozen, got))
        print(f"FAIL world-pass GL: line {diff + 1} differs from the C++ runtime's:\n  C++  {a}\n  Rust {b}")
        return 1
    print(f"ok   world-pass GL: {len(frames)} frames ({drawn} drawing) equal to the C++ runtime's in pixels and GL "
          f"state; {got[0]}")
    return max(gl_other_names(args, classes), gl_after_panic(args, classes, got))


def gl_other_names(args, classes):
    """The highlight in a game with other names (Vanilla, Forge, Fabric): the same pixels and GL state as in Lunar Client."""
    games = ["lunar", *probe_classes.GAMES]
    renamed = [variant_classes(args.work, classes, game)[0] for game in games]
    with ThreadPoolExecutor(len(games)) as pool:
        done = list(pool.map(lambda game, c: run_probe(args, c, "bedwars", game), games, renamed))
    runs = {}
    for game, (code, events, _, data) in zip(games, done):
        gl = data.parent / "gl.txt"
        runs[game] = gl.read_text(encoding="utf-8").splitlines() if gl.exists() else []
        if code != 0 or events != expected_lines("bedwars", "mcp", "events"):
            print(f"FAIL world-pass GL with the names of {game}: exit {code}; events: {events[-3:]}")
            return 1
    lunar, failed = runs["lunar"], 0
    drawn = sum(1 for l in lunar[1:] if not l.endswith(" drawn=0"))
    for game in probe_classes.GAMES:
        differ = sum(a != b for a, b in zip(runs[game], lunar)) + abs(len(runs[game]) - len(lunar))
        failed |= bool(differ or not drawn)
        print(f"{'FAIL' if differ or not drawn else 'ok  '} world-pass GL with the names of {game}: {differ} of {len(lunar) - 1} frames "
              f"differ from Lunar Client's ({drawn} drawing)")
    return int(failed)


def gl_after_panic(args, classes, without):
    """One panic in the middle of the highlight's drawing: that frame lacks what was still to be drawn (and keeps the
    colour set last, which every frame leaves behind); the game's GL state is back, and each later frame is as without
    the panic."""
    code, events, _, data = run_probe(args, classes, "bedwars", "mcp", INSIDE_HIGHLIGHT)
    gl, log = data.parent / "gl.txt", data / "logs" / "runtime.log"
    if code != 0 or not gl.exists() or events != expected_lines("bedwars", "mcp", "events"):
        print(f"FAIL world-pass GL with a panic: exit {code}; events: {events}")
        return 1
    restarts = log.read_text(encoding="utf-8", errors="replace").count("the runtime failed in render-entities ")
    got = gl.read_text(encoding="utf-8").splitlines()
    differ = [i for i, (a, b) in enumerate(zip(without, got)) if a != b]
    if restarts != 1 or len(got) != len(without) or len(differ) != 1:
        print(f"FAIL world-pass GL with a panic: {restarts} failures in runtime.log (1 expected); {len(got) - 1} frames "
              f"({len(without) - 1} expected); {len(differ)} differ in pixels or GL state from the run without it "
              f"(1 expected: the frame that failed), at lines {differ[:5]}")
        return 1
    print("ok   world-pass GL with a panic in the middle of a frame: only that frame differs")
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
                   help=f"one of {', '.join([*VARIANTS, *OVERLAYS])}, or jni-<seed>")
    p.add_argument("--overlay", type=Path, help="VigilTestOverlay.dll: its variants instead of the others")
    p.add_argument("--update-events", action="store_true",
                   help="write each script's events to tests/probe-game/expected (review the change)")
    p.add_argument("--jobs", type=int, default=JOBS, help="runs at once (default %(default)s)")
    p.add_argument("--frame-ms", type=int, help="pause after each frame (default 16): a slow machine, on which "
                                                "every script must still give its events")
    p.add_argument("--stall", nargs=2, type=int, metavar=("TICK", "MS"),
                   help="one pause at a tick, in the first attempt only: a stalled run is repeated")
    f = sub.add_parser("failure")
    for a in ("--dll", "--host", "--work"):
        f.add_argument(a, type=Path, required=True)
    f.add_argument("--entry", action="append", choices=[*INSIDE, *ENTRIES, *REFUSED_STARTS, *IMPOSSIBLE_STARTS])
    f.add_argument("--jobs", type=int, default=JOBS, help="runs at once (default %(default)s)")
    q = sub.add_parser("perf")
    for a in ("--dll", "--host", "--work"):
        q.add_argument(a, type=Path, required=True)
    q.add_argument("--runs", type=int, default=5)
    g = sub.add_parser("gl")
    for a in ("--dll", "--host", "--work"):
        g.add_argument(a, type=Path, required=True)
    n = sub.add_parser("endure")
    for a in ("--dll", "--host", "--work"):
        n.add_argument(a, type=Path, required=True)
    n.add_argument("--script", default="match", choices=SCRIPTS)
    n.add_argument("--minutes", type=int, default=30)
    d = sub.add_parser("ends")
    for a in ("--dll", "--host", "--harness", "--work"):
        d.add_argument(a, type=Path, required=True)
    d.add_argument("--end", action="append", choices=list(ENDS))
    d.add_argument("--jobs", type=int, default=JOBS, help="games at once (default %(default)s)")
    c = sub.add_parser("record")
    for a in ("--dll", "--host", "--harness", "--work"):
        c.add_argument(a, type=Path, required=True)
    c.add_argument("--reference", type=Path, default=REFERENCE)
    c.add_argument("--jobs", type=int, default=JOBS, help="runs at once (default %(default)s)")
    r = sub.add_parser("replay")
    for a in ("--harness", "--work"):
        r.add_argument(a, type=Path, required=True)
    r.add_argument("--reference", type=Path, default=REFERENCE)
    r.add_argument("--jobs", type=int, default=JOBS, help="tapes at once (default %(default)s)")
    v = sub.add_parser("live")
    for a in ("--harness", "--work", "--tapes"):
        v.add_argument(a, type=Path, required=True)
    v.add_argument("--jobs", type=int, default=2, help="tapes at once (default %(default)s; a tape has up to 256 MB)")
    args = ap.parse_args()
    # Every run has a working folder of its own, and Java loads a library by its absolute path only.
    for name, value in vars(args).items():
        if isinstance(value, Path):
            setattr(args, name, value.resolve())
    return {"probe": cmd_probe, "failure": cmd_failure, "perf": cmd_perf, "gl": cmd_gl, "endure": cmd_endure, "ends": cmd_ends,
            "record": cmd_record, "replay": cmd_replay, "live": cmd_live}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())

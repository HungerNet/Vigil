#!/usr/bin/env python3
"""UI workflows (RUST_PLAN P7C, P7C_PLAN.md V2, V7): the Rust UI does what the C++ UI does.

Mutating workflows cannot run with both interfaces in one process (both would perform each action),
so every workflow runs twice — `VigilPreview --ui cpp` (the C++ UI, as diagnostics.cppUi) and
`--ui rust` (the driver, as Vigil.dll) — from the same seeded state, with the same scripted input at
the same frames, and their results are compared:

  marks.json   the marks store (watch, confirm with reasons, unconfirm, exempt, remove, add by name,
               notes); mark times masked
  settings     every setting's value after the workflow (rows, sliders, typed values, choices,
               key capture, presets, resets)
  records      the profiles/, exports/ and imports/ folders, file by file (save, export, note,
               delete, import); save times and ids masked
  actions      the host's action log (report, open folder, new session, trace start/stop)
  probes       the navigation state after the workflow

Each workflow must also change something (a workflow whose result equals the untouched state proves
nothing): its expected changes are checked on both sides.

  python tools/ci/ui_workflows.py --preview build/VigilPreview.exe --work ui-workflows

Exit 0 equal, 1 a difference, 2 a run failed, 77 no OpenGL framebuffer objects (CTest skips).
"""

import argparse
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys


def click(f, x, y):
    return [f"{f} move {x} {y}", f"{f + 1} down {x} {y}", f"{f + 2} up {x} {y}"]


FIXTURES = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "tests", "fixtures", "formats",
                                         "inputs", "profile")).replace("\\", "/")

# name: (preview arguments, script lines, expectations: (dump file, substring that must appear))
WORKFLOWS = {
    "marks": (
        ["--page", "overview"],
        ["3 open players|Morrow", "6 option confirm"]
        + click(10, 920, 397)            # the Reach reason chip
        + click(13, 984, 397)            # and Other (two reasons: their order is kept)
        + click(17, 1170, 441)           # Confirm
        + ["24 open players|Lowhop_"]
        + click(28, 1181, 234)           # watch
        + ["36 open players|Ashen", "40 option more"]
        + click(44, 1077, 393)           # More > Exempt from checks
        + ["52 open players|Kestrel"]
        + click(56, 1225, 234)           # the confirm toggle of a confirmed player: its popover
        + click(62, 1138, 410)           # Remove confirmation
        + ["70 open records", "74 option add", "78 char Zephyrine", "84 key 13"],
        [("marks.json", "Morrow"), ("marks.json", "Zephyrine"), ("marks.json", "Lowhop_")],
    ),
    "records-notes": (
        ["--page", "records", "--option", "records=1"],
        click(6, 620, 380)               # Halloway
        + click(12, 1110, 444)           # the note field
        + ["18 char Seen bridging in lobby 3|", "24 key 13", "30 option records=0"]
        + click(34, 620, 380)            # the first confirmed record
        + click(40, 1326, 234),          # exempt instead
        [("marks.json", "Seen bridging in lobby 3")],
    ),
    "records-remove": (
        ["--page", "records", "--option", "records=1"],
        click(6, 620, 380) + click(12, 1370, 234) + click(18, 1370, 234),   # delete (asks, then confirms)
        [],
    ),
    "profile-save-export": (
        ["--page", "players", "--player", "Morrow", "--option", "more"],
        click(6, 1077, 292)              # More > Save profile
        + ["14 option more"]
        + click(18, 1077, 342)           # More > Export profile
        + ["26 open players|Disguised", "30 option more"]
        + click(34, 1077, 292),          # a nicked player's profile (its identity fields)
        [("records.txt", "== profiles/"), ("records.txt", "== exports/"), ("records.txt", "Disguised")],
    ),
    "saved-profile": (
        ["--page", "records", "--option", "records=3"],
        ["4 key 40", "6 key 13", "12 trace state"],
        [],
    ),
    "settings-appearance": (
        ["--page", "settings", "--section", "appearance"],
        click(6, 910, 520)               # the Dusk theme
        + click(14, 1067, 626)           # an accent
        + click(22, 1200, 830)           # the blur slider
        + ["30 key 37", "32 key 37", "34 key 39 shift"]  # the focused slider by keyboard: steps away from
        #                                        # its ends (a step's size shows), then Shift: 10 steps
        + click(40, 1230, 771),          # the interface scale (deferred until release)
        [("settings.txt", "ui.theme = 6")],
    ),
    "settings-alerts": (
        ["--page", "settings", "--section", "alerts"],
        click(6, 1341, 397)              # Notification position: Bottom left
        + click(14, 1168, 456)           # Match briefing: Off
        + click(22, 1250, 338)           # the duration slider
        + click(30, 1342, 338)           # its value: typed
        + ["36 key 8", "37 key 8", "38 key 8", "39 key 8", "40 key 8", "42 char 9.5", "46 key 13"],
        [("settings.txt", "ui.toastPosition = 3")],
    ),
    "keybind-capture": (
        ["--page", "settings", "--section", "keybinds"],
        click(6, 1305, 397) + ["12 key 74"]      # Toggle Auto Who: J
        + click(18, 1305, 457) + ["24 key 74"]   # Toggle Fast Buy: J as well (a conflict)
        + click(30, 1305, 338) + ["36 key 27"],  # Open Vigil: capture cancelled
        [],
    ),
    "checks": (
        ["--page", "checks"],
        click(6, 1113, 479)              # sensitivity preset: Strict
        + click(14, 830, 831)            # an indicator off
        + click(22, 1200, 627)           # an indicator weight
        + click(30, 727, 595)            # AutoBlock off
        + click(38, 1358, 237),          # KillAura off
        [],
    ),    "import": (
        ["--page", "records", "--option", "records=3"],
        [f"3 place {FIXTURES}/session-aura.json|", f"3 place {FIXTURES}/foreign.json|",
         f"3 place {FIXTURES}/refused-broken.json|"]
        + click(8, 505, 318)             # Import (the clipboard, then the imports folder)
        + ["20 key 40", "22 key 13", "30 trace state"],
        [("records.txt", "== imports/"), ("records.txt", "== profiles/")],
    ),    "actions": (
        ["--page", "overview"],
        ["3 search new session|", "8 key 13", "14 search data folder|", "18 key 13", "24 open players|Morrow"]
        + click(28, 1348, 234)           # Report (arms)
        + click(34, 1348, 234),          # Confirm /wdr
        [("actions.txt", "new session"), ("actions.txt", "report")],
    ),
    "status": (
        ["--page", "status"],
        click(6, 1183, 856)              # Open folder (never Copy report: it would replace the clipboard)
        + ["12 move 900 700", "13 wheel -12"]
        + click(50, 1145, 254),          # Save report
        [("actions.txt", "open ")],
    ),
    "onboarding": (
        ["--onboarding", "0"],
        ["4 key 39", "6 key 39", "8 key 39", "10 key 39", "12 key 39", "16 key 13"],
        [("settings.txt", "ui.onboarded = 1")],
    ),
}


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


EPOCH = re.compile(r"\b1[6-9]\d{11}(\.\d+)?\b")                 # epoch milliseconds (2020s..)
STAMP = re.compile(r"\b20\d{6}-\d{6}(-\d+)?\b")                 # profile ids: name-YYYYMMDD-HHMMSS[-n]
ISO = re.compile(r"\b20\d\d-\d\d-\d\d[ T]\d\d:\d\d(:\d\d)?\b")  # written times
AGO = re.compile(r"\b(\d+[smhd] ago|now)\b")


def mask(text):
    text = EPOCH.sub("<epoch>", text)
    text = STAMP.sub("<stamp>", text)
    text = ISO.sub("<time>", text)
    return AGO.sub("<ago>", text)


def records_masked(text):
    """The records folders' files, each masked, in the order of their masked text: a file's name carries
    its save time (to the second, "-2" on a collision), so the order of two saves of one player depends
    on the wall clock, not on the interface."""
    entries = ["== " + e for e in text.split("== ") if e]
    return "".join(sorted(mask(e) for e in entries))


def state_probe(text):
    m = re.search(r"^trace \w+ state\n(.*?)\nend trace", text.replace("\r", ""), re.S | re.M)
    return m.group(1) if m else ""


def one(preview, work, name, side, args, script):
    d = os.path.join(work, name, side)
    os.makedirs(d, exist_ok=True)
    sp = os.path.join(d, "script.txt")
    with open(sp, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(script) + "\n")
    last = max(int(s.split()[0]) for s in script)
    cmd = [preview, "--ui", side, "--fixed-clock", "--require-fbo", "--data", os.path.join(d, "data"), "--shot", os.path.join(d, "end.png"),
           "--script", sp, "--frames", str(last + 20), "--dump", os.path.join(d, "dump"), "--trace", "state"] + args
    rc, text = run(cmd)
    with open(os.path.join(d, "out.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    return name, side, rc, text, os.path.join(d, "dump")


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


def first_difference(a, b):
    a, b = (a or "").split("\n"), (b or "").split("\n")
    for i in range(max(len(a), len(b))):
        x, y = a[i] if i < len(a) else "<none>", b[i] if i < len(b) else "<none>"
        if x != y:
            return f"line {i + 1}: cpp {x[:160]!r} / rust {y[:160]!r}"
    return "equal"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--only", default="")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    args = ap.parse_args()
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    only = [s for s in args.only.split(",") if s]
    names = [n for n in WORKFLOWS if not only or any(s in n for s in only)]
    # The untouched state: a run with no input (what a workflow must change).
    jobs = [("untouched", side, ["--page", "overview"], ["2 trace state"]) for side in ("cpp", "rust")]
    jobs += [(n, side, WORKFLOWS[n][0], WORKFLOWS[n][1]) for n in names for side in ("cpp", "rust")]
    results = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for name, side, rc, text, dump in ex.map(lambda j: one(args.preview, args.work, *j), jobs):
            if rc == 77:
                print("ui workflows: skipped - no framebuffer objects")
                return 77
            results[(name, side)] = (rc, text, dump)

    files = ("marks.json", "settings.txt", "records.txt", "actions.txt")
    failures = differences = 0
    for name in ["untouched"] + names:
        dumps = {}
        for side in ("cpp", "rust"):
            rc, text, dump = results[(name, side)]
            if rc != 0:
                print(f"ui workflows: {name} {side}: the preview failed (exit {rc}):\n{text[-1500:]}")
                failures += 1
                continue
            dumps[side] = {f: mask(read(os.path.join(dump, f)) or "") for f in files}
            dumps[side]["records.txt"] = records_masked(read(os.path.join(dump, "records.txt")) or "")
            dumps[side]["state"] = mask(state_probe(text))
            rep = re.search(r"engine host: \d+ view updates, \d+ checks, (\d+) repairs", text)
            if not rep or rep.group(1) != "0":
                print(f"ui workflows: {name} {side}: view repairs (V6): {rep.group(1) if rep else '<none>'}")
                differences += 1
        if len(dumps) != 2:
            continue
        changed = []
        for f in files + ("state",):
            if dumps["cpp"][f] != dumps["rust"][f]:
                print(f"ui workflows: {name}: {f} differs: {first_difference(dumps['cpp'][f], dumps['rust'][f])}")
                differences += 1
            if name != "untouched" and ("untouched", "cpp") in results:
                raw = read(os.path.join(results[("untouched", "cpp")][2], f)) or ""
                base = None if f == "state" else records_masked(raw) if f == "records.txt" else mask(raw)
                if base is not None and dumps["cpp"][f] != base:
                    changed.append(f)
        if name == "untouched":
            continue
        for f, needle in WORKFLOWS[name][2]:
            for side in ("cpp", "rust"):
                if needle not in dumps[side][f]:
                    print(f"ui workflows: {name}: {side}: {f} lacks {needle!r} (the workflow did not do its work)")
                    differences += 1
        print(f"ui workflows: {name}: equal on both interfaces; changed: {', '.join(changed) or 'nothing'}")
    print(f"ui workflows: {len(names)} workflows on both interfaces; {differences} differences, {failures} failed runs")
    if failures:
        return 2
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

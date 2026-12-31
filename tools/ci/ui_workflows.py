#!/usr/bin/env python3
"""UI workflows: what somebody reaches with the mouse, the keyboard and the clipboard in Vigil's interface.

Each workflow starts from the same demonstration, gets a script of input, and must leave behind what
tests/fixtures/ui-reference/workflows.json holds (--record writes it anew):

  marks.json   the marks store (watch, confirm with reasons, unconfirm, exempt, remove, add by name,
               notes); mark times masked
  settings     every setting's value after the workflow (rows, sliders, typed values, choices,
               key capture, presets, resets)
  records      the profiles/, exports/ and imports/ folders, file by file (save, export, note,
               delete, import); save times, ids and the writing version masked; each file is kept as
               its name and the SHA-1 of its masked text (the run's dump in --work holds the text)
  actions      the host's action log (report, open folder, new session, trace start/stop)
  state        where the interface is after the workflow
  clipboard    what was copied: only for the words that a workflow expects (a report tells of the computer)

Each workflow must also change something (a workflow whose result equals the untouched state proves
nothing): its expected changes are checked, and the untouched run itself is compared as well.

  python tools/ci/ui_workflows.py --preview build/cargo/release/vigil-app-preview.exe --work ui-workflows

Exit 0 equal, 1 a difference, 2 a run failed. Without a graphics card (hosted runners; --soft) it draws in memory.
"""

import argparse
import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_REFERENCE = os.path.join(HERE, "..", "..", "tests", "fixtures", "ui-reference", "workflows.json")


def click(f, x, y):
    return [f"{f} move {x} {y}", f"{f + 1} down {x} {y}", f"{f + 2} up {x} {y}"]


FIXTURES = os.path.normpath(os.path.join(HERE, "..", "..", "tests", "fixtures", "formats",
                                         "inputs", "profile")).replace("\\", "/")

# name: (preview arguments, script lines, expectations: (dump file, substring that must appear))
WORKFLOWS = {
    "marks": (
        ["--page", "overview"],
        ["3 open players|Morrow", "6 option confirm"]
        + click(12, 950, 424)            # Reach is ticked already, now "Something else" as well
        + click(17, 1170, 479)           # Confirm
        + ["24 open players|Lowhop_"]
        + click(28, 1112, 234)           # watch
        + ["36 open players|Ashen", "40 option more"]
        + click(44, 1077, 444)           # More > Exempt from checks
        + ["52 open players|Kestrel"]
        + click(56, 1225, 234)           # the confirm toggle of a confirmed player: its popover
        + click(62, 1138, 420)           # Remove confirmation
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
    "evidence-card": (                   # of a player here, and of a past match
        ["--page", "players", "--player", "Kestrel"],
        click(6, 1007, 235) + ["40 open matches"] + click(60, 1000, 445) + click(80, 1195, 235),
        [("records.txt", "== cards/Kestrel")],
    ),
    "past-match": (                      # a flagged player of it is opened and saved; the match is deleted (asks, then does)
        ["--page", "matches"],
        click(6, 1000, 445) + click(30, 1240, 235) + click(50, 851, 249) + click(60, 1370, 234) + click(66, 1370, 234),
        [("records.txt", "== profiles/Kestrel"), ("records.txt", "== history/matches.json")],
    ),
    "saved-profile": (
        ["--page", "records", "--option", "records=3"],
        ["4 key 40", "6 key 13", "12 trace state"],
        [],
    ),
    "settings-appearance": (
        ["--page", "settings", "--section", "appearance"],
        click(6, 910, 520)               # the Dusk theme
        + click(14, 1049, 653)           # an accent
        + ["20 move 900 600", "21 wheel -12"]
        + click(42, 1240, 850)           # the blur slider
        + ["50 key 37", "52 key 37", "54 key 39 shift"]  # the focused slider by keyboard: steps away from
        #                                        # its ends (a step's size shows), then Shift: 10 steps
        + click(60, 1230, 789),          # the interface scale (deferred until release)
        [("settings.txt", "ui.theme = 6"), ("settings.txt", "ui.scale = 1.5\n"), ("settings.txt", "ui.blur = 2.")],
    ),
    "settings-theme-editor": (
        ["--page", "settings", "--section", "appearance"],
        click(6, 1325, 540)              # the Custom theme
        + click(14, 940, 760)            # a colour from the field
        + click(22, 1150, 735) + [f"{26 + k} key 8" for k in range(8)] + ["36 char #20C040", "40 key 13"],
        [("settings.txt", "ui.theme = 9"), ("settings.txt", "ui.custom.hue = 132")],
    ),
    "settings-server-list": (
        ["--page", "settings", "--section", "servers"],
        ["5 move 900 600", "6 wheel -12"]
        + click(40, 1000, 448) + ["46 char Survival.example.net:25565", "50 key 13"]
        + click(60, 809, 448)            # PvP
        + click(66, 1000, 448) + ["72 char duels.example.net", "76 key 13"],
        [("settings.txt", "servers.smp = 0 text survival.example.net\n"), ("settings.txt", "servers.pvp = 0 text duels.example.net\n")],
    ),
    "settings-alerts": (
        ["--page", "settings", "--section", "on screen"],
        click(6, 1218, 467) + click(30, 1107, 618)       # Notification position: Bottom left
        + click(50, 1250, 398)           # the duration slider
        + click(58, 1342, 398)           # its value: typed
        + ["64 key 8", "65 key 8", "66 key 8", "67 key 8", "68 key 8", "70 char 9.5", "74 key 13"]
        + click(78, 1328, 544)           # Notification size: Detailed
        + click(100, 500, 410)            # the tab Alerts
        + click(130, 1081, 494),         # Match briefing: Off
        [("settings.txt", "ui.toastPosition = 3"), ("settings.txt", "ui.toastSize = 1"), ("settings.txt", "alerts.briefing = 0"),
         ("settings.txt", "ui.toastSeconds = 9.5")],
    ),
    "move-overlay": (                    # Both are dragged, then one moved on with the arrow keys; Escape goes back to the settings.
        ["--page", "settings", "--section", "on screen"],
        click(50, 1300, 649)
        + ["90 move 1400 50", "92 down 1400 50", "94 move 900 500", "96 move 500 600", "98 up 500 600",
           "102 move 800 100", "104 down 800 100", "106 move 805 700", "108 move 805 960", "110 up 805 960",
           "114 key 9", "118 key 39", "120 key 39 shift", "130 key 27", "150 trace state"],
        [("settings.txt", "ui.toastPosition = 4\n"), ("settings.txt", "ui.cardY = 1\n"), ("state", "open 1 ")],
    ),
    "settings-advanced": (
        ["--page", "settings", "--section", "advanced"],
        ["2 set combat.range 8", "2 set exempt.iceTicks 10", "5 move 900 600", "20 wheel -40"]
        + click(60, 815, 871)            # Reset all advanced settings
        + ["66 key 49 ctrl", "74 search Settle", "84 key 13"],  # Overview; a setting from the search: opens the section
        [("settings.txt", "combat.range = 6\n"), ("settings.txt", "exempt.iceTicks = 40\n"), ("state", "section 15 ")],
    ),
    "settings-own-servers": (
        ["--page", "settings", "--section", "servers"],
        ["5 move 900 600", "6 wheel -12"]
        + click(40, 808, 604) + ["46 char Friends", "50 move 900 500", "51 wheel -12"]  # Add a server profile, its name
        + click(90, 1335, 606)           # PvP
        + click(98, 1000, 758) + ["104 char play.example.net:25565", "108 key 13", "112 char 10.0.0.7", "116 key 13"],
        [("settings.txt", 'servers.own = 0 text {"profiles":[{"name":"Friends","kind":"pvp","combat":"automatic","addresses":["play.example.net","10.0.0.7"]}]}')],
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
        click(6, 1113, 480)              # sensitivity preset: Strict
        + click(14, 830, 853)            # an indicator off
        + click(22, 1200, 628)           # an indicator weight
        + click(30, 727, 655)            # AutoBlock off
        + click(38, 1358, 237),          # KillAura off
        [("settings.txt", "checks.killaura.enabled = 0"), ("settings.txt", "checks.killaura.preset = 2"),
         ("settings.txt", "checks.autoblock.enabled = 0")],
    ),
    "import": (
        ["--page", "records", "--option", "records=3"],
        [f"3 place {FIXTURES}/session-aura.json|", f"3 place {FIXTURES}/foreign.json|",
         f"3 place {FIXTURES}/refused-broken.json|"]
        + click(8, 505, 318)             # Import (the clipboard, then the imports folder)
        + ["20 key 40", "22 key 13", "30 trace state"],
        [("records.txt", "== imports/"), ("records.txt", "== profiles/")],
    ),
    # The same button with something on the clipboard (the preview's own, never the computer's): two files copied in Explorer,
    # of which one is not a profile, a file's path in quotation marks, and a profile's text.
    "import-copied-files": (
        ["--page", "records", "--option", "records=3"],
        [f"3 copied-files {FIXTURES}/session-aura.json|{FIXTURES}/refused-not-a-profile.json"] + click(8, 505, 318),
        [("records.txt", "== profiles/Aura")],
    ),
    "import-copied-path": (
        ["--page", "records", "--option", "records=3"],
        [f'3 copied "{FIXTURES}/session-aura.json"|'] + click(8, 505, 318),
        [("records.txt", "== profiles/Aura")],
    ),
    "import-copied-text": (
        ["--page", "records", "--option", "records=3"],
        [f"3 copied-text-of {FIXTURES}/session-aura.json|"] + click(8, 505, 318),
        [("records.txt", "== profiles/Aura")],
    ),
    "paste": (
        ["--page", "records", "--option", "records=1"],
        ["3 copied Seen bridging in lobby 3|"]
        + click(6, 620, 380)             # Halloway
        + click(12, 1110, 444)           # the note field
        + ["18 char \x16", "24 key 13"],         # Ctrl+V, as Windows gives it to a text field
        [("marks.json", "Seen bridging in lobby 3")],
    ),
    "actions": (
        ["--page", "overview"],
        ["3 search new session|", "8 key 13", "14 search data folder|", "18 key 13", "24 open players|Morrow"]
        + click(28, 1348, 234)           # Report (arms)
        + click(34, 1348, 234),          # Confirm /wdr
        [("actions.txt", "new session"), ("actions.txt", "report")],
    ),
    "report-with-a-reason": (
        ["--page", "players", "--player", "Lowhop_"],
        ["0 server play.example.net",
         '1 set servers.own|{"profiles":[{"name":"Friends","addresses":["example.net"],"report":"/report <player> <reason>"}]}']
        + click(6, 1348, 234)            # Report: asks for the reason
        + click(20, 1100, 395)           # the second one
        + click(30, 1333, 488),          # Send
        [("actions.txt", "report Lowhop_: Speed")],
    ),
    "report-command": (                  # a server's own command, typed
        ["--page", "settings", "--section", "servers"],
        ['1 set servers.own|{"profiles":[{"name":"Friends","kind":"smp","addresses":["example.net"]}]}', "5 move 900 600", "6 wheel -12"]
        + click(40, 900, 617) + ["50 move 900 500", "51 wheel -12"]
        + click(90, 1303, 649) + click(110, 1000, 693) + ["116 char ticket {player}"],
        [("settings.txt", '"report":"/ticket <player>"')],
    ),
    "match-summary": (                   # a player is reported, the menu closes, and the server says that the match is over
        ["--page", "players", "--player", "Lowhop_"],
        ["1 set utilities.matchSummary 1"]
        + click(10, 1348, 234) + click(30, 1348, 234)   # Report, and again to send it
        + ["50 close", "80 said Winner:", "150 move 10 10"],
        [("actions.txt", "report Lowhop_"), ("state", "open 0 ")],
    ),
    "status": (
        ["--page", "status"],
        ["2 move 900 700", "3 wheel -3"]
        + click(40, 1183, 670)           # Open folder
        + ["46 move 900 700", "47 wheel -12"]
        + click(84, 1145, 283)           # Save report
        + click(92, 1020, 283),          # Copy report
        [("actions.txt", "open "), ("clipboard.txt", "Vigil diagnostics report"), ("clipboard.txt", "[Game & hooks]")],
    ),
    "help": (                            # everything is chosen, and an email is wanted
        ["--page", "help"],
        click(10, 845, 599) + click(30, 526, 687),   # Choose everything, Write email
        [("actions.txt", "package 415")],
    ),
    "replay-names": (                    # one is kept, renamed with Enter, and not with Esc
        ["--page", "replays", "--option", "replays-tab=2"],
        click(10, 1030, 378)             # Keep
        + click(20, 1170, 230)           # the pencil
        + ["30 key 8 ctrl", "32 char Best game|", "36 key 13"]
        + click(50, 1170, 230) + ["60 char xyz", "64 key 27"],
        [("actions.txt", "keep Hypixel Bed Wars 01-01 20.24.vreplay true"),
         ("actions.txt", "rename Hypixel Bed Wars 01-01 20.24.vreplay to Best game")],
    ),
    # The first start: the sample alert is opened with the menu key (released first: it opened the menu), every choice is
    # made, Enter ends it.
    "onboarding": (
        ["--onboarding", "0"],
        ["2 key 161", "4 key 39", "40 key 161", "60 key 39"]
        + click(80, 720, 407)            # alerts on the screen: off
        + click(90, 879, 470)            # bottom left
        + click(100, 1033, 537)          # Strict, for every check
        + click(110, 967, 621)           # the theme Paper
        + ["130 key 39"]
        + click(150, 1087, 344)          # Auto Who
        + click(160, 1087, 458)          # the party detectors
        + ["180 key 13"],
        [("settings.txt", "ui.onboarded = 1"), ("settings.txt", "alerts.toast = 0"),
         ("settings.txt", "ui.toastPosition = 3"), ("settings.txt", "checks.reach.preset = 2"),
         ("settings.txt", "checks.killaura.preset = 2"), ("settings.txt", "ui.theme = 7"),
         ("settings.txt", "utilities.autoWho = 1"), ("settings.txt", "utilities.partyChat = 1"),
         ("settings.txt", "utilities.partyQueue = 1"), ("settings.txt", "utilities.fastBuy = 0"),
         ("settings.txt", "discord.presence = 0"), ("settings.txt", "ui.discordSeen = 1"),
         ("state", "open 1 "), ("state", " onboarding 0 ")],
    ),
    # Escape ends it from the sample alert, by a click on the alert it goes on; the menu stays open.
    "onboarding-escape": (
        ["--onboarding", "0"],
        ["4 key 39"] + click(40, 1400, 50) + ["60 key 37", "80 key 27"],
        [("settings.txt", "ui.onboarded = 1"), ("state", "open 1 "), ("state", " onboarding 0 step 1 ")],
    ),
    # Its switch for Discord.
    "onboarding-discord": (
        ["--onboarding", "4"],
        click(40, 1087, 515) + ["60 key 13"],
        [("settings.txt", "ui.onboarded = 1"), ("settings.txt", "discord.presence = 1"), ("settings.txt", "discord.numbers = 0"),
         ("settings.txt", "ui.discordSeen = 1")],
    ),
    # Who has seen the introduction before it had that switch is offered it over the page: once, whatever the answer.
    "discord-offer-yes": (
        ["--page", "overview"], ["0 set ui.discordSeen 0"] + click(40, 1364, 190),
        [("settings.txt", "discord.presence = 1"), ("settings.txt", "ui.discordSeen = 1"), ("state", "open 1 page 0 ")],
    ),
    "discord-offer-choose": (
        ["--page", "overview"], ["0 set ui.discordSeen 0"] + click(40, 1258, 190),
        [("settings.txt", "discord.presence = 0"), ("settings.txt", "ui.discordSeen = 1"), ("state", " section 13 ")],
    ),
    "discord-offer-no": (
        ["--page", "overview"], ["0 set ui.discordSeen 0"] + click(40, 1143, 190),
        [("settings.txt", "discord.presence = 0"), ("settings.txt", "ui.discordSeen = 1"), ("state", "open 1 page 0 ")],
    ),
    # The menu key closes the menu, but not while the press that opened it lasts.
    "menu-key-held": (["--page", "overview"], ["10 key 161"], [("state", "open 1 ")]),
    "menu-key": (["--page", "overview"], ["10 key 161", "20 key 161"], [("state", "open 0 ")]),
    "menu-key-typing": (["--page", "overview"], ["6 search Mor", "10 key 161", "20 key 161"],
                        [("state", "open 1 "), ("state", " search 1 ")]),
}

FILES = ("marks.json", "settings.txt", "records.txt", "actions.txt")


def run(cmd):
    # The import's file name is the profile's export time in local time: always the zone of the reference.
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=dict(os.environ, TZ="CST6CDT"))
    return r.returncode, r.stdout.decode("utf-8", "replace")


EPOCH = re.compile(r"\b1[6-9]\d{11}(\.\d+)?\b")                 # epoch milliseconds (2020s..)
STAMP = re.compile(r"\b20\d{6}-\d{6}(-\d+)?\b")                 # profile ids: name-YYYYMMDD-HHMMSS[-n]
ISO = re.compile(r"\b20\d\d-\d\d-\d\d[ T]\d\d:\d\d(:\d\d)?\b")  # written times
AGO = re.compile(r"\b(\d+[smhd] ago|now)\b")
WRITER = re.compile(r'"vigil": "[^"]*"')                         # the version that wrote a profile


def mask(text):
    text = EPOCH.sub("<epoch>", text)
    text = STAMP.sub("<stamp>", text)
    text = ISO.sub("<time>", text)
    text = WRITER.sub('"vigil": "<version>"', text)
    return AGO.sub("<ago>", text)


def stored(f, text):
    """What the reference keeps of a result file. The records folders hold whole profiles and exports
    (megabytes per workflow): each file is kept as its masked name and the SHA-1 of its masked text;
    a difference names the file (the run's own dump, in --work, holds the text)."""
    if f != "records.txt":
        return text
    entries = ["== " + e for e in text.split("== ") if e]
    return "".join(e.split("\n", 1)[0] + "  " + hashlib.sha1(e.encode("utf-8")).hexdigest() + "\n" for e in entries)


def records_masked(text):
    """The records folders' files, each masked, in the order of their masked text: a file's name carries
    its save time (to the second, "-2" on a collision), so the order of two saves of one player depends
    on the wall clock, not on the interface."""
    entries = ["== " + e for e in text.split("== ") if e]
    return "".join(sorted(mask(e) for e in entries))


def state_probe(text):
    m = re.search(r"^trace \w+ state\n(.*?)\nend trace", text.replace("\r", ""), re.S | re.M)
    return m.group(1) if m else ""


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


def one(preview, work, soft, name, args, script):
    d = os.path.join(work, name)
    os.makedirs(d, exist_ok=True)
    sp = os.path.join(d, "script.txt")
    with open(sp, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(script) + "\n")
    last = max(int(s.split()[0]) for s in script)
    cmd = [preview, "--fixed-clock", *(["--soft"] if soft else []), "--data", os.path.join(d, "data"), "--shot", os.path.join(d, "end.png"),
           "--script", sp, "--frames", str(last + 20), "--dump", os.path.join(d, "dump"), "--trace", "state"] + args
    rc, text = run(cmd)
    with open(os.path.join(d, "out.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    result = None
    if rc == 0:
        dump = os.path.join(d, "dump")
        result = {f: mask(read(os.path.join(dump, f)) or "") for f in FILES}
        result["records.txt"] = records_masked(read(os.path.join(dump, "records.txt")) or "")
        result["state"] = mask(state_probe(text))
        # Only for what a workflow expects: a copied report tells of the computer.
        result["clipboard.txt"] = read(os.path.join(dump, "clipboard.txt")) or ""
    # The engine must have run throughout.
    rep = re.search(r"engine host: (\w+), \d+ frames, \d+ runtime queries, (\d+) restarts", text)
    repairs = None if rep is None else ("0" if rep.group(1) == "running" and rep.group(2) == "0" else f"{rep.group(1)}, {rep.group(2)} restarts")
    return name, rc, text, result, repairs


def first_difference(a, b, left="reference", right="now"):
    a, b = (a or "").split("\n"), (b or "").split("\n")
    for i in range(max(len(a), len(b))):
        x, y = a[i] if i < len(a) else "<none>", b[i] if i < len(b) else "<none>"
        if x != y:
            return f"line {i + 1}: {left} {x[:160]!r} / {right} {y[:160]!r}"
    return "equal"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--reference", default=DEFAULT_REFERENCE)
    ap.add_argument("--soft", action="store_true", help="draw in memory, without the graphics card")
    ap.add_argument("--only", default="")
    ap.add_argument("--record", action="store_true", help="write the references (after looking at what changed)")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    args = ap.parse_args()
    if not args.soft:
        rc = check(args)
        if rc != 77:
            return rc
        print("ui workflows: no graphics card with OpenGL framebuffers here: drawn in memory only")
        args.soft = True
    return check(args)


def check(args):
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    only = [s for s in args.only.split(",") if s]
    names = [n for n in WORKFLOWS if not only or any(s in n for s in only)]
    # The untouched state: a run with no input (what a workflow must change).
    jobs = [("untouched", ["--page", "overview"], ["2 trace state"])]
    jobs += [(n, WORKFLOWS[n][0], WORKFLOWS[n][1]) for n in names]
    results = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        for name, rc, text, result, repairs in ex.map(lambda j: one(args.preview, args.work, args.soft, *j), jobs):
            if rc == 77:
                ex.shutdown(cancel_futures=True)
                return 77
            results[name] = (rc, text, result, repairs)

    with open(args.reference, encoding="utf-8") as f:
        document = json.load(f)
    ref = document["workflows"]
    if args.record:
        for name, (rc, _, now, _) in results.items():
            if rc == 0:
                ref[name] = {f: stored(f, now[f]) for f in FILES + ("state",)}
        for name in [n for n in ref if n != "untouched" and n not in WORKFLOWS]:
            del ref[name]
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(document, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"ui workflows: recorded {len(results)} workflows")
    failures = differences = 0
    for name in ["untouched"] + names:
        rc, text, now, repairs = results[name]
        if rc != 0:
            print(f"ui workflows: {name}: the preview failed (exit {rc}):\n{text[-1500:]}")
            failures += 1
            continue
        if repairs not in (None, "0"):
            print(f"ui workflows: {name}: the engine host did not run throughout: {repairs}")
            differences += 1
        want = ref.get(name)
        if want is None:
            print(f"ui workflows: {name}: not in the references")
            differences += 1
        for f in FILES + ("state",) if want else ():
            if want[f] != stored(f, now[f]):
                print(f"ui workflows: {name}: {f} differs: {first_difference(want[f], stored(f, now[f]))}")
                differences += 1
        if name == "untouched":
            continue
        changed = [f for f in FILES if stored(f, now[f]) != ref["untouched"][f]]
        for f, needle in WORKFLOWS[name][2]:
            if needle not in now[f]:
                print(f"ui workflows: {name}: {f} lacks {needle!r} (the workflow did not do its work)")
                differences += 1
        print(f"ui workflows: {name}: as frozen; changed: {', '.join(changed) or 'nothing'}")

    print(f"ui workflows: {len(names)} workflows on the Rust interface; {differences} differences, {failures} failed runs")
    if failures:
        return 2
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

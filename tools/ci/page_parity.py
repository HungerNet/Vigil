#!/usr/bin/env python3
"""Page references: the Rust interface shows
and does what the C++ interface did when it was removed.

Until 1.0-dev.28 a preview drew both interfaces in one process and compared them. 1.0-dev.29 removed the C++
interface; before it did, every capture was frozen from that comparison into
tests/fixtures/ui-reference/pages.json: the frame's digest (FNV-1a 64 of its RGBA bytes) and every probe
(focus order and focused control, navigation state, labels, search results). The check now runs the Rust
interface (`vigil-app-preview --reference`: fixed clock, fixed version, the world band cleared) and
compares both. Nothing differs from run to run, so the tolerance is 0.

  views     every page, tab, overlay and state under every theme at 0.8 and 1.4, and at 1.0 under
            theme 0; the state, focus and labels probes after the capture
  keyboard  scripted key sequences (Tab, Shift+Tab, Ctrl+1..8, Ctrl+K, /, arrows, Enter, Backspace,
            Escape layering) with a probe after every key
  search    a corpus of queries; the result lists (group, score, title, subtitle)

The frames are drawn in memory (vigil_ui::soft), the same on every computer, so their digests are exact everywhere; where there
is a graphics card (--both, the default) its last frame must also be close to the one drawn in memory. Without one (hosted
runners; --soft) the themes are 0 and 4 only, unless --themes says otherwise.

  python tools/ci/page_parity.py --preview build/cargo/release/vigil-app-preview.exe --work page-parity [--record]

--themes, --scales, --phases and --only choose a part of the matrix; --keep keeps every capture. Exit 0
equal, 1 a difference, 2 a run failed. --record writes what was drawn and probed into the references: after an intended
change, once the pictures of --keep were looked at.

--against runs every capture through a second preview too (an earlier build's) and requires the same frame
and probes.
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

VK_TAB, VK_RETURN, VK_ESCAPE, VK_BACK, VK_SPACE = 9, 13, 27, 8, 32
VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN = 37, 38, 39, 40

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_REFERENCE = os.path.join(HERE, "..", "..", "tests", "fixtures", "ui-reference", "pages.json")

# A server where a report wants its reason.
OWN_WITH_REASON = '{"profiles":[{"name":"Friends","addresses":["example.net"],"report":"/report <player> <reason>"}]}'

# Each view: name, preview arguments, script lines ("frame action args"; the page opens at frame 1).
VIEWS = [
    ("overview", ["--page", "overview"], []),
    ("overview-hover", ["--page", "overview", "--mouse", "560,420"], []),
    ("overview-contrast", ["--page", "overview"], ["0 set ui.contrast 1"]),
    ("overview-reduced-motion", ["--page", "overview", "--frames", "30"], ["0 set ui.motion 1"]),
    ("overview-beta-off", ["--page", "overview", "--rules", "26.4.1 modern"], []),
    ("overview-beta-on", ["--page", "overview", "--rules", "26.4.1 modern"], ["0 set alerts.trial 1"]),
    ("overview-played", ["--page", "overview", "--rules", "1.8.9 1.8"], []),
    ("overview-played-beta-on", ["--page", "overview", "--rules", "1.8.9 1.8"], ["0 set alerts.trial 1"]),
    ("overview-focus", ["--page", "overview", "--option", "tab=4"], []),
    ("overview-focus-always", ["--page", "overview"], ["0 set ui.focusRing 1", "2 key 9"]),
    ("menu-opening", ["--page", "overview", "--frames", "6"], []),
    ("menu-closing", ["--page", "overview", "--frames", "70"], ["62 close"]),
    ("players", ["--page", "players"], []),
    ("players-scope1", ["--page", "players", "--option", "scope=1"], []),
    ("players-scope2", ["--page", "players", "--option", "scope=2"], []),
    ("players-scope3", ["--page", "players", "--option", "scope=3"], []),
    ("player-summary", ["--page", "players", "--player", "Kestrel"], []),
    ("player-summary-watched", ["--page", "players", "--player", "Morrow"], []),
    ("player-evidence", ["--page", "players", "--player", "Kestrel", "--tab", "evidence"], []),
    ("player-evidence-details", ["--page", "players", "--player", "Kestrel", "--tab", "evidence", "--option", "details"], []),
    ("replay", [*"--page players --player Kestrel --tab evidence --option replay=35".split()], []),
    ("replay-side", [*"--page players --player Kestrel --tab evidence --option replay=35side".split()], []),
    ("replay-space", [*"--page players --player Kestrel --tab evidence --option replay=35space".split()], []),
    ("replay-space-eyes", [*"--page players --player Kestrel --tab evidence --option replay=35suspect".split()], []),
    ("replay-playing", [*"--page players --player Morrow --tab evidence --option replay=35 --frames 90".split()], ["40 key 32"]),
    ("replay-half-screen", [*"--page players --player Kestrel --tab evidence --option replay=35 --size 960x1080".split()], []),
    ("player-behavior", ["--page", "players", "--player", "Kestrel", "--tab", "behavior"], []),
    ("player-identity", ["--page", "players", "--player", "Kestrel", "--tab", "identity"], []),
    ("player-confirm", ["--page", "players", "--player", "Morrow", "--option", "confirm"], []),
    ("player-confirmed", ["--page", "players", "--player", "Kestrel", "--option", "confirm"], []),
    ("player-confirm-several", ["--page", "players", "--player", "Lowhop_", "--option", "confirm"], []),
    ("player-report", ["--page", "players", "--player", "Lowhop_", "--option", "report"],
     ["0 server play.example.net", f"0 set servers.own|{OWN_WITH_REASON}"]),
    ("player-more", ["--page", "players", "--player", "Kestrel", "--option", "more"], []),
    ("records", ["--page", "records"], []),
    ("records-reasons", ["--page", "records"],
     ["8 move 990 438", "9 down 990 438", "10 up 990 438", "11 move 700 800"]),
    ("records-1", ["--page", "records", "--option", "records=1"], []),
    ("records-2", ["--page", "records", "--option", "records=2"], []),
    ("records-3", ["--page", "records", "--option", "records=3"], []),
    ("records-saved-open", ["--page", "records", "--option", "records=1"], ["3 key 40", "5 key 13"]),
    ("records-add", ["--page", "records", "--option", "add"], ["3 char Ves"]),
    ("matches", ["--page", "matches"], []),
    ("matches-servers", ["--page", "matches"], ["8 move 703 276", "9 down 703 276", "10 up 703 276", "11 move 5 5"]),
    ("matches-half-screen", ["--page", "matches", "--size", "960x1080"], []),
    ("replays", ["--page", "replays"], []),
    ("replays-clips", ["--page", "replays", "--option", "replays-tab=1"], []),
    ("replays-small", ["--page", "replays", "--size", "854x480"], []),
    ("checks", ["--page", "checks"], []),
    # Values of the user's own: the common sensitivity asks before it replaces them.
    ("checks-custom", ["--page", "checks", "--frames", "40"],
     ["0 set checks.reach.preset 2", "8 move 642 277", "9 down 642 277", "10 up 642 277", "11 move 5 5"]),
    ("checks-scrolled", ["--page", "checks", "--mouse", "800,600", "--wheel", "-6", "--frames", "60"], []),
    # A newer version: the checks that only it has, those in beta, and the ones that rest with each kind of combat.
    ("checks-modern", ["--page", "checks", "--rules", "26.4.1 modern"], []),
    ("checks-modern-resting", ["--page", "checks", "--rules", "26.4.1 modern", "--option", "check=2"], []),
    ("checks-modern-old-combat", ["--page", "checks", "--rules", "1.21.11 1.8", "--mouse", "470,500", "--wheel", "-3", "--frames", "60"], []),
    # 1.8.9 as it is played: with the checks and indicators that the C++ engine did not have.
    ("checks-played", ["--page", "checks", "--rules", "1.8.9 1.8", "--mouse", "470,500", "--wheel", "-6", "--frames", "60"], []),
    ("checks-played-newest", ["--page", "checks", "--rules", "1.8.9 1.8", "--option", "check=11"], []),
    # The game in one half of the screen.
    ("checks-half-screen", ["--page", "checks", "--size", "960x1080"], []),
    ("status-half-screen", ["--page", "status", "--size", "960x1080"], []),
    ("player-half-screen", ["--page", "players", "--player", "Kestrel", "--size", "960x1080"], []),
    ("evidence-half-screen", [*"--page players --player Kestrel --tab evidence --size 960x1080".split()], []),
    ("confirmed-half-screen", ["--page", "records", "--option", "records=0", "--size", "960x1080"], []),
    ("saved-half-screen", ["--page", "records", "--option", "records=3", "--size", "960x1080"], []),
    ("utilities", ["--page", "utilities"], []),
    ("utilities-on", ["--page", "utilities"],
     ["0 set utilities.autoGlhf 1", "0 set utilities.autoGg 1", "0 set utilities.matchSummary 1", "0 set utilities.reportReminder 1"]),
    ("utilities-below", [*"--page utilities --mouse 900,700 --wheel -12 --frames 60".split()], []),
    ("utilities-hypixel", ["--page", "utilities", "--option", "utility-tab=1"], []),
    ("utilities-hypixel-below", [*"--page utilities --option utility-tab=1 --mouse 900,700 --wheel -12 --frames 60".split()], []),
    ("status", ["--page", "status"], []),
    ("help", ["--page", "help"], []),
    ("status-details", ["--page", "status", "--option", "status-details"], []),
    ("status-diagnostics", [*"--page status --option status-details --mouse 900,700 --wheel -12 --frames 60".split()], []),
    ("search-empty", ["--page", "overview", "--search", "-"], []),
    ("search-player", ["--page", "overview", "--search", "kes"], []),
    ("search-setting", ["--page", "overview", "--search", "contrast"], []),
    ("search-check", ["--page", "overview", "--search", "reach"], []),
    ("search-none", ["--page", "overview", "--search", "zzzzqq"], []),
    ("onboarding-0", ["--onboarding", "0"], []),
    ("onboarding-1", ["--onboarding", "1"], []),
    ("onboarding-2", ["--onboarding", "2"], []),
    ("onboarding-3", ["--onboarding", "3"], []),
    ("onboarding-4", ["--onboarding", "4"], []),
    ("onboarding-alert-below", ["--onboarding", "1"], ["0 set ui.toastPosition 3"]),
    ("onboarding-mixed", ["--onboarding", "3"], ["0 set checks.reach.preset 2"]),
    ("onboarding-small", ["--onboarding", "4", "--size", "854x480"], []),
    ("onboarding-beta", ["--onboarding", "3", "--rules", "1.8.9 1.8"], []),
    ("onboarding-all-beta", ["--onboarding", "3", "--rules", "26.4.1 modern"], []),
    ("onboarding-mod", ["--onboarding", "4", "--rules", "26.4.1 modern", "--game", "mod vanilla fabric 26.4.1"], []),
    ("discord-offer", ["--page", "overview"], ["0 set ui.discordSeen 0"]),
    ("discord-offer-small", ["--page", "players", "--size", "854x480"], ["0 set ui.discordSeen 0"]),
    ("settings-discord-on", ["--page", "settings", "--section", "discord"],
     ["0 set discord.presence 1"]),
    ("hint-overview", ["--page", "overview"], ["0 set ui.hintsSeen 0"]),
    ("hint-players", ["--page", "players", "--player", "Kestrel"], ["0 set ui.hintsSeen 0"]),
    ("hud", ["--hud"], []),
    ("hud-notice", ["--hud", "--frames", "40"], ["2 notify Profile saved|Kestrel was saved to Records."]),
    ("hud-late", ["--hud", "--frames", "600"], []),
    ("hud-detailed", ["--hud"], ["0 set ui.toastSize 1"]),
    ("hud-below", ["--hud"], ["0 set ui.toastPosition 3"]),
    ("hud-moved", ["--hud", "--frames", "40"],
     ["0 set ui.toastPosition 4", "0 set ui.toastX 0.3", "0 set ui.toastY 0.8", "0 set ui.cardX 0.9", "0 set ui.cardY 1",
      "2 notify Profile saved|Kestrel was saved to Records."]),
    ("activation-moved", ["--activation", "--frames", "40"], ["0 set ui.cardX 0", "0 set ui.cardY 0.8"]),
    ("move-overlay", ["--page", "settings", "--section", "alerts", "--option", "move-overlay"], []),
    ("move-overlay-detailed", ["--page", "settings", "--section", "alerts", "--option", "move-overlay"],
     ["0 set ui.toastSize 1", "0 set ui.toastPosition 3", "0 set ui.cardY 1"]),
    ("hud-summary", ["--hud", "--frames", "60"],
     ["0 set utilities.matchSummary 1", "3 said Winner:"]),
    ("activation", ["--activation", "--frames", "40"], []),
    ("theme-transition", ["--page", "overview", "--transition-to", "2", "--transition-frames", "6"], []),
] + [
    (f"settings-{s.replace(' & ', '-').replace(' ', '-')}", ["--page", "settings", "--section", s], [])
    for s in ("general", "servers", "players", "alerts", "suspect highlight", "sounds",
              "appearance", "accessibility", "keybinds", "recordings", "data", "discord", "updates", "advanced", "about")
] + [
    ("settings-custom-theme", ["--page", "settings", "--section", "appearance"], ["0 set ui.theme 9"]),
    ("settings-custom-editor", ["--page", "settings", "--section", "appearance", "--mouse", "900,600", "--wheel", "-8",
                                "--frames", "60"], ["0 set ui.theme 9"]),
    ("settings-dropdown-open", ["--page", "settings", "--section", "appearance", "--option", "tab=63", "--frames", "100"],
     ["0 set ui.theme 9", "80 key 13"]),
    ("settings-small", ["--page", "settings", "--section", "sounds"], ["0 set ui.scale 0.5", "0 set ui.sounds 1"]),
    ("overview-large", ["--page", "overview"], ["0 set ui.scale 2"]),
    ("overview-blur-most", ["--page", "overview"], ["0 set ui.blur 3"]),
    ("settings-scrolled", ["--page", "settings", "--section", "general", "--mouse", "900,600", "--wheel", "-8",
                           "--frames", "60"], []),
    ("settings-own-servers", ["--page", "settings", "--section", "servers"],
     ['0 set servers.own {"profiles":[{"name":"Friends","kind":"smp","addresses":["play.example.net","10.0.0.7"]},{"name":"Arena","kind":"pvp"}]}',
      "0 set servers.smp|survival.example.net, 10.0.0.9", "0 set servers.pvp|duels.example.net"]),
    ("settings-advanced-changed", ["--page", "settings", "--section", "advanced"],
     ["2 set combat.range 8", "5 move 900 600", "20 wheel -40"]),
    ("settings-found", ["--page", "settings", "--section", "general", "--frames", "60"],
     ["3 move 550 216", "5 down 550 216", "7 up 550 216", "12 char volume"]),
    ("settings-focus", ["--page", "settings", "--section", "appearance", "--option", "tab=6"], []),
    ("settings-typed-number", ["--page", "settings", "--section", "alerts", "--option", "tab=41",
                               "--option", "edit"], ["8 char 4"]),
]


def keys(start, *seq):
    """Script lines: each key (vk or (vk, 'ctrl'/'shift')) at its own frame, a state and focus probe after it."""
    out, f = [], start
    for k in seq:
        vk, mod = (k, "") if isinstance(k, int) else k
        out.append(f"{f} key {vk} {mod}".strip())
        out.append(f"{f + 2} trace state")
        out.append(f"{f + 2} trace focus")
        f += 3
    return out


TAB, STAB = VK_TAB, (VK_TAB, "shift")
KEYBOARD = [
    ("kb-overview-tab", ["--page", "overview"], keys(3, *([TAB] * 14), *([STAB] * 4))),
    ("kb-players-tab", ["--page", "players", "--player", "Kestrel"], keys(3, *([TAB] * 16), *([STAB] * 3))),
    ("kb-records-tab", ["--page", "records"], keys(3, *([TAB] * 10), STAB)),
    ("kb-matches-arrows", ["--page", "matches"], keys(3, VK_DOWN, VK_DOWN, VK_UP, VK_RETURN, VK_BACK)),
    ("kb-escape-replay", ["--page", "players", "--player", "Kestrel", "--tab", "evidence", "--option", "replay=35"],
     keys(3, VK_RIGHT, VK_LEFT, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-overlay", ["--page", "settings", "--section", "alerts", "--option", "move-overlay"],
     keys(3, TAB, VK_DOWN, VK_ESCAPE, VK_ESCAPE)),
    ("kb-checks-tab", ["--page", "checks"], keys(3, *([TAB] * 12), STAB)),
    ("kb-settings-tab", ["--page", "settings", "--section", "appearance"], keys(3, *([TAB] * 14), *([STAB] * 3))),
    ("kb-status-tab", ["--page", "status"], keys(3, *([TAB] * 8))),
    ("kb-pages", ["--page", "overview"], keys(3, *[(48 + n, "ctrl") for n in (2, 3, 4, 5, 6, 7, 8, 9, 1)], VK_BACK, VK_BACK)),
    ("kb-players-arrows", ["--page", "players"], keys(3, VK_DOWN, VK_DOWN, VK_DOWN, VK_UP, VK_RETURN, VK_BACK)),
    ("kb-records-arrows", ["--page", "records", "--option", "records=1"], keys(3, VK_DOWN, VK_RETURN, VK_BACK)),
    ("kb-search", ["--page", "overview"], keys(3, (75, "ctrl")) + ["10 char kes"] + keys(12, VK_DOWN, VK_UP, VK_RETURN)),
    ("kb-search-slash", ["--page", "players"], keys(3, 191) + ["10 char morrow"] + keys(12, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-popup", ["--page", "players", "--player", "Morrow", "--option", "confirm"],
     keys(3, VK_ESCAPE, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-more", ["--page", "players", "--player", "Kestrel", "--option", "more"], keys(3, VK_DOWN, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-search", ["--page", "overview", "--search", "kes"], keys(3, VK_ESCAPE, VK_ESCAPE)),
    # A popup (the theme editor's "Start from" dropdown) is the innermost layer: Escape closes it first.
    ("kb-escape-dropdown", ["--page", "settings", "--section", "appearance", "--option", "tab=63"],
     ["0 set ui.theme 9", "80 key 13", "90 trace state"] + keys(91, VK_ESCAPE, VK_ESCAPE)),
    ("kb-onboarding", ["--onboarding", "0"], keys(4, VK_RIGHT, VK_RIGHT, VK_LEFT, TAB, TAB, VK_ESCAPE)),
    ("kb-picker", ["--page", "records", "--option", "add"], ["3 char Ve"] + keys(5, VK_DOWN, VK_UP, VK_ESCAPE)),
]

SEARCH_QUERIES = [
    "", "k", "kes", "Kestrel", "KESTREL", "morrow", "halloway", "vexley", "fennick", "5f1c", "5f1c0063",
    "reach", "aura", "kill", "autoclick", "velocity", "scaffold", "contrast", "theme", "focus ring", "scale",
    "ui.theme", "alerts.", "toast", "sound", "keybind", "menu key", "overview", "players", "records", "checks",
    "utilities", "settings", "status", "monitor", "new session", "data folder", "intro", "add", "watch",
    "confirm", "matches", "move the overlay", "evidence", "export", "import", "about", "version", "zzzzqq", " ", "  kes  ", "%", "a" * 300,
    "é", "—", "..", "\\", "Ke st", "1", "0.5",
]


def run(cmd):
    # A past match's day is shown in local time: always the zone of the reference.
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=dict(os.environ, TZ="CST6CDT"))
    return r.returncode, r.stdout.decode("utf-8", "replace")


def traces(text):
    """{(side, probe, n): body} — the probes in the order they were printed."""
    out, seen = {}, {}
    cur, body = None, []
    for line in text.replace("\r", "").split("\n"):
        if cur is None:
            m = re.match(r"^trace (cpp|rust|ui) (.*)$", line)
            if m:
                cur, body = (m.group(1), m.group(2)), []
        elif line == "end trace":
            n = seen.get(cur, 0)
            seen[cur] = n + 1
            out[(cur[0], cur[1], n)] = "\n".join(body)
            cur = None
        else:
            body.append(line)
    return out


def side_probes(text, side):
    """[(probe, n, body)] of one side, in a stable order."""
    return sorted((p, n, b) for (s, p, n), b in traces(text).items() if s == side)


def first_difference(a, b, left="reference", right="now"):
    a, b = (a or "").split("\n"), (b or "").split("\n")
    for i in range(max(len(a), len(b))):
        x, y = a[i] if i < len(a) else "<none>", b[i] if i < len(b) else "<none>"
        if x != y:
            return f"line {i + 1}: {left} {x!r} / {right} {y!r}"
    return "equal"


def digest_of(text, side):
    m = re.search(rf"^digest {side} ([0-9a-f]{{16}})\s*$", text, re.M)
    return m.group(1) if m else None


def repairs_bad(text):
    """The engine ran throughout - the engine
    host is running, or restarted where the case asked for it (--restart-at), never stopped or unavailable."""
    m = re.search(r"engine host: (\w+), \d+ frames, \d+ runtime queries, (\d+) restarts", text)
    if m is None:   # a run that ends before the capture (the refused interface) prints none, as before
        return []
    return [] if m.group(1) in ("running", "restarted") else [("engine host", "running", m.group(1))]


def body_hash(body):
    return hashlib.sha1(body.encode("utf-8")).hexdigest()[:16]


def capture(preview, work, name, args, script, theme, scale, probes, keep, against=None, soft=False):
    """One capture. 'against': the same capture through that preview as well, the same frame and probes required."""
    d = os.path.join(work, name)
    os.makedirs(d, exist_ok=True)
    tag = f"t{theme}-s{scale}"
    extra = []
    for p in probes:
        extra += ["--trace", p]
    if script:
        sp = os.path.join(d, f"{tag}.script")
        with open(sp, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(script) + "\n")
        extra += ["--script", sp]
        if "--frames" not in args:
            last = max(int(s.split()[0]) for s in script)
            extra += ["--frames", str(max(90, last + 12))]

    def one(suffix, exe):
        data = os.path.join(d, f"{tag}{suffix}-data")  # a data folder of its own: the jobs run in parallel
        png = os.path.join(d, f"{tag}{suffix}.png")
        cmd = [exe, "--reference", "--soft" if soft else "--both", "--data", data, "--shot", png,
               "--theme", str(theme), "--scale", scale] + args + extra
        rc, text = run(cmd)
        shutil.rmtree(data, ignore_errors=True)
        with open(os.path.join(d, f"{tag}{suffix}.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        return rc, text, png

    rc, text, png = one("", preview)
    r = dict(name=name, tag=tag, key=f"{name} {tag}", rc=rc, text=text, digest=digest_of(text, "ui"),
             probes=side_probes(text, "rust"), bad=repairs_bad(text))
    if against and rc == 0:
        crc, ctext, _ = one("-against", against)
        r["compare_rc"] = crc
        if crc != 0:
            r["text"] = ctext
        want = side_probes(ctext, "rust")
        for what, a, b in (("the frame", digest_of(ctext, "ui"), r["digest"]), ("probes", [(p, n) for p, n, _ in want], [(p, n) for p, n, _ in r["probes"]])):
            if a is None or a != b:
                r["bad"].append((f"{what} (against {os.path.basename(against)})", str(a), str(b)))
        r["bad"] += [(f"{p} #{n} (against {os.path.basename(against)})", a, b)
                     for (p, n, a), (_, _, b) in zip(want, r["probes"]) if a != b]
        r["bad"] += repairs_bad(ctext)
    if not keep and rc == 0 and theme not in (0, 4):
        for p in (png, png.replace(".png", "-against.png")):
            try:
                os.remove(p)
            except OSError:
                pass
    return r


def theme_list(spec):
    out = []
    for part in spec.split(","):
        if "-" in part:
            a, b = part.split("-", 1)
            out.extend(range(int(a), int(b) + 1))
        else:
            out.append(int(part))
    return out


def jobs_for(args, themes):
    phases = set(args.phases.split(","))
    only = [s for s in args.only.split(",") if s]
    pick = lambda n: not only or any(s in n for s in only)  # noqa: E731
    scales = [s.strip() for s in args.scales.split(",")]
    jobs = []
    if "views" in phases:
        for name, a, script in VIEWS:
            if not pick(name):
                continue
            for theme in theme_list(themes):
                for scale in scales:
                    jobs.append((name, a, script, theme, scale, ["state", "focus", "labels"]))
            if args.unit_scale:
                jobs.append((name, a, script, 0, "1", ["state", "focus", "labels"]))
    if "keyboard" in phases:
        for name, a, script in KEYBOARD:
            if pick(name):
                for scale in scales:
                    jobs.append((name, a, script, 0, scale, ["state", "focus"]))
    if "search" in phases and pick("search-corpus"):
        # Before and after the Records page has scanned the saved profiles.
        for name, page in (("search-corpus", "overview"), ("search-corpus-records", "records")):
            jobs.append((name, ["--page", page, "--option", "records=1"], [], 0, "1",
                         [f"search:{q}" for q in SEARCH_QUERIES]))
    return jobs


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True, help="vigil-app-preview.exe")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE, help="pages.json")
    ap.add_argument("--against", help="a second preview: the same frame and probes in every capture")
    ap.add_argument("--record", action="store_true", help="write the references from this run")
    ap.add_argument("--soft", action="store_true", help="in memory only, without the graphics card")
    ap.add_argument("--themes", help="0-8; without a graphics card 0,4")
    ap.add_argument("--scales", default="0.8,1.4")
    ap.add_argument("--no-unit-scale", dest="unit_scale", action="store_false", help="skip the 1.0 captures")
    ap.add_argument("--phases", default="views,keyboard,search")
    ap.add_argument("--only", default="", help="comma-separated substrings of view names")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    ap.add_argument("--keep", action="store_true")
    args = ap.parse_args()
    if not args.soft:
        rc = check(args)
        if rc != 77:
            return rc
        print("page parity: no graphics card with OpenGL framebuffers here: drawn in memory only")
        args.soft = True
    return check(args)


def check(args):
    themes = args.themes or ("0,4" if args.soft else "0-8")
    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    jobs = jobs_for(args, themes)
    with open(args.reference, encoding="utf-8") as f:
        ref = json.load(f)

    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        futs = [ex.submit(capture, args.preview, args.work, n, a, s, t, sc, p, args.keep, args.against, args.soft)
                for n, a, s, t, sc, p in jobs]
        for fut in concurrent.futures.as_completed(futs):
            r = fut.result()
            # Without a graphics card none works. If some did, the card is there, and one that finds none is a failure like any other.
            if (r["rc"] == 77 or r.get("compare_rc") == 77) and all(x["rc"] == 77 for x in results):
                ex.shutdown(cancel_futures=True)
                return 77
            results.append(r)
    results.sort(key=lambda r: r["key"])

    failures = [r for r in results if r["rc"] != 0 or r["digest"] is None or r.get("compare_rc", 0) != 0]
    for r in failures:
        print(f"page parity: {r['key']}: the preview failed (exit {r['rc']}):\n{r['text'][-1500:]}")
    ok = [r for r in results if r not in failures]
    if args.record:
        known = {v[0] for v in VIEWS + KEYBOARD} | {"search-corpus", "search-corpus-records"}
        for part in ("frames", "captures"):  # without the views that are gone
            ref[part] = {k: v for k, v in ref[part].items() if k.split()[0] in known}
        for r in ok:
            ref["frames"][r["key"]] = r["digest"]
            ref["captures"][r["key"]] = [(p, n, body_hash(b)) for p, n, b in r["probes"]]
            ref["probes"].update((body_hash(b), b) for _, _, b in r["probes"])
        used = {h for c in ref["captures"].values() for _, _, h in c}
        ref["probes"] = {h: b for h, b in ref["probes"].items() if h in used}
        for part in ("frames", "captures", "probes"):
            ref[part] = dict(sorted(ref[part].items()))
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(ref, f, indent=1, ensure_ascii=False)
            f.write("\n")
        print(f"page parity: recorded {len(ok)} captures")

    differences, compared_probes, missing = 0, 0, 0
    for r in ok:
        want = ref["captures"].get(r["key"])
        if want is None:
            print(f"page parity: {r['key']}: not in the references")
            missing += 1
            continue
        got = [(p, n, b) for p, n, b in r["probes"]]
        if [(p, n) for p, n, _ in want] != [(p, n) for p, n, _ in got]:
            print(f"page parity: {r['key']}: probes {[(p, n) for p, n, _ in got]} instead of {[(p, n) for p, n, _ in want]}")
            differences += 1
        for (p, n, h), (_, _, b) in zip(want, got):
            compared_probes += 1
            if body_hash(b) != h:
                print(f"page parity: {r['key']}: probe {p} #{n} differs: {first_difference(ref['probes'][h], b)}")
                differences += 1
        for probe, a, b in r["bad"]:
            print(f"page parity: {r['key']}: {probe}: {first_difference(a, b)}")
            differences += 1
        if ref["frames"].get(r["key"]) != r["digest"]:
            print(f"page parity: {r['key']}: frame {r['digest']} instead of {ref['frames'].get(r['key'])}")
            differences += 1
    unrun = 0 if (args.only or args.phases != "views,keyboard,search" or themes != "0-8" or args.scales != "0.8,1.4"
                  or not args.unit_scale) else len(set(ref["captures"]) - {r["key"] for r in results})
    if unrun:
        print(f"page parity: {unrun} referenced captures were not run")
    print(f"page parity: {len(ok)} captures ({len(VIEWS)} views, {len(KEYBOARD)} key sequences, {len(SEARCH_QUERIES)} queries) "
          f"{'in memory only' if args.soft else 'in memory and on the graphics card'}; {compared_probes} probes and {len(ok) - missing} frames compared"
          + (f"; every frame and probe also compared with {os.path.basename(args.against)}'s" if args.against else "")
          + f"; {differences} differences, {missing + unrun} missing, {len(failures)} failed runs")
    if failures:
        return 2
    return 1 if differences or missing or unrun else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Page parity (RUST_PLAN P7C, P7C_PLAN.md V1, V3, V4): the Rust UI shows and does what the C++ UI does.

`VigilPreview --ui compare` runs both interfaces in one process from the same engine state, the same
frames, clock and input, each drawing into the framebuffer in turn; it counts the pixels in which the
two final frames differ and prints each interface's probes (focus order and focused control, the
navigation state, search results). Nothing differs from run to run, so the tolerance is 0.

  views     every page, tab, overlay and state (V1) under every theme and at each scale; the state and
            focus probes of both interfaces after the capture must be equal too
  keyboard  scripted key sequences (Tab, Shift+Tab, Ctrl+1..7, Ctrl+K, /, arrows, Enter, Backspace,
            Escape layering) with a probe after every key (V3)
  search    a corpus of queries; both interfaces' result lists (group, score, title, subtitle) (V4)

Input given to both interfaces in one process must not mutate shared state (both would perform it):
mutating workflows run on each interface separately (ui_workflows.py, V2).

  python tools/ci/page_parity.py --preview build/VigilPreview.exe --work page-parity

--themes (default 0-8), --scales (default 0.8,1.4), --phases (default views,keyboard,search), --only
(view name substrings), --jobs (default: half the processors), --keep (keep every PNG; by default only
the captures that differ and a review set are kept). Exit 0 equal, 1 a difference, 2 a run failed,
77 no OpenGL framebuffer objects (CTest skips).
"""

import argparse
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys

VK_TAB, VK_RETURN, VK_ESCAPE, VK_BACK, VK_SPACE = 9, 13, 27, 8, 32
VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN = 37, 38, 39, 40

# Each view: name, preview arguments, script lines ("frame action args"; the page opens at frame 1).
VIEWS = [
    ("overview", ["--page", "overview"], []),
    ("overview-hover", ["--page", "overview", "--mouse", "560,420"], []),
    ("overview-contrast", ["--page", "overview"], ["0 set ui.contrast 1"]),
    ("overview-reduced-motion", ["--page", "overview", "--frames", "30"], ["0 set ui.motion 1"]),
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
    ("player-behavior", ["--page", "players", "--player", "Kestrel", "--tab", "behavior"], []),
    ("player-identity", ["--page", "players", "--player", "Kestrel", "--tab", "identity"], []),
    ("player-confirm", ["--page", "players", "--player", "Morrow", "--option", "confirm"], []),
    ("player-more", ["--page", "players", "--player", "Kestrel", "--option", "more"], []),
    ("records", ["--page", "records"], []),
    ("records-1", ["--page", "records", "--option", "records=1"], []),
    ("records-2", ["--page", "records", "--option", "records=2"], []),
    ("records-3", ["--page", "records", "--option", "records=3"], []),
    ("records-saved-open", ["--page", "records", "--option", "records=1"], ["3 key 40", "5 key 13"]),
    ("records-add", ["--page", "records", "--option", "add"], ["3 char Ves"]),
    ("checks", ["--page", "checks"], []),
    ("checks-scrolled", ["--page", "checks", "--mouse", "800,600", "--wheel", "-6", "--frames", "60"], []),
    ("utilities", ["--page", "utilities"], []),
    ("status", ["--page", "status"], []),
    ("status-diagnostics", ["--page", "status", "--mouse", "900,700", "--wheel", "-12", "--frames", "60"], []),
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
    ("hud", ["--hud"], []),
    ("hud-notice", ["--hud", "--frames", "40"], ["2 notify Profile saved|Kestrel was saved to Records."]),
    ("hud-late", ["--hud", "--frames", "600"], []),
    ("activation", ["--activation", "--frames", "40"], []),
    ("theme-transition", ["--page", "overview", "--transition-to", "2", "--transition-frames", "6"], []),
] + [
    (f"settings-{s.replace(' ', '-')}", ["--page", "settings", "--section", s], [])
    for s in ("general", "alerts", "keybinds", "suspect highlight", "exemptions", "hit attribution",
              "appearance", "accessibility", "data", "about")
] + [
    ("settings-custom-theme", ["--page", "settings", "--section", "appearance"], ["0 set ui.theme 9"]),
    ("settings-custom-editor", ["--page", "settings", "--section", "appearance", "--mouse", "900,600", "--wheel", "-8",
                                "--frames", "60"], ["0 set ui.theme 9"]),
    ("settings-dropdown-open", ["--page", "settings", "--section", "appearance", "--mouse", "900,600", "--wheel", "-8",
                                "--frames", "70"], ["0 set ui.theme 9", "50 move 1217 360", "51 down 1217 360", "52 up 1217 360"]),
    ("settings-scrolled", ["--page", "settings", "--section", "general", "--mouse", "900,600", "--wheel", "-8",
                           "--frames", "60"], []),
    ("settings-focus", ["--page", "settings", "--section", "appearance", "--option", "tab=6"], []),
    ("settings-typed-number", ["--page", "settings", "--section", "alerts", "--option", "tab=3",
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
    ("kb-checks-tab", ["--page", "checks"], keys(3, *([TAB] * 12), STAB)),
    ("kb-settings-tab", ["--page", "settings", "--section", "appearance"], keys(3, *([TAB] * 14), *([STAB] * 3))),
    ("kb-status-tab", ["--page", "status"], keys(3, *([TAB] * 8))),
    ("kb-pages", ["--page", "overview"], keys(3, *[(48 + n, "ctrl") for n in (2, 3, 4, 5, 6, 7, 1)], VK_BACK, VK_BACK)),
    ("kb-players-arrows", ["--page", "players"], keys(3, VK_DOWN, VK_DOWN, VK_DOWN, VK_UP, VK_RETURN, VK_BACK)),
    ("kb-records-arrows", ["--page", "records", "--option", "records=1"], keys(3, VK_DOWN, VK_RETURN, VK_BACK)),
    ("kb-search", ["--page", "overview"], keys(3, (75, "ctrl")) + ["10 char kes"] + keys(12, VK_DOWN, VK_UP, VK_RETURN)),
    ("kb-search-slash", ["--page", "players"], keys(3, 191) + ["10 char morrow"] + keys(12, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-popup", ["--page", "players", "--player", "Morrow", "--option", "confirm"],
     keys(3, VK_ESCAPE, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-more", ["--page", "players", "--player", "Kestrel", "--option", "more"], keys(3, VK_DOWN, VK_ESCAPE, VK_ESCAPE)),
    ("kb-escape-search", ["--page", "overview", "--search", "kes"], keys(3, VK_ESCAPE, VK_ESCAPE)),
    # A popup (the theme editor's "Start from" dropdown) is the innermost layer: Escape closes it first.
    ("kb-escape-dropdown", ["--page", "settings", "--section", "appearance"],
     ["0 set ui.theme 9", "2 move 900 600", "3 wheel -8", "50 move 1217 360", "51 down 1217 360", "52 up 1217 360",
      "54 trace state"] + keys(55, VK_ESCAPE, VK_ESCAPE)),
    ("kb-onboarding", ["--onboarding", "0"], keys(4, VK_RIGHT, VK_RIGHT, VK_LEFT, TAB, TAB, VK_ESCAPE)),
    ("kb-picker", ["--page", "records", "--option", "add"], ["3 char Ve"] + keys(5, VK_DOWN, VK_UP, VK_ESCAPE)),
]

SEARCH_QUERIES = [
    "", "k", "kes", "Kestrel", "KESTREL", "morrow", "halloway", "vexley", "fennick", "5f1c", "5f1c0063",
    "reach", "aura", "kill", "autoclick", "velocity", "scaffold", "contrast", "theme", "focus ring", "scale",
    "ui.theme", "alerts.", "toast", "sound", "keybind", "menu key", "overview", "players", "records", "checks",
    "utilities", "settings", "status", "monitor", "new session", "data folder", "intro", "add", "watch",
    "confirm", "evidence", "export", "import", "about", "version", "zzzzqq", " ", "  kes  ", "%", "a" * 300,
    "é", "—", "..", "\\", "Ke st", "1", "0.5",
]


def run(cmd):
    r = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout.decode("utf-8", "replace")


def traces(text):
    """{(side, probe, n): body} — the probes in the order they were printed."""
    out, seen = {}, {}
    cur, body = None, []
    for line in text.replace("\r", "").split("\n"):
        if cur is None:
            m = re.match(r"^trace (cpp|rust) (.*)$", line)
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


def compare_traces(text):
    """The probes whose two sides differ, as (probe, cpp, rust); and the number compared."""
    t = traces(text)
    bad, n = [], 0
    for (side, probe, k), body in sorted(t.items()):
        if side != "cpp":
            continue
        n += 1
        other = t.get(("rust", probe, k))
        if other != body:
            bad.append((f"{probe} #{k}", body, other))
    if any(side == "rust" and ("cpp", p, k) not in t for side, p, k in t):
        bad.append(("unpaired", "", ""))
    return bad, n


def first_difference(a, b):
    a, b = (a or "").split("\n"), (b or "").split("\n")
    for i in range(max(len(a), len(b))):
        x, y = a[i] if i < len(a) else "<none>", b[i] if i < len(b) else "<none>"
        if x != y:
            return f"line {i + 1}: cpp {x!r} / rust {y!r}"
    return "equal"


def capture(preview, work, name, args, script, theme, scale, probes, keep):
    d = os.path.join(work, name)
    os.makedirs(d, exist_ok=True)
    tag = f"t{theme}-s{scale}"
    data = os.path.join(d, f"{tag}-data")  # a data folder of its own: the jobs run in parallel
    cmd = [preview, "--ui", "compare", "--fixed-clock", "--require-fbo", "--data", data, "--shot", os.path.join(d, f"{tag}.png"),
           "--theme", str(theme), "--scale", scale] + args
    for p in probes:
        cmd += ["--trace", p]
    if script:
        sp = os.path.join(d, f"{tag}.script")
        with open(sp, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(script) + "\n")
        cmd += ["--script", sp]
        if "--frames" not in args:
            last = max(int(s.split()[0]) for s in script)
            cmd += ["--frames", str(max(90, last + 12))]
    rc, text = run(cmd)
    shutil.rmtree(data, ignore_errors=True)
    with open(os.path.join(d, f"{tag}.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    m = re.search(r"compare: (\d+) differing pixels of (\d+)", text)
    pixels = int(m.group(1)) if m else -1
    total = int(m.group(2)) if m else 0
    bad, n = compare_traces(text)
    m2 = re.search(r"engine host: \d+ view updates, \d+ checks, (\d+) repairs", text)
    if not m2 or m2.group(1) != "0":
        bad.append(("view repairs (V6)", "0", m2.group(1) if m2 else "<none>"))
    if pixels == 0 and not keep:
        for side in ("cpp", "rust"):
            p = os.path.join(d, f"{tag}-{side}.png")
            # A review set stays: theme 0 and 4 at each scale (the Rust side only).
            if side == "cpp" or theme not in (0, 4):
                try:
                    os.remove(p)
                except OSError:
                    pass
    return dict(name=name, tag=tag, rc=rc, text=text, pixels=pixels, total=total, bad=bad, probes=n)


def theme_list(spec):
    out = []
    for part in spec.split(","):
        if "-" in part:
            a, b = part.split("-", 1)
            out.extend(range(int(a), int(b) + 1))
        else:
            out.append(int(part))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True, help="VigilPreview.exe")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--themes", default="0-8")
    ap.add_argument("--scales", default="0.8,1.4")
    ap.add_argument("--phases", default="views,keyboard,search")
    ap.add_argument("--only", default="", help="comma-separated substrings of view names")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    ap.add_argument("--keep", action="store_true")
    args = ap.parse_args()

    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    phases = set(args.phases.split(","))
    only = [s for s in args.only.split(",") if s]
    pick = lambda n: not only or any(s in n for s in only)  # noqa: E731
    scales = [s.strip() for s in args.scales.split(",")]
    jobs = []
    if "views" in phases:
        for name, a, script in VIEWS:
            if pick(name):
                for theme in theme_list(args.themes):
                    for scale in scales:
                        jobs.append((name, a, script, theme, scale, ["state", "focus", "labels"]))
    if "keyboard" in phases:
        for name, a, script in KEYBOARD:
            if pick(name):
                for scale in scales:
                    jobs.append((name, a, script, 0, scale, ["state", "focus"]))
    if "search" in phases and pick("search-corpus"):
        # Before and after the Records page has scanned the saved profiles (both stores learn them then).
        for name, page in (("search-corpus", "overview"), ("search-corpus-records", "records")):
            jobs.append((name, ["--page", page, "--option", "records=1"], [], 0, "1",
                         [f"search:{q}" for q in SEARCH_QUERIES]))

    failures = differences = 0
    captures = pixels_total = probes = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        futs = [ex.submit(capture, args.preview, args.work, n, a, s, t, sc, p, args.keep) for n, a, s, t, sc, p in jobs]
        for fut in concurrent.futures.as_completed(futs):
            r = fut.result()
            case = f"{r['name']} {r['tag']}"
            if r["rc"] == 77:
                print(f"page parity: skipped - {r['text'].strip() or 'no framebuffer objects'}")
                return 77
            if r["rc"] != 0 or r["pixels"] < 0:
                print(f"page parity: {case}: the preview failed (exit {r['rc']}):\n{r['text'][-2000:]}")
                failures += 1
                continue
            captures += 1
            pixels_total += r["total"]
            probes += r["probes"]
            if r["pixels"]:
                print(f"page parity: {case}: {r['pixels']} of {r['total']} pixels differ")
                differences += 1
            for probe, a, b in r["bad"]:
                print(f"page parity: {case}: probe {probe} differs: {first_difference(a, b)}")
                differences += 1
    print(f"page parity: {captures} captures ({len(VIEWS)} views, {len(KEYBOARD)} key sequences, "
          f"{len(SEARCH_QUERIES)} queries), {pixels_total} pixels and {probes} probes compared; "
          f"{differences} differences, {failures} failed runs")
    if failures:
        return 2
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

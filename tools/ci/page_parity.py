#!/usr/bin/env python3
"""Page references (RUST_PLAN P7C completion, P7C_COMPLETION_PLAN.md §4.2, V1): the Rust interface shows
and does what the C++ interface did when it was removed.

Until 1.0-dev.28 this instrument compared the two interfaces in one process (`VigilPreview --ui compare`).
P7C-1 removed the C++ interface; before it did, every capture was frozen from that comparison into
tests/fixtures/ui-reference/pages.json: the frame's digest (FNV-1a 64 of its RGBA bytes) and every probe
(focus order and focused control, navigation state, labels, search results). The check now runs the Rust
interface alone (`VigilPreview --reference`: fixed clock, fixed version, the world band cleared) and
compares both. Nothing differs from run to run, so the tolerance is 0.

  views     every page, tab, overlay and state (V1) under every theme at 0.8 and 1.4, and at 1.0 under
            theme 0; the state, focus and labels probes after the capture
  keyboard  scripted key sequences (Tab, Shift+Tab, Ctrl+1..7, Ctrl+K, /, arrows, Enter, Backspace,
            Escape layering) with a probe after every key (V3)
  search    a corpus of queries; the result lists (group, score, title, subtitle) (V4)

Frame digests are exact only on the renderer they were recorded on (the references name it). On another
renderer the probes are still compared and the pixels are reported as not compared; --anchor records
that renderer's digests once every probe matches (P7C_COMPLETION_PLAN.md §4.3).

  python tools/ci/page_parity.py --preview build/VigilPreview.exe --work page-parity
  python tools/ci/page_parity.py --preview build/VigilPreview.exe --work page-parity --anchor

--freeze made the references, from a preview that still had the C++ interface (1.0-dev.28 with the
harness changes of P7C_COMPLETION_PLAN.md §4.1): each capture ran in comparison (0 differing pixels and
equal probes required) and alone with --reference (its probes equal the comparison's, the real version
and build replaced by the fixed ones); the captures whose two digests differ are the ones that show the
version, and are listed in the references. --themes, --scales, --phases, --only, --jobs, --keep as
before. Exit 0 equal, 1 a difference, 2 a run failed, 77 no OpenGL framebuffer objects (CTest skips).

--against runs every capture through a second preview too and requires the same frame and probes, on any
renderer: with vigil-app-preview (the Rust runtime's host and drivers) as --preview and VigilPreview (the
C++ ones) as --against, it is P9_PLAN.md V11's comparison of the interface under the two runtimes.

  python tools/ci/page_parity.py --preview vigil-app-preview.exe --against VigilPreview.exe --work page-parity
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
REFERENCE_VERSION, REFERENCE_BUILD = "1.0-reference", "reference"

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


def renderer_of(text):
    m = re.search(r"^renderer (.*?)\s*$", text, re.M)
    return m.group(1) if m else "?"


def repairs_bad(text):
    """V6 since the P7D completion (no view is left to repair): the Rust engine ran throughout - the engine
    host is running, or restarted where the case asked for it (--restart-at), never stopped or unavailable."""
    m = re.search(r"engine host: (\w+), \d+ frames, \d+ runtime queries, (\d+) restarts", text)
    if m is None:   # a run that ends before the capture (the refused interface) prints none, as before
        return []
    return [] if m.group(1) in ("running", "restarted") else [("engine host (V6)", "running", m.group(1))]


def body_hash(body):
    return hashlib.sha1(body.encode("utf-8")).hexdigest()[:16]


def capture(preview, work, name, args, script, theme, scale, probes, keep, mode, version, against=None):
    """One capture. mode 'reference' runs the Rust interface alone (--reference); mode 'freeze' also runs
    the comparison of the two interfaces (a preview of 1.0-dev.28). 'against': the same capture through
    that preview as well, the same frame and probes required."""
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

    def one(ui, flag, suffix, exe=preview):
        data = os.path.join(d, f"{tag}{suffix}-data")  # a data folder of its own: the jobs run in parallel
        png = os.path.join(d, f"{tag}{suffix}.png")
        cmd = [exe, "--ui", ui, flag, "--require-fbo", "--data", data, "--shot", png,
               "--theme", str(theme), "--scale", scale] + args + extra
        rc, text = run(cmd)
        shutil.rmtree(data, ignore_errors=True)
        with open(os.path.join(d, f"{tag}{suffix}.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        return rc, text, png

    rc, text, png = one("rust", "--reference", "")
    r = dict(name=name, tag=tag, key=f"{name} {tag}", rc=rc, text=text, digest=digest_of(text, "ui"),
             renderer=renderer_of(text), probes=side_probes(text, "rust"), bad=repairs_bad(text))
    if against and rc == 0:
        crc, ctext, _ = one("rust", "--reference", "-against", against)
        r["compare_rc"] = crc
        if crc != 0:
            r["text"] = ctext
        want = side_probes(ctext, "rust")
        for what, a, b in (("the frame", digest_of(ctext, "ui"), r["digest"]), ("renderer", renderer_of(ctext), r["renderer"]),
                           ("probes", [(p, n) for p, n, _ in want], [(p, n) for p, n, _ in r["probes"]])):
            if a is None or a != b:
                r["bad"].append((f"{what} (against {os.path.basename(against)})", str(a), str(b)))
        r["bad"] += [(f"{p} #{n} (against {os.path.basename(against)})", a, b)
                     for (p, n, a), (_, _, b) in zip(want, r["probes"]) if a != b]
        r["bad"] += repairs_bad(ctext)
    if mode == "freeze" and rc == 0:
        crc, ctext, _ = one("compare", "--fixed-clock", "-compare")
        r["compare_rc"] = crc
        m = re.search(r"compare: (\d+) differing pixels of (\d+)", ctext)
        r["compare_pixels"] = int(m.group(1)) if m else -1
        r["compare_digest"] = digest_of(ctext, "rust")
        cpp, rust = side_probes(ctext, "cpp"), side_probes(ctext, "rust")
        if cpp != rust:
            r["bad"].append(("comparison probes", repr(cpp)[:400], repr(rust)[:400]))
        # The reference run's probes are the comparison's, with the fixed version and build.
        real_version, real_build = version
        fixed = [(p, n, b.replace(real_version, REFERENCE_VERSION).replace(real_build, REFERENCE_BUILD)) for p, n, b in cpp]
        if fixed != r["probes"]:
            for (p, n, a), (_, _, b) in zip(fixed, r["probes"]):
                if a != b:
                    r["bad"].append((f"{p} #{n} (reference run against the comparison)", a, b))
                    break
            else:
                r["bad"].append(("probe count", str(len(fixed)), str(len(r["probes"]))))
        r["bad"] += repairs_bad(ctext)
    if not keep and rc == 0 and theme not in (0, 4):
        for p in (png, png.replace(".png", "-against.png"), png.replace(".png", "-compare.png"), png.replace(".png", "-compare-cpp.png"),
                  png.replace(".png", "-compare-rust.png")):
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


def jobs_for(args):
    phases = set(args.phases.split(","))
    only = [s for s in args.only.split(",") if s]
    pick = lambda n: not only or any(s in n for s in only)  # noqa: E731
    scales = [s.strip() for s in args.scales.split(",")]
    jobs = []
    if "views" in phases:
        for name, a, script in VIEWS:
            if not pick(name):
                continue
            for theme in theme_list(args.themes):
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


def read_version(path):
    text = open(path, encoding="utf-8").read()
    v = re.search(r'#define VIGIL_VERSION_STRING "([^"]+)"', text).group(1)
    b = re.search(r'#define VIGIL_BUILD_ID "([^"]+)"', text).group(1)
    return v, b


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--preview", required=True, help="VigilPreview.exe")
    ap.add_argument("--work", required=True, help="output directory (recreated)")
    ap.add_argument("--reference", default=DEFAULT_REFERENCE, help="pages.json")
    ap.add_argument("--against", help="a second preview: the same frame and probes in every capture")
    ap.add_argument("--freeze", action="store_true", help="make the references (a preview of 1.0-dev.28)")
    ap.add_argument("--version-header", help="with --freeze: that build's generated core/version.h")
    ap.add_argument("--anchor", action="store_true", help="record this renderer's digests (every probe must match)")
    ap.add_argument("--themes", default="0-8")
    ap.add_argument("--scales", default="0.8,1.4")
    ap.add_argument("--no-unit-scale", dest="unit_scale", action="store_false", help="skip the 1.0 captures")
    ap.add_argument("--phases", default="views,keyboard,search")
    ap.add_argument("--only", default="", help="comma-separated substrings of view names")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    ap.add_argument("--keep", action="store_true")
    args = ap.parse_args()

    shutil.rmtree(args.work, ignore_errors=True)
    os.makedirs(args.work)
    jobs = jobs_for(args)
    mode = "freeze" if args.freeze else "reference"
    version = read_version(args.version_header) if args.freeze else ("", "")
    ref = None
    if not args.freeze:
        with open(args.reference, encoding="utf-8") as f:
            ref = json.load(f)

    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        futs = [ex.submit(capture, args.preview, args.work, n, a, s, t, sc, p, args.keep, mode, version, args.against)
                for n, a, s, t, sc, p in jobs]
        for fut in concurrent.futures.as_completed(futs):
            r = fut.result()
            if r["rc"] == 77 or r.get("compare_rc") == 77:
                print(f"page parity: skipped - {r['text'].strip()[-200:] or 'no framebuffer objects'}")
                return 77
            results.append(r)
    results.sort(key=lambda r: r["key"])

    failures = [r for r in results if r["rc"] != 0 or r["digest"] is None or r.get("compare_rc", 0) != 0
                or r.get("compare_pixels", 0) < 0]
    for r in failures:
        print(f"page parity: {r['key']}: the preview failed (exit {r['rc']}):\n{r['text'][-1500:]}")
    ok = [r for r in results if r not in failures]
    renderers = sorted({r["renderer"] for r in ok})
    if len(renderers) > 1:
        print(f"page parity: the captures ran on more than one renderer: {renderers}")
        return 2
    renderer = renderers[0] if renderers else "?"

    if args.freeze:
        differences = 0
        version_views = []
        for r in ok:
            if r["compare_pixels"] != 0:
                print(f"page parity: {r['key']}: the two interfaces differ in {r['compare_pixels']} pixels")
                differences += 1
            for probe, a, b in r["bad"]:
                print(f"page parity: {r['key']}: {probe}: {first_difference(a, b, 'cpp', 'rust')}")
                differences += 1
            if r["compare_digest"] != r["digest"]:
                version_views.append(r["key"])
        if differences or failures:
            print(f"page parity: not frozen: {differences} differences, {len(failures)} failed runs")
            return 1 if differences else 2
        bodies, captures = {}, {}
        for r in ok:
            entry = []
            for p, n, b in r["probes"]:
                h = body_hash(b)
                bodies[h] = b
                entry.append([p, n, h])
            captures[r["key"]] = entry
        out = {
            "comment": "Frozen by tools/ci/page_parity.py --freeze from 1.0-dev.28 (P7C_COMPLETION_PLAN.md §4.2): "
                       "every capture's probes and, per renderer, its frame digest; the C++ and Rust interfaces "
                       "agreed in every capture (0 differing pixels, equal probes).",
            "frozen_from": f"{version[0]} build {version[1]}",
            "version_views": sorted(version_views),
            "renderers": {renderer: {r["key"]: r["digest"] for r in ok}},
            "captures": captures,
            "probes": dict(sorted(bodies.items())),
        }
        os.makedirs(os.path.dirname(os.path.abspath(args.reference)), exist_ok=True)
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(out, f, indent=1, ensure_ascii=False, sort_keys=False)
            f.write("\n")
        print(f"page parity: froze {len(ok)} captures on {renderer} ({len(bodies)} distinct probe bodies; "
              f"{len(version_views)} captures show the version: {', '.join(version_views) or 'none'})")
        return 0

    # Check (and --anchor).
    digests = ref["renderers"].get(renderer)
    differences, compared_pixels, compared_probes, missing = 0, 0, 0, 0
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
        if digests is not None:
            compared_pixels += 1
            if digests.get(r["key"]) != r["digest"]:
                print(f"page parity: {r['key']}: frame {r['digest']} instead of {digests.get(r['key'])}")
                differences += 1
    unrun = 0 if (args.only or args.phases != "views,keyboard,search" or args.themes != "0-8" or args.scales != "0.8,1.4"
                  or not args.unit_scale) else len(set(ref["captures"]) - {r["key"] for r in results})
    if unrun:
        print(f"page parity: {unrun} referenced captures were not run")
    print(f"page parity: {len(ok)} captures ({len(VIEWS)} views, {len(KEYBOARD)} key sequences, {len(SEARCH_QUERIES)} queries) "
          f"on {renderer}; {compared_probes} probes and {compared_pixels} frames compared"
          + ("" if digests is not None else " (no frozen digests for this renderer: those pixels not compared)")
          + (f"; every frame and probe also compared with {os.path.basename(args.against)}'s" if args.against else "")
          + f"; {differences} differences, {missing + unrun} missing, {len(failures)} failed runs")
    if args.anchor:
        if differences or missing or failures:
            print("page parity: not anchored: every probe must match first")
            return 1
        ref["renderers"][renderer] = {r["key"]: r["digest"] for r in ok}
        with open(args.reference, "w", encoding="utf-8", newline="\n") as f:
            json.dump(ref, f, indent=1, ensure_ascii=False, sort_keys=False)
            f.write("\n")
        print(f"page parity: anchored {len(ok)} frame digests for {renderer}")
        return 0
    if failures:
        return 2
    return 1 if differences or missing or unrun else 0


if __name__ == "__main__":
    sys.exit(main())

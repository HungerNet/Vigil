#!/usr/bin/env python3
"""Makes the table of Minecraft 1.8.9's names (docs/plans/GAME_PROFILES.md).

Vigil speaks of the game's classes, fields and methods in the names that Lunar Client has (MCP). The game as Mojang ships it has short,
scrambled names; Forge has the readable classes, and members called field_… and func_…; Fabric (Legacy Fabric) names of its own for the classes
too. The table holds, for everything in asked-1.8.9.txt, every class of the game that declares it, with its names there. Each row is looked up in the game's own file.

  python make_names.py --game 1.8.9.jar --srg mcp-1.8.9-srg.zip --csv mcp_stable-22-1.8.9.zip
                       --fabric intermediary-1.8.9.jar --out ../../rust/crates/vigil-runtime/src/names/1.8.9.txt [--check]

The game: "downloads.client" of the version's file in https://piston-meta.mojang.com/mc/game/version_manifest_v2.json. The two archives:
https://maven.minecraftforge.net/de/oceanlabs/mcp/ (mcp/1.8.9, mcp_stable/22-1.8.9). Fabric's names:
https://maven.legacyfabric.net/net/legacyfabric/intermediary/1.8.9/. None of them belongs into this repository.
--check compares with what is there instead of writing. Exit 0 fine, 1 a difference or an entry that the game does not have.
"""
import argparse
import csv
import io
import re
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from classfile import read_jar  # noqa: E402

ASKED = Path(__file__).with_name("asked-1.8.9.txt")
# Lunar Client's names where MCP has others: (class, Lunar's name): MCP's.
LUNARS = {("net/minecraft/scoreboard/ScorePlayerTeam", "getPrefix"): "getColorPrefix",
          ("net/minecraft/scoreboard/ScorePlayerTeam", "getSuffix"): "getColorSuffix"}
HEADER = """\
# Minecraft 1.8.9: names as in Lunar Client (MCP), in the game as Mojang ships it, in Forge, in Legacy Fabric. Made by tools/names/make_names.py.
# A class, its scrambled name, Fabric's; below it its members: name, type, scrambled name, Forge's name, Fabric's.
"""


def translate(descriptor: str, classes: dict) -> str:
    return re.sub(r"L([^;]+);", lambda m: f"L{classes.get(m[1], m[1])};", descriptor)


def read_fabric(path: Path) -> tuple[dict, dict]:
    """The classes' names, and those of what each class declares: (class, its name, its type), all scrambled."""
    with zipfile.ZipFile(path) as z:
        lines = [l.split("\t") for l in z.read("mappings/mappings.tiny").decode("utf-8").splitlines()]
    if lines[0] != ["v1", "official", "intermediary"]:
        sys.exit(f"{path}: not the names that were expected: {lines[0]}")
    return ({l[1]: l[2] for l in lines if l[0] == "CLASS"}, {(l[1], l[3], l[2]): l[4] for l in lines if l[0] in ("FIELD", "METHOD")})


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("--game", "--srg", "--csv", "--fabric", "--out"):
        ap.add_argument(a, type=Path, required=True)
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()

    jar = read_jar(a.game)
    fabrics, fabric = read_fabric(a.fabric)
    readable = {}
    with zipfile.ZipFile(a.csv) as z:
        for f in ("fields.csv", "methods.csv"):
            readable |= {r["searge"]: r["name"] for r in csv.DictReader(io.StringIO(z.read(f).decode("utf-8")))}
    with zipfile.ZipFile(a.srg) as z:
        lines = [l.split() for l in z.read("joined.srg").decode("utf-8").splitlines()]
    mcp = {l[1]: l[2] for l in lines if l and l[0] == "CL:" and l[1] in jar}
    scrambled = {m: s for s, m in mcp.items()}

    # (name, type) -> [(class, scrambled name, Forge's name)], all names and types as MCP has them.
    known: dict[tuple, list] = {}
    for l in lines:
        if not l or l[0] not in ("FD:", "MD:"):
            continue
        kind = "field" if l[0] == "FD:" else "method"
        (owner, short), (owner_mcp, forge) = l[1].rsplit("/", 1), l[2 if kind == "field" else 3].rsplit("/", 1)
        if owner not in jar:
            continue  # The server's part.
        types = [t for k, n, t in jar[owner][1] if (k, n) == (kind, short) and (kind == "field" or t == l[2])]
        for t in types:
            if len(types) > 1:  # Several fields of one short name, told apart by their types: the list does not say which.
                forge = f"?{forge}"
            name = readable.get(forge, forge)
            for n in [name] + [lunars for (c, lunars), m in LUNARS.items() if (c, m) == (owner_mcp, name)]:
                known.setdefault((n, translate(t, mcp)), []).append((owner_mcp, short, forge))

    asked = [l.split() for l in ASKED.read_text(encoding="utf-8").splitlines() if l and not l.startswith("#")]
    bad, foreign, members, classes = [], [], {}, set()
    for entry in asked:
        if len(entry) == 1:
            if entry[0] not in scrambled:
                bad.append(f"{entry[0]}: no such class")
            classes.add(entry[0])
            continue
        name, t = entry
        rows = known.get((name, t), [])
        classes |= {c for c in re.findall(r"L([^;]+);", t) if c in scrambled}
        if not rows:
            foreign.append(f"{name} {t}")
        for owner, short, forge in rows:
            members.setdefault(owner, []).append((name, t, short, forge))
        if any("?" in r[2] for r in rows):
            bad.append(f"{name} {t}: several fields of one name")
    # What a class only overrides, the class above it has with the same names; and what keeps its name needs no row.
    def above(c: str) -> set:
        seen, todo = set(), list(jar[c][0])
        while todo:
            p = todo.pop()
            if p in jar and p not in seen:
                seen.add(p)
                todo += jar[p][0]
        return seen

    def in_fabric(c: str, short: str, t: str) -> str:
        """A method that replaces one of a class above has that one's name there; what is not the game's keeps its own."""
        found = {fabric[k] for k in ((p, short, t) for p in (c, *above(c))) if k in fabric}
        if len(found) > 1:
            bad.append(f"{c}.{short} {t}: Fabric has {found}")
        return min(found, default=short)

    members = {c: [(*r, in_fabric(scrambled[c], r[2], translate(r[1], scrambled))) for r in rows] for c, rows in members.items()}
    every = {c: set(rows) for c, rows in members.items()}
    for c in list(members):
        inherited = set().union(*(every.get(mcp.get(p), set()) for p in above(scrambled[c])))
        members[c] = [r for r in members[c] if r not in inherited and not r[0] == r[2] == r[3] == r[4]]
        if not members[c]:
            del members[c]
    classes |= set(members)

    out = [HEADER]
    for c in sorted(classes & set(scrambled)):
        out.append(f"{c} {scrambled[c]} {fabrics[scrambled[c]]}\n")
        for name, t, short, forge, theirs in sorted(members.get(c, [])):
            kind = "method" if t.startswith("(") else "field"
            if (kind, short, translate(t, scrambled)) not in jar[scrambled[c]][1]:
                bad.append(f"{c}.{name} {t}: the game has no {scrambled[c]}.{short}")
            out.append(f"  {name} {t} {short} {forge} {theirs}\n")
    text = "".join(out)

    # How often a class below the declaring one has another field of the same short name and type: whoever asks that class gets the wrong one.
    hidden = []
    for c in jar:
        for p in above(c):
            for name, t, short, *_ in members.get(mcp.get(p), []):
                if not t.startswith("(") and ("field", short, translate(t, scrambled)) in jar[c][1]:
                    hidden.append(f"{mcp[c].rsplit('/', 1)[1]} hides {mcp[p].rsplit('/', 1)[1]}.{name} ({short})")

    print(f"{len(classes)} classes, {sum(map(len, members.values()))} members; not Minecraft's: {len(foreign)}")
    print(f"not Minecraft's: {', '.join(foreign)}")
    print(f"{len(hidden)} fields hidden below: {'; '.join(sorted(hidden))}")
    for b in bad:
        print(f"FAIL {b}")
    if a.check:
        if a.out.read_bytes().replace(b"\r\n", b"\n") != text.encode("utf-8"):
            print(f"FAIL {a.out} is not what this makes")
            return 1
    elif not bad:
        a.out.write_text(text, encoding="utf-8", newline="\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

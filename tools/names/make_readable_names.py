#!/usr/bin/env python3
"""Makes the table of names of Minecraft 26 (docs/plans/MC_26.md).

From 26.1 on Mojang ships the game with readable names, and Fabric and NeoForge leave them. Vigil goes on speaking of its classes, fields
and methods in the names of 1.21.11; changed-26.txt says what a version has otherwise. Everything Vigil needs is looked up in the game's own
file, in the class that it is listed under.

  python make_readable_names.py --game 26.1.2=client.jar [--game VERSION=JAR ...]
                                --out ../../rust/crates/vigil-runtime/src/names/26.txt [--check]

A game: "downloads.client" of the version's file in https://piston-meta.mojang.com/mc/game/version_manifest_v2.json; one for every version
of changed-26.txt, in its order. They do not belong into this repository.
--check compares with what is there instead of writing. Exit 0 fine, 1 a difference or an entry that a game does not have.
"""
import argparse
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from classfile import read_jar  # noqa: E402

HEADER = """\
# Minecraft {0}: names. Made by tools/names/make_readable_names.py.
# A class as Vigil calls it (1.21.11's names), and its name in each version; below it its members: name, type, name in each version. -: not there.
"""


def lines(name: str):
    for line in Path(__file__).with_name(name).read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            yield line


def read_changes():
    """[(version, {class: its new name}, [(sign, class, name, type, new name)])]"""
    steps, owner = [], ""
    for line in lines("changed-26.txt"):
        words = line.split()
        if words[0] == "version":
            steps.append((words[1], {}, []))
        elif not line.startswith(" "):
            owner = words[0]
            if len(words) == 3:
                steps[-1][1][owner] = words[2]
        else:
            sign, name, kind, *new = words
            steps[-1][2].append((sign, owner, name, kind, new[0] if new else name))
    return steps


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--game", action="append", required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()

    games = dict(g.split("=", 1) for g in a.game)
    steps, bad = read_changes(), []
    if list(games) != [version for version, _, _ in steps]:
        print(f"FAIL --game is needed for {', '.join(version for version, _, _ in steps)}")
        return 1

    # What is needed now: {(class, name, type): name in the game}; and the classes that have another name.
    needed, renamed, owner, listed = {}, {}, "", set()
    for line in lines("asked-1.21.11.txt"):
        if not line.startswith(" "):
            owner = line
            listed.add(owner)
        else:
            name, kind = line.split()
            needed[(owner, name, kind)] = name

    classes, members, counts = {}, {}, []
    for k, (version, new_classes, changes) in enumerate(steps):
        renamed |= new_classes
        for sign, owner, name, kind, new in changes:
            key = (owner, name, kind)
            listed.add(owner)
            if (sign == "+") == (key in needed):
                bad.append(f"{version}: {sign} {owner}.{name} {kind}: {'already there' if sign == '+' else 'not known'}")
            elif sign == "-":
                del needed[key]
            else:
                needed[key] = new

        jar = read_jar(games[version])
        theirs = lambda c: renamed.get(c, c)  # noqa: B023
        for owner, name, kind in needed:
            game_kind = re.sub(r"L([^;]+);", lambda m: f"L{theirs(m[1])};", kind)
            what = "method" if kind[0] == "(" else "field"
            here = needed[(owner, name, kind)]
            if theirs(owner) not in jar or (what, here, game_kind) not in jar[theirs(owner)][1]:
                bad.append(f"{version}: the game has no {theirs(owner)}.{here} {game_kind}")
            members.setdefault((owner, name, kind), ["-"] * len(steps))[k] = here
            for c in re.findall(r"L([^;]+);", kind):
                if theirs(c) in jar:
                    listed.add(c)
                elif c.startswith(("net/minecraft/", "com/mojang/blaze3d/", "com/mojang/renderpearl/")):
                    bad.append(f"{version}: the game has no class {theirs(c)}, which {owner}.{name} is made with")
        for c in listed:
            classes.setdefault(c, ["-"] * len(steps))[k] = theirs(c) if theirs(c) in jar else "-"
        counts.append(f"{version}: {sum(row[k] != '-' for row in classes.values())} classes, {len(needed)} members")

    out = [HEADER.format(", ".join(games))]
    for c in sorted(classes):
        if set(classes[c]) == {"-"}:
            continue
        out.append(f"{c} {' '.join(classes[c])}\n")
        out += [f"  {n} {t} {' '.join(row)}\n" for (o, n, t), row in sorted(members.items()) if o == c]
    text = "".join(out)

    print("\n".join(counts))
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

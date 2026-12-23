#!/usr/bin/env python3
"""Makes the table of names of a scrambled modern Minecraft, 1.21.11 (docs/plans/MC_1_21_11.md).

Vigil speaks of its classes, fields and methods in the names that Mojang gave, which NeoForge has in the running game. The game as Mojang
ships it has short, scrambled names, and Fabric names of its own ("intermediary"). Every entry of asked-<version>.txt is looked up in the
game's own file, in the class that it is listed under.

  python make_modern_names.py --version 1.21.11 --game client.jar --mojang client.txt --intermediary intermediary.jar
                              --out ../../rust/crates/vigil-runtime/src/names/1.21.11.txt [--check]

The first two: "downloads.client" and "downloads.client_mappings" of the version's file in
https://piston-meta.mojang.com/mc/game/version_manifest_v2.json. The third: https://maven.fabricmc.net/net/fabricmc/intermediary/.
None of them belongs into this repository; Mojang's list must not be passed on as a whole.
--check compares with what is there instead of writing. Exit 0 fine, 1 a difference or an entry that the game does not have.
"""
import argparse
import re
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from classfile import read_jar  # noqa: E402

HEADER = """\
# Minecraft {0}: names as Mojang gave them (NeoForge), in the game as Mojang ships it, in Fabric. Made by tools/names/make_modern_names.py.
# A class, its scrambled name, Fabric's; below it its members: name, type, scrambled name, Fabric's.
"""
PRIMITIVE = {"void": "V", "int": "I", "long": "J", "float": "F", "double": "D", "boolean": "Z", "byte": "B", "short": "S", "char": "C"}


def descriptor(source: str) -> str:
    """java.lang.String[] -> [Ljava/lang/String;"""
    name = source.replace("[]", "")
    return "[" * source.count("[]") + (PRIMITIVE.get(name) or f"L{name.replace('.', '/')};")


def translate(kind: str, classes: dict) -> str:
    return re.sub(r"L([^;]+);", lambda m: f"L{classes.get(m[1], m[1])};", kind)


def read_mojang(path: Path):
    """({class: scrambled}, {(class, name, type): scrambled}), both in Mojang's names."""
    classes, members, owner = {}, {}, ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.lstrip().startswith("#"):
            continue
        left, right = line.strip().split(" -> ")
        if not line.startswith(" "):
            owner = left.replace(".", "/")
            classes[owner] = right.rstrip(":").replace(".", "/")
            continue
        kind, name = re.sub(r"^(\d+:)+", "", left).split(" ", 1)
        if "(" in name:
            name, arguments = re.sub(r"\).*", "", name).split("(")
            kind = f"({''.join(descriptor(a) for a in arguments.split(',') if a)}){descriptor(kind)}"
        else:
            kind = descriptor(kind)
        members[(owner, name, kind)] = right
    return classes, members


def read_intermediary(path: Path):
    """({class: Fabric's name}, {(class, name, type): Fabric's name}), both in the scrambled names."""
    classes, members, owner = {}, {}, ""
    with zipfile.ZipFile(path) as z:
        for line in z.read("mappings/mappings.tiny").decode("utf-8").splitlines()[1:]:
            words = line.strip().split("\t")
            if words[0] == "c":
                owner = words[1]
                classes[owner] = words[2]
            else:
                members[(owner, words[2], words[1])] = words[3]
    return classes, members


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--version", required=True)
    for a in ("--game", "--mojang", "--intermediary", "--out"):
        ap.add_argument(a, type=Path, required=True)
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()

    jar = read_jar(a.game)
    scrambled, short = read_mojang(a.mojang)
    fabrics, fabric = read_intermediary(a.intermediary)

    def above(c: str) -> list:
        """A class of the game and everything above it, nearest first."""
        out, todo = [], [c]
        while todo:
            p = todo.pop(0)
            if p in jar and p not in out:
                out.append(p)
                todo += jar[p][0]
        return out

    bad, classes, members, owner, named = [], set(), {}, "", 0
    for line in Path(__file__).with_name(f"asked-{a.version}.txt").read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        if not line.startswith(" "):
            owner = line
            classes.add(owner)
            if owner not in scrambled or scrambled[owner] not in jar:
                bad.append(f"{owner}: no such class")
            continue
        name, kind = line.split()
        classes |= {c for c in re.findall(r"L([^;]+);", kind) if c in scrambled}
        theirs, there, what = short.get((owner, name, kind)), scrambled.get(owner), "method" if kind[0] == "(" else "field"
        # The list calls some records' and enumerations' members by the names they keep.
        if theirs is None or (what, theirs, translate(kind, scrambled)) not in jar[there][1]:
            bad.append(f"{owner}.{name} {kind}: the game has no {there}.{theirs}")
            continue
        # Fabric names a method where it is declared first, and leaves out what has its own name already.
        rows = [fabric[k] for c in above(there) if (k := (c, theirs, translate(kind, scrambled))) in fabric]
        if len(set(rows)) > 1:
            bad.append(f"{owner}.{name} {kind}: Fabric has {', '.join(rows)}")
        if not rows and theirs != name:
            bad.append(f"{owner}.{name} {kind}: Fabric has no name for {there}.{theirs}")
        members.setdefault(owner, []).append((name, kind, theirs, rows[0] if rows else name))
        named += 1

    out = [HEADER.format(a.version)]
    for c in sorted(classes & set(scrambled)):
        out.append(f"{c} {scrambled[c]} {fabrics.get(scrambled[c], scrambled[c])}\n")
        out += [f"  {' '.join(m)}\n" for m in sorted(members.get(c, [])) if not m[0] == m[2] == m[3]]
    text = "".join(out)

    print(f"{len(classes)} classes, {named} members")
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

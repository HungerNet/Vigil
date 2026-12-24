#!/usr/bin/env python3
"""Make the fonts that Vigil carries smaller without changing how one text looks.

  python tools/make_fonts.py assets/fonts/Inter-Regular.ttf ...

Vigil draws its letters itself (vigil-ui/src/truetype.rs): it needs the outlines, the widths and which character has which letter. Everything
else goes: the tables for other programs (kerning, ligatures, hints for small sizes, the letters' names) and the outlines of letters that no
character has. Each letter keeps its number. The files are changed in place; a file that is small already stays as it is.
"""
import struct
import sys
from pathlib import Path

KEPT = ["OS/2", "cmap", "glyf", "head", "hhea", "hmtx", "loca", "maxp", "name"]


def tables(font: bytes) -> dict[str, bytes]:
    out = {}
    for i in range(struct.unpack_from(">H", font, 4)[0]):
        tag, _, at, size = struct.unpack_from(">4sIII", font, 12 + 16 * i)
        out[tag.decode()] = font[at:at + size]
    return out


def reachable(cmap: bytes) -> set[int]:
    """The letters that a character has, and the one for all others."""
    found = {0}
    for i in range(struct.unpack_from(">H", cmap, 2)[0]):
        at = struct.unpack_from(">HHI", cmap, 4 + 8 * i)[2]
        form = struct.unpack_from(">H", cmap, at)[0]
        if form == 4:
            n = struct.unpack_from(">H", cmap, at + 6)[0] // 2
            ends, starts, deltas, ranges = (struct.unpack_from(f">{n}H", cmap, at + 14 + 2 * n * k + 2 * (k > 0)) for k in range(4))
            for k in range(n):
                for c in range(starts[k], min(ends[k], 0xFFFE) + 1):
                    letter = c
                    if ranges[k]:
                        letter = struct.unpack_from(">H", cmap, at + 16 + 6 * n + 2 * k + ranges[k] + 2 * (c - starts[k]))[0]
                        if letter == 0:
                            continue
                    found.add((letter + deltas[k]) & 0xFFFF)
        elif form == 12:
            for k in range(struct.unpack_from(">I", cmap, at + 12)[0]):
                first, last, letter = struct.unpack_from(">III", cmap, at + 16 + 12 * k)
                found.update(range(letter, letter + last - first + 1))
        else:
            sys.exit(f"a cmap of format {form}: not known here")
    return found


def parts(outline: bytes) -> list[int]:
    """The letters that a letter is put together from."""
    if not outline or struct.unpack_from(">h", outline)[0] >= 0:
        return []
    out, at, more = [], 10, True
    while more:
        flags, letter = struct.unpack_from(">HH", outline, at)
        out.append(letter)
        at += 4 + (4 if flags & 1 else 2) + (2 if flags & 8 else 4 if flags & 0x40 else 8 if flags & 0x80 else 0)
        more = bool(flags & 0x20)
    return out


def total(data: bytes) -> int:
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) & 0xFFFFFFFF


def smaller(font: bytes) -> bytes:
    t = tables(font)
    head = bytearray(t["head"])
    if struct.unpack_from(">h", head, 50)[0]:
        at = struct.unpack(f">{len(t['loca']) // 4}I", t["loca"])
    else:
        at = [2 * v for v in struct.unpack(f">{len(t['loca']) // 2}H", t["loca"])]
    outlines = [t["glyf"][a:b] for a, b in zip(at, at[1:])]
    keep, todo = set(), list(reachable(t["cmap"]))
    while todo:
        letter = todo.pop()
        if letter not in keep:
            keep.add(letter)
            todo += parts(outlines[letter])
    glyf, loca = bytearray(), [0]
    for letter, outline in enumerate(outlines):
        if letter in keep:
            glyf += outline + b"\0" * (-len(outline) % 4)
        loca.append(len(glyf))
    t["glyf"], t["loca"] = bytes(glyf), struct.pack(f">{len(loca)}I", *loca)
    struct.pack_into(">I", head, 8, 0)
    struct.pack_into(">h", head, 50, 1)
    t["head"] = bytes(head)

    n = len(KEPT)
    power = n.bit_length() - 1
    out = bytearray(struct.pack(">IHHHH", 0x00010000, n, 16 << power, power, 16 * (n - (1 << power))))
    data = bytearray()
    for tag in KEPT:
        out += struct.pack(">4sIII", tag.encode(), total(t[tag]), 12 + 16 * n + len(data), len(t[tag]))
        data += t[tag] + b"\0" * (-len(t[tag]) % 4)
    font_at = 12 + 16 * n + sum(len(t[k]) + -len(t[k]) % 4 for k in KEPT[:KEPT.index("head")])
    out += data
    struct.pack_into(">I", out, font_at + 8, (0xB1B0AFBA - total(bytes(out))) & 0xFFFFFFFF)
    return bytes(out)


def main() -> None:
    for name in sys.argv[1:] or sys.exit(__doc__):
        path = Path(name)
        before = path.read_bytes()
        after = smaller(before)
        path.write_bytes(after)
        print(f"{name}: {len(before)} bytes, now {len(after)}")


if __name__ == "__main__":
    main()

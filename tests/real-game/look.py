"""What a picture of the game shows, without anything that Python does not bring."""

import struct
import zlib
from pathlib import Path


def rows(path: Path) -> tuple[int, list[bytes]]:
    """How many bytes a pixel has, and the lines of a PNG."""
    data, at, packed, palette = path.read_bytes(), 8, b"", b""
    width = height = each = 0
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        part = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            width, height, depth, colours, _, _, woven = struct.unpack(">IIBBBBB", part)
            if depth not in (8, 16) or woven:
                raise ValueError(f"{path.name}: {depth} bits, colours {colours}")
            each = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colours] * depth // 8
        elif kind == b"PLTE":
            palette = part
        elif kind == b"IDAT":
            packed += part
        at += size + 12
    raw, line, out = zlib.decompress(packed), width * each, []
    above = bytearray(line)
    for y in range(height):
        how, now = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1:(y + 1) * (line + 1)])
        for x in range(line) if how else ():
            left, up, corner = now[x - each] if x >= each else 0, above[x], above[x - each] if x >= each else 0
            if how == 4:
                guess = left + up - corner
                add = min((left, up, corner), key=lambda v: abs(guess - v))
            else:
                add = (0, left, up, (left + up) // 2)[how]
            now[x] = now[x] + add & 255
        out.append(bytes(now))
        above = now
    if palette and each == 1:
        return 3, [b"".join(palette[3 * i:3 * i + 3] for i in line) for line in out]
    return each, out


def beside_the_menu(path: Path) -> int:
    """The brightest that is seen at the left and the right edge, where Vigil's menu does not reach: 0 is black, 255 white."""
    each, lines = rows(path)
    width, brightest = len(lines[0]) // each, 0
    # (The first and the last lines can be the window's own frame.)
    for line in lines[len(lines) // 5:len(lines) * 4 // 5]:
        for x in (width // 50, width - 1 - width // 50):
            pixel = line[x * each:(x + 1) * each]
            brightest = max(brightest, *(pixel[:3] if each in (3, 4) else pixel[:1] if each < 3 else pixel[:6:2]))
    return brightest

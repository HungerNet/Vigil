"""Reads what a class file declares: its name, its supertypes, its fields and methods."""
import struct
import zipfile


def parse(b: bytes):
    """(name, supertypes, {(kind, name, descriptor): access}); kind is "field" or "method"."""
    u2 = lambda o: struct.unpack_from(">H", b, o)[0]
    pool, p, i = [None] * u2(8), 10, 1
    while i < len(pool):
        t = b[p]
        if t == 1:
            n = u2(p + 1)
            pool[i] = b[p + 3:p + 3 + n].decode("utf-8", "replace")
            p += 3 + n
        elif t in (7, 8, 16, 19, 20):
            pool[i] = u2(p + 1)
            p += 3
        elif t in (3, 4, 9, 10, 11, 12, 17, 18):
            p += 5
        elif t in (5, 6):
            p += 9
            i += 1
        elif t == 15:
            p += 4
        else:
            raise ValueError(f"constant {t}")
        i += 1
    cls = lambda k: pool[pool[k]] if k else None
    name, parent, count = cls(u2(p + 2)), cls(u2(p + 4)), u2(p + 6)
    supers = [parent] * bool(parent) + [cls(u2(p + 8 + 2 * k)) for k in range(count)]
    p += 8 + 2 * count
    members = {}
    for kind in ("field", "method"):
        n = u2(p)
        p += 2
        for _ in range(n):
            members[(kind, pool[u2(p + 2)], pool[u2(p + 4)])] = u2(p)
            attributes = u2(p + 6)
            p += 8
            for _ in range(attributes):
                p += 6 + struct.unpack_from(">I", b, p + 2)[0]
    return name, supers, members


def read_jar(path) -> dict:
    """{class: (supertypes, members)} of every class in a jar."""
    out = {}
    with zipfile.ZipFile(path) as z:
        for entry in z.namelist():
            if entry.endswith(".class") and not entry.startswith("META-INF/"):
                name, supers, members = parse(z.read(entry))
                out[name] = (supers, members)
    return out

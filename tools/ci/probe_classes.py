"""The probe game's binding variants (P9_PLAN.md §4.4): member renames applied to the compiled
stand-ins, so one set of Java sources serves every variant.

A rename changes a member's declaration and every reference to it, in every class: the stand-ins
and the probe's own code keep working, and only JNI lookups by the old name fail. The JVM names a
field or method by name and descriptor, so a renamed member may share a name with another one.
Methods are renamed by override family (a declaration and every override of it), so virtual
dispatch is unchanged. Only classes under net/minecraft and com/mojang are renamed.

  obfuscated  the members the product carries a fallback name for (posX -> s), where
              docs/reference/mcp-obfuscation-map.json confirms the pair: every confirmed fallback
              is taken
  missing-*   one variant per member class: every member of the class(es) gets an unknown name,
              so the bindings degrade as on an incomplete client
  vanilla     the names of the game as Mojang ships it: classes and members, from the table Vigil itself reads
              (vigil-runtime/src/names). Every subclass also gets a field of its own with the short name and type of one
              that it inherits, as some have in the real game: a lookup in the wrong class finds that one.
  forge       the same with Forge's names: only the members have others
  lunar       the camera's position under its MCP names, as in the real Lunar Client: the stand-in has it under the scrambled ones, which
              Vigil tries, and where it finds none it works the position out from the player's
"""
import json
import re
import struct
from pathlib import Path

RENAMED_PACKAGES = ("net/minecraft/", "com/mojang/")
OBJECT_METHODS = {("toString", "()Ljava/lang/String;"), ("equals", "(Ljava/lang/Object;)Z"), ("hashCode", "()I"),
                  ("clone", "()Ljava/lang/Object;"), ("finalize", "()V")}

# The product's fallback names (vigil-runtime/src/game and sampler.rs) that it
# tries with the MCP descriptor: (owner, member, descriptor, obfuscated name). Methods have a
# descriptor starting with "(". getChatGUI (d) and printChatMessage (a) are left out: the product
# pairs those names only with fully obfuscated descriptors ("(Leu;)V").
FALLBACKS = [
    ("net/minecraft/client/Minecraft", "thePlayer", "Lnet/minecraft/client/entity/EntityPlayerSP;", "h"),
    ("net/minecraft/client/Minecraft", "theWorld", "Lnet/minecraft/client/multiplayer/WorldClient;", "f"),
    ("net/minecraft/client/Minecraft", "currentScreen", "Lnet/minecraft/client/gui/GuiScreen;", "m"),
    ("net/minecraft/client/Minecraft", "ingameGUI", "Lnet/minecraft/client/gui/GuiIngame;", "q"),
    ("net/minecraft/client/gui/GuiChat", "inputField", "Lnet/minecraft/client/gui/GuiTextField;", "a"),
    ("net/minecraft/client/entity/EntityPlayerSP", "sendChatMessage", "(Ljava/lang/String;)V", "e"),
    ("net/minecraft/client/gui/GuiTextField", "getText", "()Ljava/lang/String;", "b"),
    ("net/minecraft/entity/Entity", "entityId", "I", "c"),
    ("net/minecraft/entity/Entity", "posX", "D", "s"),
    ("net/minecraft/entity/Entity", "posY", "D", "t"),
    ("net/minecraft/entity/Entity", "posZ", "D", "u"),
    ("net/minecraft/entity/Entity", "rotationYaw", "F", "y"),
    ("net/minecraft/entity/Entity", "rotationPitch", "F", "z"),
    ("net/minecraft/entity/Entity", "isSprinting", "()Z", "aw"),
    ("net/minecraft/entity/Entity", "isSneaking", "()Z", "av"),
    ("net/minecraft/entity/Entity", "isInvisible", "()Z", "ax"),
    ("net/minecraft/entity/Entity", "getEntityBoundingBox", "()Lnet/minecraft/util/AxisAlignedBB;", "aR"),
    ("net/minecraft/entity/EntityLivingBase", "hurtTime", "I", "au"),
    ("net/minecraft/entity/EntityLivingBase", "isSwingInProgress", "Z", "ar"),
    ("net/minecraft/entity/EntityLivingBase", "swingProgressInt", "I", "as"),
    ("net/minecraft/entity/EntityLivingBase", "getHealth", "()F", "bn"),
    ("net/minecraft/entity/player/EntityPlayer", "isUsingItem", "()Z", "bS"),
    ("net/minecraft/entity/player/EntityPlayer", "isBlocking", "()Z", "bW"),
    ("net/minecraft/client/network/NetworkPlayerInfo", "getResponseTime", "()I", "c"),
    ("net/minecraft/inventory/Slot", "slotNumber", "I", "e"),
    ("net/minecraft/inventory/Container", "windowId", "I", "d"),
]

# One missing variant per member class: the classes whose members the product binds together.
MISSING = {
    "entity": ["net/minecraft/entity/Entity"],
    "living": ["net/minecraft/entity/EntityLivingBase"],
    "player": ["net/minecraft/entity/player/EntityPlayer", "net/minecraft/client/entity/AbstractClientPlayer"],
    "other": ["net/minecraft/client/entity/EntityOtherPlayerMP"],
    "playerinfo": ["net/minecraft/client/network/NetworkPlayerInfo"],
    "team": ["net/minecraft/scoreboard/ScorePlayerTeam", "net/minecraft/scoreboard/Team"],
    "container": ["net/minecraft/inventory/Slot", "net/minecraft/inventory/Container"],
    "render": ["net/minecraft/client/renderer/entity/RenderManager", "net/minecraft/util/AxisAlignedBB",
               "net/minecraft/util/Timer"],
}
MISSING_SUFFIX = "_missing"
GAMES = ["vanilla", "forge", "fabric"]
RENAMES_CLASSES = ("vanilla", "fabric")  # (Forge keeps the classes' readable names.)
# Where the stand-ins are simpler than the game: the interface that declares a class's members there.
INTERFACES = {
    "net/minecraft/entity/Entity": "net/minecraft/command/ICommandSender",
    "net/minecraft/client/Minecraft": "net/minecraft/util/IThreadListener",
    "net/minecraft/world/World": "net/minecraft/world/IBlockAccess",
}
NAMES = Path(__file__).resolve().parents[2] / "rust" / "crates" / "vigil-runtime" / "src" / "names" / "1.8.9.txt"


def confirmed_fallbacks(map_path):
    """FALLBACKS split by the map: (confirmed, notes). A pair is confirmed when the map has the member
    on that owner (or on an unknown owner) with the same descriptor and obfuscated name."""
    m = json.loads(Path(map_path).read_text(encoding="utf-8"))
    entries = [(e, "(" in (e.get("jni_sig_mcp") or "")) for e in m["fields"] + m["methods"]]
    confirmed, notes = [], []
    for owner, name, desc, obf in FALLBACKS:
        dotted = owner.replace("/", ".")
        hits = [e for e, _ in entries
                if e.get("resolved") and e["mcp"] == name and e.get("jni_sig_mcp") == desc
                and e.get("owner_mcp") in (dotted, "?")]
        if any(e["obf"] == obf for e in hits):
            confirmed.append((owner, name, desc, obf))
        elif hits:
            notes.append(f"{owner}.{name}: the map says {hits[0]['obf']}, the product {obf}")
        else:
            notes.append(f"{owner}.{name} -> {obf}: not in the map (unconfirmed, kept)")
    return confirmed, notes


# --- class files ---------------------------------------------------------------------------------

class ClassFile:
    def __init__(self, data):
        self.data = data
        pos = 8
        (count,) = struct.unpack_from(">H", data, pos)
        pos += 2
        self.pool = [None]
        self.offsets = {}  # pool index -> offset of its tag byte
        i = 1
        while i < count:
            self.offsets[i] = pos
            tag = data[pos]
            if tag == 1:
                (n,) = struct.unpack_from(">H", data, pos + 1)
                self.pool.append((1, data[pos + 3:pos + 3 + n].decode("utf-8", "surrogatepass")))
                pos += 3 + n
            elif tag in (7, 8, 16, 19, 20):
                self.pool.append((tag, struct.unpack_from(">H", data, pos + 1)[0]))
                pos += 3
            elif tag == 15:
                self.pool.append((tag, data[pos + 1], struct.unpack_from(">H", data, pos + 2)[0]))
                pos += 4
            elif tag in (9, 10, 11, 12, 17, 18):
                self.pool.append((tag, *struct.unpack_from(">HH", data, pos + 1)))
                pos += 5
            elif tag in (3, 4):
                self.pool.append((tag, data[pos + 1:pos + 5]))
                pos += 5
            elif tag in (5, 6):
                self.pool.append((tag, data[pos + 1:pos + 9]))
                self.pool.append(None)
                i += 1
                pos += 9
            else:
                raise ValueError(f"constant pool tag {tag}")
            i += 1
        self.pool_end = pos
        self.access, this, sup, n_if = struct.unpack_from(">HHHH", data, pos)
        pos += 8
        self.name = self.class_name(this)
        self.super = self.class_name(sup) if sup else None
        self.interfaces = [self.class_name(struct.unpack_from(">H", data, pos + 2 * k)[0]) for k in range(n_if)]
        pos += 2 * n_if
        self.members = {"field": [], "method": []}  # [offset of name_index, access, name, descriptor]
        for kind in ("field", "method"):
            (n,) = struct.unpack_from(">H", data, pos)
            pos += 2
            for _ in range(n):
                acc, ni, di, n_attr = struct.unpack_from(">HHHH", data, pos)
                self.members[kind].append([pos + 2, acc, self.pool[ni][1], self.pool[di][1]])
                pos += 8
                for _ in range(n_attr):
                    (length,) = struct.unpack_from(">I", data, pos + 2)
                    pos += 6 + length

    def utf8(self, index):
        return self.pool[index][1]

    def class_name(self, index):
        return self.utf8(self.pool[index][1])

    def refs(self):
        """(pool index, kind, owner, name, descriptor) for every field and method reference."""
        for i, e in enumerate(self.pool):
            if e and e[0] in (9, 10, 11):
                nat = self.pool[e[2]]
                yield i, ("field" if e[0] == 9 else "method"), self.class_name(e[1]), self.utf8(nat[1]), self.utf8(nat[2])


def renamed_class(name):
    return name.startswith(RENAMED_PACKAGES)


class Classes:
    def __init__(self, folder, game=False):
        """game: the whole game gets its names, with what the probe's own classes override of it."""
        self.folder, self.game = Path(folder), game
        self.files = {}
        for p in self.folder.rglob("*.class"):
            cf = ClassFile(p.read_bytes())
            self.files[cf.name] = (p, cf)

    def declares(self, cls, kind, name, desc):
        f = self.files.get(cls)
        return bool(f) and any(m[2] == name and m[3] == desc for m in f[1].members[kind])

    def supertypes(self, cls):
        f = self.files.get(cls)
        if not f:
            return []
        return ([f[1].super] if f[1].super else []) + f[1].interfaces

    def declaring(self, cls, kind, name, desc):
        """The class that declares the member a reference through cls reaches (JVM resolution)."""
        seen, todo = set(), [cls]
        while todo:
            c = todo.pop(0)
            if c in seen or c not in self.files:
                continue
            seen.add(c)
            if self.declares(c, kind, name, desc):
                return c
            todo.extend(self.supertypes(c))
        return None

    def family(self, cls, name, desc):
        """A method's override family: its topmost declaration among the stand-ins, or None when the
        family reaches outside them (java.lang.Object's methods, JDK interfaces)."""
        top, seen, todo = cls, set(), [cls]
        while todo:
            c = todo.pop(0)
            if c in seen:
                continue
            seen.add(c)
            if c == "java/lang/Object":
                if (name, desc) in OBJECT_METHODS:
                    return None
                continue
            if c not in self.files:
                return None  # another JDK supertype: it may declare the method
            if self.declares(c, "method", name, desc):
                if renamed_class(c):
                    top = c
                elif not self.game:
                    return None
            todo.extend(self.supertypes(c))
        return top if renamed_class(top) else None

    def apply(self, renames):
        """renames: {(kind, owner, name, desc): new name}, owner the declaring class (for methods, any
        class of the family). Rewrites every class file in place; returns the renames applied."""
        key_of = {}
        for (kind, owner, name, desc), new in renames.items():
            decl = self.declaring(owner, kind, name, desc)
            if not decl or not renamed_class(decl):
                continue
            if kind == "method":
                fam = self.family(decl, name, desc)
                if fam is None or name.startswith("<"):
                    continue
                key_of[("method", fam, name, desc)] = new
            else:
                key_of[("field", decl, name, desc)] = new

        def target(kind, cls, name, desc):
            decl = self.declaring(cls, kind, name, desc)
            if not decl:
                return None
            if kind == "method":
                fam = self.family(decl, name, desc)
                return key_of.get(("method", fam, name, desc)) if fam else None
            return key_of.get(("field", decl, name, desc))

        for path, cf in self.files.values():
            data = bytearray(cf.data)
            extra = []  # appended constant pool entries (bytes)
            next_index = len(cf.pool)
            utf8_index = {}

            def new_utf8(text):
                nonlocal next_index
                if text not in utf8_index:
                    b = text.encode("utf-8")
                    extra.append(b"\x01" + struct.pack(">H", len(b)) + b)
                    utf8_index[text] = next_index
                    next_index += 1
                return utf8_index[text]

            patches = []  # (offset, new u2)
            for kind in ("field", "method"):
                for off, _acc, name, desc in cf.members[kind]:
                    new = target(kind, cf.name, name, desc)
                    if new:
                        patches.append((off, new_utf8(new)))
            for i, kind, owner, name, desc in list(cf.refs()):
                new = target(kind, owner, name, desc)
                if not new:
                    continue
                name_index = new_utf8(new)  # appended first, when new
                nat_index = next_index
                extra.append(b"\x0c" + struct.pack(">HH", name_index, cf.pool[cf.pool[i][2]][2]))
                next_index += 1
                patches.append((cf.offsets[i] + 3, nat_index))
                if self.game and kind == "field":  # by the class that declares it: one below may have another of this name
                    decl = new_utf8(self.declaring(owner, kind, name, desc))
                    extra.append(b"\x07" + struct.pack(">H", decl))
                    patches.append((cf.offsets[i] + 1, next_index))
                    next_index += 1
            if not patches:
                continue
            for off, value in patches:
                struct.pack_into(">H", data, off, value)
            struct.pack_into(">H", data, 8, next_index)
            out = bytes(data[:cf.pool_end]) + b"".join(extra) + bytes(data[cf.pool_end:])
            # The patches were made at the old offsets, before the appended entries moved the rest.
            path.write_bytes(out)
        return key_of


def read_names(game):
    """The table: ({class: the game's name}, {class: {(member, type): the game's name}}), all in MCP's names."""
    classes, members = {}, {}
    for line in NAMES.read_text(encoding="utf-8").splitlines():
        words = line.split()
        if line.startswith("#") or not words:
            continue
        if not line.startswith(" "):
            current = words[0]
            classes[current] = words[{"vanilla": 1, "forge": 0, "fabric": 2}[game]]
        else:
            members.setdefault(current, {})[(words[0], words[1])] = words[{"vanilla": 2, "forge": 3, "fabric": 4}[game]]
    return classes, members


def add_members(path, kind, members):
    """Gives a compiled class more fields, or methods without a body: (name, type)."""
    cf = ClassFile(path.read_bytes())
    data = cf.data
    pos = cf.pool_end + 8 + 2 * len(cf.interfaces)
    for k in ("field", "method"):
        count_at = pos
        (count,) = struct.unpack_from(">H", data, count_at)
        pos += 2
        for _ in range(count):
            (attributes,) = struct.unpack_from(">H", data, pos + 6)
            pos += 8
            for _ in range(attributes):
                pos += 6 + struct.unpack_from(">I", data, pos + 2)[0]
        if k == kind:
            break
    pool, new, n = b"", b"", len(cf.pool)
    for name, desc in members:
        for text in (name, desc):
            b = text.encode("utf-8")
            pool += b"\x01" + struct.pack(">H", len(b)) + b
        new += struct.pack(">HHHH", 0x0001 if kind == "field" else 0x0401, n, n + 1, 0)  # public (abstract)
        n += 2
    path.write_bytes(data[:8] + struct.pack(">H", n) + data[10:cf.pool_end] + pool + data[cf.pool_end:count_at]
                     + struct.pack(">H", count + len(members)) + data[count_at + 2:pos] + new + data[pos:])


def add_interface(folder, cls, interface, methods):
    """Compiles an interface with these methods, (name, type), and has a compiled class implement it."""
    text = lambda t: b"\x01" + struct.pack(">H", len(t.encode("utf-8"))) + t.encode("utf-8")
    pool = [text(interface), b"\x07\x00\x01", text("java/lang/Object"), b"\x07\x00\x03"]
    body = struct.pack(">HHHHHH", 0x0601, 2, 4, 0, 0, len(methods))  # public interface abstract; no interfaces, no fields
    for name, desc in methods:
        pool += [text(name), text(desc)]
        body += struct.pack(">HHHH", 0x0401, len(pool) - 1, len(pool), 0)  # public abstract
    path = Path(folder) / (interface + ".class")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\xca\xfe\xba\xbe\x00\x00\x00\x34" + struct.pack(">H", len(pool) + 1) + b"".join(pool) + body + b"\x00\x00")

    path = Path(folder) / (cls + ".class")
    cf = ClassFile(path.read_bytes())
    data, n, at = cf.data, len(cf.pool), cf.pool_end + 6
    path.write_bytes(data[:8] + struct.pack(">H", n + 2) + data[10:cf.pool_end] + text(interface) + b"\x07" + struct.pack(">H", n)
                     + data[cf.pool_end:at] + struct.pack(">H", len(cf.interfaces) + 1) + struct.pack(">H", n + 1) + data[at + 2:])


def rename_classes(folder, names):
    """Gives the compiled classes other names, wherever a class file says them."""
    for path in sorted(Path(folder).rglob("*.class")):
        cf = ClassFile(path.read_bytes())
        out = b""
        for i in sorted(cf.offsets):
            at = cf.offsets[i]
            end = cf.offsets.get(i + 1, cf.offsets.get(i + 2, cf.pool_end))
            if cf.pool[i][0] == 1:
                text = cf.pool[i][1]
                text = names.get(text) or re.sub(r"L([^;<>()]+);", lambda m: f"L{names.get(m[1], m[1])};", text)
                b = text.encode("utf-8", "surrogatepass")
                out += b"\x01" + struct.pack(">H", len(b)) + b
            else:
                out += cf.data[at:end]
        path.unlink()
        path = Path(folder) / (names.get(cf.name, cf.name) + ".class")
        path.write_bytes(cf.data[:10] + out + cf.data[cf.pool_end:])


def apply_game(classes_dir, game):
    """The stand-ins with the names of another game (vanilla, forge, fabric)."""
    classes = Classes(classes_dir, game=True)
    class_names, members = read_names(game)
    for cls, interface in INTERFACES.items():
        methods = [what for what in members[interface] if classes.declares(cls, "method", *what)]
        add_interface(classes_dir, cls, interface, methods)
    classes = Classes(classes_dir, game=True)
    asked = {what for rows in members.values() for what in rows}

    def above(cls):
        seen, todo = [], [cls]
        while todo:
            c = todo.pop(0)
            if c not in seen:
                seen.append(c)
                todo += classes.supertypes(c)
        return seen

    # A method that the game declares in a class above the stand-in's.
    for cls, (_path, cf) in classes.files.items():
        for _off, _acc, name, desc in cf.members["method"]:
            c = next((c for c in above(cls) if (name, desc) in members.get(c, {})), cls)
            if not any(classes.declares(d, "method", name, desc) for d in above(c)):
                add_members(classes.files[c][0], "method", [(name, desc)])
    classes = Classes(classes_dir, game=True)
    renames, unknown, decoys = {}, [], {}
    for cls, (path, cf) in classes.files.items():
        if not cls.startswith("net/minecraft/"):
            continue
        for kind in ("field", "method"):
            for _off, _acc, name, desc in cf.members[kind]:
                if (name, desc) not in asked:
                    continue
                below = [c for c in classes.files if cls in above(c)]  # a stand-in declares some of them higher up than the game
                rows = [members[c][(name, desc)] for c in above(cls) + below if (name, desc) in members.get(c, {})]
                if rows:
                    renames[(kind, cls, name, desc)] = rows[0]
                else:
                    unknown.append(f"{cls}.{name} {desc}")
        own = {(name, desc) for _off, _acc, name, desc in cf.members["field"]}
        inherited = {(short, desc) for c in above(cls)[1:] for (name, desc), short in members.get(c, {}).items()
                     if not desc.startswith("(")}
        if inherited - own:
            decoys[path] = sorted(inherited - own)
    if unknown:
        raise ValueError(f"the game declares these elsewhere (INTERFACES): {unknown}")
    applied = classes.apply(renames)
    if game in RENAMES_CLASSES:
        for path, fields in decoys.items():
            add_members(path, "field", fields)
        others = sorted(c for c in classes.files if c.startswith("net/minecraft/") and c not in class_names)
        package = "net/minecraft/" if game == "fabric" else ""  # (Where the game's own are: they use each other.)
        rename_classes(classes_dir, class_names | {c: f"{package}zz{i}" for i, c in enumerate(others)})
    return [f"{len(applied)} members renamed"]


def apply_variant(classes_dir, variant, map_path):
    """Applies a binding variant to compiled stand-ins; returns notes (lines) for the run report."""
    if variant in GAMES:
        return apply_game(classes_dir, variant)
    classes = Classes(classes_dir)
    if variant == "lunar":
        camera = {("field", "net/minecraft/client/renderer/entity/RenderManager", short, "D"): f"renderPos{axis}"
                  for short, axis in zip("opq", "XYZ")}
        return [f"{len(classes.apply(camera))} members renamed"]
    if variant == "obfuscated":
        confirmed, notes = confirmed_fallbacks(map_path)
        renames = {(("method" if d.startswith("(") else "field"), o, n, d): obf for o, n, d, obf in confirmed}
        applied = classes.apply(renames)
        return [f"{len(applied)} of {len(FALLBACKS)} fallbacks renamed"] + notes
    if variant.startswith("missing-"):
        owners = MISSING[variant[len("missing-"):]]
        renames = {}
        for owner in owners:
            _, cf = classes.files[owner]
            for kind in ("field", "method"):
                for _off, _acc, name, desc in cf.members[kind]:
                    if name.startswith("<"):
                        continue
                    if kind == "method" and classes.family(owner, name, desc) not in owners:
                        continue  # declared above these classes (or by the JDK): not theirs
                    renames[(kind, owner, name, desc)] = name + MISSING_SUFFIX
        applied = classes.apply(renames)
        return [f"{len(applied)} members of {', '.join(o.rsplit('/', 1)[1] for o in owners)} renamed"]
    raise ValueError(variant)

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
"""
import json
import struct
from pathlib import Path

RENAMED_PACKAGES = ("net/minecraft/", "com/mojang/")
OBJECT_METHODS = {("toString", "()Ljava/lang/String;"), ("equals", "(Ljava/lang/Object;)Z"), ("hashCode", "()I"),
                  ("clone", "()Ljava/lang/Object;"), ("finalize", "()V")}

# The product's fallback names (src/game: sampler, mc, context, utilities_runtime, world_render) that it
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
    def __init__(self, folder):
        self.folder = Path(folder)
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
                if not renamed_class(c):
                    return None
                top = c
            todo.extend(self.supertypes(c))
        return top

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
            if not patches:
                continue
            for off, value in patches:
                struct.pack_into(">H", data, off, value)
            struct.pack_into(">H", data, 8, next_index)
            out = bytes(data[:cf.pool_end]) + b"".join(extra) + bytes(data[cf.pool_end:])
            # The patches were made at the old offsets, before the appended entries moved the rest.
            path.write_bytes(out)
        return key_of


def apply_variant(classes_dir, variant, map_path):
    """Applies a binding variant to compiled stand-ins; returns notes (lines) for the run report."""
    classes = Classes(classes_dir)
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

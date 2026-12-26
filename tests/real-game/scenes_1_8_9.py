"""Fights, bridges and broken blocks for play_1_8_9.py: honest, and with what cheat clients were seen to do to them in a world of our own.

As in rust/crates/vigil-detection/tests (common/duel.rs, hidden.rs, bridging.rs), where the same things are tried a hundred times; here the real
game shows them to Vigil.
"""
import math

from server_1_8_9 import GROUND, Player

SWORD, WOOL, PICKAXE = 267, 35, 257
SPRINTS, SNEAKS, USES = 8, 2, 16
REACH, HALF, EYES = 3.0, 0.4, 1.62


def towards(p: Player, x: float, y: float, z: float) -> None:
    """Looks at a place."""
    dx, dy, dz = x - p.x, y - (p.y + EYES), z - p.z
    p.yaw = math.degrees(math.atan2(-dx, dz)) % 360
    p.pitch = -math.degrees(math.atan2(dy, math.hypot(dx, dz)))


# ── Fights ───────────────────────────────────────────────────────────────────────────────────────
class Fighter(Player):
    """Walks around another one and hits them. `waits`: every other push or so comes that much later (KnockbackDelay). `cut`: what is left of a
    push after its first tick, along the ground and up (Velocity)."""

    def __init__(self, number: int, name: str, waits: int = 0, cut: tuple | None = None, line: int = 2, resets: float = 0.0) -> None:
        super().__init__(number, name, fights)
        self.waits, self.cut, self.line, self.resets = waits, cut, line, resets
        self.other: Fighter = self
        self.pushes: list[tuple] = []
        self.aside, self.turns, self.safe, self.last, self.cuts = 40.0, 0, 0, -100, False
        self.trail: list[tuple] = []  # where they were in the last ticks


def fights(p: Fighter) -> None:
    dice = p.random
    p.trail = [*p.trail[-20:], (p.x, p.y, p.z)]
    # (Nobody sees the other one where they are: that takes the line from the server, and the game draws them a little later still.)
    seen = p.other.trail or [(p.other.x, p.other.y, p.other.z)]
    ox, oy, oz = seen[max(0, len(seen) - 2 - p.line)]
    if p.tick >= p.turns:
        p.aside, p.turns = dice.uniform(-70, 70), p.tick + dice.randrange(8, 33)
    far = math.hypot(ox - p.x, oz - p.z)
    towards(p, ox, oy + 0.9, oz)
    looks, jumps = p.yaw, dice.random() < 0.012
    p.yaw += p.aside * 0.3 if far > 3.2 else p.aside + (180 if far < 1.6 else 90 if far < 2.2 else 0)
    if p.cuts:
        p.vx, p.vy, p.vz, p.cuts = p.vx * p.cut[0], p.vy * p.cut[1], p.vz * p.cut[0], False
    if p.pushes and p.pushes[0][0] <= p.tick:
        jumps |= p.on_ground and dice.random() < p.resets
        _, p.vx, p.vy, p.vz = p.pushes.pop(0)
        p.cuts = p.cut is not None
        p.on_ground = False if not jumps else p.on_ground
    p.walk(jump=jumps)
    p.yaw = looks
    if far <= REACH + HALF and dice.random() < 0.5:
        o, p.swings = p.other, True
        if p.tick >= o.safe:
            o.safe, o.hurts = p.tick + 10, True
            flat, up = (0.9, 0.5) if p.tick - p.last >= 8 else (0.4, 0.4)
            dx, dz = (ox - p.x) / max(far, 0.01), (oz - p.z) / max(far, 0.01)
            due = p.tick + o.line + (o.waits if dice.random() < 0.6 else 0)
            o.pushes.append((max(due, o.pushes[-1][0]) if o.pushes else due, dx * flat, up, dz * flat))
        p.last, p.vx, p.vz = p.tick, p.vx * 0.6, p.vz * 0.6


def fight(names: tuple[str, str], **first) -> list[Player]:
    one, two = Fighter(0, names[0], **first), Fighter(1, names[1], resets=0.7)
    one.other, two.other, two.team = two, one, "green"
    one.x, one.z, two.x, two.z = 6.0, 14.0, 6.0, 17.0
    return [one, two]


class Blocker(Player):
    """Stands before somebody who hits them now and then, and hits back. `knows`: the sword goes up right before each of these hits (BlockHit)."""

    def __init__(self, number: int, name: str, knows: bool | None) -> None:
        super().__init__(number, name, blocks)
        self.knows = knows
        self.other: Blocker = self
        self.hits, self.raises, self.lowers = 25 + 7 * number, -1, -1


def blocks(p: Blocker) -> None:
    dice = p.random
    towards(p, p.other.x, p.other.y + 0.9, p.other.z)
    p.go(0, 0, 0)
    if p.tick == p.raises:
        p.flags, p.lowers = USES, p.tick + dice.randint(3, 5)
    if p.tick in (p.lowers, p.hits - 1):
        p.flags = 0
    if p.tick != p.hits:
        return
    p.swings, p.other.hurts = True, True
    p.hits += dice.randint(12, 30)
    o = p.other
    if o.knows is not None:
        o.raises = p.hits - dice.randint(1, 3) if o.knows else p.tick + dice.randint(1, p.hits - p.tick - 1)


def blocking(names: tuple[str, str], knows: bool) -> list[Player]:
    one, two = Blocker(0, names[0], knows), Blocker(1, names[1], None)
    one.other, two.other, two.team = two, one, "green"
    one.x, one.z, two.x, two.z = 6.0, 14.0, 6.0, 16.6
    return [one, two]


# ── Bridges ──────────────────────────────────────────────────────────────────────────────────────
class Builder(Player):
    """Bridges backwards, `way`: "eagle" sneaks as soon as the middle has left the block (LegitScaff), "held" is
    stopped at the edge at full speed (SafeWalk), "hands" sneaks by hand, "runs" is always quick enough."""

    def __init__(self, number: int, name: str, way: str) -> None:
        super().__init__(number, name, builds)
        self.way, self.held, self.pitch = way, WOOL, 79.0
        self.x, self.z, self.yaw = 6.5, -60.0, 180.0
        self.speed, self.edge, self.mark = 0.0, math.ceil(self.z) + 1.0, -0.3


def builds(p: Builder) -> None:
    past = p.z - p.edge
    sneaks = p.way == "eagle" and past > 0 or p.way == "hands" and (past > p.mark or past > 0.07)
    p.speed = p.speed * 0.546 + 0.098 * (0.3 if sneaks else 1)
    step = p.speed
    if sneaks or p.way == "held":
        while step > 0 and p.z + step >= p.edge + 0.3:
            step = max(0.0, step - 0.05)
    p.go(0, 0, step)
    past = p.z - p.edge
    if past > 0 if p.way == "runs" else past > 0.05 and p.random.random() < 0.4:
        p.swings = True
        p.edge += 1
        p.mark = p.random.gauss(-0.27, 0.17)
    p.flags = SNEAKS if sneaks else 0


# ── Broken blocks ────────────────────────────────────────────────────────────────────────────────
class Digger(Player):
    """Breaks one block of the ground after the other. `way`: "looks" at each, "elsewhere" looks into the sky, "through" breaks those that are
    covered on every side."""

    def __init__(self, number: int, name: str, way: str) -> None:
        super().__init__(number, name, digs)
        self.way, self.held, self.x, self.z = way, PICKAXE, 4.5, 14.5


def digs(p: Digger) -> None:
    n, stage = p.tick // 30, p.tick % 30 // 3
    at = (6 + n % 4, GROUND - (2 if p.way == "through" else 1), 14 + n // 4 % 2)
    towards(p, at[0] + 0.5, at[1] + 0.9, at[2] + 0.5)
    if p.way == "elsewhere":
        p.yaw, p.pitch = (p.yaw + 170) % 360, -40.0
    p.go(0, 0, 0)
    p.swings = p.tick % 6 == 0
    if p.tick % 3 == 0:
        p.digs = (at, stage)


# ── Potions ──────────────────────────────────────────────────────────────────────────────────────
class Thrower(Player):
    """Throws a splash potion every second. By software nobody ever sees it in the hand, and the sword is back after the same time (Throwpot);
    by hand it is there for a moment, now and then too short to be seen."""

    def __init__(self, number: int, name: str, software: bool) -> None:
        super().__init__(number, name, throws)
        self.software, self.x, self.z, self.pitch = software, 6.0, 14.0, 80.0
        self.at, self.shows, self.back = 20, 0, 3


def throws(p: Thrower) -> None:
    p.go(0, 0, 0)
    if p.tick == p.at - p.shows:
        p.held = 373
    if p.tick == p.at:
        p.held, p.throws = 0, True
    if p.tick == p.at + p.back:
        p.held, p.at = SWORD, p.at + 20
        p.shows, p.back = (0, 3) if p.software else (p.random.choice((0, 1, 1, 2)), p.random.randint(2, 5))


SCENES = [
    # who plays, seconds, whom Vigil should find and by what (nobody else)
    (lambda: fight(("Fair", "FairTwo")), 40, {}),
    (lambda: fight(("FarAway", "FairThree"), line=4, resets=0.5), 40, {}),
    (lambda: fight(("LatePushes", "FairFour"), waits=5), 50, {"LatePushes": "fakelag"}),
    (lambda: fight(("CutAlong", "FairFive"), cut=(0, 1)), 40, {"CutAlong": "velocity"}),
    (lambda: fight(("CutAll", "FairSix"), cut=(0, 0)), 30, {"CutAll": "velocity"}),
    (lambda: blocking(("BlocksOften", "HitsOne"), False), 40, {}),
    (lambda: blocking(("BlocksInTime", "HitsTwo"), True), 50, {"BlocksInTime": "autoblock"}),
    (lambda: [Digger(0, "Digger", "looks")], 13, {}),
    (lambda: [Digger(0, "Nuker", "elsewhere")], 13, {"Nuker": "nuker"}),
    (lambda: [Digger(0, "Through", "through")], 13, {"Through": "nuker"}),
    (lambda: [Thrower(0, "ThrowsByHand", False)], 34, {}),
    (lambda: [Thrower(0, "Throwpot", True)], 34, {"Throwpot": "throwpot"}),
    (lambda: [Builder(0, "SneaksByHand", "hands")], 30, {}),
    (lambda: [Builder(0, "RunsOn", "runs")], 15, {}),
    (lambda: [Builder(0, "LegitScaff", "eagle")], 30, {"LegitScaff": "legitscaff"}),
    (lambda: [Builder(0, "SafeWalk", "held")], 30, {"SafeWalk": "safewalk"}),
]

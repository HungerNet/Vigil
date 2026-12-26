"""A server for one player with Minecraft 1.8.9: a flat world and players who are only played (play_1_8_9.py says what they do).

It speaks the part of the game's protocol (version 47) that such a world needs, only to this computer. What others see of a player comes in
the rhythm of a real server: where somebody is every second tick, in steps of 1/32 of a block, with whether they stood on the ground at that moment; a
swing of the arm at once.
"""
import json
import math
import random
import socket
import struct
import threading
import time
import uuid

GROUND = 64
JUMP, GRAVITY, DRAG = 0.42, 0.08, 0.98


def varint(n: int) -> bytes:
    n &= 0xFFFFFFFF
    out = bytearray()
    while True:
        out.append(n & 127 | (128 if n > 127 else 0))
        n >>= 7
        if not n:
            return bytes(out)


def text(s: str) -> bytes:
    b = s.encode()
    return varint(len(b)) + b


def angle(degrees: float) -> int:
    return int(degrees * 256 / 360) & 255


def place(x: int, y: int, z: int) -> bytes:
    return struct.pack(">Q", (x & 0x3FFFFFF) << 38 | (y & 0xFFF) << 26 | z & 0x3FFFFFF)


class Player:
    """Somebody who is only played. `move` is one tick; vanilla's own steps (EntityLivingBase.moveEntityWithHeading) unless it says otherwise."""

    def __init__(self, number: int, name: str, move) -> None:
        self.id, self.name, self.move = 100 + number, name, move
        self.uuid = uuid.uuid3(uuid.NAMESPACE_DNS, name).bytes
        self.x, self.y, self.z = 8.0, float(GROUND), 8.0
        self.vx = self.vy = self.vz = 0.0
        self.yaw, self.pitch, self.on_ground = 0.0, 0.0, True
        self.flags, self.held, self.swings = 0, 267, False  # an iron sword
        self.throws = False  # a splash potion leaves their hand in this tick
        self.team = "red"
        self.hurts = False  # somebody hit them in this tick
        self.digs: tuple | None = None  # the block that they broke a little more in this tick, and how far (0 to 9)
        self.tick = 0
        self.random = random.Random(name)

    def walk(self, forward: bool = True, sprint: bool = True, jump: bool = False, slow: float = 1.0) -> None:
        way = math.radians(self.yaw)
        fx, fz = -math.sin(way), math.cos(way)
        if jump and self.on_ground:
            self.vy = JUMP
            if sprint:
                self.vx, self.vz = self.vx + fx * 0.2, self.vz + fz * 0.2
        push = (0.13 if sprint else 0.1) if self.on_ground else (0.026 if sprint else 0.02)
        push *= 0.98 * slow if forward else 0
        self.vx, self.vz = self.vx + fx * push, self.vz + fz * push
        drag = 0.91 * 0.6 if self.on_ground else 0.91
        self.go(self.vx, self.vy, self.vz)
        self.vx, self.vz = self.vx * drag, self.vz * drag
        self.vy = (0.0 if self.on_ground and self.vy <= 0 else self.vy) - GRAVITY
        self.vy *= DRAG
        self.flags = 8 if sprint else 0

    def go(self, x: float, y: float, z: float) -> None:
        self.x, self.z = self.x + x, self.z + z
        self.on_ground = self.y + y <= GROUND
        self.y = max(float(GROUND), self.y + y)

    def glide(self, speed: float, up: float) -> None:
        """What a cheat does: that far, whatever the game would allow."""
        way = math.radians(self.yaw)
        self.go(-math.sin(way) * speed, up, math.cos(way) * speed)
        self.flags = 8


class Server:
    def __init__(self) -> None:
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.port = self.listener.getsockname()[1]
        self.client: socket.socket | None = None
        self.lock = threading.Lock()
        self.joined, self.gone = threading.Event(), threading.Event()
        self.said: list[str] = []
        self.buffer = b""
        threading.Thread(target=self._serve, daemon=True).start()

    # ── What the game says ───────────────────────────────────────────────────────────────────────

    def _serve(self) -> None:
        while True:
            self.client, _ = self.listener.accept()
            self.client.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self.buffer = b""
            try:
                self._talk()
            except OSError:
                pass
            if self.joined.is_set():
                return self.gone.set()

    def leave(self) -> None:
        """The server ends the connection; the game has no world any more."""
        self.client.shutdown(socket.SHUT_RDWR)

    def _need(self, n: int) -> None:
        while len(self.buffer) < n:
            got = self.client.recv(65536)
            if not got:
                raise OSError("the game is gone")
            self.buffer += got

    def _number(self) -> int:
        n = shift = 0
        while True:
            self._need(1)
            b, self.buffer = self.buffer[0], self.buffer[1:]
            n |= (b & 127) << shift
            shift += 7
            if b < 128:
                return n

    def _packet(self) -> tuple[int, bytes]:
        size = self._number()
        self._need(size)
        data, self.buffer = self.buffer[:size], self.buffer[size:]
        return data[0], data[1:]  # (every number here is below 128)

    def _talk(self) -> None:
        _, hello = self._packet()
        wants = hello[-1]
        if wants == 1:  # somebody asks for the list of servers
            self._packet()
            about = {"version": {"name": "1.8.9", "protocol": 47}, "players": {"max": 2, "online": 0}, "description": {"text": "Vigil's test"}}
            self.send(0, text(json.dumps(about)))
            _, ping = self._packet()
            return self.send(1, ping)
        _, name = self._packet()
        name = name[1:].decode()
        me = uuid.uuid3(uuid.NAMESPACE_DNS, name)
        self.send(2, text(str(me)) + text(name))
        self.send(0x01, struct.pack(">iBbBB", 1, 0, 0, 0, 20) + text("flat") + b"\0")
        self.send(0x05, place(8, GROUND, 8))
        self.send(0x39, struct.pack(">bff", 0, 0.05, 0.1))
        for x in range(-6, 7):
            for z in range(-6, 7):
                self.send(0x21, self._chunk(x, z))
        self.listed(me.bytes, name)
        # As in a match on Hypixel, everybody has a team: whoever has the player's own is not judged, and so far Vigil takes two players
        # without any team for a team as well.
        self.team("blue", "\u00a79", [name])
        self.team("red", "\u00a7c", [])
        self.team("green", "\u00a7a", [])
        self.send(0x08, struct.pack(">dddffb", 8.5, GROUND, 8.5, 0, 10, 0))
        self.board("BED WARS", ["Red: 3"])
        self.joined.set()
        while True:
            kind, data = self._packet()
            if kind == 0x01:
                self.said.append(data[1:].decode("utf-8", "replace"))

    # ── What the server says ─────────────────────────────────────────────────────────────────────

    def send(self, kind: int, data: bytes) -> None:
        with self.lock:
            self.client.sendall(varint(len(data) + 1) + bytes([kind]) + data)

    @staticmethod
    def _chunk(x: int, z: int) -> bytes:
        """Sandstone from 48 to 63 and air above it, in full light."""
        solid = struct.pack("<H", 24 << 4)  # sandstone
        blocks = solid * 4096 + b"\0\0" * 4096
        data = blocks + b"\0" * 4096 + b"\xff" * 4096 + b"\1" * 256
        return struct.pack(">ii?H", x, z, True, 0b11000) + varint(len(data)) + data

    def listed(self, who: bytes, name: str) -> None:
        self.send(0x38, varint(0) + varint(1) + who + text(name) + varint(0) + varint(0) + varint(40) + b"\0")

    def board(self, title: str, lines: list[str]) -> None:
        self.send(0x3B, text("side") + b"\0" + text(title) + text("integer"))
        self.send(0x3D, b"\1" + text("side"))
        for n, line in enumerate(lines):
            self.send(0x3C, text(line) + b"\0" + text("side") + varint(n + 1))

    def team(self, name: str, color: str, members: list[str]) -> None:
        self.send(0x3E, text(name) + b"\0" + text(name) + text(color) + text("") + b"\0" + text("always") + b"\x0f"
                  + varint(len(members)) + b"".join(map(text, members)))

    def say(self, line: str) -> None:
        self.send(0x02, text(json.dumps({"text": line})) + b"\0")

    def _metadata(self, p: Player) -> bytes:
        return struct.pack(">BbBfBbB", 0 << 5 | 0, p.flags, 3 << 5 | 6, 20.0, 0 << 5 | 10, 127, 127)

    def play(self, p: Player, seconds: float, phase: int = 0) -> int:
        return self.play_all([p], seconds, phase)

    def play_all(self, players: list[Player], seconds: float, phase: int = 0) -> int:
        """That long, 20 steps a second; how many steps came late."""
        seen = [self._comes(p) for p in players]
        late, due = 0, time.perf_counter() + 1
        for tick in range(int(seconds * 20)):
            for p in players:
                p.tick, p.swings, p.hurts, p.digs, p.throws = tick, False, False, None, False
            for p in players:
                p.move(p)
            wait = due - time.perf_counter()
            late += wait < -0.02
            if wait > 0:
                time.sleep(wait)
            due += 0.05
            packets = [(0x0B, varint(p.id) + b"\0") for p in players if p.swings]
            packets += [(0x1A, struct.pack(">ib", p.id, 2)) for p in players if p.hurts]
            for p, was in zip(players, seen):
                if p.throws:
                    was["potion"] = was.get("potion", 200_000 + 1000 * p.id) + 1
                    eyes = [math.floor(v * 32) for v in (p.x, p.y + 1.52, p.z)]
                    packets.append((0x0E, varint(was["potion"]) + b"\x49" + struct.pack(">iiibbihhh", *eyes, 0, 0, 16421, 0, -2000, 0)))
                    was["breaks"] = tick + 3
                if was.get("breaks") == tick:
                    packets.append((0x13, varint(1) + varint(was["potion"])))
                if p.held != was["held"]:
                    was["held"] = p.held
                    item = struct.pack(">hbh", p.held, 1, 16421 if p.held == 373 else 0) + b"\0" if p.held > 0 else struct.pack(">h", -1)
                    packets.append((0x04, varint(p.id) + struct.pack(">h", 0) + item))
                if p.digs:
                    packets.append((0x25, varint(p.id) + place(*p.digs[0]) + bytes([p.digs[1]])))
                # (A server tells where somebody is every second tick, and as soon as something else about them changes.)
                changed = p.flags != was["flags"]
                if changed:
                    was["flags"] = p.flags
                    packets.append((0x1C, varint(p.id) + self._metadata(p)))
                if tick % 2 == phase or changed:
                    packets += self._moves(p, was)
            if tick % 100 == 0:
                packets.append((0x00, varint(tick + 1)))
            for kind, data in packets:
                self.send(kind, data)
        for p in players:
            self.send(0x25, varint(p.id) + place(0, 0, 0) + b"\x0a")
            self.send(0x13, varint(2) + varint(p.id) + varint(100_000 + p.id))
            self.send(0x38, varint(4) + varint(1) + p.uuid)
        return late

    def _comes(self, p: Player) -> dict:
        self.listed(p.uuid, p.name)
        self.send(0x3E, text(p.team) + b"\3" + varint(1) + text(p.name))
        time.sleep(0.3)
        at = [math.floor(v * 32) for v in (p.x, p.y, p.z)]
        self.send(0x0C, varint(p.id) + p.uuid + struct.pack(">iiiBBh", *at, angle(p.yaw), angle(p.pitch), p.held) + self._metadata(p))
        self.send(0x04, varint(p.id) + struct.pack(">hhbh", 0, p.held, 1, 0) + b"\0")
        self.send(0x04, varint(p.id) + struct.pack(">hhbh", 4, 310, 1, 0) + b"\0")
        # A snowball that somebody threw high over them.
        up = [at[0], at[1] + 32 * 12, at[2]]
        self.send(0x0E, varint(100_000 + p.id) + b"\x3d" + struct.pack(">iiibbi", *up, 0, 0, 0))
        return {"at": at, "flags": p.flags, "held": p.held}

    @staticmethod
    def _moves(p: Player, was: dict) -> list[tuple]:
        now = [math.floor(v * 32) for v in (p.x, p.y, p.z)]
        step = [b - a for a, b in zip(was["at"], now)]
        turn = struct.pack(">BB?", angle(p.yaw), angle(p.pitch), p.on_ground)
        was["at"] = now
        if all(-128 <= s < 128 for s in step):
            moves = (0x17, varint(p.id) + struct.pack(">bbb", *step) + turn)
        else:
            moves = (0x18, varint(p.id) + struct.pack(">iii", *now) + turn)
        return [moves, (0x19, varint(p.id) + bytes([angle(p.yaw)]))]

    def idle(self, seconds: float) -> None:
        for _ in range(max(1, int(seconds / 2))):
            self.send(0x00, varint(7))
            time.sleep(min(2.0, seconds))

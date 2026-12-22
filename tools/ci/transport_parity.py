#!/usr/bin/env python3
"""V17 (P9_PLAN.md §6): the C++ and the Rust HTTPS transport on the same URLs: the same status, body and
error text, and the ones frozen from the C++ transport (tests/fixtures/runtime/transport.txt, the offline cases).

  transport_parity.py --rust <vigil-runtime-harness.exe> [--cpp <runtime_text.exe> [--freeze]] [--network]

Without --cpp the Rust transport is compared with the fixture alone. --freeze writes the fixture from the C++
transport's answers. "(error *)" there: what the server that hangs up and the one without TLS give is Windows'
choice, so both transports need the same code only when they run together.

Without --network nothing leaves this machine, except the name lookup of a reserved name that cannot exist
(nonexistent.invalid, RFC 2606): the URLs both must refuse, a closed port, and local servers that hang up,
answer without TLS or never answer (the timeout). A refused URL must not reach the local server at all.

--network adds the cases that need a real HTTPS server (a certificate Windows trusts): a profile lookup,
an unknown name (404) and a body over 1 MB, all public pages of Mojang's. It sends what the identity tools
send (the agent Vigil/<version>, no cookies). It is not a CTest and not run in CI.
"""
import argparse
import re
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

DLL_INIT_FAILED = 0xC0000142  # a process could not start (desktop resources): retried
MB = 1 << 20
FIXTURE = Path(__file__).resolve().parents[2] / "tests" / "fixtures" / "runtime" / "transport.txt"
TIMEOUT_MS = 1500  # the offline cases'; the silent server is waited for this long


class Server:
    """A local TCP server that treats every connection the same way."""

    def __init__(self, behaviour):
        self.behaviour, self.connections, self.held = behaviour, 0, []
        self.sock = socket.create_server(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                c, _ = self.sock.accept()
            except OSError:
                return
            self.connections += 1
            c.settimeout(5)
            try:
                c.recv(65536)  # the TLS ClientHello
                if self.behaviour == "plain":
                    c.sendall(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                if self.behaviour == "silent":
                    self.held.append(c)  # neither answered nor closed
                    continue
                c.shutdown(socket.SHUT_WR)
                while c.recv(65536):
                    pass
            except OSError:
                pass
            c.close()


def closed_port():
    with socket.create_server(("127.0.0.1", 0)) as s:
        return s.getsockname()[1]


def run(cmd):
    for _ in range(3):
        t = time.monotonic()
        p = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, stdin=subprocess.DEVNULL,
                           encoding="utf-8", errors="replace", timeout=600)
        if p.returncode & 0xFFFFFFFF != DLL_INIT_FAILED:
            break
    return p.returncode, [l for l in p.stdout.splitlines() if l.startswith("http ")], time.monotonic() - t


def parse(line):
    head, error = line.split(" error=", 1)
    f = head.split(" ")
    kv = dict(x.split("=", 1) for x in f[2:])
    size, digest = kv["body"].split(":")
    return {"ok": f[1] == "1", "status": int(kv["status"]), "size": int(size), "digest": digest, "head": kv["head"],
            "error": error}


def same(a, b):
    if a["size"] > MB and b["size"] > MB:  # cut after whichever read passed 1 MB: the first 1 MB + 1 decide
        return all(a[k] == b[k] for k in ("ok", "status", "head", "error"))
    return a == b


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cpp", type=Path)
    ap.add_argument("--rust", type=Path, required=True)
    ap.add_argument("--network", action="store_true", help="also the cases that fetch from Mojang's servers")
    ap.add_argument("--freeze", action="store_true", help="write the fixture from the C++ transport's answers")
    args = ap.parse_args()
    if args.freeze and not args.cpp:
        ap.error("--freeze records the C++ transport: it needs --cpp")
    refused, hangup, plain, silent = Server("hangup"), Server("hangup"), Server("plain"), Server("silent")
    # (name, url, what both must answer: a predicate on the parsed line)
    refusal = lambda text: lambda r: not r["ok"] and r["status"] == 0 and r["size"] == 0 and r["error"] == text
    failure = lambda r: not r["ok"] and r["status"] == 0 and r["size"] == 0 and r["error"].startswith("request failed (error ")
    code = lambda n: refusal(f"request failed (error {n})")
    cases = [
        ("plain HTTP is refused", f"http://127.0.0.1:{refused.port}/x", refusal("only HTTPS is allowed")),
        ("plain HTTP on port 443", "http://127.0.0.1:443/x", refusal("only HTTPS is allowed")),
        ("another scheme", f"ftp://127.0.0.1:{refused.port}/x", refusal("only HTTPS is allowed")),
        ("not a URL", "not a url", refusal("invalid URL")),
        ("an empty URL", "", refusal("invalid URL")),
        ("a host too long for the buffer", "https://" + "a" * 300 + "/", refusal("invalid URL")),
        ("a path too long for the buffer", f"https://127.0.0.1:{refused.port}/" + "p" * 2100, refusal("invalid URL")),
        ("a query too long for the buffer", f"https://127.0.0.1:{refused.port}/?" + "q" * 2100, refusal("invalid URL")),
        ("a port out of range", "https://127.0.0.1:99999/", refusal("invalid URL")),
        ("a name that does not exist", "https://nonexistent.invalid/", code(12007)),
        ("a closed port", f"https://127.0.0.1:{closed_port()}/", code(12029)),
        ("a server that hangs up", f"https://127.0.0.1:{hangup.port}/", failure),
        ("a server without TLS", f"https://127.0.0.1:{plain.port}/", failure),
        ("a server that never answers (the timeout)", f"https://127.0.0.1:{silent.port}/", code(12002)),
    ]
    groups = [(TIMEOUT_MS, cases)]
    if args.network:
        got = lambda status, test: lambda r: r["ok"] and r["status"] == status and r["error"] == "" and test(r["size"])
        profile = "https://api.mojang.com/users/profiles/minecraft/"
        groups.append((8000, [
            ("a profile", profile + "Notch", got(200, lambda n: 0 < n < 1024)),
            ("an unknown profile (404)", profile + "zz_no_such_zz_zz", got(404, lambda n: n < 4096)),
            ("a body over 1 MB", "https://libraries.minecraft.net/com/google/guava/guava/17.0/guava-17.0.jar",
             got(200, lambda n: n > MB)),
        ]))
    frozen, answers, failed = {}, [], 0
    if not args.freeze:
        frozen = dict(l.split(": ", 1) for l in FIXTURE.read_text(encoding="utf-8").splitlines())
        if list(frozen) != [name for name, _, _ in cases]:
            print(f"FAIL {FIXTURE.name} does not hold the offline cases, in their order")
            return 1
    sides = [("C++", [args.cpp, "--http"])] if args.cpp else []
    sides.append(("Rust", [args.rust, "http"]))
    for timeout, group in groups:
        urls = [u for _, u, _ in group]
        out = {}
        for side, cmd in sides:
            rc, lines, _ = run([*cmd, timeout, *urls])
            if rc != 0 or len(lines) != len(urls):
                print(f"FAIL the {side} transport exited {rc:#x} with {len(lines)} of {len(urls)} answers")
                return 1
            out[side] = [parse(l) for l in lines]
        for (name, url, expected), c, r in zip(group, out.get("C++", out["Rust"]), out["Rust"]):
            answer = f"status {c['status']}, {c['size']} bytes, {c['error']}"
            if expected is failure:
                answer = re.sub(r"\(error \d+\)", "(error *)", answer)
            if group is cases:
                answers.append(f"{name}: {answer}\n")
            text = lambda x: f"status {x['status']}, {x['size']} bytes ({x['digest']}), error {x['error']!r}"
            if not same(c, r):
                print(f"FAIL {name}: C++ {text(c)}; Rust {text(r)}")
                failed += 1
            elif not expected(c):
                print(f"FAIL {name}: the answer is {text(c)}, not what the case expects")
                failed += 1
            elif frozen.get(name, answer) != answer:
                print(f"FAIL {name}: the answer is {answer!r}; {FIXTURE.name} has {frozen[name]!r}")
                failed += 1
            else:
                size = f"{'over 1 MB, the first 1 MB' if c['size'] > MB else str(c['size']) + ' bytes'} equal"
                print(f"ok   {name}: " + (f"status {c['status']}, {size}" if c["ok"] else c["error"]))
    if refused.connections:
        print(f"FAIL a refused URL reached the local server ({refused.connections} connections)")
        failed += 1
    for name, s in (("hangs up", hangup), ("has no TLS", plain), ("never answers", silent)):
        if not s.connections:
            print(f"FAIL no transport reached the server that {name}")
            failed += 1
    if args.freeze and not failed:
        FIXTURE.write_bytes("".join(answers).encode("utf-8"))
        print(f"     wrote {FIXTURE.name}: {len(answers)} answers")
    if not args.network:
        print("note the fetches from a real server (a profile, a 404, a body over 1 MB) need --network")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Vigil.update, the signed offer of a release (docs/DESIGN.md), and Vigil-Mod.update, the mod's (docs/DESIGN.md).

    sign_update.py sign --exe <Vigil-Inject-<version>-windows.exe> --version <v> --key <private.pem> --out <Vigil.update> [--news <version.yaml>]
    sign_update.py sign --mod <Vigil-Mod-<version>.jar> --version <v> --key <private.pem> --out <Vigil-Mod.update> [--news <version.yaml>]
    sign_update.py public --key <private.pem>          the public key as vigil-launcher/src/update.rs takes it

`sign` refuses a key that is not the one this source's Vigil.exe accepts: installed copies would refuse the offer.

Two lines: the offer as JSON, and the ECDSA P-256 signature (r and s, hex) of that line's SHA-256. The private key comes from the release
environment and is made once with: openssl ecparam -name prime256v1 -genkey -noout -out private.pem
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


REPO = Path(__file__).resolve().parents[2]
UPDATE_RS = REPO / "rust" / "crates" / "vigil-launcher" / "src" / "update.rs"
NEWER_JAVA = REPO / "java" / "mod" / "src" / "vigil" / "mod" / "Newer.java"


def find_openssl() -> str | None:
    """OpenSSL's program: on the PATH, or the one that Git for Windows brings along."""
    found, git = shutil.which("openssl"), shutil.which("git")
    if found or not git:
        return found
    inside = [p / d / "bin" / "openssl.exe" for p in Path(git).resolve().parents for d in ("mingw64", "usr")]
    return next((str(p) for p in inside if p.exists()), None)


def openssl(*args: str, data: bytes = b"") -> bytes:
    return subprocess.run([find_openssl() or "openssl", *args], input=data, capture_output=True, check=True).stdout


def new_key(path: Path) -> None:
    openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", str(path))


def accepted_key() -> str:
    """The public key in the source of Vigil.exe; empty when it has none yet."""
    return re.search(r'pub const KEY: &str =\s*"([0-9a-fA-F]*)";', UPDATE_RS.read_text(encoding="utf-8")).group(1).lower()


def mods_key() -> str:
    """The same key in the source of the mod's own classes."""
    return "".join(re.search(r'String KEY = "([0-9a-f]+)"\s*\+ "([0-9a-f]+)";', NEWER_JAVA.read_text(encoding="utf-8")).groups())


def mods_classes() -> int:
    """The number of the mod's classes, which a library may need."""
    return int(re.search(r"int CLASSES = (\d+);", NEWER_JAVA.read_text(encoding="utf-8")).group(1))


def public_key(key: Path) -> str:
    der = openssl("ec", "-in", str(key), "-pubout", "-outform", "DER")
    # SubjectPublicKeyInfo of P-256: 26 bytes that are always the same, 04, x, y.
    if len(der) != 91 or der[26] != 4:
        raise ValueError("not a P-256 key")
    return der[27:].hex()


# How a P-256 key begins in base64, how long it is there and in bytes, and the bytes that every one begins with.
KINDS = {"EC PRIVATE KEY": ("MHcCAQEE", 164, 121, "30770201010420"),
         "PRIVATE KEY": ("MIGHAgEAMBMG", 184, 138, "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420")}


def without_its_frame(text: str) -> tuple[str, str]:
    """A whole key whose line BEGIN or END was not copied."""
    text = re.sub(r"\s", "", text)
    for kind, (start, letters, size, always) in KINDS.items():
        at = text.find(start)
        body = text[at:at + letters] if at >= 0 else ""
        if len(body) == letters and re.fullmatch(r"[A-Za-z0-9+/]+={0,2}", body):
            der = base64.b64decode(body)
            if len(der) == size and der.hex().startswith(always):
                return kind, body
    return "", ""


def what_it_is(text: str) -> str:
    """What was pasted instead of the private key, without a letter of it."""
    if "PUBLIC KEY" in text:
        return "a public key, not the private one"
    if not text.strip():
        return "nothing"
    if re.fullmatch(r"\s*[0-9a-fA-F]{128}\s*", text):
        return "the 128 digits of the public half, not the private key"
    lines = [ln for ln in text.splitlines() if ln.strip()]
    there = [word for word in ("BEGIN", "END") if word in text]
    begun = " A key begins in it, but not all of it is there." if any(k[0] in re.sub(r"\s", "", text) for k in KINDS.values()) else ""
    return (f"no whole private key, but {len(text.strip())} characters in {len(lines)} line{'s'[:len(lines) != 1]}, {'with ' + ' and '.join(there) if there else 'without BEGIN and END'}.{begun}"
            " The key has 226 characters in 5 lines, from -----BEGIN EC PRIVATE KEY----- to -----END EC PRIVATE KEY-----")


def pasted(text: str) -> str:
    """The private key in what somebody pasted into the secret: without what stands around it, and with the line ends that a PEM file needs."""
    text = text.replace("\\r", "").replace("\\n", "\n")
    kind, body = next(iter(re.findall(r"-----\s*BEGIN ((?:EC )?PRIVATE KEY)\s*-----(.*?)-----\s*END \1\s*-----", text, re.S)), ("", ""))
    if not kind:
        kind, body = without_its_frame(text)
    if not kind:
        raise ValueError("the secret VIGIL_UPDATE_KEY holds " + what_it_is(text))
    body = re.sub(r"[^A-Za-z0-9+/=]", "", body)
    return "\n".join([f"-----BEGIN {kind}-----", *(body[i:i + 64] for i in range(0, len(body), 64)), f"-----END {kind}-----", ""])


def refuse(why: str) -> int:
    """Says it where everybody can read it: a run's full log only shows to who is signed in. (Nothing of the key is in it.)"""
    print("::error::The update was not signed: " + why if os.environ.get("GITHUB_ACTIONS") else why, file=sys.stdout if os.environ.get("GITHUB_ACTIONS") else sys.stderr, flush=True)
    return 1


def raw_signature(der: bytes) -> str:
    """r and s as 32 bytes each, from SEQUENCE { INTEGER r, INTEGER s }."""
    if der[0] != 0x30 or der[1] != len(der) - 2:
        raise ValueError("not a signature")
    out, at = "", 2
    for _ in range(2):
        if der[at] != 2:
            raise ValueError("not a signature")
        n = der[at + 1]
        out += der[at + 2:at + 2 + n].lstrip(b"\0").rjust(32, b"\0").hex()
        at += 2 + n
    return out


def plain(text: str) -> str:
    """Without Markdown: what shows the news in Vigil and the mod shows letters only. (GitHub's page keeps it.)"""
    code: list[str] = []
    text = re.sub(r"`([^`]+)`", lambda m: code.append(m[1]) or f"\0{len(code) - 1}\0", text)  # What is in it is no Markdown.
    text = re.sub(r"!?\[([^\]]+)\]\([^)\s]+\)", r"\1", text)
    for mark in (r"\*\*", "__", "~~", r"\*", "_"):
        text = re.sub(rf"(?<!\w){mark}(?=\S)(.+?)(?<=\S){mark}(?!\w)", r"\1", text)
    return re.sub("\0(\\d+)\0", lambda m: code[int(m[1])], text)


def news_of(version_yaml: Path) -> list[str]:
    """The changelog entry's own points as plain text, without what is indented below them and without the list of files."""
    lines = version_yaml.read_text(encoding="utf-8").partition("description: |")[2].partition("**Take one of these files**")[0].splitlines()
    points = [plain(ln[4:].strip()).rstrip(":") for ln in lines if ln.startswith("  - ")]
    return [p if len(p) <= 140 else p[:139].rsplit(" ", 1)[0] + "\u2026" for p in points[:8]]


def offer_line(file: bytes, version: str, news: list[str], classes: int = 0) -> bytes:
    """`classes`: for the mod, the number of the classes that it needs. (The news stay last: the mod reads the first of each word.)"""
    offer = {"program": "Vigil Mod" if classes else "Vigil", "version": version, "size": len(file), "sha256": hashlib.sha256(file).hexdigest(),
             **({"classes": classes} if classes else {}), "news": news}
    return json.dumps(offer, ensure_ascii=True).encode()


def signed(line: bytes, key: Path) -> bytes:
    return line + b"\n" + raw_signature(openssl("dgst", "-sha256", "-sign", str(key), data=line)).encode() + b"\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["sign", "public"])
    ap.add_argument("--key", required=True)
    ap.add_argument("--exe")
    ap.add_argument("--mod")
    ap.add_argument("--version")
    ap.add_argument("--news", default=str(REPO / "version.yaml"))
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.what == "public":
        print(public_key(Path(a.key)))
        return 0
    if bool(a.exe) == bool(a.mod) or not (a.version and a.out):
        ap.error("sign needs --exe or --mod, and --version and --out")
    try:
        Path(a.key).write_text(pasted(Path(a.key).read_text(encoding="utf-8-sig")), encoding="ascii", newline="\n")
        mine = public_key(Path(a.key))
    except ValueError as e:
        return refuse(str(e))
    except (OSError, subprocess.CalledProcessError):
        return refuse("OpenSSL cannot read the private key in VIGIL_UPDATE_KEY; a part of it is missing or changed")
    who, accepted = ("the mod", mods_key()) if a.mod else ("Vigil.exe", accepted_key())
    if mine != accepted:
        return refuse(f"VIGIL_UPDATE_KEY is another key: its public half begins with {mine[:12]}, and {who} accepts {accepted[:12]}")
    line = offer_line(Path(a.mod or a.exe).read_bytes(), a.version, news_of(Path(a.news)), mods_classes() if a.mod else 0)
    Path(a.out).write_bytes(signed(line, Path(a.key)))
    print(line.decode())
    return 0


if __name__ == "__main__":
    sys.exit(main())

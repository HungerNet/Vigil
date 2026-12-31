#!/usr/bin/env python3
"""Makes the table of one version of Minecraft that a recorded match is played with (docs/DESIGN.md, "Watching a match in the game").

A server has to tell the game which numbers its packets, registries and tags have; they change with every version. All of them come from
Mojang's own server of that version: from its reports, its data, and what Numbers.java asks it. Only numbers and names are kept.

  python make_tables.py --version 26.3 --server server.jar [--java java] [--javac javac]
                        --out ../../rust/crates/vigil-runtime/src/film/26.3.txt [--check]

server.jar: "downloads.server" of the version's file in https://piston-meta.mojang.com/mc/game/version_manifest_v2.json. It does not belong
into this repository. Java has to be the one that the version runs with (21 for 1.21.11, 25 for 26).
1.21.11 is scrambled: --named takes the same server after ForgeAutoRenamingTool (net.minecraftforge, from their Maven) went over it with
Mojang's list of names: --input server.jar --output named.jar --map server_mappings.txt --reverse.
--check compares with what is there instead of writing. Exit 0 fine, 1 a difference.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

# The packets that the server on this computer sends and hears.
SENT = """add_entity block_entity_data block_update chunk_batch_finished chunk_batch_start container_close container_set_content
container_set_slot set_cursor_item damage_event disconnect forget_level_chunk game_event keep_alive level_chunk_with_light level_event login open_screen
player_abilities player_info_remove player_info_update player_position remove_entities rotate_head set_action_bar_text set_camera
set_chunk_cache_center set_display_objective set_entity_data set_entity_motion set_equipment set_experience set_held_slot set_objective
set_player_team set_score reset_score set_subtitle_text set_time tab_list
set_title_text set_titles_animation sound animate swing_animation system_chat teleport_entity""".split()
HEARD = """attack chat chat_command container_click interact move_player_pos move_player_pos_rot player_action player_input
set_carried_item use_item use_item_on""".split()
CONFIGURING = ["registry_data", "select_known_packs", "update_tags", "finish_configuration"]
CONFIGURED = ["select_known_packs", "finish_configuration"]
ITEMS = "air arrow book compass gray_dye lime_dye mace player_head red_dye slime_ball sugar".split()
COMPONENTS = "custom_name lore dyed_color enchantment_glint_override".split()


def short(name: str) -> str:
    return name.removeprefix("minecraft:")


def ranges(numbers: list[int]) -> str:
    """1-3 7"""
    out, all_ = [], sorted(set(numbers))
    for n in all_:
        if out and out[-1][1] == n - 1:
            out[-1][1] = n
        else:
            out.append([n, n])
    return " ".join(f"{a}" if a == b else f"{a}-{b}" for a, b in out)


def noises(said: list[list[str]], sets: Path) -> list[str]:
    """What blocks sound like to step on and to place, and which states each of these belongs to. Silent ones are left out."""
    kinds, states = [], []
    for first, last, *of in said:
        if len(of) == 1:
            told = json.loads((sets / f"{short(of[0])}.json").read_text(encoding="utf-8"))
            of = [told.get("step_sound", ""), told.get("place_sound", ""), float(told.get("volume", 1)), float(told.get("pitch", 1))]
        if not of or not all(isinstance(s, str) and s for s in of[:2]) or short(of[0]) == "intentionally_empty":
            continue
        kind = " ".join([short(of[0]), short(of[1]), str(of[2]), str(of[3])])
        if kind not in kinds:
            kinds.append(kind)
        if states and states[-1][1] == int(first) - 1 and states[-1][2] == kinds.index(kind):
            states[-1][1] = int(last)
        else:
            states.append([int(first), int(last), kinds.index(kind)])
    return [f"noise {k}" for k in kinds] + [f"sounds {a} {b} {k}" for a, b, k in states]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--version", required=True)
    ap.add_argument("--server", type=Path, required=True)
    ap.add_argument("--named", type=Path, help="that server with Mojang's names, for a version whose own are scrambled")
    ap.add_argument("--java", default="java")
    ap.add_argument("--javac", default="javac")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    quiet = {k: v for k, v in os.environ.items() if k not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")}

    with tempfile.TemporaryDirectory() as t:
        work = Path(t)
        with zipfile.ZipFile(a.server) as z:
            z.extractall(work / "server", [n for n in z.namelist() if n.startswith("META-INF/") and n.endswith(".jar")])
        jars = os.pathsep.join(str(p) for p in (work / "server").rglob("*.jar"))
        named = os.pathsep.join([str(a.named.resolve()), jars]) if a.named else jars
        subprocess.run([a.javac, "-nowarn", "-cp", named, "-d", work, Path(__file__).with_name("Numbers.java")], check=True, env=quiet,
                       stderr=subprocess.DEVNULL)
        subprocess.run([a.java, "-cp", jars, "net.minecraft.data.Main", "--reports", "--server", "--output", work / "out"], cwd=work,
                       check=True, env=quiet, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        told = subprocess.run([a.java, "-cp", os.pathsep.join([named, str(work)]), "Numbers"], cwd=work, check=True, env=quiet,
                              capture_output=True, text=True).stdout
        told = [line.split("@", 1)[1].split() for line in told.splitlines() if "@" in line]
        packets = json.loads((work / "out/reports/packets.json").read_text(encoding="utf-8"))
        fixed = json.loads((work / "out/reports/registries.json").read_text(encoding="utf-8"))
        data = work / "out/data/minecraft"

        said = {}
        for words in told:
            said.setdefault(words[0], []).append(words[1:])
        lists = {r[0]: r[1:] for r in said["registry"]}
        lines = [f"# Minecraft {a.version}: the numbers a recorded match is played with. Made by tools/replay/make_tables.py.",
                 f"version {a.version}", f"protocol {said['protocol'][0][0]}"]
        for state, way, sign, names in (("configuration", "clientbound", "c", CONFIGURING), ("play", "clientbound", "s", SENT),
                                        ("configuration", "serverbound", "h", CONFIGURED), ("play", "serverbound", "h", HEARD)):
            for name in names:
                if there := packets[state][way].get(f"minecraft:{name}"):
                    lines.append(f"packet {sign} {name} {there['protocol_id']}")
        # A registry that the server tells the game: the names in its order. Of the others the game knows the numbers.
        numbers = {r: {n: e["protocol_id"] for n, e in v["entries"].items()} for r, v in fixed.items()}
        for (name,) in said["synced"]:
            folder = data / short(name)
            entries = sorted(p.relative_to(folder).with_suffix("").as_posix() for p in folder.rglob("*.json"))
            numbers[name] = {f"minecraft:{n}": i for i, n in enumerate(entries)}
            lines.append(f"synced {short(name)} {' '.join(entries)}")
        for name in ITEMS:
            lines.append(f"item {name} {lists['minecraft:item'].index('minecraft:' + name)}")
        for name in COMPONENTS:
            lines.append(f"component {name} {lists['minecraft:data_component_type'].index('minecraft:' + name)}")
        lines.append(f"kinds {' '.join(map(short, lists['minecraft:entity_type']))}")
        lines.append(f"chests {' '.join(str(lists['minecraft:menu'].index(f'minecraft:generic_9x{n}')) for n in range(1, 7))}")
        for name in ("sign", "hanging_sign"):
            lines.append(f"{name} {lists['minecraft:block_entity_type'].index('minecraft:' + name)}")
        lines += [f"data {' '.join(d)}" for d in said["data"]]
        lines += [f"number {' '.join(n)}" for n in said["number"]]
        lines.append(f"states {said['states'][0][0]}")
        lines += [f"holds {' '.join(h)}" for h in said["holds"]]
        lines += noises(said["sounds"], data / "block_sound_set")

        tags = {}
        for file in sorted((data / "tags").rglob("*.json")):
            path = file.relative_to(data / "tags").with_suffix("").as_posix()
            of = max((r for r in numbers if path.startswith(short(r) + "/")), key=len, default=None)
            if of:
                values = json.loads(file.read_text(encoding="utf-8"))["values"]
                tags.setdefault(of, {})[path[len(short(of)) + 1:]] = [v if isinstance(v, str) else v["id"] for v in values]

        def members(of: str, name: str) -> list[int]:
            found = []
            for v in tags[of][name]:
                found += members(of, short(v[1:])) if v.startswith("#") else [numbers[of][v]]
            return found

        for of in sorted(tags):
            lines += [f"tag {short(of)} {name} {ranges(members(of, name))}".rstrip() for name in tags[of]]

    text = "\n".join(lines) + "\n"
    if a.check:
        same = a.out.read_text(encoding="utf-8") == text
        print("fine" if same else f"FAIL {a.out} is another one")
        return 0 if same else 1
    a.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"{a.out}: {len(lines)} lines, {len(text)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())

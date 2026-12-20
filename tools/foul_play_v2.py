"""Offline, single-worker Foul Play using the Showdown player channel."""

import argparse
from hashlib import sha256
from importlib.metadata import version
import json
import logging
from pathlib import Path
import random
import signal
import subprocess
import sys
from time import process_time_ns

from fp import __file__ as fp_file
from fp.battle.protocol import update_battle
from fp.config import FoulPlayConfig
from fp.battle.state import Pokemon
from foul_play_match import REVISION, choose, load_prior, preview, revival_target


def normalize_events(battle, lines: list[str]) -> list[str]:
    result = []
    illusion_end = None
    for line in lines:
        if line == illusion_end:
            illusion_end = None
            continue
        illusion_end = None
        fields = line.split("|")
        if len(fields) == 4 and fields[1] == "replace":
            revealed = Pokemon.from_switch_string(fields[3], nickname=fields[2])
            if revealed.name in {"zoroark", "zoroarkhisui"}:
                if fields[2].startswith(battle.opponent.name + "a:"):
                    party = [battle.opponent.active, *battle.opponent.reserve]
                    matches = [p for p in party if p is not None and p.name == revealed.name]
                    if len(matches) != 1:
                        raise ValueError("ambiguous Illusion identity")
                    matches[0].nickname = revealed.nickname
                illusion_end = f"|-end|{fields[2]}|Illusion"
        if len(fields) == 4 and fields[1] == "cant" and fields[3] == "move: Throat Chop":
            fields[3] = "Throat Chop"
        result.append("|".join(fields))
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prior", type=Path)
    parser.add_argument("ms", type=int)
    args = parser.parse_args()
    root = Path(fp_file).resolve().parent.parent
    if subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip() != REVISION:
        raise ValueError("unexpected Foul Play revision")
    subprocess.run(["git", "-C", root, "diff", "--quiet", "HEAD", "--", "fp"], check=True)
    if not 1 <= args.ms <= 1000 or version("poke-engine") != "0.0.48":
        raise ValueError("invalid search budget or poke-engine version")
    logging.basicConfig(level=logging.WARNING)
    FoulPlayConfig.pokemon_format = "gen9ou"
    FoulPlayConfig.parallelism = FoulPlayConfig.search_threads = 1
    FoulPlayConfig.search_time_ms = args.ms
    pool = load_prior(args.prior)
    identity = sha256(REVISION.encode())
    for file in [Path(__file__), Path(__file__).with_name("foul_play_match.py"),
                 Path(__file__).with_name("foul_play_opening.py"),
                 *sorted(args.prior.glob("team-*.txt"))]:
        identity.update(sha256(file.read_bytes()).digest())
    print("porygon-fp-2", identity.hexdigest(), flush=True)
    lines: list[str] = []
    battle = None
    for line in sys.stdin:
        if not line.startswith("|request|"):
            lines.append(line.rstrip("\n"))
            continue
        signal.alarm(15)
        start = process_time_ns()
        request = json.loads(line.removeprefix("|request|"))
        initial = request.get("teamPreview", False)
        if initial:
            random.seed(1)
            battle = preview(lines, request, pool)
            lines.clear()
        if battle is None:
            raise ValueError("missing team preview")
        lines.append(line.rstrip("\n"))
        if not update_battle(battle, "\n".join(normalize_events(battle, lines))):
            raise ValueError("unexpected wait")
        lines.clear()
        choice = revival_target(request)
        if choice is None:
            choice = choose(battle, initial)
        else:
            print(f"adapter revival target rqid={battle.rqid} {choice}", file=sys.stderr)
        print(request["rqid"], process_time_ns() - start, choice, sep="\t", flush=True)
        signal.alarm(0)


if __name__ == "__main__":
    main()

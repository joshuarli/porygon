"""Offline, single-worker Foul Play using the Showdown player channel."""

import argparse
from collections import Counter
from copy import deepcopy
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
from fp.battle.state import Battle, LastUsedMove
from fp.config import FoulPlayConfig
from fp.data.sets import PokemonMoveset, PokemonSet, PredictedPokemonSet
from fp.modes.base import format_decision
from fp.modes.standard_battle import StandardBattleMode
from fp.search.main import get_result_from_mcts, select_move_from_mcts_results
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from fp.teams.team_converter import export_to_dict
from foul_play_opening import spread

REVISION = "8f541f80f91f960603673796559f796b10ccf0fb"


def load_prior(path: Path) -> dict[str, list[PredictedPokemonSet]]:
    pool: dict[str, list[PredictedPokemonSet]] = {}
    for file in sorted(path.glob("team-*.txt")):
        for row in export_to_dict(file.read_text()):
            traits = PokemonSet(row["ability"], row["item"], row["nature"],
                                spread(row), 1, tera_type=row["tera_type"])
            pool.setdefault(row["species"], []).append(
                PredictedPokemonSet(traits, PokemonMoveset(row["moves"])))
    return pool


def preview(lines: list[str], request: dict, pool: dict[str, list[PredictedPokemonSet]]) -> Battle:
    battle = Battle("offline")
    battle.pokemon_format = FoulPlayConfig.pokemon_format
    battle.generation = battle.format_spec.generation
    battle.battle_type = battle.format_spec.battle_type
    battle.mode = StandardBattleMode()
    battle.user.initialize_first_turn_user_from_json(request)
    battle.opponent.name = {"p1": "p2", "p2": "p1"}[battle.user.name]
    species = [line.split("|")[3] for line in lines
               if line.startswith(f"|poke|{battle.opponent.name}|")]
    if len(species) != 6:
        raise ValueError("incomplete preview")
    battle.initialize_team_preview(species, battle.pokemon_format)
    for mon in battle.opponent.reserve:
        sets = pool[mon.name]
        battle.mode.team_datasets.pkmn_sets[mon.name] = deepcopy(sets)
        battle.mode.smogon_sets.pkmn_sets[mon.name] = [deepcopy(s.pkmn_set) for s in sets]
        moves = Counter(m for s in sets for m in s.pkmn_moveset.moves)
        battle.mode.smogon_sets.raw_pkmn_sets[mon.name] = {
            "moves": [(m, n / len(sets)) for m, n in moves.most_common()]
        }
    return battle


def revival_target(request: dict) -> str | None:
    if request.get("forceSwitch") != [True]:
        return None
    party = request["side"]["pokemon"]
    if not any(mon["active"] and mon.get("reviving") for mon in party):
        return None
    for slot, mon in enumerate(party, 1):
        if mon["condition"] == "0 fnt":
            return f"switch {slot}"
    raise ValueError("revival request has no fainted target")


def choose(battle: Battle, initial: bool) -> str:
    sample = deepcopy(battle)
    if initial:
        sample.team_preview = True
        sample.user.active = sample.user.reserve.pop(0)
        sample.opponent.active = sample.opponent.reserve.pop(0)
    else:
        sample.user.update_from_request_json(sample.request_json)
    count, ms = sample.mode.search_params(sample)
    results = []
    for i, (state, chance) in enumerate(sample.mode.prepare_battles(sample, count)):
        encoded = battle_to_poke_engine_state(state).to_string()
        results.append((get_result_from_mcts(encoded, ms, i, 1), chance, i))
    action = select_move_from_mcts_results(results)
    if initial:
        if not action.startswith("switch "):
            raise ValueError(f"invalid preview {action}")
        lead = next(p.index for p in battle.user.reserve if p.name == action[7:])
        battle.user.last_selected_move = LastUsedMove("teampreview", action, battle.turn)
        return "team " + str(lead) + "".join(str(i) for i in range(1, 7) if i != lead)
    battle.user.last_selected_move = LastUsedMove(
        battle.user.active.name, action.removesuffix("-tera"), battle.turn)
    return format_decision(sample, action)[0].removeprefix("/").removeprefix("choose ")


def normalize_failed_actions(lines: list[str]) -> list[str]:
    result = []
    for line in lines:
        fields = line.split("|")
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
    for file in [Path(__file__), Path(__file__).with_name("foul_play_opening.py"),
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
        if not update_battle(battle, "\n".join(normalize_failed_actions(lines))):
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

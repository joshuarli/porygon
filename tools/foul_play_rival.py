"""Offline Foul Play in Gen 9 Random Battle, reading one Showdown player channel.

It uses the environment of `foul_play_match.py` and the commands of `doubles_rival.py`. Foul Play
usually downloads its random-battle sets; SETS replaces them with sets counted in this program's
own generated teams. The worlds it samples are searched one after the other on one thread.
"""

import argparse
from copy import deepcopy
from hashlib import sha256
from importlib.metadata import version
import json
import logging
from pathlib import Path
import random
import subprocess
import sys
from time import process_time_ns

REVISION = "8f541f80f91f960603673796559f796b10ccf0fb"
ENGINE_VERSION = "0.0.48"
FORMAT = "gen9randombattle"

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("foul", type=Path, help="the Foul Play checkout")
parser.add_argument("sets", type=Path, help="JSON: species, then 'level,item,ability,moves,tera', then count")
parser.add_argument("ms", type=int, help="search time for one sampled world")
args = parser.parse_args()
sys.path.insert(0, str(args.foul))

from fp.battle.protocol import process_battle_updates, update_battle
from fp.battle.state import Battle, LastUsedMove
from fp.config import FoulPlayConfig
from fp.modes.base import format_decision
from fp.modes.random_battle import RandomBattleMode
from fp.search.main import get_result_from_mcts, select_move_from_mcts_results
from fp.search.poke_engine_helpers import battle_to_poke_engine_state


def expect(name: str, found: str, wanted: str) -> None:
    if found != wanted:
        raise ValueError(f"{name} is {found}, not {wanted}")


def random_mode(sets: Path) -> RandomBattleMode:
    mode = RandomBattleMode()
    mode.datasets.raw_pkmn_sets = json.loads(sets.read_text())
    mode.datasets.pkmn_mode = FORMAT
    mode.datasets._initialize_pkmn_sets()
    return mode


def revival_target(request: dict) -> str | None:
    party = request["side"]["pokemon"]
    if request.get("forceSwitch") != [True] or not any(mon["active"] and mon.get("reviving") for mon in party):
        return None
    return next(f"switch {slot}" for slot, mon in enumerate(party, 1) if mon["condition"] == "0 fnt")


class Seat:
    def __init__(self, mode: RandomBattleMode) -> None:
        self.mode = mode
        self.battle: Battle | None = None
        self.unread: list[str] = []

    def begin(self, request: dict) -> None:
        battle = Battle("offline")
        battle.pokemon_format = FORMAT
        battle.generation = battle.format_spec.generation
        battle.battle_type = battle.format_spec.battle_type
        battle.mode = self.mode
        battle.user.name = request["side"]["id"]
        battle.opponent.name = {"p1": "p2", "p2": "p1"}[battle.user.name]
        battle.started = True
        battle.request_json = request
        battle.rqid = request["rqid"]
        battle.user.initialize_first_turn_user_from_json(request)
        own_lead = f"|switch|{battle.user.name}"
        start = self.unread.index("|start")
        battle.msg_list = [line for line in self.unread[start + 1:] if not line.startswith(own_lead)]
        process_battle_updates(battle)
        self.battle = battle

    def read(self, lines: list[str]) -> str | None:
        requests = [line for line in lines if line.startswith("|request|") and line != "|request|"]
        self.unread += [line for line in lines if not line.startswith("|request|")]
        if not requests:
            return None
        # The server numbers requests and Foul Play demands a number; a local channel has none.
        request = {"rqid": 0, **json.loads(requests[-1].removeprefix("|request|"))}
        if self.battle is None:
            if "|start" not in self.unread:
                raise ValueError("the first request came without the start of the battle")
            self.begin(request)
            waiting = request.get("wait", False)
        else:
            waiting = not update_battle(self.battle, "\n".join([*self.unread, f"|request|{json.dumps(request)}"]))
        self.unread.clear()
        if waiting:
            return None
        return revival_target(request) or self.choose()

    def choose(self) -> str:
        sample = deepcopy(self.battle)
        sample.user.update_from_request_json(sample.request_json)
        count, ms = sample.mode.search_params(sample)
        results = []
        for index, (world, chance) in enumerate(sample.mode.prepare_battles(sample, count)):
            state = battle_to_poke_engine_state(world).to_string()
            results.append((get_result_from_mcts(state, max(ms, 1), index, 1), chance, index))
        action = select_move_from_mcts_results(results)
        active = self.battle.user.active
        self.battle.user.last_selected_move = LastUsedMove(active.name, action.removesuffix("-tera"), self.battle.turn)
        return format_decision(sample, action)[0].removeprefix("/").removeprefix("choose ")


def main() -> None:
    git = ["git", "-C", str(args.foul)]
    expect("Foul Play", subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip(), REVISION)
    expect("Foul Play's changes", subprocess.check_output([*git, "status", "--porcelain", "fp"], text=True), "")
    expect("poke-engine", version("poke-engine"), ENGINE_VERSION)
    logging.basicConfig(level=logging.ERROR)
    FoulPlayConfig.pokemon_format = FORMAT
    FoulPlayConfig.parallelism = FoulPlayConfig.search_threads = 1
    FoulPlayConfig.search_time_ms = args.ms
    mode = random_mode(args.sets)
    digests = " ".join(sha256(path.read_bytes()).hexdigest() for path in [Path(__file__), args.sets])
    print(f"foul-play {REVISION} poke-engine {ENGINE_VERSION} {args.ms} ms adapter and sets {digests}", flush=True)
    seat = Seat(mode)
    for line in sys.stdin:
        command = json.loads(line)
        start = process_time_ns()
        choice, drawn = None, 0
        if "name" in command:
            expect("the format", command["format"], FORMAT)
            random.seed(command["seed"])
            seat = Seat(mode)
        elif any(line.startswith("|error|[Invalid choice]") for line in command["lines"]):
            choice, drawn = "default", 1
        else:
            choice = seat.read(command["lines"])
        print(json.dumps({"choice": choice, "cpu_ns": process_time_ns() - start, "random": drawn}), flush=True)


if __name__ == "__main__":
    main()

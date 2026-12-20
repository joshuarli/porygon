"""Run from a separate pinned Foul Play checkout on a fresh Gen 9 OU opening."""

import argparse
from pathlib import Path
import random
from typing import TypedDict

from fp.battle.helpers import calculate_stats

from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from fp.data.sets import PokemonMoveset, PokemonSet, PredictedPokemonSet
from fp.modes.standard_battle import StandardBattleMode
from fp.search.main import find_best_move
from fp.teams.team_converter import export_to_dict


class Export(TypedDict):
    species: str
    level: str
    evs: dict[str, str]
    ivs: dict[str, str]
    nature: str
    moves: list[str]
    ability: str
    item: str
    tera_type: str


def spread(row: Export) -> tuple[int, ...]:
    return tuple(int(value or 0) for value in row["evs"].values())


def own(row: Export) -> Pokemon:
    mon = Pokemon(row["species"], int(row["level"] or 100))
    mon.set_spread(row["nature"], spread(row))
    ivs = tuple(int(value or 31) for value in row["ivs"].values())
    mon.stats = calculate_stats(mon.base_stats, mon.level, ivs, spread(row), row["nature"])
    mon.hp = mon.max_hp = mon.stats.pop("hp")
    mon.item = row["item"]
    mon.ability = row["ability"]
    mon.tera_type = row["tera_type"]
    for move in row["moves"]:
        mon.add_move(move)
    return mon


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("team", type=Path)
    parser.add_argument("prior", type=Path)
    parser.add_argument("public_species", nargs=6, help="Showdown species IDs, lead first")
    args = parser.parse_args()
    random.seed(1)
    FoulPlayConfig.pokemon_format = "gen9ou"
    FoulPlayConfig.parallelism = 1
    FoulPlayConfig.search_threads = 1
    FoulPlayConfig.search_time_ms = 50
    battle = Battle("offline")
    battle.pokemon_format = FoulPlayConfig.pokemon_format
    battle.generation = battle.format_spec.generation
    battle.battle_type = battle.format_spec.battle_type
    battle.mode = StandardBattleMode()
    battle.turn = 1
    rows = export_to_dict(args.team.read_text())
    if len(rows) != 6:
        raise ValueError("expected six own team members")
    battle.user.active, *battle.user.reserve = map(own, rows)
    battle.opponent.active, *battle.opponent.reserve = [
        Pokemon(species, 100) for species in args.public_species
    ]
    priors = battle.mode.team_datasets.pkmn_sets
    for path in sorted(args.prior.glob("team-*.txt")):
        for row in export_to_dict(path.read_text()):
            if row["species"] in args.public_species:
                traits = PokemonSet(row["ability"], row["item"], row["nature"],
                                    spread(row), 1, tera_type=row["tera_type"])
                candidate = PredictedPokemonSet(traits, PokemonMoveset(row["moves"]))
                priors.setdefault(row["species"], []).append(candidate)
    for mon in [battle.opponent.active, *battle.opponent.reserve]:
        if not battle.mode.team_datasets.get_all_remaining_sets(mon):
            raise ValueError(f"no compatible prior for {mon.name}")
    choice = find_best_move(battle)
    options = set(rows[0]["moves"]) | {"switch " + row["species"] for row in rows[1:]}
    if choice.removesuffix("-tera") not in options:
        raise ValueError(f"unexpected opening choice {choice}")
    print(choice)


if __name__ == "__main__":
    main()

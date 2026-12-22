"""Offline v7 with event-conditioned Avalanche rolls and the user's Slow Start."""

import ctypes
from collections.abc import Callable
from functools import cache
from pathlib import Path
import sys
from unittest.mock import patch

from fp.battle import inference, protocol
from fp.battle.state import Battle, Battler, DamageDealt
from fp.data.sets.base import PokemonSet
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from poke_engine import State

import foul_play_match
import foul_play_v2
import foul_play_v4
import foul_play_v6
import foul_play_v7

upstream_speed = Battle.get_effective_speed


def slow_start_speed(battle: Battle, battler: Battler) -> int:
    speed = upstream_speed(battle, battler)
    if battler is battle.user and "slowstart" in battler.active.volatile_statuses:
        return speed // 2
    return speed


def preceding_hit(events: list[str], actor: str) -> str | None:
    previous = None
    hit = None
    for line in events:
        fields = line.split("|")
        match fields:
            case ["", "move", source, move, target, *_]:
                if source.startswith(actor + "a:") and move == "Avalanche":
                    return hit if previous and previous[:2] == (target, source) else None
                previous = (source, target, protocol.normalize_name(move))
                hit = None
            case ["", "-damage", victim, _] if previous and previous[1] == victim:
                hit = previous[2]
            case ["", "switch" | "drag" | "turn" | "upkeep" | "faint" | "move", *_]:
                previous = None
                hit = None
    return None


def library_path() -> Path:
    extension = {"darwin": "dylib", "linux": "so"}[sys.platform]
    return Path(__file__).resolve().parents[1] / "target/search/release/examples" / f"libhit_rolls.{extension}"


@cache
def native() -> ctypes.CDLL:
    library = ctypes.CDLL(str(library_path()))
    library.porygon_avalanche.argtypes = [ctypes.c_uint8, ctypes.c_char_p, ctypes.c_char_p]
    library.porygon_avalanche.restype = ctypes.c_int32
    return library


def maxima(state: State, *, user: bool, hit: str) -> list[int]:
    if not hit or "\x00" in hit:
        raise ValueError("invalid Avalanche trigger")
    packed = native().porygon_avalanche(1 if user else 2, hit.encode(), state.to_string().encode())
    if packed < 0:
        raise ValueError(f"no Avalanche rolls after {hit!r}")
    return [packed >> 16, packed & 65535]


def check[T](battle: Battle, copy: Battle, candidates: list[T], kind: str, damage: DamageDealt,
             first: bool, lower: bool, *, get_pkmn_set: Callable[[T], PokemonSet],
             allow_emptying: bool = False) -> None:
    def infer() -> None:
        foul_play_v7.check(battle, copy, candidates, kind, damage, first, lower,
                           get_pkmn_set=get_pkmn_set, allow_emptying=allow_emptying)

    if damage.move == "avalanche":
        ours = kind == "damage_received"
        actor = battle.user if ours else battle.opponent
        hit = preceding_hit(battle.msg_list, actor.name)
        if hit and first != ours:
            def probe(state: Battle, *_: object) -> tuple[list[int], None] | tuple[None, list[int]]:
                rolls = maxima(battle_to_poke_engine_state(state), user=ours, hit=hit)
                return (rolls, None) if ours else (None, rolls)

            with patch.object(inference, "poke_engine_get_damage_rolls", probe):
                return infer()
    infer()


if __name__ == "__main__":
    native()
    foul_play_v2.normalize_events = foul_play_v6.normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = foul_play_v6.move
    Battle.get_effective_speed = slow_start_speed
    inference._do_check = check
    foul_play_v2.main()

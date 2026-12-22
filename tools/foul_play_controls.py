"""Isolated move-order and volatile controls for offline player-channel replay."""

from fp import constants
from fp.battle import inference, protocol
from fp.battle.helpers import normalize_name
from fp.battle.state import Battle, Pokemon
from fp.data import all_move_json, pokedex
from foul_play_v6 import move

upstream_priority = inference.can_have_priority_modified
upstream_speed = inference.can_have_speed_modified


def possible(actor: Pokemon, ability: str) -> bool:
    if actor.ability is not None:
        return actor.ability == ability
    return any(normalize_name(value) == ability for value in pokedex[actor.name][constants.ABILITIES].values())


def priority_uncertain(battle: Battle, actor: Pokemon, action: str) -> bool:
    heal = all_move_json.get(action, {}).get("flags", {}).get("heal")
    return upstream_priority(battle, actor, action) or bool(heal and possible(actor, "triage"))


def speed_uncertain(battle: Battle, actor: Pokemon) -> bool:
    return upstream_speed(battle, actor) or (
        actor.status is not None and actor.ability is None and possible(actor, "quickfeet")
    )


def throat_chop(battle: Battle, fields: list[str]) -> None:
    side = battle.opponent if protocol.is_opponent(battle, fields) else battle.user
    actor = side.active
    keep = normalize_name(fields[3]) == "throatchop" and "throatchop" in actor.volatile_statuses
    move(battle, fields)
    if keep and actor is side.active and "throatchop" not in actor.volatile_statuses:
        actor.volatile_statuses.append("throatchop")

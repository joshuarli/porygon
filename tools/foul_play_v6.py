"""Retain existing Substitute and Magnet Rise until their explicit end events."""

from fp.battle import protocol
from fp.battle.helpers import normalize_name
from fp.battle.state import Battle
import foul_play_match
import foul_play_v2
import foul_play_v4
from foul_play_v5 import normalize_events

upstream_move = protocol.move


def move(battle: Battle, fields: list[str]) -> None:
    effect = normalize_name(fields[3])
    if effect not in {"magnetrise", "substitute"}:
        upstream_move(battle, fields)
        return
    side = battle.opponent if protocol.is_opponent(battle, fields) else battle.user
    actor = side.active
    active = effect in actor.volatile_statuses
    upstream_move(battle, fields)
    if active and actor is side.active and effect not in actor.volatile_statuses:
        actor.volatile_statuses.append(effect)


if __name__ == "__main__":
    foul_play_v2.normalize_events = normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = move
    foul_play_v2.main()

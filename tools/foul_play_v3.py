"""Run the pinned v2 bridge with event-time singles status attribution."""

from fp.battle import protocol
from fp.battle.helpers import normalize_name
from fp.battle.state import Battle, Pokemon
from foul_play_v2 import main

upstream_cure = protocol.curestatus
upstream_end = protocol.end_volatile_status


def end_effect(battle: Battle, fields: list[str]) -> None:
    if fields[3] == "move: Future Sight":
        sender = battle.user if protocol.is_opponent(battle, fields) else battle.opponent
        sender.future_sight = (0, "")
        return
    upstream_end(battle, fields)


def cure_by_identity(battle: Battle, fields: list[str]) -> None:
    slot, nickname = fields[2].split(": ", 1)
    side = battle.opponent if protocol.is_opponent(battle, fields) else battle.user
    if slot == side.name + "a":
        target = side.active
    elif slot == side.name:
        party = [p for p in [side.active, *side.reserve] if p is not None]
        matches = [p for p in party if p.nickname == nickname]
        if not matches:
            matches = [p for p in party if p.name == normalize_name(nickname)]
        if len(matches) != 1:
            raise ValueError("unresolved status target")
        target = matches[0]
    else:
        raise ValueError("unexpected status slot")
    if not isinstance(target, Pokemon):
        raise ValueError("missing status target")
    upstream_cure(battle, [*fields[:2], f"{slot}: {target.name}", *fields[3:]])


if __name__ == "__main__":
    protocol.curestatus = cure_by_identity
    protocol.end_volatile_status = end_effect
    main()

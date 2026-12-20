"""Keep positive Defense stages in critical Body Press reverse inference."""

from copy import deepcopy
from unittest.mock import patch

from fp import constants
from fp.battle import inference, protocol
from fp.battle.state import Battle
import foul_play_match
import foul_play_v2
import foul_play_v4
import foul_play_v6

original_check = inference._do_check


def boosted_press(battle: Battle, kind: str) -> Battle:
    actor, target = ((battle.user.active, battle.opponent.active)
                     if kind == "damage_received" else (battle.opponent.active, battle.user.active))
    if actor.boosts[constants.DEFENSE] <= 0 or (
        target.ability == "unaware" and actor.ability != "moldbreaker"
    ):
        return battle
    result = deepcopy(battle)
    attacker = result.user.active if kind == "damage_received" else result.opponent.active
    attacker.stats[constants.DEFENSE] = int(actor.calculate_boosted_stats()[constants.DEFENSE])
    attacker.boosts[constants.DEFENSE] = 0
    return result


def check(battle, copy, candidates, kind, damage, first, lower, **kwargs):
    if damage.move == "bodypress" and damage.crit:
        rolls = inference.poke_engine_get_damage_rolls

        def probe(state, *args):
            return rolls(boosted_press(state, kind), *args)

        with patch.object(inference, "poke_engine_get_damage_rolls", probe):
            return original_check(battle, copy, candidates, kind, damage, first, lower, **kwargs)
    return original_check(battle, copy, candidates, kind, damage, first, lower, **kwargs)


if __name__ == "__main__":
    foul_play_v2.normalize_events = foul_play_v6.normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = foul_play_v6.move
    inference._do_check = check
    foul_play_v2.main()

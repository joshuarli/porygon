"""V10 with a pending Taunt expiry projected across a replacement request."""

from copy import deepcopy

from fp import constants
from fp.battle import inference, protocol
from fp.battle.state import Battle
import foul_play_match
import foul_play_v2
import foul_play_v4
import foul_play_v6
import foul_play_v8
import foul_play_v9
import foul_play_v10


def replacement(battle: Battle) -> Battle:
    if not battle.force_switch:
        return battle
    result = battle
    for seat in ("user", "opponent"):
        side = getattr(battle, seat)
        actor = side.active
        if (actor is None or constants.TAUNT not in actor.volatile_statuses
                or actor.volatile_status_durations.get(constants.TAUNT) != 3
                or side.last_used_move.turn != battle.turn):
            continue
        if result is battle:
            result = deepcopy(battle)
        projected = getattr(result, seat).active
        projected.volatile_statuses.remove(constants.TAUNT)
        projected.volatile_status_durations[constants.TAUNT] = 0
    return result


def choose(battle: Battle, initial: bool) -> str:
    return foul_play_v4.choose(battle if initial else replacement(battle), initial)


if __name__ == "__main__":
    foul_play_v8.native()
    foul_play_v2.update_battle = foul_play_v9.update
    foul_play_v2.normalize_events = foul_play_v6.normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = foul_play_v6.move
    protocol.form_change = foul_play_v10.form_change
    Battle.get_effective_speed = foul_play_v8.slow_start_speed
    inference._do_check = foul_play_v8.check
    foul_play_v2.main()

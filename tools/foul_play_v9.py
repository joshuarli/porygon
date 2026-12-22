"""V8 with the user's move lock reconciled against the current request."""

from fp import constants
from fp.battle import inference, protocol
from fp.battle.state import Battle

import foul_play_match
import foul_play_v2
import foul_play_v4
import foul_play_v6
import foul_play_v8


def reconcile(battle: Battle) -> None:
    active = battle.request_json.get("active")
    if not active or not any("pp" in m for m in active[0]["moves"]):
        return
    actor = battle.user.active
    if constants.LOCKED_MOVE in actor.volatile_statuses:
        protocol.remove_volatile(actor, constants.LOCKED_MOVE)
        actor.volatile_status_durations[constants.LOCKED_MOVE] = 0


def update(battle: Battle, message: str) -> bool:
    pending = protocol.update_battle(battle, message)
    if pending:
        reconcile(battle)
    return pending


if __name__ == "__main__":
    foul_play_v8.native()
    foul_play_v2.update_battle = update
    foul_play_v2.normalize_events = foul_play_v6.normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = foul_play_v6.move
    Battle.get_effective_speed = foul_play_v8.slow_start_speed
    inference._do_check = foul_play_v8.check
    foul_play_v2.main()

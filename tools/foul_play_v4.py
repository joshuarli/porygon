"""Constrain the pinned external selector to the request's Tera permission."""

from types import SimpleNamespace
from unittest.mock import patch

from fp.battle import protocol
from fp.battle.state import Battle
from fp.search.main import select_move_from_mcts_results
from poke_engine import MctsResult

import foul_play_match
import foul_play_v2
from foul_play_v3 import cure_by_identity, end_effect, format_action


def constrain(result: MctsResult, request: dict) -> MctsResult | SimpleNamespace:
    active = request.get("active")
    if not active or active[0].get("canTerastallize"):
        return result
    options = [opt for opt in result.side_one if not opt.move_choice.endswith("-tera")]
    if len(options) == len(result.side_one):
        return result
    visits = sum(opt.visits for opt in options)
    if visits <= 0:
        raise ValueError("no visited option after excluding unoffered Tera")
    return SimpleNamespace(total_visits=visits, side_one=options)


def choose(battle: Battle, initial: bool) -> str:
    def select(results: list) -> str:
        return select_move_from_mcts_results([
            (constrain(result, battle.request_json), chance, i)
            for result, chance, i in results
        ])

    with patch.object(foul_play_match, "select_move_from_mcts_results", select):
        return foul_play_match.choose(battle, initial)


if __name__ == "__main__":
    foul_play_match.format_decision = format_action
    foul_play_v2.choose = choose
    protocol.curestatus = cure_by_identity
    protocol.end_volatile_status = end_effect
    foul_play_v2.main()

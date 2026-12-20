import io
import json
import unittest
from contextlib import redirect_stdout

from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_audit import Audit, replay, selected


class ChannelTests(unittest.TestCase):
    def test_refuse_crossed_request_before_update(self):
        stream = io.StringIO('game\t5\tP1\n|request|{"side":{"id":"p2"}}\n')
        with self.assertRaisesRegex(ValueError, "wrong perspective"):
            replay(stream, {}, Audit())

    def test_selection_tracks_requested_slot_and_turn(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.user.active = Pokemon("pikachu", 100)
        battle.turn = 8
        selected(battle, {"active": [{"moves": [{"id": "thunder"}, {"id": "surf"}]}]},
                 "move 2 terastallize")
        self.assertEqual(battle.user.last_selected_move.move, "surf")
        self.assertEqual(battle.user.last_selected_move.turn, 8)

    def test_knockout_before_recharge_keeps_a_known_move_for_speed_inference(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.user.active = Pokemon("slaking", 100)
        request = {"active": [{"moves": [{"id": "recharge"}], "trapped": True}]}
        selected(battle, request, "move 1")
        self.assertEqual(battle.user.last_selected_move.move, "recharge")

    def test_capture_only_empty_intersection(self):
        import logging
        handler = Audit()
        logger = logging.Logger("audit-test")
        logger.addHandler(handler)
        with redirect_stdout(io.StringIO()) as out:
            logger.debug("one is invalid based on reverse damage calc. damage_dealt=100")
            self.assertEqual(out.getvalue(), "")
            logger.warning("Would remove all possibilities, not removing any")
        self.assertEqual(json.loads(out.getvalue())["rejected"],
                         ["one is invalid based on reverse damage calc. damage_dealt=100"])


if __name__ == "__main__":
    unittest.main()

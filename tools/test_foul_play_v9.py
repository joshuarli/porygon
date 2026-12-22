import unittest

from fp import constants
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_v9 import reconcile


class LockTests(unittest.TestCase):
    def setUp(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        self.battle = Battle("audit")
        for side in (self.battle.user, self.battle.opponent):
            side.active = Pokemon("dragonite", 100)
            side.active.volatile_statuses = [constants.LOCKED_MOVE, "substitute"]
            side.active.volatile_status_durations[constants.LOCKED_MOVE] = 1

    def test_full_pp_menu_clears_only_own_stale_lock(self):
        request = {"active": [{"moves": [{"id": "outrage", "pp": 15}, {"id": "rest", "pp": 8}]}]}
        self.battle.request_json = request
        reconcile(self.battle)
        player = self.battle.user.active
        self.assertEqual(player.volatile_statuses, ["substitute"])
        self.assertEqual(player.volatile_status_durations[constants.LOCKED_MOVE], 0)
        self.assertIn(constants.LOCKED_MOVE, self.battle.opponent.active.volatile_statuses)
        self.assertEqual(self.battle.opponent.active.volatile_status_durations[constants.LOCKED_MOVE], 1)
        self.assertIs(self.battle.request_json, request)

    def test_wait_for_an_ordinary_menu(self):
        for request in ({"active": [{"moves": [{"id": "outrage"}], "trapped": True}]},
                        {"active": [{"moves": [{"id": "recharge"}], "trapped": True}]},
                        {"forceSwitch": [True]}, {"wait": True}, {"teamPreview": True}):
            self.battle.request_json = request
            reconcile(self.battle)
            self.assertIn(constants.LOCKED_MOVE, self.battle.user.active.volatile_statuses)
            self.assertEqual(self.battle.user.active.volatile_status_durations[constants.LOCKED_MOVE], 1)


if __name__ == "__main__":
    unittest.main()

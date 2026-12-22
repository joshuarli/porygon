import unittest
from unittest.mock import patch

from fp import constants
from fp.battle.state import Battle, LastUsedMove, Pokemon
from fp.config import FoulPlayConfig

from foul_play_v11 import choose, replacement


class PivotTests(unittest.TestCase):
    def setUp(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        self.battle = Battle("taunt")
        self.battle.turn = 3
        self.battle.force_switch = True
        for side, name in [(self.battle.user, "corviknight"), (self.battle.opponent, "vigoroth")]:
            side.active = Pokemon(name, 100)
            side.active.volatile_statuses = [constants.TAUNT, "substitute"]
            side.active.volatile_status_durations[constants.TAUNT] = 3
            side.last_used_move = LastUsedMove(name, "uturn" if name == "corviknight" else "earthquake", 3)

    def test_project_only_the_expiring_effect(self):
        self.battle.user.active.volatile_status_durations[constants.TAUNT] = 2
        sample = replacement(self.battle)
        self.assertIsNot(sample, self.battle)
        self.assertEqual(sample.opponent.active.volatile_statuses, ["substitute"])
        self.assertEqual(sample.opponent.active.volatile_status_durations[constants.TAUNT], 0)
        self.assertEqual(sample.user.active.volatile_statuses, [constants.TAUNT, "substitute"])
        self.assertEqual(sample.user.active.volatile_status_durations[constants.TAUNT], 2)
        self.assertIn(constants.TAUNT, self.battle.opponent.active.volatile_statuses)
        self.assertEqual(self.battle.opponent.active.volatile_status_durations[constants.TAUNT], 3)

    def test_require_current_turn_and_replacement(self):
        self.battle.force_switch = False
        self.assertIs(replacement(self.battle), self.battle)
        self.battle.force_switch = True
        self.battle.turn = 4
        self.assertIs(replacement(self.battle), self.battle)
        self.battle.turn = 3
        self.battle.user.active.volatile_status_durations[constants.TAUNT] = 4
        self.battle.opponent.active.volatile_statuses.remove(constants.TAUNT)
        self.assertIs(replacement(self.battle), self.battle)

    @patch("foul_play_v4.choose", return_value="switch 2")
    def test_both_sides_expire_in_the_selector_only(self, search):
        self.assertEqual(choose(self.battle, False), "switch 2")
        sample, initial = search.call_args.args
        self.assertFalse(initial)
        self.assertEqual(sample.user.active.volatile_statuses, ["substitute"])
        self.assertEqual(sample.opponent.active.volatile_statuses, ["substitute"])
        self.assertIn(constants.TAUNT, self.battle.user.active.volatile_statuses)
        choose(self.battle, True)
        search.assert_called_with(self.battle, True)

import unittest

from fp.battle.protocol import cant
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_v2 import normalize_failed_actions


class FailedActionTests(unittest.TestCase):
    def test_throat_chop_is_a_reason_not_a_revealed_move(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("test")
        battle.generation = "gen9"
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        battle.opponent.active = Pokemon("sylveon", 100)
        line = "|cant|p2a: Sylveon|move: Throat Chop"
        cant(battle, normalize_failed_actions([line])[0].split("|"))
        self.assertIsNone(battle.opponent.active.get_move("throatchop"))

    def test_other_events_remain_intact(self) -> None:
        lines = ["|cant|p2a: Sylveon|move: Taunt|Wish", "|move|p1a: X|Throat Chop"]
        self.assertEqual(normalize_failed_actions(lines), lines)

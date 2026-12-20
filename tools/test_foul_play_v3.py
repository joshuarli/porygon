import unittest

from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_v3 import cure_by_identity, end_effect, format_action


class StatusTests(unittest.TestCase):
    def test_no_move_requires_forced_recharge(self) -> None:
        battle = Battle("test")
        battle.rqid = 7
        active = {"moves": [{"move": "Recharge", "id": "recharge"}], "trapped": True}
        battle.request_json = {"active": [active]}
        self.assertEqual(format_action(battle, "No Move"), ["/choose move 1", "7"])
        active["trapped"] = False
        with self.assertRaises(ValueError):
            format_action(battle, "No Move")
    def test_future_sight_ends_on_target_but_belongs_to_sender(self) -> None:
        battle = Battle("test")
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        battle.user.future_sight = (1, "slowking")
        battle.opponent.future_sight = (2, "gardevoir")
        end_effect(battle, "|-end|p2a: Klefki|move: Future Sight".split("|"))
        self.assertEqual(battle.user.future_sight, (0, ""))
        self.assertEqual(battle.opponent.future_sight, (2, "gardevoir"))
    def test_form_names_and_reserve_identity(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("test")
        battle.generation = "gen9"
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        active = Pokemon("moltresgalar", 100)
        bench = Pokemon("goodrahisui", 100)
        bench.nickname = "Goodra"
        battle.opponent.active = active
        battle.opponent.reserve = [bench]
        active.status = bench.status = "brn"
        cure_by_identity(battle, "|-curestatus|p2: Goodra|brn".split("|"))
        self.assertIsNone(bench.status)
        self.assertEqual(active.status, "brn")
        with self.assertRaises(ValueError):
            cure_by_identity(battle, "|-curestatus|p2: Missing|brn".split("|"))
        self.assertEqual(active.status, "brn")
        with self.assertNoLogs("fp.battle.protocol", level="WARNING"):
            cure_by_identity(battle, "|-curestatus|p2a: Moltres|brn".split("|"))
        self.assertIsNone(active.status)

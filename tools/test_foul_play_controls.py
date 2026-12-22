import unittest

from fp.battle import protocol
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from fp.modes.standard_battle import StandardBattleMode
from foul_play_controls import priority_uncertain, speed_uncertain, throat_chop
from foul_play_v6 import move


class Counterexamples(unittest.TestCase):
    def setUp(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = self.battle = Battle("test")
        battle.generation = "gen9"
        battle.mode = StandardBattleMode()
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        battle.user.active = Pokemon("luxray", 100)
        battle.opponent.active = Pokemon("lycanrocdusk", 100)

    def test_healing_priority_uses_the_pinned_move_flag_and_possible_ability(self):
        actor = Pokemon("comfey", 100)
        for action in ("drainingkiss", "gigadrain", "floralhealing"):
            self.assertTrue(priority_uncertain(self.battle, actor, action))
        self.assertFalse(priority_uncertain(self.battle, actor, "calmmind"))
        actor.ability = "flowerveil"
        self.assertFalse(priority_uncertain(self.battle, actor, "drainingkiss"))
        actor.ability = "triage"
        self.assertTrue(priority_uncertain(self.battle, actor, "drainingkiss"))
        self.assertTrue(priority_uncertain(self.battle, Pokemon("klefki", 100), "reflect"))

    def test_quick_feet_covers_poison_without_assuming_an_unseen_ability(self):
        actor = Pokemon("ursaring", 100)
        self.assertFalse(speed_uncertain(self.battle, actor))
        actor.status = "tox"
        self.assertTrue(speed_uncertain(self.battle, actor))
        actor.ability = "guts"
        self.assertFalse(speed_uncertain(self.battle, actor))
        actor.ability = "quickfeet"
        self.assertFalse(speed_uncertain(self.battle, actor))
        other = Pokemon("comfey", 100)
        other.status = "tox"
        self.assertFalse(speed_uncertain(self.battle, other))

    def test_throat_chop_cannot_clear_its_own_silence(self):
        for side in (self.battle.user, self.battle.opponent):
            actor = side.active
            actor.add_move("throatchop")
            who = f"{side.name}a: {actor.name}"
            fields = ["", "move", who, "Throat Chop", ""]
            throat_chop(self.battle, fields)
            self.assertNotIn("throatchop", actor.volatile_statuses)
            for handler in (move, throat_chop):
                actor.volatile_statuses.append("throatchop")
                before = actor.get_move("throatchop").current_pp
                handler(self.battle, fields)
                self.assertEqual(actor.get_move("throatchop").current_pp, before - 1)
                self.assertEqual(actor.volatile_statuses.count("throatchop"), int(handler is throat_chop))
            protocol.end_volatile_status(self.battle, ["", "-end", who, "Throat Chop", "[silent]"])
            self.assertNotIn("throatchop", actor.volatile_statuses)

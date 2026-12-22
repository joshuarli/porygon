import unittest

from fp import constants
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_v10 import form_change, temporary_face, upstream_form_change


class IceFaceTests(unittest.TestCase):
    def setUp(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("ice")
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        actor = battle.user.active = Pokemon("eiscue", 100)
        actor.stats[constants.DEFENSE] = 256
        actor.hp = actor.max_hp = 292
        actor.ability = "iceface"
        self.restore = "|detailschange|p1a: Eiscue|Eiscue, M"
        self.crack = "|detailschange|p1a: Eiscue|Eiscue-Noice, M"
        self.ability = "|-activate|p1a: Eiscue|ability: Ice Face"
        self.row = {"active": True, "details": "Eiscue-Noice, M", "condition": "68/292 par",
                    "stats": {"atk": 284, "def": 176, "spa": 149, "spd": 136, "spe": 359}}
        battle.request_json = {"side": {"pokemon": [self.row]}}
        form_change(battle, self.crack.split("|"))
        battle.msg_list = [self.ability, self.restore, "|move|p2a: Pawmot|Nuzzle|p1a: Eiscue",
                           self.ability, "|-damage|p1a: Eiscue|68/292 par", self.crack]
        self.battle = battle

    def test_restore_then_crack_before_the_next_request(self):
        actor = self.battle.user.active
        self.assertEqual((actor.name, actor.stats[constants.DEFENSE]), ("eiscuenoice", 176))
        actor.hp = 120
        actor.ability = "iceface"
        form_change(self.battle, self.restore.split("|"))
        self.assertEqual((actor.name, actor.stats[constants.DEFENSE]), ("eiscue", 256))
        self.assertEqual((actor.hp, actor.ability), (120, "iceface"))
        form_change(self.battle, self.crack.split("|"))
        self.assertEqual((actor.name, actor.stats[constants.DEFENSE], actor.hp), ("eiscuenoice", 176, 68))
        self.assertEqual(self.row["details"], "Eiscue-Noice, M")

    def test_frozen_handler_cannot_resolve_the_intermediate_form(self):
        with self.assertRaisesRegex(AssertionError, "exactly 1 eiscue"):
            upstream_form_change(self.battle, self.restore.split("|"))

    def test_one_transition_uses_the_actual_request_stats(self):
        self.row.update(details="Eiscue, M", stats={"def": 271})
        self.battle.msg_list = self.battle.msg_list[:2]
        form_change(self.battle, self.restore.split("|"))
        self.assertEqual(self.battle.user.active.stats[constants.DEFENSE], 271)

    def test_unconfirmed_changes_cannot_borrow_an_earlier_form(self):
        events = self.battle.msg_list
        for lines in (events[1:], events[:-1], events[:3] + events[4:],
                      events[:-1] + [self.crack.replace("p1a", "p2a")],
                      events[:2] + ["|turn|7"] + events[2:],
                      events[:2] + ["|switch|p1a: Abomasnow|Abomasnow|384/384"] + events[2:]):
            self.battle.msg_list = lines
            self.assertFalse(temporary_face(self.battle, self.restore.split("|")))
        self.battle.msg_list = events
        self.row["active"] = False
        self.assertFalse(temporary_face(self.battle, self.restore.split("|")))
        self.row["active"] = True
        del self.battle.user.active.ice_face_stats
        with self.assertRaisesRegex(ValueError, "prior Ice Face"):
            form_change(self.battle, self.restore.split("|"))

    def test_opponent_form_never_reads_the_user_request(self):
        actor = self.battle.opponent.active = Pokemon("eiscuenoice", 100)
        self.battle.request_json = None
        form_change(self.battle, self.restore.replace("p1a", "p2a").split("|"))
        self.assertEqual(actor.name, "eiscue")
        self.assertEqual(self.battle.user.active.name, "eiscuenoice")


if __name__ == "__main__":
    unittest.main()

import unittest

from fp.battle import protocol
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from fp.modes.standard_battle import StandardBattleMode
from foul_play_v6 import move, upstream_move


class PersistentTests(unittest.TestCase):
    def test_attempt_spends_pp_but_only_end_clears_effect(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        for name, action in [("Klefki", "Magnet Rise"), ("Tropius", "Substitute")]:
            for actor in ("p1", "p2"):
                for handle in (upstream_move, move):
                    battle = Battle("test")
                    battle.generation = "gen9"
                    battle.mode = StandardBattleMode()
                    battle.user.name = "p1"
                    battle.opponent.name = "p2"
                    battle.user.active = Pokemon("gastrodon", 100)
                    battle.opponent.active = Pokemon("gastrodon", 100)
                    side = battle.user if actor == "p1" else battle.opponent
                    mon = side.active = Pokemon(name.lower(), 100)
                    effect = action.lower().replace(" ", "")
                    mon.add_move(effect)
                    pp = mon.get_move(effect).current_pp
                    mon.volatile_statuses.append(effect)
                    handle(battle, ["", "move", f"{actor}a: {name}", action, "", "[still]"])
                    self.assertEqual(mon.get_move(effect).current_pp, pp - 1)
                    self.assertEqual(effect in mon.volatile_statuses, handle is move)
                    if handle is move:
                        protocol.end_volatile_status(battle, ["", "-end", f"{actor}a: {name}", action])
                        self.assertNotIn(effect, mon.volatile_statuses)

import unittest

from fp.battle.protocol import cant, heal_or_damage, illusion_end
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_v2 import normalize_events


class FailedActionTests(unittest.TestCase):
    def test_throat_chop_is_a_reason_not_a_revealed_move(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("test")
        battle.generation = "gen9"
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        battle.opponent.active = Pokemon("sylveon", 100)
        line = "|cant|p2a: Sylveon|move: Throat Chop"
        cant(battle, normalize_events(battle, [line])[0].split("|"))
        self.assertIsNone(battle.opponent.active.get_move("throatchop"))

    def test_other_events_remain_intact(self) -> None:
        lines = ["|cant|p2a: Sylveon|move: Taunt|Wish", "|move|p1a: X|Throat Chop"]
        self.assertEqual(normalize_events(None, lines), lines)

    def test_revealed_reserve_can_be_revived(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("test")
        battle.generation = "gen9"
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        side = battle.opponent
        side.active = Pokemon("oinkolognef", 100)
        zor = Pokemon("zoroarkhisui", 100)
        side.reserve = [zor]
        reveal = "|replace|p2a: Zoroark|Zoroark-Hisui, M"
        end = "|-end|p2a: Zoroark|Illusion"
        self.assertEqual(normalize_events(battle, [reveal, end]), [reveal])
        self.assertEqual(normalize_events(battle, [end]), [end])
        illusion_end(battle, reveal.split("|"))
        self.assertIs(side.active, zor)
        zor.hp = 0
        side.active = Pokemon("pawmot", 100)
        side.reserve.append(zor)
        heal_or_damage(battle, "|-heal|p2: Zoroark|50/100|[from] move: Revival Blessing".split("|"))
        self.assertEqual(zor.hp, zor.max_hp * 0.5)

import unittest

from fp.battle import protocol
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from fp.modes.standard_battle import StandardBattleMode
from foul_play_v5 import normalize_events, normalize_v2


class DancerTests(unittest.TestCase):
    activation = "|-activate|p2a: Gardevoir|ability: Dancer"
    copied = "|move|p2a: Gardevoir|Revelation Dance||[still]"

    def test_trace_copy_does_not_extend_the_request_moveset(self) -> None:
        FoulPlayConfig.pokemon_format = "gen9ou"
        for normalize, expected in [(normalize_v2, 5), (normalize_events, 4)]:
            battle = Battle("test")
            battle.generation = "gen9"
            battle.mode = StandardBattleMode()
            battle.user.name = "p2"
            battle.opponent.name = "p1"
            battle.opponent.active = Pokemon("oricorio", 100)
            mon = battle.user.active = Pokemon("gardevoir", 100)
            mon.ability = "dancer"
            for move in ("healingwish", "mysticalfire", "moonblast", "psyshock"):
                mon.add_move(move)
            lines = normalize(battle, [self.activation, self.copied])
            protocol.move(battle, lines[1].split("|"))
            self.assertEqual(len(mon.moves), expected)
            self.assertEqual(mon.get_move("revelationdance") is None, expected == 4)

    def test_no_inference_from_still_alone_or_another_actor(self) -> None:
        for lines in ([self.copied], [self.activation, self.copied.replace("p2a", "p1a")],
                      [self.activation, "|turn|7", self.copied],
                      [self.activation, self.copied.replace("[still]", "[from] ability: Dancer")]):
            self.assertEqual(normalize_events(None, lines), lines)

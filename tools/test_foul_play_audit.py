import io
import json
import unittest
from contextlib import redirect_stdout
from pathlib import Path

import poke_engine
from fp import constants
from fp.battle.state import Battle, Pokemon
from fp.config import FoulPlayConfig
from foul_play_audit import Audit, avalanche_rolls, preceding_hit, replay, selected
from foul_play_v7 import boosted_press


class ChannelTests(unittest.TestCase):
    def test_only_direct_damage_from_the_avalanche_target_counts(self):
        attack = "|move|p1a: Mew|Thunderbolt|p2a: Avalugg"
        reply = "|move|p2a: Avalugg|Avalanche|p1a: Mew"
        damage = "|-damage|p2a: Avalugg|30/100"
        self.assertEqual(preceding_hit([attack, damage, "|-damage|p1a: Mew|90/100|[from] item: Life Orb",
                                        reply], "p2"), "thunderbolt")
        for events in (
            ["|-miss|p1a: Mew|p2a: Avalugg"],
            ["|-immune|p2a: Avalugg"],
            ["|-activate|p2a: Avalugg|Substitute|[damage]"],
            [damage + "|[from] psn"],
            [damage, "|turn|2"],
            [damage, "|switch|p1a: Mew|Mew|100/100"],
        ):
            with self.subTest(events=events):
                self.assertIsNone(preceding_hit([attack, *events, reply], "p2"))
        self.assertIsNone(preceding_hit([attack, damage, reply], "p1"))

    def test_hit_conditioned_rolls_in_both_directions(self):
        helper = Path("target/search/release/examples/avalanche")
        if not helper.is_file():
            self.skipTest("build the search probe avalanche example for the cross-language check")
        for actor in ("user", "opponent"):
            moves = ("avalanche", "hornleech") if actor == "user" else ("thunderbolt", "avalanche")
            a, b = [poke_engine.Side(pokemon=[poke_engine.Pokemon(
                id="mew", types=("psychic", "typeless"), hp=300, maxhp=300,
                moves=[poke_engine.Move(id=move)],
            )]) for move in moves]
            state = poke_engine.State(side_one=a, side_two=b)
            hit = moves[1] if actor == "user" else moves[0]
            self.assertEqual(avalanche_rolls(helper, state, actor, hit), [54, 81])

    def test_pinned_avalanche_rolls_omit_the_preceding_hit(self):
        def side(move):
            return poke_engine.Side(pokemon=[poke_engine.Pokemon(
                id="mew", types=("psychic", "typeless"), hp=300, maxhp=300,
                moves=[poke_engine.Move(id=move)],
            )])

        for move, expected in (("splash", 25), ("thunderbolt", 49), ("hornleech", 49)):
            state = poke_engine.State(side_one=side(move), side_two=side("avalanche"))
            _, rolls = poke_engine.calculate_damage(state, move, "avalanche", True)
            self.assertEqual(rolls, [28, 42])
            branches = poke_engine.generate_instructions(state, move, "avalanche")
            branch = max(branches, key=lambda b: b.percentage)
            after = state.apply_instructions(branch)
            self.assertEqual(300 - after.side_one.pokemon[0].hp, expected)

    def test_critical_press_probe_is_directional_and_does_not_change_inputs(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.user.active = Pokemon("registeel", 100)
        battle.opponent.active = Pokemon("bronzong", 100)
        defense = constants.DEFENSE
        for kind, side in (("damage_received", "user"), ("damage_dealt", "opponent")):
            actor = getattr(battle, side).active
            actor.boosts[defense] = 1
            actor.stats[defense] = 301
            result = boosted_press(battle, kind)
            projected = getattr(result, side).active
            self.assertEqual((projected.stats[defense], projected.boosts[defense]), (451, 0))
            self.assertEqual((actor.stats[defense], actor.boosts[defense]), (301, 1))
            actor.boosts[defense] = -1
            self.assertIs(boosted_press(battle, kind), battle)
        battle.user.active.boosts[defense] = 2
        battle.opponent.active.ability = "unaware"
        self.assertIs(boosted_press(battle, "damage_received"), battle)
        battle.user.active.ability = "moldbreaker"
        self.assertEqual(boosted_press(battle, "damage_received").user.active.stats[defense], 602)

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

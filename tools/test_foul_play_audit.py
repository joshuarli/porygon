import io
import json
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import poke_engine
from fp import constants
from fp.battle.state import Battle, DamageDealt, Pokemon
from fp.config import FoulPlayConfig
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from foul_play_audit import (
    Audit, avalanche_rolls, comatose_boots, controlled_input, replay,
    revealed_opponent, selected, shields_down,
)
from foul_play_v7 import boosted_press
from foul_play_v8 import library_path, maxima, native, preceding_hit, slow_start_speed


class ChannelTests(unittest.TestCase):
    def test_tera_entry_follows_the_opposing_slot_only_until_its_next_switch(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.generation = "gen9"
        battle.user.name = "p1"
        battle.opponent.name = "p2"
        battle.opponent.active = Pokemon("azelf", 100)
        audit = Audit(control="entry")
        with patch("foul_play_audit.upstream_switch") as switch:
            audit.switch(battle, "|switch|p2a: Azelf|Azelf, tera:Normal|100/100".split("|"))
            self.assertIs(audit.restore_entry(battle), battle)
            audit.switch(battle, "|switch|p1a: Hitmonchan|Hitmonchan, M|304/304".split("|"))
            battle.opponent.active = target = Pokemon("zoroarkhisui", 100)
            trial = audit.restore_entry(battle)
            self.assertTrue(trial.opponent.active.terastallized)
            self.assertEqual(trial.opponent.active.tera_type, "normal")
            self.assertFalse(target.terastallized)
            target.terastallized = True
            target.tera_type = "ground"
            self.assertIs(audit.restore_entry(battle), battle)
            target.terastallized = False
            audit.switch(battle, "|drag|p2a: tera:Ghost|Azelf|100/100".split("|"), "drag")
            self.assertIs(audit.restore_entry(battle), battle)
            self.assertEqual(switch.call_count, 3)
            audit.switch(battle, "|switch|p2a: Azelf|Azelf, tera:Dark, tera:Normal|90/100".split("|"))
            self.assertIs(audit.restore_entry(battle), battle)

    def test_category_control_distinguishes_attacking_and_defending_stages(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.generation = "gen9"
        battle.user.active = actor = Pokemon("gastrodon", 100)
        battle.opponent.active = target = Pokemon("dondozo", 100)
        target.ability = "unaware"
        actor.boosts[constants.ATTACK] = 1
        actor.boosts[constants.SPECIAL_ATTACK] = 2
        target.boosts[constants.DEFENSE] = 2
        hit = DamageDealt(actor.name, target.name, "clearsmog", 0.2, True)

        def change(move):
            return controlled_input(battle, True, hit._replace(move=move), "stages")

        special = change("clearsmog").user.active
        self.assertEqual(special.boosts[constants.SPECIAL_ATTACK], 0)
        self.assertEqual(special.boosts[constants.ATTACK], 1)
        physical = change("rockblast").user.active
        self.assertEqual(physical.boosts[constants.SPECIAL_ATTACK], 2)
        self.assertEqual(physical.boosts[constants.ATTACK], 0)
        for move in ("bodypress", "powertrip", "storedpower", "foulplay", "terablast", "splash"):
            self.assertIs(change(move), battle)
        self.assertIs(controlled_input(battle, True, hit, "combined"), battle)
        self.assertIs(controlled_input(battle, True, hit._replace(crit=False), "stages"), battle)
        both = change("sacredsword")
        self.assertEqual(both.user.active.boosts[constants.ATTACK], 0)
        self.assertEqual(both.opponent.active.boosts[constants.DEFENSE], 0)
        actor.ability = "moldbreaker"
        self.assertIs(change("clearsmog"), battle)
        self.assertEqual(change("sacredsword").opponent.active.boosts[constants.DEFENSE], 0)
        self.assertEqual(actor.boosts[constants.SPECIAL_ATTACK], 2)
        self.assertEqual(target.boosts[constants.DEFENSE], 2)

    def test_scrappy_uses_ghost_immunity_bypass_only_on_the_roll_copy(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.generation = "gen9"
        battle.user.active = actor = Pokemon("flamigo", 100)
        battle.opponent.active = target = Pokemon("stantler", 100)
        actor.ability = "scrappy"
        target.ability = "intimidate"
        target.terastallized = True
        target.tera_type = "ghost"
        actor.add_move("closecombat")
        target.add_move("splash")
        hit = DamageDealt(actor.name, target.name, "closecombat", 0.71, False)
        trial = controlled_input(battle, True, hit, "scrappy")
        for sample, immune in ((trial, False), (battle, True)):
            state = battle_to_poke_engine_state(sample)
            damage = poke_engine.calculate_damage(state, "closecombat", "splash", True)[0]
            self.assertEqual(damage[0] == 0, immune)
        self.assertTrue(target.terastallized)
        self.assertIs(controlled_input(battle, True, hit._replace(move="bravebird"), "scrappy"), battle)
        actor.ability = "tangledfeet"
        self.assertIs(controlled_input(battle, True, hit, "scrappy"), battle)

    def test_critical_unaware_isolates_the_attack_stage_in_both_seats(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.generation = "gen9"
        battle.user.active = actor = Pokemon("porygonz", 100)
        battle.opponent.active = target = Pokemon("dondozo", 100)
        actor.ability = "download"
        actor.stats[constants.SPECIAL_ATTACK] = 369
        actor.boosts[constants.SPECIAL_ATTACK] = 1
        target.ability = "unaware"
        target.stats[constants.SPECIAL_DEFENSE] = 166
        actor.add_move("shadowball")
        target.add_move("splash")
        audit = Audit()
        hit = DamageDealt(actor.name, target.name, "shadowball", 0.4, True)
        trial = controlled_input(battle, True, hit, "unaware")
        self.assertEqual(controlled_input(battle, True, hit, "combined").user.active.boosts,
                         trial.user.active.boosts)
        for sample, critical in ((battle, 337), (trial, 226), (battle, 337)):
            state = battle_to_poke_engine_state(sample)
            before = state.to_string()
            self.assertEqual(audit.rolls(state, "shadowball", "splash", True)[0], [151, critical])
            self.assertEqual(state.to_string(), before)
        original, adjusted = audit.inputs.values()
        self.assertEqual(original["user"]["stats"][2], 369)
        self.assertEqual(original["user"]["stages"], [0, 0, 1, 0, 0])
        self.assertEqual(adjusted["user"]["stages"], [0] * 5)
        self.assertEqual(original["opponent"], adjusted["opponent"])
        self.assertEqual(adjusted["maxima"][0], [151, 226])
        self.assertIs(controlled_input(battle, False, hit, "unaware"), battle)
        self.assertIs(controlled_input(battle, True, hit._replace(crit=False), "unaware"), battle)
        battle.user, battle.opponent = battle.opponent, battle.user
        actor.boosts[constants.ATTACK] = 2
        physical = hit._replace(move="bravebird")
        changed = controlled_input(battle, False, physical, "unaware")
        self.assertEqual(changed.opponent.active.boosts[constants.ATTACK], 0)
        self.assertEqual(changed.opponent.active.boosts[constants.SPECIAL_ATTACK], 1)
        self.assertEqual(actor.boosts[constants.ATTACK], 2)
        actor.ability = "moldbreaker"
        self.assertIs(controlled_input(battle, False, physical, "unaware"), battle)

    def test_tablets_control_keeps_the_stage_and_only_changes_the_roll_copy(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.generation = "gen9"
        battle.user.active = actor = Pokemon("excadrill", 100)
        battle.opponent.active = target = Pokemon("wochien", 100)
        actor.ability = "moldbreaker"
        actor.stats[constants.ATTACK] = 405
        actor.boosts[constants.ATTACK] = 2
        target.ability = "tabletsofruin"
        target.stats[constants.DEFENSE] = 294
        actor.add_move("ironhead")
        target.add_move("splash")
        hit = DamageDealt(actor.name, target.name, "ironhead", 0.5, False)
        trial = controlled_input(battle, True, hit, "tablets")
        self.assertEqual(controlled_input(battle, True, hit, "combined").user.active.ability,
                         trial.user.active.ability)
        for sample, maximum in ((trial, 210), (battle, 280)):
            state = battle_to_poke_engine_state(sample)
            self.assertEqual(state.side_one.attack_boost, 2)
            self.assertEqual(poke_engine.calculate_damage(state, "ironhead", "splash", True)[0][0], maximum)
        target.ability = "unaware"
        self.assertIs(controlled_input(battle, True, hit, "tablets"), battle)

    def test_comatose_only_blocks_boots_from_toxic_spikes_on_immediate_reveal(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        reveal = "|-ability|p2a: Komala|Comatose"

        def infer(lines, rock=False):
            battle = Battle("audit")
            battle.generation = "gen9"
            foe = battle.opponent
            foe.name = "p2"
            foe.active = Pokemon("komala", 100)
            foe.side_conditions[constants.TOXIC_SPIKES] = 2
            if rock:
                foe.side_conditions[constants.STEALTH_ROCK] = 1
            comatose_boots(battle, lines)
            self.assertEqual(foe.side_conditions[constants.TOXIC_SPIKES], 2)
            return foe.active.item

        self.assertEqual(infer([reveal]), constants.UNKNOWN_ITEM)
        self.assertEqual(infer([reveal], rock=True), constants.HEAVY_DUTY_BOOTS)
        for events in ([], [reveal.replace("p2", "p1")], [reveal.replace("Comatose", "Immunity")],
                       ["|switch|p2a: Komala|Komala|100/100", reveal]):
            self.assertEqual(infer(events), constants.HEAVY_DUTY_BOOTS)

    def test_illusion_requires_the_same_active_slot_and_an_explicit_end(self):
        hit = "|-damage|p1a: Farigiraf|0 fnt"
        end = "|-end|p1a: Zoroark|Illusion"
        reveal = ["|replace|p1a: Zoroark|Zoroark, M", end]
        self.assertEqual(revealed_opponent("p1", [hit, reveal[0]], [hit, *reveal]), "zoroark")
        hisui = ["|replace|p1a: Zoroark|Zoroark-Hisui, M", end]
        self.assertEqual(revealed_opponent("p1", [hit, hisui[0]], [hit, *hisui]), "zoroarkhisui")
        self.assertIsNone(revealed_opponent("p2", [hit, reveal[0]], reveal))
        for boundary in ("|turn|4", "|upkeep", "|switch|p1a: Azelf|Azelf|100/100",
                         "|drag|p1a: Azelf|Azelf|84/100", "|faint|p1a: Farigiraf"):
            self.assertIsNone(revealed_opponent("p1", [hit, boundary, reveal[0]], [hit, boundary, *reveal]))
        self.assertIsNone(revealed_opponent("p1", [hit, reveal[0]], [hit, reveal[0]]))
        self.assertIsNone(revealed_opponent("p1", [hit, reveal[0]], [reveal[0], end.replace("p1a", "p2a")]))
        other = "|replace|p1a: Zoroark|Azelf"
        self.assertIsNone(revealed_opponent("p1", [other], [other, end]))
        self.assertIsNone(revealed_opponent("p1", [hit, reveal[0]], [*reveal, hit, reveal[0]]))

    def test_only_guard_the_disguised_active_on_the_delivered_hit(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.user.name = "p2"
        battle.opponent.name = "p1"
        battle.user.active = Pokemon("greninja", 100)
        battle.opponent.active = Pokemon("farigiraf", 100)
        move = ["", "move", "p2a: Greninja", "Dark Pulse", "p1a: Farigiraf"]
        hit = "|-damage|p1a: Farigiraf|0 fnt"
        reveal = "|replace|p1a: Zoroark|Zoroark, M"
        end = "|-end|p1a: Zoroark|Illusion"
        audit = Audit(control="illusion")
        audit.original = lambda b, copy, rows, *args, **kwargs: rows.clear()
        audit.context = {"events": ["|".join(move), hit, reveal, end]}
        damage = audit.observe(battle, move, [hit, reveal])
        self.assertIsNotNone(damage)
        for full in (True, False):
            rows = [1, 2]
            audit.check(battle, None, rows, "damage_received", damage, True, False, allow_emptying=full)
            self.assertEqual(rows, [1, 2])
        battle.opponent.active = Pokemon("zoroark", 100)
        audit.check(battle, None, rows, "damage_received", damage, True, False)
        self.assertEqual(rows, [])
        battle.opponent.active = Pokemon("farigiraf", 100)
        audit.context["events"] = ["|".join(move), hit]
        damage = audit.observe(battle, move, [hit])
        rows = [1, 2]
        audit.check(battle, None, rows, "damage_received", damage, True, False)
        self.assertEqual(rows, [])

    def test_slow_start_requires_own_active_volatile(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        for side in (battle.user, battle.opponent):
            side.active = Pokemon("regigigas", 100)
            side.active.ability = "slowstart"
            side.active.stats[constants.SPEED] = 236
            side.active.volatile_statuses.append("slowstart")
            self.assertEqual(battle.get_effective_speed(side), 236)
        self.assertEqual(slow_start_speed(battle, battle.user), 118)
        self.assertEqual(slow_start_speed(battle, battle.opponent), 236)
        battle.user.active.volatile_statuses.clear()
        self.assertEqual(slow_start_speed(battle, battle.user), 236)

    def test_shields_down_preserves_hp_before_the_first_hit(self):
        FoulPlayConfig.pokemon_format = "gen9ou"
        battle = Battle("audit")
        battle.user.name = "p1"
        actor = Pokemon("miniorgreen", 100)
        actor.set_spread("lonely", "4,252,0,0,0,252")
        battle.user.active = actor
        battle.request_json = {"side": {"pokemon": [{
            "details": "Minior-Green", "condition": "0 fnt",
            "stats": {"atk": 328, "def": 140, "spa": 236, "spd": 156, "spe": 339},
        }]}}
        event = "|-formechange|p1a: Minior|Minior-Meteor||[from] ability: Shields Down".split("|")
        shields_down(battle, event)
        self.assertEqual((actor.hp, actor.name), (262, "miniormeteor"))
        self.assertEqual(actor.stats[constants.DEFENSE], 140)
        registered = Pokemon("miniormeteor", 100)
        registered.set_spread("lonely", "4,252,0,0,0,252")
        self.assertEqual(registered.stats[constants.DEFENSE], 212)
        shields_down(battle, event[:5])
        self.assertEqual(actor.hp, 0)

    def test_beat_up_has_no_per_ally_power_and_gets_dark_tera_floor(self):
        def rolls(move, tera, members):
            active = poke_engine.Pokemon(id="mew", types=("psychic", "typeless"),
                                         terastallized=tera, tera_type="dark",
                                         moves=[poke_engine.Move(id=move)])
            target = poke_engine.Pokemon(id="mew", types=("psychic", "typeless"),
                                         moves=[poke_engine.Move(id="splash")])
            state = poke_engine.State(side_one=poke_engine.Side(pokemon=[active]*members),
                                      side_two=poke_engine.Side(pokemon=[target]))
            return poke_engine.calculate_damage(state, move, "splash", True)[0]

        for members in (1, 2, 6):
            self.assertEqual(rolls("beatup", False, members), [0, 0])
            self.assertEqual(rolls("beatup", True, members), [84, 126])
            self.assertEqual(rolls("beatup", True, members), rolls("bite", True, members))

    def test_icicle_spear_multiscale_rounding_rejects_registered_dragonite(self):
        user = poke_engine.Side(pokemon=[poke_engine.Pokemon(
            id="cloyster", level=100, types=("water", "ice"), attack=289, ability="skilllink",
            moves=[poke_engine.Move(id="iciclespear")],
        )])

        def maximum(hp):
            foe = poke_engine.Side(pokemon=[poke_engine.Pokemon(
                id="dragonite", level=100, types=("dragon", "flying"), defense=227,
                hp=hp, maxhp=386, ability="multiscale", moves=[poke_engine.Move(id="outrage")],
            )])
            state = poke_engine.State(side_one=user, side_two=foe)
            return poke_engine.calculate_damage(state, "iciclespear", "outrage", True)[0][0]

        self.assertEqual((maximum(386), maximum(385)), (90, 168))
        observed = 0.17 * 386
        self.assertLess(observed, maximum(386) * 0.85 * 0.975 - 5)
        self.assertGreaterEqual(observed, (maximum(385) // 2) * 0.85 * 0.975 - 5)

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

    def test_in_process_avalanche_boundary(self):
        if not library_path().is_file():
            self.skipTest("build the search probe hit_rolls example")
        library = native()
        self.assertEqual(library.porygon_avalanche(0, b"tackle", b""), -1)
        self.assertEqual(library.porygon_avalanche(1, None, None), -1)
        self.assertEqual(library.porygon_avalanche(2, b"\xff", b""), -1)
        for user, hit in [(True, "hornleech"), (False, "thunderbolt")]:
            moves = ("avalanche", hit) if user else (hit, "avalanche")
            a, b = [poke_engine.Side(pokemon=[poke_engine.Pokemon(
                id="mew", types=("psychic", "typeless"), hp=300, maxhp=300,
                moves=[poke_engine.Move(id=move)],
            )]) for move in moves]
            state = poke_engine.State(side_one=a, side_two=b)
            before = state.to_string()
            self.assertEqual(maxima(state, user=user, hit=hit), [54, 81])
            self.assertEqual(state.to_string(), before)
            with self.assertRaises(ValueError):
                maxima(state, user=user, hit=hit+"\x00")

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

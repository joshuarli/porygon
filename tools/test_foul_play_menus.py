import unittest
from foul_play_menus import offered


def party() -> list[dict]:
    return [{"active": i == 0, "condition": "10/10" if i < 3 else "0 fnt"} for i in range(6)]


class MenuTests(unittest.TestCase):
    def test_uncertain_trapping_keeps_visible_switches_and_filters_disabled_moves(self):
        active = {"moves": [{"id": "growl", "pp": 10}, {"id": "bite", "pp": 0},
                            {"id": "rest", "disabled": True}],
                  "canTerastallize": "Steel", "maybeTrapped": True}
        request = {"active": [active], "side": {"pokemon": party()}}
        moves = {"move 1", "move 1 terastallize"}
        self.assertEqual(offered(request), moves | {"switch 2", "switch 3"})
        active["trapped"] = True
        self.assertEqual(offered(request), moves)

    def test_recharge_and_locked_moves_keep_the_single_offered_index(self):
        for name in ("recharge", "outrage", "struggle"):
            request = {"active": [{"trapped": True, "moves": [{"id": name}]}],
                       "side": {"pokemon": party()}}
            self.assertEqual(offered(request), {"move 1"})

    def test_reviving_changes_the_switch_targets_to_fainted_slots(self):
        team = party()
        request = {"forceSwitch": [True], "side": {"pokemon": team}}
        self.assertEqual(offered(request), {"switch 2", "switch 3"})
        team[0]["reviving"] = True
        self.assertEqual(offered(request), {"switch 4", "switch 5", "switch 6"})

    def test_preview_retains_the_adapter_reserve_order(self):
        team = party()
        for member in team:
            member["condition"] = "10/10"
        request = {"teamPreview": True, "side": {"pokemon": team}}
        self.assertEqual(len(offered(request)), 6)
        self.assertIn("team 412356", offered(request))
        self.assertNotIn("team 465321", offered(request))


if __name__ == "__main__":
    unittest.main()

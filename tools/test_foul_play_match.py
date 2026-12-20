import unittest

from foul_play_match import revival_target


class RevivalTests(unittest.TestCase):
    def test_only_fainted_slots_when_reviving(self) -> None:
        lead = {"active": True, "condition": "50/100", "reviving": True}
        bench = {"active": False, "condition": "50/100"}
        fainted = {"active": False, "condition": "0 fnt"}
        request = {"forceSwitch": [True], "side": {"pokemon": [lead, bench, fainted, fainted]}}
        self.assertEqual(revival_target(request), "switch 3")
        lead["reviving"] = False
        self.assertIsNone(revival_target(request))
        lead["reviving"] = True
        request["forceSwitch"] = [False]
        self.assertIsNone(revival_target(request))

    def test_reject_empty_target_list(self) -> None:
        lead = {"active": True, "condition": "10/100", "reviving": True}
        with self.assertRaises(ValueError):
            revival_target({"forceSwitch": [True], "side": {"pokemon": [lead]}})


if __name__ == "__main__":
    unittest.main()

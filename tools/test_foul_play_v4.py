import unittest
from types import SimpleNamespace

from foul_play_v4 import constrain


class PermissionTests(unittest.TestCase):
    def test_locked_outrage_and_struggle_preserve_only_offered_options(self) -> None:
        for move in ("outrage", "struggle"):
            request = {"active": [{"moves": [{"id": move}]}]}
            plain = SimpleNamespace(move_choice=move, visits=11)
            tera = SimpleNamespace(move_choice=move + "-tera", visits=20)
            options = [plain, tera]
            if move == "struggle":
                options.append(SimpleNamespace(move_choice="switch gallade", visits=7))
            result = SimpleNamespace(side_one=options, total_visits=sum(x.visits for x in options))
            filtered = constrain(result, request)
            self.assertEqual(filtered.side_one, [plain, *options[2:]])
            self.assertEqual(filtered.total_visits, result.total_visits - 20)
            request["active"][0]["canTerastallize"] = "Dark"
            self.assertIs(constrain(result, request), result)

    def test_no_legal_visits_fails_closed(self) -> None:
        only = SimpleNamespace(move_choice="outrage-tera", visits=3)
        with self.assertRaises(ValueError):
            constrain(SimpleNamespace(side_one=[only]), {"active": [{"trapped": True}]})

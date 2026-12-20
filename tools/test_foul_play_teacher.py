import io
import json
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import foul_play_teacher as teacher


class TeacherTest(unittest.TestCase):
    def test_replay_uses_recorded_action_after_search(self):
        request = {"teamPreview": True, "side": {"id": "p1"}, "rqid": 1}
        stream = io.StringIO('game\t7\tP1\n|request|' + json.dumps(request) + '\nchoice\tteam 213456\n')
        output = io.StringIO()
        battle = object()
        with patch.object(teacher, 'preview', return_value=battle), \
             patch.object(teacher, 'normalize_events', side_effect=lambda b, lines: lines), \
             patch.object(teacher.protocol, 'update_battle', return_value=True), \
             patch.object(teacher, 'targets', return_value=[{'action': 'team 123456', 'probability': 1, 'value': 0.5}]) as search, \
             patch.object(teacher, 'selected') as selected:
            self.assertEqual(teacher.replay(stream, {}, 1, output), 1)
        search.assert_called_once_with(battle, True, v4=False)
        selected.assert_called_once_with(battle, request, 'team 213456')
        self.assertEqual(json.loads(output.getvalue())['actual'], 'team 213456')

    def test_search_mixes_by_sample_mass_before_combining_values(self):
        def option(name, visits, total):
            return SimpleNamespace(move_choice=name, visits=visits, total_score=total)
        def result(visits, a, b):
            return SimpleNamespace(total_visits=visits, side_one=[a, b])
        samples = [(object(), 0.75), (object(), 0.25)]
        results = [result(10, option("move 1", 8, 4), option("switch 2", 2, 1)),
                   result(100, option("move 1", 20, 15), option("switch 2", 80, 20))]
        mode = SimpleNamespace(search_params=lambda _: (2, 1), prepare_battles=lambda *_: samples)
        sample = SimpleNamespace(user=SimpleNamespace(update_from_request_json=lambda _: None),
                                 mode=mode, request_json={})
        with patch.object(teacher, "battle_to_poke_engine_state"), \
             patch.object(teacher, "get_result_from_mcts", side_effect=results), \
             patch.object(teacher, "map_action", side_effect=lambda _, name: name):
            a, b = teacher.targets(sample, False)
        self.assertAlmostEqual(a["probability"], 0.65)
        self.assertAlmostEqual(b["probability"], 0.35)
        self.assertAlmostEqual(a["value"], 0.3375 / 0.65)
        self.assertAlmostEqual(b["value"], 0.125 / 0.35)

    def test_rejects_wrong_perspective(self):
        stream = io.StringIO('game\t7\tP1\n|request|{"side":{"id":"p2"}}\n')
        with self.assertRaisesRegex(ValueError, 'perspective'):
            teacher.replay(stream, {}, 1, io.StringIO())


if __name__ == '__main__':
    unittest.main()

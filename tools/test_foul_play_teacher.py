import io
import json
import unittest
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
        search.assert_called_once_with(battle, True)
        selected.assert_called_once_with(battle, request, 'team 213456')
        self.assertEqual(json.loads(output.getvalue())['actual'], 'team 213456')

    def test_rejects_wrong_perspective(self):
        stream = io.StringIO('game\t7\tP1\n|request|{"side":{"id":"p2"}}\n')
        with self.assertRaisesRegex(ValueError, 'perspective'):
            teacher.replay(stream, {}, 1, io.StringIO())


if __name__ == '__main__':
    unittest.main()

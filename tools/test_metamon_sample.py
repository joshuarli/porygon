import unittest

from metamon_sample import audit, candidate_actions, parse_records


class SampleAuditTest(unittest.TestCase):
    def test_candidate_mask_separates_missing_from_unavailable_actions(self):
        state = {"forced_switch": False, "can_tera": True,
                 "player_active_pokemon": {"moves": [{}, {}]}, "available_switches": [{}]}
        self.assertEqual(candidate_actions(state), {0, 1, 4, 9, 10})
        forced = dict(state, forced_switch=True)
        self.assertEqual(candidate_actions(forced), {4})
        spent = dict(state, can_tera=False)
        self.assertEqual(candidate_actions(spent), {0, 1, 4})
        result = audit([{"states": [state, forced, spent, state], "actions": [10, 0, 9, -1]}])
        self.assertEqual((result["candidate_checks"], result["outside_candidates"]), (3, 2))
        with self.assertRaises(ValueError):
            candidate_actions(dict(state, available_switches=[{}]*6))

    def test_concatenated_records_and_label_counts(self):
        records = parse_records('{"states":[{"forced_switch":true,"battle_won":false,"battle_lost":false}],"actions":[-1]}\n {"states":[],"actions":[]}')
        result = audit(records)
        self.assertEqual(result['records'], 2)
        self.assertEqual(result['labels'], {'-1': 1})
        self.assertEqual(result['forced_switch'], 1)
        self.assertEqual(result['minus_one_nonterminal'], 1)
        self.assertEqual(result['minus_one_forced'], 1)

    def test_rejects_unpaired_records(self):
        with self.assertRaises(ValueError):
            audit([{'states': [{}], 'actions': []}])

    def test_rejects_non_integer_labels(self):
        with self.assertRaises(ValueError):
            audit([{'states': [{}], 'actions': [True]}])


if __name__ == '__main__':
    unittest.main()

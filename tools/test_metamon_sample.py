import unittest

from metamon_sample import audit, parse_records


class SampleAuditTest(unittest.TestCase):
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

import argparse
from collections import Counter
import json
import sys


def parse_records(text):
    decoder = json.JSONDecoder()
    records = []
    offset = 0
    while True:
        while offset < len(text) and text[offset].isspace():
            offset += 1
        if offset == len(text):
            return records
        record, offset = decoder.raw_decode(text, offset)
        records.append(record)


def audit(records):
    labels = Counter()
    state_fields = Counter()
    forced = terminal = 0
    pairs = 0
    for record in records:
        states, actions = record['states'], record['actions']
        if len(states) != len(actions):
            raise ValueError('states and actions have different lengths')
        for state, action in zip(states, actions):
            if type(action) is not int:
                raise ValueError('action label is not an integer')
            labels[str(action)] += 1
            state_fields.update(state.keys())
            forced += state.get('forced_switch') is True
            terminal += state.get('battle_won') is True or state.get('battle_lost') is True
            pairs += 1
    return {'records': len(records), 'pairs': pairs, 'labels': dict(sorted(labels.items(), key=lambda item: int(item[0]))), 'forced_switch': forced, 'terminal': terminal, 'state_fields': dict(sorted(state_fields.items()))}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('sample', nargs='?', type=argparse.FileType('r'), default=sys.stdin)
    args = parser.parse_args()
    print(json.dumps(audit(parse_records(args.sample.read())), indent=2))


if __name__ == '__main__':
    main()

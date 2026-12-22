import argparse
from collections import Counter
import json
import sys
from typing import TextIO


def parse_records(text: str) -> list[dict]:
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


def candidate_actions(state: dict) -> set[int]:
    moves = state["player_active_pokemon"]["moves"]
    switches = state["available_switches"]
    if not isinstance(moves, list) or not isinstance(switches, list) or len(moves) > 4 or len(switches) > 5:
        raise ValueError("unsupported singles action slots")
    if type(state["forced_switch"]) is not bool or type(state["can_tera"]) is not bool:
        raise ValueError("invalid action flags")
    candidates = set(range(4, 4 + len(switches)))
    if not state["forced_switch"]:
        candidates.update(range(len(moves)))
        if state["can_tera"]:
            candidates.update(range(9, 9 + len(moves)))
    return candidates


def audit(records: list[dict]) -> dict:
    labels = Counter()
    state_fields = Counter()
    forced = terminal = unknown_live = unknown_forced = 0
    pairs = 0
    checked = outside = 0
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
            ended = state.get('battle_won') is True or state.get('battle_lost') is True
            terminal += ended
            unknown_live += action == -1 and not ended
            unknown_forced += action == -1 and state.get('forced_switch') is True
            if action != -1 and not ended:
                checked += 1
                outside += action not in candidate_actions(state)
            pairs += 1
    if not pairs:
        raise ValueError("no state/action pairs")
    return {"records": len(records), "pairs": pairs, "labels": dict(labels),
            "forced_switch": forced, "terminal": terminal,
            "minus_one_nonterminal": unknown_live, "minus_one_forced": unknown_forced,
            "candidate_checks": checked, "outside_candidates": outside,
            "state_fields": dict(sorted(state_fields.items()))}


def inspect(stream: TextIO) -> None:
    limit = 32 * 1024 * 1024
    text = stream.read(limit + 1)
    if len(text) > limit:
        raise ValueError("sample exceeds 32 Mi characters")
    print(json.dumps(audit(parse_records(text)), indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(description="Count labels and state fields in a bounded Metamon JSON sample.")
    parser.add_argument("sample", nargs="?", help="decompressed JSON file (default stdin)")
    args = parser.parse_args()
    if args.sample is None:
        inspect(sys.stdin)
    else:
        with open(args.sample, encoding="utf-8") as stream:
            inspect(stream)


if __name__ == '__main__':
    main()

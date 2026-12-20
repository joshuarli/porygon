"""Attribute Dancer copies in the offline player channel before v4 inference."""

from fp.battle import protocol
from fp.battle.state import Battle
import foul_play_match
import foul_play_v2
import foul_play_v4

normalize_v2 = foul_play_v2.normalize_events


def normalize_events(battle: Battle, lines: list[str]) -> list[str]:
    events = normalize_v2(battle, lines)
    for i in range(1, len(events)):
        match events[i - 1].split("|"):
            case ["", "-activate", actor, "ability: Dancer"]:
                fields = events[i].split("|")
                if (len(fields) == 6 and fields[1:3] == ["move", actor]
                        and fields[-1] == "[still]"):
                    events[i] += "|[from] ability: Dancer"
    return events


if __name__ == "__main__":
    foul_play_v2.normalize_events = normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    foul_play_v2.main()

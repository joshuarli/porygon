"""Audit the offline selector's root options against the player's request."""

from copy import deepcopy
from fp.battle.state import Battle
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from poke_engine import State, monte_carlo_tree_search

from foul_play_match import revival_target
from foul_play_v3 import format_action
from foul_play_v4 import constrain


def map_action(sample: Battle, action: str) -> str:
    mapped = format_action(sample, action)[0].removeprefix("/").removeprefix("choose ")
    fields = mapped.split()
    if fields[0] == "move" and not fields[1].isdigit():
        matches = [i for i, move in enumerate(sample.request_json["active"][0]["moves"], 1)
                   if move["id"] == fields[1]]
        if len(matches) != 1:
            raise ValueError(f"unmapped move {fields[1]}")
        fields[1] = str(matches[0])
    return " ".join(fields)


def prepare(battle: Battle, initial: bool) -> Battle:
    sample = deepcopy(battle)
    if initial:
        sample.team_preview = True
        sample.user.active = sample.user.reserve.pop(0)
        sample.opponent.active = sample.opponent.reserve.pop(0)
    else:
        sample.user.update_from_request_json(sample.request_json)
    return sample


def lead(index: int) -> str:
    return "team " + str(index) + "".join(str(i) for i in range(1, 7) if i != index)


def offered(request: dict) -> set[str]:
    party = request["side"]["pokemon"]
    if len(party) != 6:
        raise ValueError("expected a six-member team")
    if request.get("teamPreview"):
        return {lead(i) for i in range(1, 7)}
    if revival_target(request) is not None:
        return {f"switch {i}" for i, p in enumerate(party, 1) if p["condition"] == "0 fnt"}
    options = {f"switch {i}" for i, p in enumerate(party, 1)
               if not p["active"] and p["condition"] != "0 fnt"}
    if request.get("forceSwitch") == [True]:
        return options
    [active] = request["active"]
    if active.get("trapped"):
        options.clear()
    for i, move in enumerate(active["moves"], 1):
        if move.get("disabled") or move.get("pp") == 0:
            continue
        options.add(f"move {i}")
        if active.get("canTerastallize"):
            options.add(f"move {i} terastallize")
    return options


def inspect(battle: Battle, request: dict, chosen: str) -> dict:
    expected = offered(request)
    if chosen not in expected:
        raise ValueError(f"choice {chosen!r} outside the offered menu {expected!r}")
    if (revive := revival_target(request)) is not None:
        return {"phase": "revival", "available": len(expected), "chosen": revive, "samples": 0}
    initial = request.get("teamPreview", False)
    sample = prepare(battle, initial)
    count, _ = sample.mode.search_params(sample)
    extra: set[str] = set()
    missing: set[str] = set()
    raw_extra: set[str] = set()
    selected = False
    draws = 0
    for state, _ in sample.mode.prepare_battles(sample, count):
        restored = State.from_string(battle_to_poke_engine_state(state).to_string())
        result = monte_carlo_tree_search(restored, duration_ms=0, iterations=1, threads=1)
        actions = {}
        for option in result.side_one:
            text = option.move_choice
            if initial:
                if not text.startswith("switch "):
                    raise ValueError(f"bad preview action {text}")
                actions[text] = lead(next(p.index for p in battle.user.reserve if p.name == text[7:]))
            else:
                actions[text] = map_action(sample, text)
        raw_extra.update(set(actions.values()) - expected)
        constrained = {actions[x.move_choice] for x in constrain(result, request).side_one}
        extra.update(constrained - expected)
        missing.update(expected - constrained)
        selected |= chosen in constrained
        draws += 1
    if not draws:
        raise ValueError("missing root search")
    phase = "preview" if initial else "forced" if request.get("forceSwitch") else "move"
    result = {"phase": phase, "available": len(expected), "samples": draws, "raw_extra": sorted(raw_extra),
              "extra": sorted(extra), "missing": sorted(missing), "selected": selected}
    if phase == "move":
        [active] = request["active"]
        result.update(trapped=active.get("trapped", False), maybe=active.get("maybeTrapped", False),
                      tera=bool(active.get("canTerastallize")), single=len(active["moves"]) == 1)
    return result

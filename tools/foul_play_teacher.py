"""Relabel a bounded prefix of player-channel decisions with experimental search targets."""

import argparse
from copy import deepcopy
from importlib.metadata import version
import json
from pathlib import Path
import random
import subprocess
import sys
from unittest.mock import patch

from fp import __file__ as fp_file
from fp.battle import protocol
from fp.config import FoulPlayConfig
from foul_play_audit import selected
from foul_play_match import REVISION, load_prior, preview, revival_target
from foul_play_v2 import normalize_events
from foul_play_v3 import cure_by_identity, end_effect, format_action
from foul_play_v4 import constrain
from fp.search.main import get_result_from_mcts
from fp.search.poke_engine_helpers import battle_to_poke_engine_state


def map_action(sample, action):
    mapped = format_action(sample, action)[0].removeprefix("/").removeprefix("choose ")
    fields = mapped.split()
    if fields[0] == "move" and not fields[1].isdigit():
        matches = [i for i, move in enumerate(sample.request_json["active"][0]["moves"], 1)
                   if move["id"] == fields[1]]
        if len(matches) != 1:
            raise ValueError(f"unmapped move {fields[1]}")
        fields[1] = str(matches[0])
    return " ".join(fields)


def targets(battle, initial, *, v4=False):
    sample = deepcopy(battle)
    if initial:
        sample.team_preview = True
        sample.user.active = sample.user.reserve.pop(0)
        sample.opponent.active = sample.opponent.reserve.pop(0)
    else:
        sample.user.update_from_request_json(sample.request_json)
    count, ms = sample.mode.search_params(sample)
    actions = {}
    for index, (state, chance) in enumerate(sample.mode.prepare_battles(sample, count)):
        result = get_result_from_mcts(battle_to_poke_engine_state(state).to_string(), ms, index, 1)
        if v4:
            result = constrain(result, sample.request_json)
        if result.total_visits <= 0:
            raise ValueError("empty search")
        for option in result.side_one:
            if not option.visits:
                continue
            action = option.move_choice
            if initial:
                if not action.startswith("switch "):
                    raise ValueError("invalid preview action")
                lead = next(p.index for p in battle.user.reserve if p.name == action[7:])
                mapped = "team " + str(lead) + "".join(str(i) for i in range(1, 7) if i != lead)
            else:
                mapped = map_action(sample, action)
            weight = chance * option.visits / result.total_visits
            row = actions.setdefault(mapped, [0.0, 0.0])
            row[0] += weight
            row[1] += weight * option.total_score / option.visits
    total = sum(row[0] for row in actions.values())
    if total <= 0:
        raise ValueError("empty weighted policy")
    return [{"action": action, "probability": weight / total, "value": score / weight}
            for action, (weight, score) in sorted(actions.items())]


def replay(stream, pool, limit, output, *, v4=False):
    battle = None
    lines = []
    context = None
    emitted = 0
    for raw in stream:
        line = raw.rstrip("\n")
        if line.startswith("game\t"):
            _, seed, seat = line.split("\t")
            if lines or seat not in {"P1", "P2"}:
                raise ValueError("bad game boundary")
            context = {"seed": int(seed), "seat": seat}
            battle = None
            random.seed(1)
            continue
        lines.append(line)
        if not line.startswith("|request|"):
            continue
        request = json.loads(line.removeprefix("|request|"))
        if context is None or request["side"]["id"] != context["seat"].lower():
            raise ValueError("wrong perspective")
        initial = request.get("teamPreview", False)
        if initial:
            battle = preview(lines[:-1], request, pool)
            lines = [line]
        if battle is None:
            raise ValueError("missing preview")
        if not protocol.update_battle(battle, "\n".join(normalize_events(battle, lines))):
            raise ValueError("unexpected wait")
        lines.clear()
        choice = next(stream, "")
        if not choice.startswith("choice\t"):
            raise ValueError("missing selection")
        actual = choice.rstrip("\n").split("\t")[1]
        if revival_target(request) is None:
            policy = targets(battle, initial, v4=v4)
            print(json.dumps({**context, "request": request["rqid"], "actual": actual,
                              "policy": policy}, allow_nan=False), file=output)
            emitted += 1
        selected(battle, request, actual)
        if emitted == limit:
            return emitted
    if not emitted:
        raise ValueError("no search decisions")
    return emitted


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prior", type=Path, help="pinned arena prior directory")
    parser.add_argument("ms", type=int, help="1 to 1000 ms per search sample")
    parser.add_argument("limit", type=int, help="maximum decisions to relabel from channel stdin")
    parser.add_argument("--v4", action="store_true", help="exclude unoffered Tera options per sample")
    args = parser.parse_args()
    root = Path(fp_file).resolve().parent.parent
    revision = subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip()
    if revision != REVISION or version("poke-engine") != "0.0.48":
        raise ValueError("unexpected Foul Play or poke-engine revision")
    subprocess.run(["git", "-C", root, "diff", "--quiet", "HEAD", "--", "fp"], check=True)
    if not 1 <= args.ms <= 1000 or args.limit < 1:
        raise ValueError("invalid search budget or limit")
    FoulPlayConfig.pokemon_format = "gen9ou"
    FoulPlayConfig.parallelism = FoulPlayConfig.search_threads = 1
    FoulPlayConfig.search_time_ms = args.ms
    with patch.object(protocol, "curestatus", cure_by_identity), patch.object(protocol, "end_volatile_status", end_effect):
        replay(sys.stdin, load_prior(args.prior), args.limit, sys.stdout, v4=args.v4)


if __name__ == "__main__":
    main()

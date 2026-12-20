"""Replay verified v3 channels from stdin and emit reverse damage contradictions as JSON lines."""

import argparse
import json
import logging
from pathlib import Path
import sys
from unittest.mock import patch

from fp.battle import inference, protocol
from fp.battle.state import LastUsedMove
from fp.config import FoulPlayConfig
from foul_play_match import load_prior, preview, revival_target
from foul_play_v2 import normalize_events
from foul_play_v3 import cure_by_identity, end_effect


class Audit(logging.Handler):
    def __init__(self):
        super().__init__()
        self.context = {}
        self.rejected = []
        self.original = inference._do_check

    def emit(self, record):
        message = record.getMessage()
        if " is invalid based on reverse damage calc." in message:
            self.rejected.append(message)
        elif message == "Would remove all possibilities, not removing any":
            print(json.dumps({**self.context, "rejected": list(dict.fromkeys(self.rejected))}), flush=True)

    def check(self, battle, copy, candidates, kind, damage, first, lower, **kwargs):
        self.rejected.clear()
        self.context.update(turn=battle.turn, kind=kind, count=len(candidates),
                            first=first, lower=lower, **damage._asdict())
        self.original(battle, copy, candidates, kind, damage, first, lower, **kwargs)


def selected(battle, request, text):
    fields = text.split()
    if (target := revival_target(request)) is not None:
        if text != target:
            raise ValueError("unexpected revival target")
        return
    if fields[0] == "move":
        move = request["active"][0]["moves"][int(fields[1]) - 1]["id"]
        action = "No Move" if move == "recharge" else move
    elif fields[0] in {"switch", "team"}:
        index = int(fields[1][0])
        name = request["side"]["pokemon"][index - 1]["details"].split(",")[0]
        action = "switch " + protocol.normalize_name(name)
    else:
        raise ValueError("unexpected choice")
    who = "teampreview" if request.get("teamPreview") else battle.user.active.name
    battle.user.last_selected_move = LastUsedMove(who, action, battle.turn)


def replay(stream, pool, audit):
    battle = None
    lines = []
    games = 0
    for raw in stream:
        line = raw.rstrip("\n")
        if line.startswith("game\t"):
            _, seed, seat = line.split("\t")
            if lines or seat not in {"P1", "P2"}:
                raise ValueError("bad game boundary")
            audit.context = {"seed": int(seed), "seat": seat}
            battle = None
            games += 1
            continue
        lines.append(line)
        if not line.startswith("|request|"):
            continue
        request = json.loads(line.removeprefix("|request|"))
        if request["side"]["id"] != audit.context["seat"].lower():
            raise ValueError("wrong perspective")
        if request.get("teamPreview"):
            battle = preview(lines[:-1], request, pool)
            lines = [line]
        if battle is None:
            raise ValueError("missing preview")
        audit.context.update(request=request["rqid"], events=lines[:-1])
        if not protocol.update_battle(battle, "\n".join(normalize_events(battle, lines))):
            raise ValueError("unexpected wait")
        lines.clear()
        choice = next(stream, "")
        if not choice.startswith("choice\t"):
            raise ValueError("missing selection")
        selected(battle, request, choice.rstrip("\n").split("\t")[1])
    if not games or lines or battle is None:
        raise ValueError("empty or incomplete channel")
    print(f"audited {games} games", file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prior", type=Path)
    args = parser.parse_args()
    FoulPlayConfig.pokemon_format = "gen9ou"
    audit = Audit()
    inference.logger.setLevel(logging.DEBUG)
    inference.logger.addHandler(audit)
    with patch.object(inference, "_do_check", audit.check), \
         patch.object(protocol, "curestatus", cure_by_identity), \
         patch.object(protocol, "end_volatile_status", end_effect):
        replay(sys.stdin, load_prior(args.prior), audit)


if __name__ == "__main__":
    main()

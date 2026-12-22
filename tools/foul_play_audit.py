"""Replay verified channels and emit reverse damage contradictions as JSON lines."""

import argparse
from importlib.metadata import version
import json
import logging
from pathlib import Path
import random
import subprocess
import sys
from typing import TextIO, override
from unittest.mock import patch

from poke_engine import State
from fp import __file__ as fp_file
from fp.battle import inference, protocol
from fp.battle.state import Battle, LastUsedMove
from fp.config import FoulPlayConfig
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from foul_play_match import REVISION, load_prior, preview, revival_target
from foul_play_v2 import normalize_events
from foul_play_v3 import cure_by_identity, end_effect
import foul_play_v5
import foul_play_v6
import foul_play_v7
import foul_play_v8
import foul_play_v9
import foul_play_menus
from foul_play_v8 import preceding_hit, slow_start_speed, upstream_speed

upstream_form_change = protocol.form_change


def shields_down(battle: Battle, fields: list[str]) -> None:
    if protocol.is_opponent(battle, fields) or "[from] ability: Shields Down" not in fields[4:]:
        upstream_form_change(battle, fields)
        return
    actor = battle.user.active
    hp = actor.hp
    upstream_form_change(battle, fields)
    actor.hp = hp


def avalanche_rolls(helper: Path, state: State, actor: str, hit: str) -> list[int]:
    result = subprocess.run([helper], input=f"{actor}\n{hit}\n{state.to_string()}\n",
                            capture_output=True, text=True, check=True, timeout=5)
    ordinary, critical = map(int, result.stdout.split())
    return [ordinary, critical]


class Audit(logging.Handler):
    def __init__(self, helper: Path | None = None, *, menus: bool = False) -> None:
        super().__init__()
        self.helper = helper
        self.menus = menus
        self.context = {}
        self.rejected = []
        self.original = inference._do_check

    @override
    def emit(self, record: logging.LogRecord) -> None:
        if self.menus:
            return
        message = record.getMessage()
        if " is invalid based on reverse damage calc." in message:
            self.rejected.append(message)
        elif message == "Would remove all possibilities, not removing any":
            print(json.dumps({**self.context, "rejected": list(dict.fromkeys(self.rejected))}), flush=True)

    def check(self, battle, copy, candidates, kind, damage, first, lower, **kwargs):
        self.rejected.clear()
        self.context.update(turn=battle.turn, kind=kind, count=len(candidates),
                            first=first, lower=lower, **damage._asdict())
        helper = self.helper
        if helper and damage.move == "avalanche":
            ours = kind == "damage_received"
            seat = self.context["seat"].lower()
            actor = seat if ours else {"p1": "p2", "p2": "p1"}[seat]
            hit = preceding_hit(self.context["events"], actor)
            if hit and first != ours:
                def probe(state, *_):
                    rolls = avalanche_rolls(helper, battle_to_poke_engine_state(state),
                                            "user" if ours else "opponent", hit)
                    return (rolls, None) if ours else (None, rolls)

                with patch.object(inference, "poke_engine_get_damage_rolls", probe):
                    self.original(battle, copy, candidates, kind, damage, first, lower, **kwargs)
                return
        self.original(battle, copy, candidates, kind, damage, first, lower, **kwargs)


def selected(battle: Battle, request: dict, text: str) -> None:
    fields = text.split()
    if (target := revival_target(request)) is not None:
        if text != target:
            raise ValueError("unexpected revival target")
        return
    if fields[0] == "move":
        action = request["active"][0]["moves"][int(fields[1]) - 1]["id"]
    elif fields[0] in {"switch", "team"}:
        index = int(fields[1][0])
        name = request["side"]["pokemon"][index - 1]["details"].split(",")[0]
        action = "switch " + protocol.normalize_name(name)
    else:
        raise ValueError("unexpected choice")
    who = "teampreview" if request.get("teamPreview") else battle.user.active.name
    battle.user.last_selected_move = LastUsedMove(who, action, battle.turn)


def replay(stream: TextIO, pool: dict, audit: Audit, *, dancer: bool = False, reconcile: bool = False) -> None:
    normalize = foul_play_v5.normalize_events if dancer else normalize_events
    update = foul_play_v9.update if reconcile else protocol.update_battle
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
            if audit.menus:
                random.seed(1)
            battle = preview(lines[:-1], request, pool)
            lines = [line]
        if battle is None:
            raise ValueError("missing preview")
        audit.context.update(request=request["rqid"], events=lines[:-1])
        if not update(battle, "\n".join(normalize(battle, lines))):
            raise ValueError("unexpected wait")
        lines.clear()
        choice = next(stream, "")
        if not choice.startswith("choice\t"):
            raise ValueError("missing selection")
        action = choice.rstrip("\n").split("\t")[1]
        if audit.menus:
            menu = foul_play_menus.inspect(battle, request, action)
            key = {k: audit.context[k] for k in ("seed", "seat", "request")}
            print(json.dumps({**key, **menu}), flush=True)
        selected(battle, request, action)
    if not games or lines or battle is None:
        raise ValueError("empty or incomplete channel")
    print(f"audited {games} games", file=sys.stderr)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prior", type=Path)
    parser.add_argument("--avalanche", type=Path, help="v7 only, path to the offline Rust roll probe")
    parser.add_argument("--shields-down", action="store_true",
                        help="v7 audit only, preserve event-time HP during own Minior form changes")
    parser.add_argument("--slow-start", action="store_true",
                        help="v7 audit only, halve own speed during the observed Slow Start volatile")
    parser.add_argument("--adapter", choices=("v3", "v4", "v5", "v6", "v7", "v8", "v9"), default="v3",
                        help="replay protocol handling (default v3)")
    parser.add_argument("--menus", action="store_true",
                        help="inspect raw and constrained roots instead of damage warnings (v4 through v9)")
    args = parser.parse_args()
    root = Path(fp_file).resolve().parent.parent
    revision = subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip()
    if revision != REVISION or version("poke-engine") != "0.0.48":
        raise ValueError("unexpected Foul Play or poke-engine revision")
    subprocess.run(["git", "-C", root, "diff", "--quiet", "HEAD", "--", "fp"], check=True)
    FoulPlayConfig.pokemon_format = "gen9ou"
    if args.avalanche and args.adapter != "v7":
        parser.error("--avalanche requires --adapter v7")
    if args.shields_down and args.adapter != "v7":
        parser.error("--shields-down requires --adapter v7")
    if args.slow_start and args.adapter != "v7":
        parser.error("--slow-start requires --adapter v7")
    if args.menus:
        if args.adapter == "v3":
            parser.error("--menus requires --adapter v4 or later")
        FoulPlayConfig.parallelism = FoulPlayConfig.search_threads = 1
        FoulPlayConfig.search_time_ms = 5
    audit = Audit(args.avalanche, menus=args.menus)
    if args.adapter == "v7":
        audit.original = foul_play_v7.check
    live_rolls = args.adapter in {"v8", "v9"}
    if live_rolls:
        foul_play_v8.native()
        audit.original = foul_play_v8.check
    speed = slow_start_speed if args.slow_start or live_rolls else upstream_speed
    inference.logger.setLevel(logging.DEBUG)
    inference.logger.addHandler(audit)
    with patch.object(inference, "_do_check", audit.check), \
         patch.object(Battle, "get_effective_speed", speed), \
         patch.object(protocol, "form_change", shields_down if args.shields_down else protocol.form_change), \
         patch.object(protocol, "move", foul_play_v6.move if args.adapter in {"v6", "v7"} or live_rolls else protocol.move), \
         patch.object(protocol, "curestatus", cure_by_identity), \
         patch.object(protocol, "end_volatile_status", end_effect):
        replay(sys.stdin, load_prior(args.prior), audit, dancer=args.adapter not in {"v3", "v4"},
               reconcile=args.adapter == "v9")


if __name__ == "__main__":
    main()

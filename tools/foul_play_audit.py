"""Replay verified channels and emit reverse damage contradictions as JSON lines."""

import argparse
from copy import deepcopy
from importlib.metadata import version
import json
import logging
from pathlib import Path
import random
import subprocess
import sys
from typing import TextIO, override
from unittest.mock import patch

import poke_engine
from poke_engine import Side, State
from fp import __file__ as fp_file
from fp import constants
from fp.battle import inference, protocol
from fp.battle.state import Battle, DamageDealt, LastUsedMove
from fp.config import FoulPlayConfig
from fp.data import all_move_json
from fp.search import poke_engine_helpers
from fp.search.poke_engine_helpers import battle_to_poke_engine_state
from foul_play_match import REVISION, load_prior, preview, revival_target
from foul_play_v2 import normalize_events
from foul_play_v3 import cure_by_identity, end_effect
import foul_play_v5
import foul_play_v6
import foul_play_v7
import foul_play_v8
import foul_play_v9
import foul_play_v10
import foul_play_v11
import foul_play_menus
import foul_play_controls as controls
from foul_play_v8 import preceding_hit, slow_start_speed, upstream_speed

upstream_form_change = protocol.form_change
upstream_damage = protocol.get_damage_dealt
upstream_switch = protocol.switch_or_drag


def revealed_opponent(seat: str, following: list[str], raw: list[str]) -> str | None:
    for event in following:
        match event.split("|"):
            case ["", "turn" | "upkeep", *_]:
                break
            case ["", "switch" | "drag" | "faint", who, *_] if who.startswith(seat + "a:"):
                break
            case ["", "replace", who, details, *_] if who.startswith(seat + "a:"):
                species = protocol.normalize_name(details.split(",")[0])
                if species in {"zoroark", "zoroarkhisui"} and raw.count(event) == 1 and any(
                    a == event and b == f"|-end|{who}|Illusion" for a, b in zip(raw, raw[1:])
                ):
                    return species
                break
    return None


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


def active_input(side: Side) -> dict:
    mon = side.pokemon[int(side.active_index)]
    return {
        "species": mon.id, "ability": mon.ability, "item": mon.item,
        "types": mon.types, "tera": mon.tera_type if mon.terastallized else None,
        "stats": [mon.attack, mon.defense, mon.special_attack, mon.special_defense, mon.speed],
        "stages": [side.attack_boost, side.defense_boost, side.special_attack_boost,
                   side.special_defense_boost, side.speed_boost],
    }


def stage_input(battle: Battle, user: bool, damage: DamageDealt) -> Battle:
    actor, target = ((battle.user.active, battle.opponent.active) if user
                     else (battle.opponent.active, battle.user.active))
    if damage.move in {"sacredsword", "darkestlariat", "chipaway"} and target.boosts.get(constants.DEFENSE, 0):
        battle = deepcopy(battle)
        (battle.opponent if user else battle.user).active.boosts[constants.DEFENSE] = 0
    if not damage.crit or target.ability != "unaware" or actor.ability in {
        "moldbreaker", "turboblaze", "teravolt", "neutralizinggas"
    }:
        return battle
    if damage.move in {"bodypress", "foulplay", "shellsidearm", "terablast", "terastarstorm",
                       "storedpower", "powertrip", "photongeyser", "sunsteelstrike", "moongeistbeam"}:
        return battle
    category = all_move_json.get(damage.move, {}).get(constants.CATEGORY)
    if category not in constants.DAMAGING_CATEGORIES:
        return battle
    stat = constants.ATTACK if category == constants.MoveCategory.PHYSICAL else constants.SPECIAL_ATTACK
    if actor.boosts.get(stat, 0) <= 0:
        return battle
    trial = deepcopy(battle)
    (trial.user if user else trial.opponent).active.boosts[stat] = 0
    return trial


def controlled_input(battle: Battle, user: bool, damage: DamageDealt, control: str) -> Battle:
    actor, target = ((battle.user.active, battle.opponent.active) if user
                     else (battle.opponent.active, battle.user.active))
    if control == "stages":
        return stage_input(battle, user, damage)
    if (control == "scrappy" and actor.ability in {"scrappy", "mindseye"}
            and target.terastallized and target.tera_type == "ghost"
            and all_move_json.get(damage.move, {}).get(constants.TYPE) in {"normal", "fighting"}):
        trial = deepcopy(battle)
        copy = (trial.opponent if user else trial.user).active
        copy.terastallized = False
        copy.types = ["ghost"]
        return trial
    if control in {"unaware", "combined"} and damage.crit and target.ability == "unaware":
        if actor.ability in {"moldbreaker", "turboblaze", "teravolt"}:
            return battle
        match damage.move:
            case "shadowball":
                stat = constants.SPECIAL_ATTACK
            case "scaleshot" | "earthquake" | "bravebird":
                stat = constants.ATTACK
            case _:
                return battle
        if actor.boosts.get(stat, 0) > 0:
            trial = deepcopy(battle)
            (trial.user if user else trial.opponent).active.boosts[stat] = 0
            return trial
    if (control in {"tablets", "combined"} and damage.move == "ironhead"
            and actor.ability == "moldbreaker" and target.ability == "tabletsofruin"):
        trial = deepcopy(battle)
        (trial.user if user else trial.opponent).active.ability = "none"
        return trial
    return battle


def comatose_boots(battle: Battle, following: list[str]) -> None:
    foe = battle.opponent
    if following and foe.side_conditions.get(constants.TOXIC_SPIKES, 0):
        match following[0].split("|"):
            case ["", "-ability", holder, "Comatose"] if holder.startswith(f"{foe.name}a: "):
                with patch.dict(foe.side_conditions, {constants.TOXIC_SPIKES: 0}):
                    inference.check_heavydutyboots(battle, following)
                return
    inference.check_heavydutyboots(battle, following)


class Audit(logging.Handler):
    def __init__(self, helper: Path | None = None, *, menus: bool = False,
                 illusions: bool = False, control: str | None = None, transitions: bool = False) -> None:
        super().__init__()
        self.helper = helper
        self.menus = menus
        self.illusions = illusions
        self.transitions = transitions
        self.move_handler = protocol.move
        self.reveal: str | None = None
        self.entry_tera: str | None = None
        self.context = {}
        self.rejected = []
        self.control = control
        self.inputs: dict[str, dict] = {}
        self.original = inference._do_check

    def transition(self, event: str, **fields) -> None:
        key = {k: self.context[k] for k in ("seed", "seat", "request")}
        print(json.dumps({**key, "event": event, **fields}), flush=True)

    def check_scarf(self, battle: Battle, lines: list[str]) -> None:
        actor = battle.opponent.active
        old = actor.item if actor else None
        inference.check_choicescarf(battle, lines)
        if actor and old != actor.item and actor.item == constants.CHOICE_SCARF:
            actions = [protocol.normalize_name(line.split("|")[3]) for line in lines if line.startswith("|move|")]
            self.transition("scarf", actor=actor.name, status=actor.status, moves=actions)

    def track_move(self, battle: Battle, fields: list[str]) -> None:
        side = battle.opponent if protocol.is_opponent(battle, fields) else battle.user
        actor = side.active
        action = protocol.normalize_name(fields[3])
        active = action in {"substitute", "magnetrise", "throatchop"} and action in actor.volatile_statuses
        self.move_handler(battle, fields)
        if active and actor is side.active:
            self.transition("volatile", actor=actor.name, action=action, kept=action in actor.volatile_statuses)

    def switch(self, battle: Battle, split_msg: list[str], switch_or_drag: str = "switch") -> None:
        if protocol.is_opponent(battle, split_msg):
            tags = [part[5:] for part in split_msg[3].split(", ")[1:] if part.startswith("tera:")]
            self.entry_tera = protocol.normalize_name(tags[0]) if len(tags) == 1 and tags[0] else None
        upstream_switch(battle, split_msg, switch_or_drag=switch_or_drag)

    def restore_entry(self, state: Battle) -> Battle:
        target = state.opponent.active
        if not self.entry_tera or target.terastallized or target.name not in {"zoroark", "zoroarkhisui"}:
            return state
        trial = deepcopy(state)
        trial.opponent.active.terastallized = True
        trial.opponent.active.tera_type = self.entry_tera
        return trial

    def observe(self, battle: Battle, move: list[str], following: list[str]) -> DamageDealt | None:
        self.reveal = revealed_opponent(battle.opponent.name, following, self.context["events"])
        return upstream_damage(battle, move, following)

    def rolls(self, state: State, ours: str, theirs: str, first: bool):
        result = poke_engine.calculate_damage(state, ours, theirs, first)
        row = {"user": active_input(state.side_one), "opponent": active_input(state.side_two),
               "moves": [ours, theirs], "first": first, "maxima": result}
        self.inputs[json.dumps(row)] = row
        return result

    @override
    def emit(self, record: logging.LogRecord) -> None:
        if self.transitions:
            if record.name == protocol.logger.name and record.levelno >= logging.WARNING:
                self.transition("warning", message=record.getMessage())
            return
        if self.menus:
            return
        message = record.getMessage()
        if " is invalid based on reverse damage calc." in message:
            self.rejected.append(message)
        elif not self.illusions and message == "Would remove all possibilities, not removing any":
            output = {**self.context, "rejected": list(dict.fromkeys(self.rejected))}
            if self.inputs:
                output["roll_inputs"] = list(self.inputs.values())
            print(json.dumps(output), flush=True)

    def check(self, battle, copy, candidates, kind, damage, first, lower, **kwargs):
        self.rejected.clear()
        self.inputs.clear()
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
        control = self.control
        if control in {"unaware", "tablets", "combined", "stages", "scrappy", "entry"}:
            rolls = inference.poke_engine_get_damage_rolls

            changed = False

            def controlled(state: Battle, *args):
                nonlocal changed
                if control == "entry":
                    trial = self.restore_entry(state)
                    changed |= trial is not state
                else:
                    trial = controlled_input(state, kind == "damage_received", damage, control)
                return rolls(trial, *args)

            with patch.object(inference, "poke_engine_get_damage_rolls", controlled):
                self.original(battle, copy, candidates, kind, damage, first, lower, **kwargs)
            if changed:
                group = "team" if kwargs.get("allow_emptying") else "smogon"
                index = 0 if kind == "damage_received" else 1
                maxima = sorted({r["maxima"][index][int(damage.crit)] for r in self.inputs.values()
                                 if r["maxima"][index]})
                print("entry", self.context["seed"], self.context["seat"], self.context["request"],
                      damage.move, self.entry_tera, group, len(candidates), ",".join(map(str, maxima)) or "-",
                      sep="\t", file=sys.stderr)
            return
        disguised = self.reveal is not None and self.reveal != battle.opponent.active.name
        if not (control == "illusion" and disguised):
            self.original(battle, copy, candidates, kind, damage, first, lower, **kwargs)
        if self.illusions and disguised:
            print(json.dumps({**self.context, "revealed": self.reveal,
                              "pool": "team" if kwargs.get("allow_emptying") else "smogon",
                              "rejected": len(self.rejected), "retained": len(candidates)}), flush=True)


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


def replay(stream: TextIO, pool: dict, audit: Audit, *, dancer: bool = False, reconcile: bool = False,
           project_taunt: bool = False) -> None:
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
            audit.entry_tera = None
            battle = None
            games += 1
            continue
        lines.append(line)
        if not line.startswith("|request|"):
            continue
        request = json.loads(line.removeprefix("|request|"))
        if request["side"]["id"] != audit.context["seat"].lower():
            raise ValueError("wrong perspective")
        audit.context["request"] = request["rqid"]
        if request.get("teamPreview"):
            if audit.menus:
                random.seed(1)
            battle = preview(lines[:-1], request, pool)
            lines = [line]
        if battle is None:
            raise ValueError("missing preview")
        audit.context["events"] = lines[:-1]
        if not update(battle, "\n".join(normalize(battle, lines))):
            raise ValueError("unexpected wait")
        lines.clear()
        choice = next(stream, "")
        if not choice.startswith("choice\t"):
            raise ValueError("missing selection")
        action = choice.rstrip("\n").split("\t")[1]
        sample = foul_play_v11.replacement(battle) if project_taunt and not request.get("teamPreview") else battle
        if audit.transitions and battle.force_switch:
            for seat in ("user", "opponent"):
                actor = getattr(battle, seat).active
                if actor and "taunt" in actor.volatile_statuses and actor.volatile_status_durations.get("taunt") == 3:
                    kept = "taunt" in getattr(sample, seat).active.volatile_statuses
                    audit.transition("taunt", actor=actor.name, side=seat, kept=kept)
        if audit.menus:
            menu = foul_play_menus.inspect(sample, request, action)
            key = {k: audit.context[k] for k in ("seed", "seat", "request")}
            print(json.dumps({**key, **menu}), flush=True)
        selected(battle, request, action)
    if not games or lines or battle is None:
        raise ValueError("empty or incomplete channel")
    print(f"audited {games} games", file=sys.stderr)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prior", type=Path)
    parser.add_argument("--avalanche", type=Path, help="v3 or v7, path to the offline Rust roll probe")
    parser.add_argument("--shields-down", action="store_true",
                        help="v7 audit only, preserve event-time HP during own Minior form changes")
    parser.add_argument("--slow-start", action="store_true",
                        help="v7 audit only, halve own speed during the observed Slow Start volatile")
    parser.add_argument("--adapter", choices=("v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "v11"), default="v3",
                        help="replay protocol handling (default v3)")
    reports = parser.add_mutually_exclusive_group()
    reports.add_argument("--menus", action="store_true",
                         help="inspect raw and constrained roots instead of damage warnings (v4 through v11)")
    reports.add_argument("--illusions", action="store_true",
                         help="trace reverse checks against a disguise revealed in the same update")
    reports.add_argument("--transitions", action="store_true",
                         help="trace inferred Choice Scarves, repeated volatile moves and protocol warnings")
    reports.add_argument("--roll-inputs", action="store_true",
                         help="include active stats, stages and native maxima for empty intersections")
    parser.add_argument("--control", choices=("unaware", "tablets", "comatose", "combined", "stages",
                                              "scrappy", "illusion", "entry", "order", "throat"),
                        help="isolate a reverse or protocol check on v8 through v11, or guard Illusion on any adapter")
    args = parser.parse_args()
    if args.transitions and args.control not in {None, "order", "throat"}:
        parser.error("--transitions supports only the order and throat controls")
    if args.control == "illusion":
        if args.menus or args.avalanche or args.shields_down or args.slow_start:
            parser.error("Illusion control requires the adapter's original damage checks")
    elif args.control and (args.adapter not in {"v8", "v9", "v10", "v11"} or args.menus or args.illusions):
        parser.error("--control requires v8 through v11 damage or transition checks")
    root = Path(fp_file).resolve().parent.parent
    revision = subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip()
    if revision != REVISION or version("poke-engine") != "0.0.48":
        raise ValueError("unexpected Foul Play or poke-engine revision")
    subprocess.run(["git", "-C", root, "diff", "--quiet", "HEAD", "--", "fp"], check=True)
    FoulPlayConfig.pokemon_format = "gen9ou"
    if args.avalanche and args.adapter not in {"v3", "v7"}:
        parser.error("--avalanche requires --adapter v3 or v7")
    if args.shields_down and args.adapter != "v7":
        parser.error("--shields-down requires --adapter v7")
    if args.slow_start and args.adapter != "v7":
        parser.error("--slow-start requires --adapter v7")
    if args.menus:
        if args.adapter == "v3":
            parser.error("--menus requires --adapter v4 or later")
        FoulPlayConfig.parallelism = FoulPlayConfig.search_threads = 1
        FoulPlayConfig.search_time_ms = 5
    if args.illusions and args.avalanche:
        parser.error("--illusions requires the adapter's own damage checks")
    audit = Audit(args.avalanche, menus=args.menus, illusions=args.illusions, control=args.control,
                  transitions=args.transitions)
    if args.adapter == "v7":
        audit.original = foul_play_v7.check
    live_rolls = args.adapter in {"v8", "v9", "v10", "v11"}
    if live_rolls:
        foul_play_v8.native()
        audit.original = foul_play_v8.check
    speed = slow_start_speed if args.slow_start or live_rolls else upstream_speed
    inference.logger.setLevel(logging.DEBUG)
    inference.logger.addHandler(audit)
    form = foul_play_v10.form_change if args.adapter in {"v10", "v11"} else upstream_form_change
    boots = comatose_boots if args.control in {"comatose", "combined"} else inference.check_heavydutyboots
    observe = args.illusions or args.control == "illusion"
    switch = audit.switch if args.control == "entry" else upstream_switch
    if args.transitions:
        protocol.logger.addHandler(audit)
    if args.control == "throat":
        audit.move_handler = controls.throat_chop
    elif args.adapter in {"v6", "v7"} or live_rolls:
        audit.move_handler = foul_play_v6.move
    priority = controls.priority_uncertain if args.control == "order" else controls.upstream_priority
    modified = controls.speed_uncertain if args.control == "order" else controls.upstream_speed
    with patch.object(inference, "_do_check", audit.check), \
         patch.object(protocol, "switch_or_drag", switch), \
         patch.object(protocol, "check_heavydutyboots", boots), \
         patch.object(poke_engine_helpers, "calculate_damage",
                      audit.rolls if args.roll_inputs else poke_engine.calculate_damage), \
         patch.object(protocol, "get_damage_dealt", audit.observe if observe else upstream_damage), \
         patch.object(Battle, "get_effective_speed", speed), \
         patch.object(protocol, "form_change", shields_down if args.shields_down else form), \
         patch.object(protocol, "move", audit.track_move if args.transitions else audit.move_handler), \
         patch.object(inference, "can_have_priority_modified", priority), \
         patch.object(inference, "can_have_speed_modified", modified), \
         patch.object(protocol, "check_choicescarf", audit.check_scarf if args.transitions else protocol.check_choicescarf), \
         patch.object(protocol, "curestatus", cure_by_identity), \
         patch.object(protocol, "end_volatile_status", end_effect):
        replay(sys.stdin, load_prior(args.prior), audit, dancer=args.adapter not in {"v3", "v4"},
               reconcile=args.adapter in {"v9", "v10", "v11"}, project_taunt=args.adapter == "v11")


if __name__ == "__main__":
    main()

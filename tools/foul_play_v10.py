"""V9 with the intermediate Ice Face restoration kept at event time."""

from fp.battle import inference, protocol
from fp.battle.helpers import normalize_name
from fp.battle.state import Battle
import foul_play_match
import foul_play_v2
import foul_play_v4
import foul_play_v6
import foul_play_v8
import foul_play_v9

upstream_form_change = protocol.form_change


def temporary_face(battle: Battle, fields: list[str]) -> bool:
    who = fields[2]
    rows = [p for p in battle.request_json["side"]["pokemon"] if p.get("active")]
    if len(rows) != 1 or normalize_name(rows[0]["details"].split(",")[0]) != "eiscuenoice":
        return False
    previous = ""
    restored = False
    activated = False
    for line in battle.msg_list:
        event = line.split("|")
        if event == fields and previous == f"|-activate|{who}|ability: Ice Face":
            restored = True
            activated = False
        elif restored:
            match event:
                case ["", "turn" | "upkeep" | "switch" | "drag" | "replace" | "faint", *_]:
                    return False
                case ["", "detailschange", actor, form]:
                    return (actor == who and normalize_name(form.split(",")[0]) == "eiscuenoice"
                            and activated)
        if line == f"|-activate|{who}|ability: Ice Face":
            activated = restored
        previous = line
    return False


def form_change(battle: Battle, fields: list[str]) -> None:
    if fields[1] != "detailschange" or protocol.is_opponent(battle, fields):
        upstream_form_change(battle, fields)
        return
    actor = battle.user.active
    target = normalize_name(fields[3].split(",")[0])
    if actor.name == "eiscue" and target == "eiscuenoice":
        actor.ice_face_stats = actor.stats.copy()
    if actor.name == "eiscuenoice" and target == "eiscue" and temporary_face(battle, fields):
        stats = getattr(actor, "ice_face_stats", None)
        if not stats:
            raise ValueError("missing prior Ice Face stats")
        hp, ability = actor.hp, actor.ability
        actor.forme_change(fields[3])
        actor.stats = stats.copy()
        actor.hp, actor.ability = hp, ability
        return
    upstream_form_change(battle, fields)


if __name__ == "__main__":
    foul_play_v8.native()
    foul_play_v2.update_battle = foul_play_v9.update
    foul_play_v2.normalize_events = foul_play_v6.normalize_events
    foul_play_match.format_decision = foul_play_v4.format_action
    foul_play_v2.choose = foul_play_v4.choose
    protocol.curestatus = foul_play_v4.cure_by_identity
    protocol.end_volatile_status = foul_play_v4.end_effect
    protocol.move = foul_play_v6.move
    protocol.form_change = form_change
    Battle.get_effective_speed = foul_play_v8.slow_start_speed
    inference._do_check = foul_play_v8.check
    foul_play_v2.main()

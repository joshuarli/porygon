"""Independently written doubles agents as offline opponents, reading one Showdown player channel.

Setup, outside the build: a Python 3.13 environment with poke-env 0.17.0 and, for showdown-brain,
lightgbm 4.7.0 and a checkout at BRAIN_REVISION. Each input line is a JSON object: {"name", "seed",
"format"} starts a battle and {"lines"} delivers channel lines. Each gets one JSON answer.
"""

import argparse
import asyncio
from hashlib import sha256
from importlib.metadata import version
import json
import logging
from pathlib import Path
import random
import subprocess
import sys
from time import process_time_ns

from poke_env import AccountConfiguration
from poke_env.concurrency import POKE_LOOP
from poke_env.player import Player
from poke_env.player.baselines import SimpleHeuristicsPlayer

POKE_ENV_VERSION = "0.17.0"
LIGHTGBM_VERSION = "4.7.0"
BRAIN_REVISION = "a8b4e1a6828391150b1655b7f40da1ee98e93d46"


def expect(name: str, found: str, wanted: str) -> None:
    if found != wanted:
        raise ValueError(f"{name} is {found}, not {wanted}")


def brain_player(root: Path) -> type[Player]:
    git = ["git", "-C", str(root)]
    expect("showdown-brain", subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip(), BRAIN_REVISION)
    expect("showdown-brain's changes", subprocess.check_output([*git, "status", "--porcelain"], text=True), "")
    expect("lightgbm", version("lightgbm"), LIGHTGBM_VERSION)
    sys.path.insert(0, str(root / "src"))
    from sb.agent_doubles import VsAgentDoubles
    return VsAgentDoubles


class Seat:
    def __init__(self, kind: type[Player], name: str, battle_format: str) -> None:
        self.choice: str | None = None
        self.room = f">battle-{battle_format}-1"
        self.player = kind(account_configuration=AccountConfiguration(name, None), battle_format=battle_format,
                           start_listening=False, log_level=logging.ERROR)
        self.player.ps_client.send_message = self.send

    async def send(self, message: str, room: str = "", message_2: str | None = None) -> None:
        if message.startswith("/choose "):
            self.choice = message.removeprefix("/choose ")

    async def read(self, lines: list[str]) -> str | None:
        self.choice = None
        ordered = sorted(lines, key=lambda line: line.startswith("|request|"))
        messages = [["", "request", line.removeprefix("|request|")] if line.startswith("|request|")
                    else line.split("|") for line in ordered if line.startswith("|")]
        await self.player._handle_battle_message([[self.room], *messages])
        return self.choice


async def serve(kind: type[Player]) -> None:
    drawn = 0

    def counted(choose):
        def wrapper(*args, **kwargs):
            nonlocal drawn
            drawn += 1
            return choose(*args, **kwargs)
        return staticmethod(wrapper)

    Player.choose_random_doubles_move = counted(Player.choose_random_doubles_move)
    seat = None
    for line in sys.stdin:
        command = json.loads(line)
        start, drawn = process_time_ns(), 0
        choice = None
        if "name" in command:
            random.seed(command["seed"])
            seat = Seat(kind, command["name"], command["format"])
            await seat.player._handle_battle_message([[seat.room], ["", "init", "battle"]])
        else:
            choice = await seat.read(command["lines"])
        print(json.dumps({"choice": choice, "cpu_ns": process_time_ns() - start, "random": drawn}), flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("agent", choices=["poke-env", "showdown-brain"])
    parser.add_argument("--brain", type=Path, help="the showdown-brain checkout")
    args = parser.parse_args()
    expect("poke-env", version("poke-env"), POKE_ENV_VERSION)
    if args.agent == "poke-env":
        kind, pinned = SimpleHeuristicsPlayer, f"poke-env {POKE_ENV_VERSION}"
    else:
        kind, pinned = brain_player(args.brain), f"showdown-brain {BRAIN_REVISION} poke-env {POKE_ENV_VERSION}"
    print(f"{pinned} adapter {sha256(Path(__file__).read_bytes()).hexdigest()}", flush=True)
    asyncio.run_coroutine_threadsafe(serve(kind), POKE_LOOP).result()


if __name__ == "__main__":
    main()

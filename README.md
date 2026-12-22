# Porygon

Porygon is an experimental, headless decision engine for competitive
Pokémon battles. Its native Gen 9 OU runner matched pinned Showdown
on a [million experimental games](docs/qualification.md#million-game-differential-results)
from a frozen synthetic population. The [evaluation record](docs/intelligence-loop.md)
covers replay, observation-only decisions and a learned model tested on
held-out synthetic teams. The [offline arena](docs/arena.md) compares
full-battle search with frozen policies and Foul Play. The
[Silver challenger](docs/challenger.md#silver-qualification) cleared
both matched-CPU v10 score windows and all 24 required native
transfer comparisons. Parity and higher milestones remain open.

See [format support](docs/qualification.md#format-and-backend-support)
and [play or replay a local battle](docs/qualification.md#registered-teams-and-submitted-commands)
with your own Gen 9 OU teams.

**Fleet Tier 3; independent active development / heavy WIP.** Not on the strategic universe's critical path. Routine fleet maintenance remains eligible; independent project work follows its own roadmap and explicit authorization.

Start with [the roadmap](docs/roadmap.md) and [battle contract](docs/battle-contract.md). See [AGENTS.md](AGENTS.md) for development constraints.

This is an unofficial research project unaffiliated with Pokémon or Nintendo.

# Porygon

Porygon is an experimental decision engine for competitive Pokémon
battles, with a local game to play against it. Its native Gen 9 OU runner matched pinned Showdown
on a [million experimental games](docs/qualification.md#million-game-differential-results)
from a frozen synthetic population. The [evaluation record](docs/intelligence-loop.md)
covers replay, observation-only decisions and a learned model tested on
held-out synthetic teams. The [offline arena](docs/arena.md) compares
full-battle search with frozen policies and Foul Play. The
[Silver challenger](docs/challenger.md#silver-qualification) cleared
both matched-CPU v10 score windows and all 24 required native
transfer comparisons. The [learned reply filter](docs/paired-search.md#v11-competitive-result)
subsequently scored 57.54% and 57.25% against v11 at matched CPU,
with both adjusted lower bounds above 50%. Gold remains open after
eight of twelve [Random Battle comparisons](docs/random-battle.md#full-battle-result) passed.

## Play a battle

```sh
make play
```

This opens a Pokémon Champions doubles battle (Regulation M-D) against Porygon in your browser,
with team preview. Both sides bring legal rental teams unless you import your own. The service
runs on your machine and works offline. Building needs Rust, Node 22.12 or later, and pnpm 12. See
[the Play guide](docs/play.md) for options, opponents and saved battles.

## Research

See [format support](docs/qualification.md#format-and-backend-support)
and [play or replay a local battle](docs/qualification.md#registered-teams-and-submitted-commands)
with your own Gen 9 OU teams. The [archive guide](docs/intelligence-loop.md#standalone-shard-inventory)
covers verifying, indexing and merging standalone recordings.

**Fleet Tier 3; independent active development / heavy WIP.** Not on the strategic universe's critical path. Routine fleet maintenance remains eligible; independent project work follows its own roadmap and explicit authorization.

Start with [the roadmap](docs/roadmap.md) and [battle contract](docs/battle-contract.md). See [AGENTS.md](AGENTS.md) for development constraints.

This is an unofficial research project unaffiliated with Pokémon or Nintendo.

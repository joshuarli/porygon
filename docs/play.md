# Porygon Play

Porygon Play is a local battle against Porygon in your browser. By default it is Pokémon
Champions doubles in the current regulation (Regulation M-D), with team preview: bring six
Pokémon, choose four, and lead with two. Both sides bring legal rental teams unless you play your
own. Gen 9 random battles remain available with `FORMAT=gen9randomdoublesbattle` or
`FORMAT=gen9randombattle`.

## Commands

| Command | Effect |
| --- | --- |
| `make play` | Builds what is out of date, starts the service on a free loopback port, opens the browser and starts a battle |
| `make play SEED=42` | Fixes the first battle. Every later battle uses a fresh seed |
| `make play AGENT=max-power` | Picks another opponent |
| `make play BUDGET_MS=200` | Limits how long `search`, `foresight`, `tactician`, `strategist` or `ace` thinks about one choice |
| `make play FORMAT=champions REGULATION=mc` | Pokémon Champions doubles in Reg M-C instead of the default Reg M-D (`FORMAT=championsbss` is Champions singles) |
| `make play FORMAT=gen9randomdoublesbattle` | Gen 9 Random Doubles instead of Champions |
| `make play TEAM=team.txt` | Play your Champions team from a Showdown text export or packed team file, in every battle |
| `make play ARGS="--no-open --port 8080"` | Passes any other option of the program |
| `make play-build` | Builds `play/target/release/porygon-play`, which `make play` runs |
| `make play-check` | Type checks, lints and tests everything |
| `make play-browser-test` | Clicks through four whole battles. Needs `agent-browser` |
| `make play-conformance` | Compares the engine, the page and Showdown. Needs the [oracle](qualification.md) |
| `make play-bindings` | Regenerates `play/web/src/contract.ts` from `play/src/contract.rs` |

`porygon-play --help` lists every option. The program is one file with the page inside it. Copy it
to a machine without Make, Node or a network and run it there.

Building needs Rust, Node 22.12 or later, and pnpm 12. The first build downloads the pinned crates,
npm packages, XSH runtime and Buildlib modules. Later builds and every battle work offline; without
a network the page draws its own figures in place of Showdown's sprites.

Ctrl-C stops the service and abandons an unfinished battle.

## Opponents

| ID | Play |
| --- | --- |
| `ace` (default) | Plays like `strategist` with about one twentieth of its computing time. A newer network rates the position, the imagined battles follow the rules more closely, and it rates its most promising plans one turn later too |
| `strategist` | Plays like `tactician`, but you search in three of every four battles it imagines. A small neural network rates the position from the sets and condition of every Pokémon on both teams |
| `tactician` | Plays like `foresight`, but you expect its plans when you search. It imagines one turn and rates the position with weights fitted to the results of its own games |
| `foresight` | Plays like `search`, but in half of the imagined battles you search for your own best reply too |
| `search` | Tries every joint action of its two active Pokémon in the same imagined battles, up to three turns ahead. It draws your hidden sets from the format's own generator |
| `heuristic` | Scores each active Pokémon's moves and switches on its own by type and estimated damage |
| `max-power` | Uses the strongest move against a random foe |
| `random` | Picks a random legal action |

Each opponent reads only its own side's Showdown channel, as a player would. None of them is the
Gen 9 OU singles champion, which does not play doubles.

In a Champions battle the searching opponents (`search` to `ace`) keep their names and computing
time but change how they rate positions: they imagine battles with legal Champions sets for the
foe's hidden Pokémon, Mega Evolution included, play those battles on, and score them by playing
on. The networks and fitted weights above were trained on random battles, so they do not rate
Champions positions yet.

## Pokémon Champions

`make play` starts Champions doubles in the current regulation, M-D at the pinned engine revision.
`REGULATION=mc` selects Reg M-C by its explicit format id, and `FORMAT=championsbss` selects
Champions singles. Regulation selection is explicit in the battle record, so an old record always
replays in the regulation it was played in.

Team preview asks you to choose four of your six and lead with the first two you pick. Choosing
them well is part of the game: the opponent sees your six species, and you see its. Neither side
sees sets. Ranked battles have no open team sheets in Play: the page never accepts them, and no
team sheet ever reaches either channel. The opponent models your hidden moves, items, abilities
and Stat Points from legal Champions sets for the revealed species.

Without a team of your own, both sides bring a legal rental team drawn from competitive Champions
sets for the regulation. To reproduce your mobile-game team, give it with `TEAM=team.txt` or paste
it with the page's **Your team** button. Accepted forms are a Showdown text export (with an `SPs:`
line for Stat Points; an `EVs:` line is read as Stat Points) or a packed team. The team is checked
against the regulation before the battle starts: an illegal team is refused with the validator's
reason, never silently repaired. Sets are played at level 50, as Champions battles adjust every
Pokémon to level 50. A `--team` file applies to every battle of the run; a team pasted in the page
applies to that battle and is stored packed in its record, so the replay reproduces it exactly.

Mega Evolution works as it does in the game: a Pokémon holding its Mega Stone can Mega Evolve
instead of moving, with the **Mega** toggle on its move choices, once per battle. In a Mega
Evolution, a Pokémon keeps its Mega forme while it is switched out, and the forme does not revert
when it faints.

Mirrored games gave these scores. A pair is one seed and its two teams, played once each way round.
The interval treats the pair as the unit, since its two games share their teams.

| Format | Match | Score | 95% interval | Pairs | Seed |
| --- | --- | ---: | --- | ---: | ---: |
| Random Doubles | `ace` against `strategist` | 0.651 | 0.617 to 0.687 | 1000 | 9811 |
| Random Doubles | `ace` against `strategist`, again | 0.643 | 0.609 to 0.678 | 1000 | 9812 |
| Random Doubles | `ace` against `tactician` | 0.758 | 0.716 to 0.801 | 500 | 9821 |
| Random Doubles | `ace` against `foresight` | 0.785 | 0.746 to 0.825 | 500 | 9821 |
| Random Doubles | `ace` against `heuristic` | 0.926 | 0.900 to 0.952 | 500 | 9821 |
| Random Doubles | `strategist` against `tactician` | 0.688 | 0.643 to 0.734 | 500 | 9111 |
| Random Doubles | `strategist` against `tactician`, again | 0.662 | 0.615 to 0.710 | 500 | 9112 |
| Random Doubles | `strategist` against `foresight` | 0.761 | 0.718 to 0.805 | 500 | 9113 |
| Random Doubles | `strategist` against `search` | 0.779 | 0.738 to 0.821 | 500 | 9113 |
| Random Doubles | `strategist` against `heuristic` | 0.935 | 0.907 to 0.961 | 500 | 9113 |
| Random Doubles | `tactician` against `foresight` | 0.575 | 0.527 to 0.624 | 500 | 7201 |
| Random Doubles | `tactician` against `search` | 0.668 | 0.621 to 0.715 | 500 | 7205 |
| Random Doubles | `tactician` against `heuristic` | 0.911 | 0.881 to 0.940 | 500 | 7202 |
| Random Doubles | `foresight` against `search` | 0.634 | 0.588 to 0.681 | 500 | 7001 |
| Random Doubles | `foresight` against `heuristic` | 0.893 | 0.861 to 0.925 | 500 | 7002 |
| Random Doubles | `search` against `heuristic` | 0.914 | 0.886 to 0.942 | 500 | 31 |
| Random Battle | `ace` against `strategist` | 0.609 | 0.573 to 0.644 | 1000 | 9811 |
| Random Battle | `ace` against `strategist`, again | 0.593 | 0.556 to 0.629 | 1000 | 9812 |
| Random Battle | `ace` against `tactician` | 0.619 | 0.572 to 0.667 | 500 | 9821 |
| Random Battle | `ace` against `foresight` | 0.802 | 0.763 to 0.842 | 500 | 9821 |
| Random Battle | `ace` against `heuristic` | 0.807 | 0.767 to 0.848 | 500 | 9821 |
| Random Battle | `strategist` against `tactician` | 0.580 | 0.532 to 0.629 | 500 | 9114 |
| Random Battle | `strategist` against `foresight` | 0.788 | 0.748 to 0.829 | 500 | 9114 |
| Random Battle | `strategist` against `heuristic` | 0.784 | 0.743 to 0.826 | 500 | 9114 |
| Random Battle | `tactician` against `foresight` | 0.721 | 0.676 to 0.766 | 500 | 7203 |
| Random Battle | `tactician` against `heuristic` | 0.808 | 0.766 to 0.850 | 500 | 7204 |
| Random Battle | `foresight` against `search` | 0.679 | 0.633 to 0.726 | 500 | 7003 |
| Random Battle | `search` against `heuristic` | 0.689 | 0.640 to 0.738 | 500 | 0 |

Two independently written agents played the same kind of pairs in Random Doubles, `ace` from seed 9821 and the
others from seed 8001:

| Match | Score | 95% interval | Pairs |
| --- | ---: | --- | ---: |
| `ace` against `poke-env` | 0.927 | 0.900 to 0.953 | 500 |
| `strategist` against `poke-env` | 0.930 | 0.904 to 0.956 | 500 |
| `tactician` against `poke-env` | 0.920 | 0.891 to 0.948 | 500 |
| `foresight` against `poke-env` | 0.926 | 0.899 to 0.953 | 500 |
| `search` against `poke-env` | 0.940 | 0.914 to 0.964 | 500 |
| `heuristic` against `poke-env` | 0.515 | 0.466 to 0.564 | 500 |
| `ace` against `showdown-brain` | 0.978 | 0.961 to 0.991 | 500 |
| `strategist` against `showdown-brain` | 0.978 | 0.961 to 0.991 | 500 |
| `tactician` against `showdown-brain` | 0.975 | 0.958 to 0.989 | 500 |
| `heuristic` against `showdown-brain` | 0.778 | 0.735 to 0.821 | 500 |

`poke-env` is the `SimpleHeuristicsPlayer` of [poke-env](https://github.com/hsahovic/poke-env) 0.17.0.
`heuristic` descends from it, so an even score is expected. `showdown-brain` is
[showdown-brain](https://github.com/Blueshadow0107/showdown-brain) at `a8b4e1a`, which rates positions
one turn ahead with a model learned from replays. Its published files lack its model of doubles
replies, so it treats replies as equally likely. It never Terastallizes. It also picked at random
in 9% of its choices, mostly when only one of its Pokémon was left. Both agents are too weak
to rank the searching opponents. No game against a strong human or a strong doubles engine has been
measured. All five searches assume random-battle levels and one of each species per team, so their
results do not carry over to other formats.

These games had no time limit, so the work per choice is fixed and the games repeat exactly. The
[platform record](platforms.md#porygon-play) lists decision times. In its matches against `strategist`, `ace` used 4.6% of
that opponent's computing time in Random Doubles and at most 4.8% in Random Battle. `strategist` uses about three times
the computing time of `tactician`. All three stop by themselves before the default limit of one second, so a
longer limit does not make them stronger. With the same short limit for both, `strategist` kept its lead
over `tactician` in Random Doubles from seed 9115:

| Limit per choice | Score | 95% interval | Pairs |
| ---: | ---: | --- | ---: |
| 50 ms | 0.647 | 0.586 to 0.708 | 300 |
| 100 ms | 0.643 | 0.584 to 0.703 | 300 |
| 250 ms | 0.663 | 0.602 to 0.725 | 300 |

To repeat a row, set its match and seed and run this in `play/`. Random Battle rows also need
`PLAY_STRENGTH_FORMAT=gen9randombattle`. Write `tactician@100:foresight@100` to give both sides
100 ms per choice. `PLAY_STRENGTH_RECEIPTS` names a directory for the result of every pair and the
choices of every game. The pair results behind the tables are in `play/evidence/strength`, and those of `ace` in
`play/evidence/unified`. A run plays on four threads unless `PLAY_STRENGTH_THREADS` says otherwise.

```sh
PLAY_STRENGTH_PAIRS=500 PLAY_STRENGTH_MATCHES=foresight:search PLAY_STRENGTH_SEED=7001 \
  cargo test --release --test strength -- --ignored --nocapture
```

Foul Play, an independent search bot for singles, played `ace` in Random Battle from seed 9841. The number in its name is
how many milliseconds it searches each imagined battle. Its default is 100:

| Match | Score | 95% interval | Pairs | CPU a choice, `ace` and Foul Play |
| --- | ---: | --- | ---: | ---: |
| `ace` against `foul-play-1` | 0.517 | 0.467 to 0.567 | 500 | 2.6 and 29.8 ms |
| `ace` against `foul-play-100` | 0.324 | 0.261 to 0.386 | 250 | 2.2 and 232.2 ms |

About 27 ms of each Foul Play choice is its Python, whatever it searches. It reads set statistics drawn from this
repository's own generator. Its search is timed, so its games do not repeat exactly. It runs in `tools/foul_play_rival.py`,
outside the program and its build. Name a Python 3.12 with `poke-engine` 0.0.48 in `PLAY_RIVAL_PYTHON` and the pinned
Foul Play checkout in `PLAY_RIVAL_FOUL`, then use `ace:foul-play-1` as the match.

The doubles agents run in `tools/doubles_rival.py`, in a Python process that reads only its own side's
channel. They are not part of the program or its build. Both are MIT licensed. Install `poke-env`
0.17.0 and `lightgbm` 4.7.0 in a Python 3.13 environment, name that Python in `PLAY_RIVAL_PYTHON` and
the showdown-brain checkout in `PLAY_RIVAL_BRAIN`, then use `tactician:poke-env` or
`tactician:showdown-brain` as the match.

The weights of `tactician` are in `play/src/planner/judge.rs`. They come from 3000 Random Doubles
games of `foresight` against itself, then 4000 of `tactician`. In games left out of the fit, their
mean log loss was 0.488. The weights that `search` and `foresight` use, set by hand, had 0.523. This
command plays the games again and prints the weights:

```sh
cargo test --release --lib fit_weights -- --ignored --nocapture
```

The network of `strategist` is `play/src/planner/strategist.net`, and `play/src/planner/net.rs` describes
its shape. It learned from 200000 Random Doubles games: 100000 of `tactician` against itself from game
1100000, and 100000 of an earlier network against itself from game 1300000. Both sides played with less
search than in a real battle, and one choice in thirty was random. Training saw both teams as they were.
In play the network only sees the teams the search imagines, so nothing hidden reaches it.

Each position is taught a mix of the final result and what two earlier networks expected of the
positions after it. In quick mirrored games against `tactician`, four networks taught on results alone
averaged 0.521 after 7000 games, 0.537 after 25000 and 0.563 after 100000. Six taught on the mix after
100000 averaged 0.596. `strategist` is the best of six networks that differ only in their random start.
It won that place on one set of battles and repeated the score on another.

The network of `ace` is `play/src/planner/mastermind.net`. It has the same shape and learned from 325000 games:
the 200000 above, 25000 of `strategist` from game 1600000, and 100000 of an earlier network from game
1700000. All were Random Doubles. The same network plays Random Battle.

Three commands repeat the process in the directory `PLAY_LEARN` names. The first plays the games of one
tape, the second trains a network and the third plays it, with the search of `ace`, against `tactician`:

```sh
PLAY_LEARN=DIR PLAY_LEARN_FIRST=1100000 PLAY_LEARN_GAMES=100000 \
  cargo test --release --lib learn::collect -- --ignored --nocapture
PLAY_LEARN=DIR PLAY_LEARN_TAPES=1100000.tape PLAY_LEARN_OUT=first PLAY_LEARN_SEED=1 \
  cargo test --release --lib learn::train -- --ignored --nocapture
PLAY_LEARN=DIR PLAY_LEARN_NETS=first PLAY_LEARN_PAIRS=1000 \
  cargo test --release --lib learn::screen -- --ignored --nocapture
```

`PLAY_LEARN_FORMAT=gen9randombattle` switches all three to Random Battle. `PLAY_LEARN_NET` names
the player of a new tape and `PLAY_LEARN_RIVAL` the one to play against, both `tactician` by default. A player is
`heuristic`, `tactician` or a network, and the network `ace` is the shipped one. A network plays with the search and
rules of `ace`. `NET@strategist` and `NET@mastermind` play it in those styles instead, with less search unless
`PLAY_LEARN_QUICK=0` is set for a match. `PLAY_LEARN_TEACHERS` names the networks whose expectations go into the mix.
Training reads positions by the rules of `ace`. `strategist.net` learned from an older reading, so these commands no
longer repeat it.
Training adds up in a different order on another number of threads, so it does not repeat to the bit.

## Records

A completed battle is saved to `${XDG_DATA_HOME:-~/.local/share}/porygon/human-play`, or to the
directory `--records` names. The record holds the format, engine revision, opponent, all seeds,
every submitted choice and the result, plus both packed teams when the format plays with supplied
teams (Champions). The service replays the battle before it reports the record
as verified. `porygon-play replay RECORD` repeats the check.

Records carry the population `human-play`. No training, evaluation or qualification command reads
that directory or this format.

## Structure

- `play/src/session.rs` owns the battle through the pinned Pikapro engine.
- `play/src/table.rs` runs one referee thread and one opponent thread per battle.
- `play/src/http.rs` serves the page and the [session contract](battle-contract.md#porygon-play-sessions).
- `play/src/planner.rs` holds the five searching opponents.
- `play/web/src` is the page, in plain TypeScript without a framework.
- `vendor/pkmn-ps` holds the [vendored client sources](../vendor/pkmn-ps/VENDORED.md) that read the
  protocol, track visible state and build choices.

`play` is its own Cargo workspace. Experiment manifests hash the root `Cargo.lock`, so the
service's dependencies must not change that file.

`play/web/src/decode.ts` checks what the service sends by hand. Its return types are generated from
Rust, so a missing field fails the build. A schema library such as Effect Schema would add far more
code to the page than the checks it replaces.

Buildlib runs the build from `tasks/tasks.xsh`. Rolldown and Lightning CSS bundle the page. xts, the
fleet's TypeScript compiler, cannot compile `pkmn/ps` yet because its grammar is too small. The
fleet's Rolldown fork has no native command line, so the build uses the npm package, which needs
Node. The finished program needs neither.

When online, the page loads Pokémon sprites, type icons and field backgrounds from Showdown's public
servers. Those images are not covered by the MIT license of its code, so the repository and program
do not contain them. When they cannot be fetched, the page draws its own figures from species and
type instead. Sounds are not played.

## Known limits

- Champions doubles and singles are offered in both pinned regulations (M-C and M-D), beside
  `gen9randomdoublesbattle` and `gen9randombattle`. Best-of-3 tournament formats are refused: Play
  is a single ranked-style battle, never a series. The
  [compatibility matrix](qualification.md#porygon-play-compatibility) shows what other formats lack.
- There is no team builder in the page yet: teams enter as a Showdown text export or packed team,
  by `--team` or by pasting. Species, move and item pickers are not offered.
- An unfinished battle is lost when the service stops.
- The type matchups in the page's tooltips use the type chart, Terastallization and the abilities it
  knows. They are not damage estimates.
- Every tooltip opens on hover. The keyboard reaches those of controls, Pokémon and conditions, and a
  touch screen shows few of them.

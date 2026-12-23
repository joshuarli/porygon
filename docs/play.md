# Porygon Play

Porygon Play is a local battle against Porygon in your browser. You control both of your active
Pokémon in Generation 9 Random Doubles, and both teams are new every battle.

## Commands

| Command | Effect |
| --- | --- |
| `make play` | Builds what is out of date, starts the service on a free loopback port, opens the browser and starts a battle |
| `make play SEED=42` | Fixes the first battle. Every later battle uses a fresh seed |
| `make play AGENT=max-power` | Picks another opponent |
| `make play BUDGET_MS=200` | Limits how long `search`, `foresight`, `tactician`, `strategist` or `mastermind` thinks about one choice |
| `make play ARGS="--no-open --port 8080"` | Passes any other option of the program |
| `play/target/release/porygon-play review RECORD` | Shows a saved battle and [reviews](#reviews) it |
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
| `mastermind` | Plays like `strategist`, but its imagined battles follow more of the rules, such as which move a Choice item locks and when Fake Out works. It rates each position again one simple turn later, and has its own network |
| `strategist` (default) | Plays like `tactician`, but you search in three of every four battles it imagines. A small neural network rates the position from the sets and condition of every Pokémon on both teams |
| `tactician` | Plays like `foresight`, but you expect its plans when you search. It imagines one turn and rates the position with weights fitted to the results of its own games |
| `foresight` | Plays like `search`, but in half of the imagined battles you search for your own best reply too |
| `search` | Tries every joint action of its two active Pokémon in the same imagined battles, up to three turns ahead. It draws your hidden sets from the format's own generator |
| `heuristic` | Scores each active Pokémon's moves and switches on its own by type and estimated damage |
| `max-power` | Uses the strongest move against a random foe |
| `random` | Picks a random legal action |

Each opponent reads only its own side's Showdown channel, as a player would. None of them is the
Gen 9 OU singles champion, which does not play doubles.

Mirrored games gave these scores. A pair is one seed and its two teams, played once each way round.
The interval treats the pair as the unit, since its two games share their teams.

| Format | Match | Score | 95% interval | Pairs | Seed |
| --- | --- | ---: | --- | ---: | ---: |
| Random Doubles | `mastermind` against `strategist` | 0.652 | 0.607 to 0.698 | 500 | 9130 |
| Random Doubles | `mastermind` against `strategist`, again | 0.676 | 0.628 to 0.725 | 500 | 9131 |
| Random Doubles | `mastermind` against `tactician` | 0.774 | 0.733 to 0.816 | 500 | 9132 |
| Random Doubles | `mastermind` against `foresight` | 0.774 | 0.732 to 0.817 | 500 | 9132 |
| Random Doubles | `mastermind` against `search` | 0.823 | 0.785 to 0.862 | 500 | 9132 |
| Random Doubles | `mastermind` against `heuristic` | 0.947 | 0.921 to 0.970 | 500 | 9132 |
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
| Random Battle | `mastermind` against `strategist` | 0.604 | 0.554 to 0.654 | 500 | 9133 |
| Random Battle | `strategist` against `tactician` | 0.580 | 0.532 to 0.629 | 500 | 9114 |
| Random Battle | `strategist` against `foresight` | 0.788 | 0.748 to 0.829 | 500 | 9114 |
| Random Battle | `strategist` against `heuristic` | 0.784 | 0.743 to 0.826 | 500 | 9114 |
| Random Battle | `tactician` against `foresight` | 0.721 | 0.676 to 0.766 | 500 | 7203 |
| Random Battle | `tactician` against `heuristic` | 0.808 | 0.766 to 0.850 | 500 | 7204 |
| Random Battle | `foresight` against `search` | 0.679 | 0.633 to 0.726 | 500 | 7003 |
| Random Battle | `search` against `heuristic` | 0.689 | 0.640 to 0.738 | 500 | 0 |

Two independently written agents played the same kind of pairs in Random Doubles from seed 8001:

| Match | Score | 95% interval | Pairs |
| --- | ---: | --- | ---: |
| `mastermind` against `poke-env` | 0.932 | 0.907 to 0.957 | 500 |
| `strategist` against `poke-env` | 0.930 | 0.904 to 0.956 | 500 |
| `tactician` against `poke-env` | 0.920 | 0.891 to 0.948 | 500 |
| `foresight` against `poke-env` | 0.926 | 0.899 to 0.953 | 500 |
| `search` against `poke-env` | 0.940 | 0.914 to 0.964 | 500 |
| `heuristic` against `poke-env` | 0.515 | 0.466 to 0.564 | 500 |
| `mastermind` against `showdown-brain` | 0.975 | 0.958 to 0.989 | 500 |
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
[platform record](platforms.md#porygon-play) lists decision times. `strategist` uses about three times
the computing time of `tactician`. Both stop by themselves before the default limit of one second, so a
longer limit does not make them stronger. With the same short limit for both, `strategist` kept its lead
over `tactician` in Random Doubles from seed 9115:

| Limit per choice | Score | 95% interval | Pairs |
| ---: | ---: | --- | ---: |
| 50 ms | 0.647 | 0.586 to 0.708 | 300 |
| 100 ms | 0.643 | 0.584 to 0.703 | 300 |
| 250 ms | 0.663 | 0.602 to 0.725 | 300 |

`mastermind` has not been matched under a short limit yet, so it is not the default.

To repeat a row, set its match and seed and run this in `play/`. Random Battle rows also need
`PLAY_STRENGTH_FORMAT=gen9randombattle`. Write `tactician@100:foresight@100` to give both sides
100 ms per choice. `PLAY_STRENGTH_RECEIPTS` names a directory for the result of every pair and the
choices of every game. The pair results behind the tables are in `play/evidence/strength`.

```sh
PLAY_STRENGTH_PAIRS=500 PLAY_STRENGTH_MATCHES=foresight:search PLAY_STRENGTH_SEED=7001 \
  cargo test --release --test strength -- --ignored --nocapture
```

The outside agents run in `tools/doubles_rival.py`, in a Python process that reads only its own side's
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

The network of `mastermind` is `play/src/planner/mastermind.net`. It has the same shape and learned from 325000
games: the 200000 above, 25000 of `strategist` from game 1600000, and 100000 of an earlier `mastermind`
network from game 1700000. Three earlier networks set the expectations in its mix.

Three commands repeat the process in the directory `PLAY_LEARN` names. The first plays the games of one
tape, the second trains a network and the third plays it against `tactician`:

```sh
PLAY_LEARN=DIR PLAY_LEARN_FIRST=1100000 PLAY_LEARN_GAMES=100000 \
  cargo test --release --lib learn::collect -- --ignored --nocapture
PLAY_LEARN=DIR PLAY_LEARN_TAPES=1100000.tape PLAY_LEARN_OUT=first PLAY_LEARN_SEED=1 \
  cargo test --release --lib learn::train -- --ignored --nocapture
PLAY_LEARN=DIR PLAY_LEARN_NETS=first PLAY_LEARN_PAIRS=1000 \
  cargo test --release --lib learn::screen -- --ignored --nocapture
```

`PLAY_LEARN_FORMAT=gen9randombattle` switches all three to Random Battle. `PLAY_LEARN_NET` names
the network that plays the games of a new tape. `PLAY_LEARN_TEACHERS` names the networks whose
expectations go into the mix, and `PLAY_LEARN_RIVAL` a network or `heuristic` to play against instead of `tactician`.
Training adds up in a different order on another number of threads, so it does not repeat to the bit.

## Records

A completed battle is saved to `${XDG_DATA_HOME:-~/.local/share}/porygon/human-play`, or to the
directory `--records` names. The record holds the format, engine revision, opponent, all seeds,
every submitted choice and the result. The service replays the battle before it reports the record
as verified. `porygon-play replay RECORD` repeats the check.

Records carry the population `human-play`. No training, evaluation or qualification command reads
that directory or this format.

## Reviews

"Review battle" appears when a battle ends. Porygon goes through your decisions one by one and
estimates your chance of winning after what you did and after up to three other joint actions. Step
through them with the chart, or with Previous and Next. The page shows the position as you saw it.
`porygon-play review RECORD` does the same for a saved battle, after checking that it replays.

An estimate is the mean over 400 imagined battles that start from your view of the position. The
review never reads the opponent's hidden team, even though the battle is over. It says so when
another action comes out at least five points better, and when a Pokémon faints far more often after
one action than after the other. The same record always gets the same review.

These are estimates, and they can be wrong:

- Both sides play on as Porygon would. A plan that Porygon does not see gets no credit.
- The search picks the best of many actions, so its own favorite looks slightly too good.
- Differences below two points are shown as about the same. They are mostly sampling luck.

The chances were compared with results in two sets of 200 Random Doubles battles from seed 5000000. The
`heuristic` set is older: it was reviewed by the `mastermind` of `eece01b`, before it looked a turn further.
`mastermind` was the opponent in both. The player was `mastermind` too, or the much weaker
`heuristic`. Each cell gives how often the player won after the decisions with that estimate:

| Estimate | `mastermind` won | `heuristic` won |
| --- | ---: | ---: |
| 0 to 10% | 2.9% of 523 | 0.4% of 1120 |
| 10 to 20% | 13.8% of 261 | 2.2% of 370 |
| 20 to 30% | 27.8% of 316 | 3.8% of 339 |
| 30 to 40% | 32.8% of 335 | 7.8% of 281 |
| 40 to 50% | 39.0% of 374 | 14.8% of 250 |
| 50 to 60% | 53.0% of 449 | 21.4% of 140 |
| 60 to 70% | 61.4% of 440 | 40.0% of 70 |
| 70 to 80% | 67.1% of 319 | 48.6% of 35 |
| 80 to 90% | 76.5% of 285 | 82.8% of 29 |
| 90 to 100% | 96.7% of 551 | 100.0% of 76 |

For a player as strong as Porygon the estimates are two to eight points too hopeful above 30%. For
a weaker player they are far too hopeful, because that player does not play on as Porygon would. Read
them as what the position is worth, not as how often you will win from it. The mean squared errors
were 0.163 and 0.080. The second is lower only because most of those battles were clearly lost.

Decisions of one battle share its result, so each row is less certain than its count suggests. No
battle of a person has been measured, and neither has Random Battle. This command repeats the first
column, and `PLAY_REVIEW_PLAYER=heuristic` the second:

```sh
PLAY_REVIEW_FIRST=5000000 PLAY_REVIEW_BATTLES=200 \
  cargo test --release --test review calibration -- --ignored --nocapture
```

A review is not saved. Reviewed records stay in the `human-play` population, and nothing learns
from them.

## Structure

- `play/src/session.rs` owns the battle through the pinned Pikapro engine.
- `play/src/table.rs` runs one referee thread and one opponent thread per battle.
- `play/src/review.rs` replays a finished battle and asks the planner about each decision.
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

- Only `gen9randomdoublesbattle` and `gen9randombattle` are offered. The
  [compatibility matrix](qualification.md#porygon-play-compatibility) shows what other formats lack.
- An unfinished battle is lost when the service stops.
- The page gives no type effectiveness hints.

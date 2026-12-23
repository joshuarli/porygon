# Porygon Play

Porygon Play is a local battle against Porygon in your browser. You control both of your active
Pokémon in Generation 9 Random Doubles, and both teams are new every battle.

## Commands

| Command | Effect |
| --- | --- |
| `make play` | Builds what is out of date, starts the service on a free loopback port, opens the browser and starts a battle |
| `make play SEED=42` | Fixes the first battle. Every later battle uses a fresh seed |
| `make play AGENT=max-power` | Picks another opponent |
| `make play BUDGET_MS=200` | Limits how long `search`, `foresight` or `tactician` thinks about one choice |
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
| `search` (default) | Tries every joint action of its two active Pokémon in the same imagined battles, up to three turns ahead. It draws your hidden sets from the format's own generator |
| `foresight` | Plays like `search`, but in half of the imagined battles you search for your own best reply too |
| `tactician` | Plays like `foresight`, but you expect its plans when you search. It imagines one turn and rates the position with weights fitted to the results of its own games |
| `heuristic` | Scores each active Pokémon's moves and switches on its own by type and estimated damage |
| `max-power` | Uses the strongest move against a random foe |
| `random` | Picks a random legal action |

Each opponent reads only its own side's Showdown channel, as a player would. None of them is the
Gen 9 OU singles champion, which does not play doubles.

Mirrored games gave these scores. Both sides played each pair of teams once.

| Format | Match | Score | 95% interval | Games | Seed |
| --- | --- | ---: | --- | ---: | ---: |
| Random Doubles | `tactician` against `foresight` | 0.575 | 0.544 to 0.605 | 1000 | 7201 |
| Random Doubles | `tactician` against `search` | 0.668 | 0.638 to 0.696 | 1000 | 7205 |
| Random Doubles | `tactician` against `heuristic` | 0.911 | 0.892 to 0.927 | 1000 | 7202 |
| Random Doubles | `foresight` against `search` | 0.634 | 0.604 to 0.663 | 1000 | 7001 |
| Random Doubles | `foresight` against `heuristic` | 0.893 | 0.872 to 0.911 | 1000 | 7002 |
| Random Doubles | `search` against `heuristic` | 0.914 | 0.895 to 0.930 | 1000 | 31 |
| Random Battle | `tactician` against `foresight` | 0.721 | 0.692 to 0.748 | 1000 | 7203 |
| Random Battle | `tactician` against `heuristic` | 0.808 | 0.782 to 0.831 | 1000 | 7204 |
| Random Battle | `foresight` against `search` | 0.679 | 0.649 to 0.707 | 1000 | 7003 |
| Random Battle | `search` against `heuristic` | 0.687 | 0.658 to 0.715 | 1000 | 0 |

The scores compare Porygon's own agents. No game against a strong human or another doubles engine
has been measured. All three searches assume random-battle levels and one of each species per team, so their
results do not carry over to other formats.

In the row with seed 7201 the 95th percentile of decision times was 271 ms for `tactician` and 515 ms
for `foresight`. In the row with seed 7001 it was 211 ms for `foresight` and 132 ms for `search`. Both
ran without a time limit on an 18-thread Apple silicon Mac that was busy with other work, more so in
the first.

To repeat a row, set its match and seed and run this in `play/`. Random Battle rows also need
`PLAY_STRENGTH_FORMAT=gen9randombattle`.

```sh
PLAY_STRENGTH_EPISODES=500 PLAY_STRENGTH_PAIRS=foresight:search PLAY_STRENGTH_SEED=7001 \
  cargo test --release --test strength -- --ignored --nocapture
```

The weights of `tactician` are in `play/src/planner/judge.rs`. They come from 3000 Random Doubles
games of `foresight` against itself, then 4000 of `tactician`. In games left out of the fit, their
mean log loss was 0.488. The weights that `search` and `foresight` use, set by hand, had 0.523. This
command plays the games again and prints the weights:

```sh
cargo test --release --lib fit_weights -- --ignored --nocapture
```

## Records

A completed battle is saved to `${XDG_DATA_HOME:-~/.local/share}/porygon/human-play`, or to the
directory `--records` names. The record holds the format, engine revision, opponent, all seeds,
every submitted choice and the result. The service replays the battle before it reports the record
as verified. `porygon-play replay RECORD` repeats the check.

Records carry the population `human-play`. No training, evaluation or qualification command reads
that directory or this format.

## Structure

- `play/src/session.rs` owns the battle through the pinned Pikapro engine.
- `play/src/table.rs` runs one referee thread and one opponent thread per battle.
- `play/src/http.rs` serves the page and the [session contract](battle-contract.md#porygon-play-sessions).
- `play/src/planner.rs` holds the three searching opponents.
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

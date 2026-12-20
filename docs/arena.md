# Offline Gen 9 OU arena

The frozen population consists of random-v0, heuristic-v2, the 892239c
calibrated model, search-duel-v1 (4,2) and the separate GPL-3.0
[Foul Play checkout](https://github.com/pmariglia/foul-play/tree/8f541f80f91f960603673796559f796b10ccf0fb).
Use the [isolated CPython environment and calibrated model recipe](intelligence-loop.md).
Keep Foul Play outside this repository. The bridge uses upstream standard
mode, protocol updates, set sampling, state conversion, poke-engine 0.0.48
MCTS and final policy selection. It calls the single worker inline.
Generated sets and their empirical move frequencies replace live datasets.
This measures this offline configuration only.

From the primary checkout with FOUL set to the clean pinned checkout,
run the following. The profile example verifies the roster splits.
Use a fresh directory per policy and schedule. Replace heuristic with
random, search or knowledge:calibrated for the other challengers.

```sh
export PATH="$PWD/.work/tmp/fp-env/bin:$PWD/target/release:$PATH"
export PYTHONPATH="$FOUL" PYTHONHASHSEED=1
cargo build --release --locked -p porygon --bins --examples
porygon gen-teams 72000 4096 prior
target/release/examples/profile
target/release/examples/arena heuristic prior 5 250 16000000 24 bounded
target/release/examples/arena heuristic prior 20 0 17000000 8 open
porygon verify bounded
porygon verify open
target/release/examples/compare bounded/pairs.tsv
```

The first number after prior is milliseconds per Foul Play MCTS sample
(one or two samples). The second caps each decision in milliseconds,
with zero disabling the comparison cap. Native single-thread elapsed time
upper-bounds its CPU consumption. Python measures process CPU including
the inline search. Timers exclude transport and startup. The common ceiling
allows unequal spending. A 15-second worker alarm guards stalled decisions.
Python sampling resets to seed 1 at preview. Wall-clock MCTS can choose
differently across runs. Replay the captured tapes for exact outcomes.

Pikapro sends the player's log and private request with an increasing
request ID. It validates choices and replays the full canonical tape before
writing experimental shards. A protocol error, refused choice, timeout or
replay failure invalidates the run. Only a complete schedule gets pairs.tsv.
A second receipt argument to compare computes a paired difference with
the same opponent and seed schedule. Never pool the two budgets.

| Challenger | 5 ms sample, 250 ms ceiling | 20 ms sample, uncapped |
|---|---:|---:|
| Random | 0/48 | 1/16 |
| Heuristic | 7/48 | 3/16 |
| Calibrated | 6/48 | 2/16 |
| Duel | 6/48 | 1/16 |

All 256 games replayed. The paired 95% Hoeffding radii are 27.72 and
48.02 percentage points respectively before clipping. Calibrated minus
heuristic scored −2.08 points [−57.53, +53.36] and −6.25 [−100, +89.78].
These small samples establish no transfer. Foul Play warned about reverse
damage inference, Illusion and Future Sight tracking. On seed 16000021
with duel in P1 it defaulted a Moltres party lookup to the active Pokémon.
The recorded result includes that decision. Adjudication and tape replay
do not validate the opponent's inferred state.

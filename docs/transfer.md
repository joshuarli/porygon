# Gen 9 OU policy transfer protocol

Use the frozen epoch 64 mean from `cargo run --release --offline --locked
--example evolve > models`. Save the first and last lines separately as
`early` and `final`. SHA-256 of the complete training output is
`693f5089a346e2d04efd405f3febb4bbc8b3bf8aa617d591743cbe6d9b8d1fd1`.
No validation-based checkpoint selection. Each generation ranks 24
antithetic perturbations by terminal points on the same 48 new team pairs
in both seats against the previous mean or heuristic. Average the best
six. The 147,456 ephemeral battles are replay checked and excluded from
the experience corpus. Training excludes every roster with at least
three species of base Speed 100 or higher. The policy uses approximate
damage, type exposure, speed, HP, hazards, Tera and switching features
on the player view. Zero coefficients retain heuristic-v2's decision.
The RL dev dependency changes Cargo.lock and thus manifest identities.
Keep earlier receipts and calibrated models with their original revision.

## Fixed test

Follow the [arena recipe](arena.md) with the same 4096-team prior.
Run heuristic and linear:final on both schedules, plus linear:early on
simple. Use new output directories and verify every tape.

* 4096 pairs from 36044800 against simple, Pikapro's poke-env port with
  setup and request Tera enabled, sample argument 1.
* 1024 pairs from 39321600 against the isolated Foul Play adapter at
  5 ms per sample in eight consecutive 128-pair blocks per policy.

Use a 250 ms common decision ceiling. Actual CPU spend differs. Freeze
the schedule regardless of outcomes. A missing pair invalidates a test.
Check sorted six-species rosters against training and prior. No mask
mirrors within these ranges. Treat each seed as one independent draw,
averaging the two seat scores with half credit for draws.

Require at least three percentage points of mean gain over heuristic
on **each** opponent and a positive simultaneous lower bound on each.
Also require positive lower bounds against early on simple and against
heuristic on the simple subset where either team meets the excluded
speed criterion. Use four one-sided tests at 0.0125 each. For paired
difference X in [−1,1] and proposed upper null mean d, average the 99
products over seeds of 1 + (k/100)(X−d)/(1+d), k=1..99.
Under independent draws with mean at most d, each product is nonnegative
with expectation at most one. Reject at 80 by Markov's inequality.
Invert by bisection. Also report the existing paired Hoeffding intervals.
These tests assume representative pseudorandom draws and independent
match noise. They cover this generator and these opponent configurations
only. Beating guided search, ladder transfer and equal spending are
separate questions.

## Reproduction

Use the pinned offline environment and prior from [arena.md](arena.md).
Run from the checkout root. Set PRIOR to the prior directory. The code
and opponent identities are fixed in the transfer example. Use f47188a
for the arena if its source changes later. The earlier 2169179 adapter
stopped at seed 36044915 on a switch refused under a hidden trap.
Discard its partial runs. The correction asks the native policy again
only after revealing the refused action, as in Runner.

```sh
set -eu
cargo build --release --offline --locked -p porygon --bins --examples
export PATH="$PWD/target/release/examples:$PWD/target/release:$PATH"
mkdir validation
evolve > validation/models
head -1 validation/models > validation/early
tail -1 validation/models > validation/final
cmp validation/final crates/porygon/tests/fixtures/epoch64.txt
run_block() {
    challenger=$1
    if test "$1" != heuristic; then challenger="linear:validation/$1"; fi
    out="validation/$2$1"
    arena "$challenger" "$3" "$4" 250 "$5" "$6" "$out"
    porygon verify "$out"
}
for name in heuristic early final; do
    run_block "$name" simple simple 1 36044800 4096
done
for i in 0 1 2 3 4 5 6 7; do
    set -- heuristic final
    if test "$((i % 2))" = 1; then set -- final heuristic; fi
    for name do
        run_block "$name" "fp$i" "$PRIOR" 5 "$((39321600 + i * 128))" 128
    done
done
transfer validation
```

The measured run parallelized the eight Foul Play blocks, alternating
which policy went first. The opponent uses timed MCTS. Exact outcomes
can vary on rerun. The transfer reader requires all 19 complete receipts,
checks each seat against its checksummed shard, reconstructs roster
splits and fails if any of the four gates misses. Retain the independent
replay check above.

For exploratory ablations run the following in the same shell.
Each variant zeroes one coefficient group without refitting.

```sh
for group in moves tera switches all; do
    evolve "$group" > "validation/$group"
    run_block "$group" simple simple 1 36044800 4096
    compare validation/simplefinal/pairs.tsv "validation/simple$group/pairs.tsv"
done
```

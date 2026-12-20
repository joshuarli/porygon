# Native projection against the frozen Foul Play v4 pilot

## Fixed protocol

Use the standalone Rust search probe, native arm64 macOS, Gen 9 OU
Sets, both seats with the same team draw and chance seed. Preserve
the [v4 opponent](laboratory.md), pinned Foul Play 8f541f80,
poke-engine 0.0.48, 4096-team prior from 72000, one thread, 5 ms
per sample, 250 ms decision ceiling. No changes to its adapter,
inference, team selection, decision rules or search budget. Exclude
pilot draws from 229376000. Two fresh contiguous windows each have
192 pairs from 232652800 and 235929600, eight blocks of 24 pairs per
window. Complete both regardless of score. No optional stopping,
replacement draws, aborted games, refused choices scored as losses
or missing pairs. A failed block invalidates the comparison.

Require each window to score at least 35% and the combined two-sided
95% Hoeffding lower bound to exceed 35%. Use one observation per
seed, the mean of the two seat scores, half credit for draws. The
radius is sqrt(ln(40)/(2 × 384)). Assume independent draws. Exclude
mask mirrors, audit unordered rosters and verify every game. A single
fixed combined test addresses the score target. This is an experimental
offline benchmark, with no matched CPU, parity, generalization or
production qualification implied.

Porygon samples three opponent registrations per decision from its
own species prior filtered by revealed moves, ability, item and Tera
type. It projects the player's own request and public board into
[MIT poke-engine v0.0.48](https://github.com/pmariglia/poke-engine/tree/bcf13823abc162a608e187b26bbf683f759f385e).
Allocate 3000 MCTS iterations per sample. Filter the root by shown
actions, pool normalized visit counts and choose the maximum.
Exchange48 handles unsupported projections. Pikapro adjudicates and
replays the games. The competitor uses the same MCTS library. No
Foul Play code, internal state or decisions are supplied to the
challenger. Neither the prior nor the learned fallback is trained
on these schedules. The donor samples chance internally, so exact
game reproduction requires tapes. Fixed work does not fix decisions.

## First trial at a540bdf

The initial pilot scored 46/96 at 229376000 before stricter move
and identifier checks. The frozen 3000-iteration trial scored
159/384 and 153/384. Its combined 312/768 (40.625%) had paired
95% Hoeffding interval 33.69–47.56%, failing the confidence gate.
All games replayed. Three output names collided with build logs before
any game was created. Moving those logs allowed the original three
blocks to start with their assigned seeds. No game was discarded.

There were 19090 searched and 449 fallback non-preview decisions
with multiple choices. Searches also covered all 768 previews. The
arena recorded 223.049 s of challenger decision wall time and 485.699 s
of rival process CPU time. The adapter emitted 82 inference and one
protocol warning lines. This evidence does not resolve those warnings.

## Second trial protocol

Increase only the per-sample budget to 7000 iterations. Keep the
same 3 samples, challenger logic, opponent, prior, timer ceilings,
two-seat schedule and scoring. Use two fresh windows starting at
239206400 and 242483200, each with eight 40-pair blocks. Finish both,
including failures. Evaluate this configuration separately from the
first. Require at least 35% per window and a combined Hoeffding lower
bound above 35%, now with radius sqrt(ln(80)/(2 × 640)) to cover
both fixed tests at 95% family confidence. No pooling across budgets.

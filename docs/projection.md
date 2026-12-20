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

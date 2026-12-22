# Observation-conditioned reconstruction experiment

Pikapro `bd86e0728a719207e564e6a3e05baf08c35d5f27` exposes no
arbitrary mid-battle constructor. In `crates/pikapro/src/battle.rs`,
`Battle::new()` takes teams and `Battle::fork()` clones a complete
battle. The immutable state view omits pending choices, requests,
the resolution queue and RNG. The public tracker also omits hidden
effects such as Choice lock. A valid continuation needs a supported
import interface, predictions for hidden effects and phase checks.
Never fork the authoritative battle for search.

The reconstruction example checks Gen 9 OU team preview. Each proposal
uses the player's registration, independently sampled sets conditioned
on the visible species and gender, and a separate RNG stream. The validator
must accept the teams without normalization and the resulting public
tracker and own request must match. No mid-turn state is imported.

The evaluator alone compares the species prior (4096 teams, seeds
72000–76095) against the actual opponent's registration at 512 fresh
seeds from 163840000. Set identity ignores gender and move order. All
512 single preview proposals matched the observation. The prior contained
3049/3072 true sets, with all six present for 489 teams. Mean inverse
concentration over unique sets was 6.39236 and multiclass Tera Brier score
was 0.45748. These describe the synthetic prior at preview only.

Given true set mass p, three independent draws include it with probability
1−(1−p)³. Grouping identical sets contiguously and taking three equally
spaced points with a single uniform offset gives min(3p,1). Averaged over
the evaluator's true sets, these are 46.73% and 55.84%. The three draws
are dependent. No continuation or posterior calibration follows from
this calculation. The arena uses independent offsets per species, a
fresh fourth attempt and the same full replay checks. It can stop before
three draws. At seed 167116800 against Simple, four blocks of 32 pairs,
guided-strata searched 3324/5479 strategic decisions versus 3322/5470
for guided-seeds. Scores were 182 vs 184 per 256, inconclusive. Extra
preview diversity alone did not resolve later particle loss.

Run `cargo run --offline --locked --example reconstruct` and `cargo test --offline --locked --example reconstruct`. The test accepts the matching synthetic preview and rejects a different roster, a conflicting own registration and a non-preview request. It does not establish observation isolation across hidden sets or continuation equivalence. No performance, calibration or search-strength result is implied.

## First observed turn

Use 512 fresh Sets seeds 330956800–330957311. Generate the P2 team
with the opponent mask. Both players use the native heuristic on
their own observations with separate agent streams. Score P1's
beliefs only. Draw three independent teams at preview from the
4096-team prior, using the match seed directly for the proposal RNG.
Replay each particle through the first turn, including replacements
and waits, with 48 attempts per transition and accepted seed reuse.
Require exact player logs and own requests. Do not replenish lost
particles. At turn two, run the guided-seeds selector on surviving
particles and check the selected choice against actual legality.

The evaluator aligns registrations by base species because a preview
can hide a form. A true set still requires the exact form and all
other canonical fields. Score Tera with the empirical frequencies
among surviving teams. Exclude empty beliefs from prediction scores
and count those failures in coverage. The matched preview row uses
the initial particles only for the same games that have survivors.

| Stage | Games with proposals | True sets represented | Tera Brier |
| --- | ---: | ---: | ---: |
| Preview | 512 | 1402/3072 | 0.608435 |
| Matched preview | 351 | 989/2106 | 0.610109 |
| Turn two | 351 | 843/2106 | 0.679830 |

Only 351/512 games retained any proposal. The selector returned
345 legal choices across 503 strategic requests using 99905 simulations.
On matched games set coverage fell and Tera loss rose. The smaller
sample of surviving particles can raise loss even if conditioning is
informative. These scores measure attrition without refills. The
full-prior preview score above uses a different estimator. Do not
infer playing strength or matched CPU from this experiment.

The refill control starts from those same survivors. Draw up to four
fresh proposals using the turn-two view, keeping at most three total.
Replay each from preview through every observation with the same
48-attempt limit and accepted seed cache. The two searches start with
the same RNG state. Across the 351 matched games the replenished pool
represented 984/2106 true sets with Tera Brier 0.612087. Across all
433 games with a replenished or surviving pool, it represented
1196/2598 with Brier 0.627320. Refills restored coverage in 82 games.
Search returned 425 legal choices on the same 503 strategic requests
and used 152562 simulations. The extra work and changing number of
particles prevent attributing the gain to better calibration alone.

```sh
cargo test --offline --locked --release -p porygon --example arena -- --include-ignored --nocapture
```

### Holding particle count fixed

For each of the 351 games with survivors, let k be the surviving
count. Average the score of every k-subset of the three preview
proposals before averaging across games. This control represents
829/2106 true sets in expectation with Tera Brier loss 0.697162.
The survivors represented 843/2106 with loss 0.679830. The paired
loss difference was −0.017331 (standard error 0.008115 across seeds).
Thus the filter helped slightly at equal count on these games.
Losing particles explains the deterioration relative to the complete
preview pool. This says nothing about the 161 games with no survivors
or about equal-compute playing strength. The same arena test above
prints the count-matched control.

## Separating cached random seeds and teams

Freeze a paired development screen of guided-reuse versus guided-seeds.
Both retain a fork seed that reproduced each observation. Reuse also
uses the last accepted synthetic team for the first refill attempt
when the particle set is empty. Both use the same conditional replay
checks, 48 attempts per transition proposal and six-request rollouts.
These policies are separate from the Visits projection.

On [calibration draws](../probes/search/evidence/reuse) of 16 Sets
pairs starting at 422707200 against Simple, Reuse and Seeds spent
1.663 and 1.666 decision CPU seconds. Against v9 at 425984000 they
spent 2.149 and 2.298 seconds. The latter ratio of 0.935 is outside
tolerance. Keep both calibration samples out of the analysis. All
128 games replayed. Keep the identical work limits for both arms.

| Window | Opponent | First seed | Blocks | Pairs per block |
| --- | --- | ---: | ---: | ---: |
| a | Simple | 429260800 | 32 | 128 |
| b | Simple | 432537600 | 32 | 128 |
| c | v9 | 435814400 | 16 | 16 |
| d | v9 | 439091200 | 16 | 16 |

For each window, block and team pair run both strategies in both
seats. Alternate the order of the two strategies between blocks.
Use four workers. Charge process CPU from the start of each strategy
step through retries, including updates while waiting. Rendering,
adjudication, rival decisions and tape verification are excluded.
Require Reuse / Seeds native CPU in [0.95, 1.05] in every window.
The gate compares the two guided strategies. Simple's rival_us is
elapsed time. V9's is child process CPU. Neither rival sets the
spending target.

Use every scheduled score with half for draws. Check distinct
species rosters against the prior, calibration and all four windows.
For each opponent pool its two windows and take the difference of
seat-averaged scores within each seed. Require both one-sided
[mixture bounds](transfer.md) to be positive at threshold 40 for
family error at most 5%. Use the 250 ms cap, 5 ms v9 samples
and previous [arena setup](arena.md). For each block choose the
first seed and size above, a zero-based two-digit block index
and either simple or v9:$PRIOR. The measured probe takes the place
of the arena executable.

```sh
d="$raw/$window$index-$policy"
"$s" "$policy" "$peer" 5 250 "$((first+i*size))" "$size" "$d" 2>"$d.log"
porygon verify "$d"
awk 'BEGIN{OFS="\t";print "seed","seat","winner","native_ns","rival_us"}
/^strategy_cpu_ns /{cpu+=$2}
/ turns native_wall_us=/{split($7,t,"=");print $1,$2,tolower($3),cpu,t[2];cpu=0}' "$d.log" >"$d/cpu.tsv"
target/release/examples/transfer guided "$raw"
```

### Common-draw results

**Reuse did not clear the improvement gate.** At 2619d43 all 34816
games completed and replayed, with no draws or replacements. All
four spending ratios passed. The check found 21568 distinct species
rosters including the prior and calibration. Both simultaneous lower
bounds include losses. Keep the two strategies as development controls.

| Opponent | Reuse | Seeds | Difference in points per 100 games | Lower bound |
| --- | ---: | ---: | ---: | ---: |
| Simple | 11920/16384 (72.75%) | 11869/16384 (72.44%) | +0.31 | −0.76 |
| V9 | 268/1024 (26.17%) | 279/1024 (27.25%) | −1.07 | −6.06 |

| Window | Reuse wins | Seeds wins | Reuse CPU s | Seeds CPU s | Ratio | Rival s against Reuse / Seeds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| a | 5896 | 5890 | 635.444 | 634.818 | 1.0010 | 0.310 / 0.315 wall |
| b | 6024 | 5979 | 624.078 | 619.790 | 1.0069 | 0.299 / 0.300 wall |
| c | 141 | 138 | 47.016 | 48.571 | 0.9680 | 394.495 / 402.948 CPU |
| d | 127 | 141 | 48.881 | 49.616 | 0.9852 | 404.252 / 409.961 CPU |

The [block ledger](../probes/search/evidence/reuse/blocks.tsv)
summarizes stderr on a busy macOS arm64 M5 Max. Peak block RSS was
11894784 bytes against Simple and 86278144 against v9. The rival
logged 50 and 46 empty intersections respectively against Reuse and
Seeds and no other warning lines. No strategic search failure was
logged. A failed replay proposal is a rejected hypothesis within a
game. All recorded games passed replay.

| Opponent | Policy | Cached team accepted / tried | Strategic requests searched | Simulations | Proposals | Rejected replays |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Simple | Reuse | 11825 / 154205 | 222615 / 348817 | 44181319 | 48326274 | 633240 |
| Simple | Seeds | 0 / 0 | 218394 / 349119 | 43763784 | 48607888 | 647101 |
| V9 | Reuse | 685 / 12384 | 14661 / 25088 | 3131184 | 3700953 | 51338 |
| V9 | Seeds | 0 / 0 | 15146 / 25585 | 3223634 | 3686902 | 51411 |

Strategic coverage moved from 62.56% to 63.82% against Simple and
from 59.20% to 58.44% against v9. The two policies reach different
positions. These rates cannot isolate the effect of the cache at a
fixed position. Either policy can reuse a fork seed. Only the last
accepted **team** counts in the cached team column.

Extract the [archived receipts](../probes/search/evidence/reuse/paired.tar.gz)
into a fresh directory. Check every block with `porygon verify` and
run `target/release/examples/transfer guided DIR`. It checks all
192 blocks against their manifests, seat outcomes, clock rows and
schedule. The expected exit is 1 with `matched=true improved=false`.
The per-game clock rows and block counters come from the original
measurements. Replay independently verifies actions and outcomes.

## Calibrating the active opponent's set

The pinned Sets generator draws uniformly among eligible set rows for
a form before validation. Visits samples from the empirical frequencies
in the same 4096-team pool used throughout. Compare three distributions
on the same compatible candidates. The empirical control uses frequency,
the uniform control assigns equal mass to distinct sets and the fitted
model uses a linear softmax. A class ignores gender and move order.
Within a class retain the observed distribution of move orders.

Use the [frozen v7 development archives](arena.md#v7-process-cpu-calibration)
4100 and 3550 for training (21957 active-foe observations), 3750 for
validation and [v5](arena.md#v5-development-baseline) for replication.
All four archives have distinct seeds and both seats. The score is for
the native agent predicting the opposing registration. Use only move
requests with at least two options and a living opposing active.
The evaluator can align preview rows with the registration in this
format. A disguise can still mislead the player. No truth, match ID,
seed or final result enters candidate selection or prediction.

The fit uses 24 passes of conditional log likelihood on represented
targets with at least two classes. Use learning rate 0.025 divided by
the square root of the one-based epoch, with L2 coefficient 0.0005.
Features include log frequency, missing item and ability activations,
previous equal-priority move order, entry hazards and different revealed
moves on a potential Choice user. Current stages, paralysis, Choice Scarf,
Tailwind and Trick Room approximate speed at the previous action. The
features are fallible evidence. They never eliminate a legal candidate.

Score exact-set multiclass Brier loss, keeping zero true probability if
the correct class is missing. Exclude and count empty pools. For five
independent draws from p, expected histogram loss adds
(1 − sum of squared probabilities)/5. Expected inclusion of the true
class is 1 − (1 − p_true)^5. Average observations within each team seed,
then take the mean and paired standard error across the 256 seeds.
These expectations assume five samples without the search deadline.
Build the [search probe](paired-search.md#reproduction) and run
`target/search/release/porygon-search posterior` to refit, check each
frozen coefficient within 1e-10 and replay the four archives.

| Archive | Observations / empty / represented | Empirical | Uniform | Fitted | Fitted minus empirical ± SE |
| --- | --- | ---: | ---: | ---: | ---: |
| v7-3750 | 11519 / 93 / 11330 | .63862 | .61942 | .60500 | −.03362 ± .00419 |
| v5 | 11119 / 56 / 10970 | .64530 | .62610 | .61171 | −.03359 ± .00421 |

Expected five-draw loss fell from .75784 to .72544 on v7 and .76656
to .73377 on v5. Expected inclusion rose from .73173 to .76084 and
from .73066 to .75485. The two equal-weight controls had expected
inclusion .74805 and .74386. This tests inference on synthetic Sets
and does not measure strategic improvement.

## Prior coverage and equal-spaced sampling

Run `porygon-search support` on the archived v9 and v10 paced
games. Compare compatible sets on accepted move requests with more
than one shown action and a live opposing active. Use the earlier
definition of class identity. The registered set is used only to
score membership and forecasts. V9 has 256 paired draws and v10
has 512. Neither supplied the fitted calibration coefficients.

The base prior draws 4096 Sets teams starting at 72000. Visible
groups the same sets by `pikapro_protocol::details_species`, as the
opponent's team preview does. This keeps Greninja-Bond with Greninja
and Rockruff-Dusk with Rockruff while preserving different abilities
and sets. Wide extends this sample to 65536 teams with the same
start. Six counts requests with at least one compatible entry per
opponent slot, including fainted members. Truth counts requests
where the true active class is present. Other projection checks can
still fail.

| Archive | Requests | Base six | Visible six | Wide six | Base truth | Visible truth | Wide truth |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| v9 | 11183 | 10805 | 10847 | 10917 | 10966 | 10993 | 11116 |
| v10 | 23141 | 22672 | 22745 | 22798 | 22851 | 22888 | 23037 |

Compare forecasts on the 11089 and 23003 requests with nonempty
active pools under every key. Average within seed across the two
seats and then over seeds. Fit applies the frozen v7 coefficients
to Wide. Systematic uses that same distribution and five equally
spaced points with one uniform random rotation modulo one. For a
class with probability p, the count has mean 5p and variance
f(1−f) for f the fractional part of 5p. Add the sum of those
variances divided by 25 to the exact Brier loss. Its probability
of inclusion is min(1, 5p). The formulas assume all five samples
complete and continuous uniform randomness.

| Method | v9 exact | v9 five | v9 inclusion | v10 exact | v10 five | v10 inclusion |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Base | .63503 | .75419 | .72624 | .63736 | .75714 | .73055 |
| Visible | .63412 | .75327 | .72746 | .63691 | .75668 | .73124 |
| Wide | .61544 | .73812 | .74348 | .61928 | .74255 | .74575 |
| Fit | .60081 | .72161 | .75574 | .60259 | .72364 | .75985 |
| Systematic | .60081 | .63910 | .86651 | .60259 | .64044 | .87184 |

The displayed key recovered the truth on 64 active requests. Wide
improved exact Brier loss over Visible by .01868 ± .00341 on v9
and .01763 ± .00239 on v10. Systematic lowered expected five-draw
error over Fit by .08250 ± .00096 and .08320 ± .00069. The ± values
are paired standard errors across seeds. Active marginal gains
leave the quality of complete teams and actual decisions open.

[Per-pair results](../probes/search/evidence/priors/support.tsv.gz)
from the shared M5 Max used 2.76 s user, .02 s system and 56803328
bytes maximum RSS. Reproduce from the repository root with the
pinned [probe build](paired-search.md#reproduction).

```sh
target/search/release/porygon-search support > "$TMPDIR/support.tsv"
gzip -dc probes/search/evidence/priors/support.tsv.gz | cmp - "$TMPDIR/support.tsv"
```

### Live prior controls

Use `paced-visits:10` (base), `wide-sets:10` (wide) and
`systematic-sets:10` (cycle). Both new policies group the wide
sample by class, apply Fit on an active opponent's move requests
and use empirical class probabilities for the remaining slots.
A draw inside a class selects an original member in proportion
to multiplicity. Wide draws independently. Cycle draws one fresh
32-bit phase per slot at each decision and adds j/5 modulo one for
sample j in 0 through 4, preserving each slot's marginal distribution
up to discretization. This can introduce correlations between samples.
Use only the observed request and the player's RNG. Keep the pace,
deadlines, search kernel and Exchange48 fallback unchanged.

The [smoke archive](../probes/search/evidence/support/smoke.tar.gz)
replayed 24 games on four Simple pairs at 655360000. The
[ledger](../probes/search/evidence/support/smoke.tsv) records no
fallback. Freeze executable SHA-256
`13de2417cfd0e6a7a850054581c52bac708747fd28d2094419956269a083f5e2`.
Use v10 with its unchanged prior. Calibrate the three modes separately
from scoring on 256 pairs each against v10 at 658636800 and Simple
at 661913600. Use four workers, blocks of 32 pairs, 5 ms samples and a
250 ms cap. Interleave rivals and rotate arms left by block plus rival
index, both zero based. Require all 3072 games to replay, all arms
within 5% of base process CPU on each rival and within 5% of v10 CPU
on the v10 window. Report whole-process costs separately. Generating
the larger prior at startup is outside the per-decision clock.

### Prior calibration and screen

All 3072 [calibration games](../probes/search/evidence/support/calibration.tar.gz)
at 20cb295 replayed. The [ledger](../probes/search/evidence/support/calibration.tsv)
reports every block. Both challengers met both CPU conditions. The
full calibration took 735.01 s elapsed, 2808.76 s user and 29.44 s
system. Maximum process RSS was 91406336 bytes on the shared M5 Max.

| Arm | Native / v10 CPU s | Native CPU s vs Simple | Fallbacks v10 / Simple |
| --- | ---: | ---: | ---: |
| Base | 339.825 / 347.226 | 238.755 | 305 / 140 |
| Wide | 333.277 / 341.482 | 239.259 | 228 / 72 |
| Cycle | 332.634 / 344.129 | 241.308 | 201 / 68 |

Use the same binary and settings with six workers and four interleaved
windows. Take 32 blocks of 32 pairs in each. Use windows a and b at
675020800 and 678297600 against v10, c and d at 681574400 and
684851200 against Simple. Check 116080 unique displayed rosters across
the larger prior, posterior learning and test archives, previous
distillation and search windows and this test. Apply the calibration
spending rules separately per window. Use paired lower bounds for
Cycle against Base and Wide on each opponent following the
[reply screen](paired-search.md#reply-calibration-and-live-screen)
at threshold 80 for four contrasts. Reject incomplete runs or any
missed gate. Use `transfer support DIRECTORY` after extracting and
replaying each block. Reserve any promotion decision for replication.

### Prior screen results

**The better coverage did not establish a score gain.** At 20cb295
all 24576 [archived games](../probes/search/evidence/support/paired.tar.gz)
replayed and the [checker](../probes/search/evidence/support/results.txt)
confirmed spending in all twelve windows and arms. No simultaneous
lower bound cleared zero. Retain the original prior. A reduction
in fallback counts on different live paths cannot establish a
decision improvement on identical positions.

| Rival | Base points | Wide points | Cycle points | Cycle vs Base pp / lower | Cycle vs Wide pp / lower |
| --- | ---: | ---: | ---: | ---: | ---: |
| v10 | 1916 | 1899 | 1908 | −0.195 / −3.296 | +0.220 / −2.969 |
| Simple | 3454 | 3445 | 3461 | +0.171 / −1.615 | +0.391 / −1.435 |

Each arm played 4096 games per rival. The paired unit is the
two-seat draw. Against v10, fallback calls numbered 2359, 1772 and
1466 in table order. Against Simple they numbered 1631, 1039 and
1118. The [ledger](../probes/search/evidence/support/paired.tsv)
includes process CPU, search iterations and warning counts by
block. The shared M5 Max took 3935.17 s elapsed, 23041.16 CPU s
and 91799552 bytes peak process RSS.

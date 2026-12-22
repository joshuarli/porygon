# Gen 9 Random Battle singles

## Opening prior

The [generator and mechanics checks](qualification.md#native-differential-runs-and-random-battle)
cover the pinned donor's Random Battle rules, including no team
preview. This experiment uses its complete `gen9randombattle` teams
through `pikapro-teams` at bd86e07. It does not apply OU legality
or invent a roster by mixing individual sets. It covers the first
move request only. There are no matches or agent rankings in this test.

Generate 131072 whole teams from keys starting at 514457600.
Apply `splitmix64` to each key and pass the result as the donor's
Gen 5 team seed. Index the teams by the lead's Pokédex number.
Include potential Illusion leads under their final slot's number
as well. At the opening, the observer has its own registration,
the player's rendered event channel and private overlay, and the
public lead number. Reject previews or any other turn. For each
candidate, start the pinned simulator with the same own team,
the whole candidate team and a separate chance stream. Retain
only matches to the observed channel and overlay. This samples
possible openings without rewinding the actual opponent or using
the true battle seed.

Use 8192 draws starting at 517734400 with alternating observer seats.
For draw `i`, use keys `2i` and `2i+1` for own and rival teams and
`splitmix64(i XOR 0xc1a48e7dd6b5d331)` for chance. Reject repeated
sorted rosters across the bank and evaluation. Compare the empirical
lead-number prior with the matched sample shrunk toward that prior
with weight 16. With no match, the predictive distribution stays
at the prior and the opening counts as unsupported. Use registrations
only for scoring after constructing both forecasts.

Sum the squared errors for inclusion of each lead move, each lead
Tera type and each reserve number. Normalize by eight, two and ten
respectively so each loss is in [0,1]. The lead registration is
the prediction target even when disguised. Require at least 95% of
openings with a match and 90% with five or more. For moves and Tera
separately, require a positive mean loss reduction and evidence
above 40 for the 99-bet one-sided test at zero. The product for
bet `k` multiplies `1+(k/100)*reduction` over draws. Average over
`k=1..99`. Report reserve error as a diagnostic. No agent trial
can use the bank as an oracle for unsupported states.

```sh
cargo test --locked --offline --release -p porygon --example random
cargo build --locked --offline --release -p porygon --example random
target/release/examples/random prior > "$TMPDIR/prior.tsv" 2> "$TMPDIR/prior.report"
```

The command reports coverage, paired estimates and a fingerprint of
the implementation, lockfile, donor and ordered output. A failed gate
returns nonzero with the complete scores. Simulation errors produce
no score table.

### Opening calibration

**Both primary scores improved.** At 444173c there were 147456
distinct rosters. Of 2657418 lead-number candidates, 1477143 matched
the observations. There was a match on 8185/8192 openings and at
least five on 8165/8192. Keep all seven misses in the denominator.
Both primary evidence values exceeded 40. The paired standard errors
below are across draws.

| Target | Lead number loss | Conditioned loss | Reduction | SE |
| --- | ---: | ---: | ---: | ---: |
| Lead moves | 0.138188 | 0.122805 | 0.015383 | 0.000573 |
| Lead Tera | 0.249190 | 0.235467 | 0.013723 | 0.000698 |
| Reserves | 0.495352 | 0.496717 | −0.001364 | 0.000032 |

Two runs produced identical [individual scores](../probes/search/evidence/random/scores.tsv.gz)
and [reports](../probes/search/evidence/random/result.txt).
The narrower pool predicts the lead better but loses precision
on the unseen bench. This qualifies an opening experiment only.
Future decisions require new conditioning. The generator and
forecast use 64-bit keys. The bank and the test draws stay separate
from any live match or learning schedule.

## Zero-shot policy protocol

Freeze the four OU checkpoints before any agent trials here. In order
use epoch 64, Student32, Exchange48 and the [soft Visits student](paired-search.md).
Random Battle has no team preview so a preview head has no decision
to make. The trial uses neither the opening prior nor retraining.
Compare to the donor's Simple Heuristics with setup and request Tera
at 524288000 and Max Base Power at 527564800. Each plays every
checkpoint for 32768 draws in both seats. Both opponents are pikapro-rl
baselines. This measures transfer across formats, without establishing
performance against independent engines or at matched process CPU.

For each draw `i` generate P1 and P2 from `2i` and `2i+1` as above.
Reject repeated rosters within and across both windows, the prior bank
and its evaluation before playing. Keep the team assignment fixed when
the policies swap seats. Use the contract's Battle stream with Gen 5
chance and AgentP1 and AgentP2 with their existing RNG. Present the
public tracker, own overlay and shown menu only. An unavailable action
can reveal a restriction only to its owner. Fail on an invalid choice,
more than eight attempts, a game over 2048 requests or incomplete
coverage. Replay every submission including private refusals from the
opening. Check the request, side, displayed legality, acceptance,
advancement and complete terminal result. Reject extra or omitted
actions. Store half points by seat, turns, accepted decisions and
refusals by pair, plus a digest of the eight tapes per draw.
The two single-team test keys start at 524288000. Serial and parallel
tests use eight draw keys starting at 530841600, disjoint from the
trial's generation and battle streams.

Use one observation per draw, the seat average with half credit for
ties. Report all six later-minus-earlier comparisons per opponent,
their paired standard errors and the shared 99-bet one-sided lower
bounds at threshold 240 across twelve tests. A positive lower bound
on both opponents establishes that contrast on these populations.
Keep the incumbent frozen regardless of this result. Choose the
highest equal-opponent mean only for follow-up development. Resolve
ties by the checkpoint order above. Report process CPU including
roster checks, simulation, replays and scoring, and peak RSS on
the shared M5 Max. To reproduce with four workers, run

```sh
cargo build --release --locked --offline -p porygon --example random
/usr/bin/time -l target/release/examples/random zero > "$TMPDIR/zero.tsv"
```

The source fingerprint includes the CLI. Use 444173c for the
original opening-prior fingerprint. Its score rows stay unchanged.

## Zero-shot results

At cc58441 all 524288 games finished and replayed on 278528 unique
rosters including the prior schedules. All three nonlinear policies
beat epoch 64 on Simple. Only Student32 and Exchange48 also cleared
the bound against Max Base Power. The soft student's closer agreement
with Visits on OU observations did not carry over to stronger play
than either of those two policies here.

| Frozen policy | Simple score | Gain over epoch 64, lower | Max Base Power score | Gain over epoch 64, lower |
| --- | ---: | ---: | ---: | ---: |
| Epoch 64 | 51.973% | — | 92.104% | — |
| Student32 | 60.181% | +7.178 pp | 94.067% | +1.447 pp |
| Exchange48 | 60.945% | +7.938 pp | 93.762% | +1.134 pp |
| Soft Visits student | 55.455% | +2.414 pp | 92.601% | −0.054 pp |

Exchange48 had the highest two-opponent mean, 77.354%. Relative
to Student32 it gained 0.764 percentage points on Simple (paired
SE 0.243, lower −0.263) and lost 0.305 on Max Base Power (SE 0.121,
lower −0.798). Use Exchange48 to study opening search. The evidence
does not distinguish a winner between those two policies.

The [draws](../probes/search/evidence/random/zero.tsv.gz) and
[report](../probes/search/evidence/random/zero.txt) include every
contrast, work counts and the run digest. The process used 116.66 CPU s
and 23216128 bytes peak RSS on a busy M5 Max. The release binary had
SHA-256 `63ba17f4b3bb2bae836ff0f5e79bd15647acac39bcbcfbf75206e7ec4c70a358`.
Run the protocol at cc58441 and compare the decompressed TSV and
standard error report byte for byte, excluding the external timer.

## Opening rollout protocol

Use the frozen Exchange48 both after the opening and as the model of
both players in every continuation. Compare the incumbent to two
single-decision interventions. Give the planner the player's own team,
opening channel, public tracker, private overlay, shown menu and
agent RNG. Keep the actual opponent, draw key and battle RNG outside
the planner. Compute the incumbent opening and sample in a separate
copy of the agent stream, so real continuations can reuse the original
agent streams.

* The coarse arm samples whole teams by the apparent lead number.
  Require that number and exactly the player's shown actions when
  starting each simulation. Deliberately ignore other opening clues
  in the proposed opponent distribution. The incumbent still uses
  the player's full observation.
* The exact arm samples from the observation matches in the
  [opening bank](#opening-prior). Check the whole player channel,
  overlay and menu again with fresh simulated chance. A match can
  still have the wrong underlying set.

Draw eight worlds with replacement for each arm using the same
eight synthetic keys. For each key sample via the Teams stream.
Allow up to 64 proposals per arm per key. If either arm cannot
fill the complete schedule, play the incumbent in both and count
the opening as unsupported. Otherwise play every displayed action
on every world to termination. Share the streams within each world,
including the opponent's simultaneous reply. A hidden refusal permits
the same private retry as in the real game. Replay every branch.

Rank by total half points over eight continuations. Keep the
incumbent unless the best alternative gains at least four half
points. Break remaining ties by displayed order. Play and verify
all three actual games from scratch, requiring identical tapes
when a choice stays unchanged.

Freeze 8192 draws per opponent, Simple at 534118400 and Exchange48
at 537395200. Retire the test keys at 540672000–540672006. Reuse the
[seat assignment, streams and roster checks](#zero-shot-policy-protocol)
including the zero-shot windows. Require positive paired 99-bet
lower bounds at threshold 80 against both the incumbent and coarse
arm on both opponents. Include unsupported openings in the score.
This tests the choice under equal rollout counts. The baseline uses
no rollouts and the two search arms share proposal generation for
this experiment. Report aggregate process costs, without inferring
a matched-CPU advantage. The six-worker command exits nonzero if
the score gate fails, after writing complete results.

```sh
cargo build --release --locked --offline -p porygon --example random
/usr/bin/time -l target/release/examples/random rollout > "$TMPDIR/rollout.tsv"
```

## Opening rollout results

**Only the comparison to the incumbent in self-play passed.**
At 2c407f5 the exact arm scored 51.78% against Exchange48, up
1.78 percentage points. Against Simple it gained 0.17 points.
The two rollout policies tracked closely on both opponents.
The data do not establish a benefit from the additional filtering.
Keep Exchange48 as the continuation for this format.

| Rival | Exchange48 | Coarse | Exact | Exact vs base, SE, lower (pp) | Exact vs coarse, SE, lower (pp) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Simple | 60.779% | 60.571% | 60.950% | +0.171, 0.356, −1.145 | +0.378, 0.357, −0.945 |
| Exchange48 | 50.000% | 51.349% | 51.782% | +1.782, 0.322, +0.601 | +0.433, 0.376, −0.966 |

All 98304 evaluation games and 6810752 branch games replayed.
Preflight counted 311296 distinct rosters. On Simple, coarse and
exact changed 9485 and 9366 of 16384 openings. Five openings lacked
support. On Exchange48, they changed 9476 and 9443, with 19
unsupported. The [seat records](../probes/search/evidence/random/rollout.tsv.gz)
include the shown action order, zero-based indices, scores in half
points for every candidate, work and digest. The [report](../probes/search/evidence/random/rollout.txt)
records the histograms and gate failure. Run the protocol at 2c407f5
and compare to the decompressed TSV. Expect exit 1 after the
verified line. Process CPU was 1996.56 s with peak RSS of 65880064
bytes on the shared M5 Max. The executable SHA-256 was
`f1984abb032b5daf6f0c4ebbfb7b6b50fcf49cceee2e00dd77e4f1d507411930`.

## Simulated replies

On the [opening records](../probes/search/evidence/random/rollout.tsv.gz),
changes exactly at the four-half-point cutoff cost 53 net points
across 4166 openings against Simple. They gained 71 across 4115
against Exchange48. Changes to a switch cost 31 across 2987 on
Simple and gained 123 across 3168 in self-play. Recompute by grouping
the exact changes by `scores_exact[exact] − scores_exact[base]` or by
the selected entry in `menu`. Sum half the difference in actual
points. These exploratory groups could reflect differences in
opponent behavior. They do not isolate the cause.

Hold the observed opening, exact proposals and matched chance fixed.
Evaluate each opening action on eight sampled worlds with the same
Exchange48 continuation as before. In each world play once against
the Exchange48 reply policy and once against the Simple reply policy.
Use the eight mirror replies alone, the eight Simple replies alone
and a mixture using mirror replies on the first four worlds and
Simple on the last four. Reuse branch tapes in the mixture. Each
policy uses eight outcomes per displayed action. Use the original
threshold, tie order and fallback. The policy receives no indication
of which opponent it will face.

Freeze 8192 draws per rival at 566886400 against Simple and 570163200
against Exchange48. Use both seats and all four live arms including
the unmodified control, with fresh roster checks including the two
earlier experiments. Retire test keys at 573440000–573440006. For each
opponent compare the matching reply policy with the incumbent and
with the other reply policy. Compare the mixture with the incumbent
on each opponent to test transfer without naming the rival. Require
positive paired lower bounds at threshold 120 across the six tests.
Report each contrast separately and reject a complete pass if any
fails. Use the [opening protocol](#opening-rollout-protocol) for
all other settings, running `random responses` in place of
`random rollout`. This comparison holds action simulations fixed.
The opponents have different computation costs.

### Reply model results

**Four of six comparisons passed.** At ec9d22a modeling Simple's
replies recovered a gain against Simple. Mirrored replies replicated
the earlier self-play gain. The mixture gained against both but
only cleared the lower bound against Simple. Neither pure reply
model can identify its opponent at the first request.

| Rival | Unmodified | Mirror replies | Simple replies | Mixed replies |
| --- | ---: | ---: | ---: | ---: |
| Simple | 60.120% | 59.949% | 63.184% | 61.938% |
| Exchange48 | 50.000% | 51.428% | 50.418% | 50.830% |

| Rival | Comparison | Gain (pp) | Paired SE | Lower (pp) |
| --- | --- | ---: | ---: | ---: |
| Simple | Simple replies vs base | +3.064 | 0.345 | +1.756 |
| Simple | Simple replies vs mirror | +3.235 | 0.400 | +1.703 |
| Simple | Mixture vs base | +1.819 | 0.354 | +0.474 |
| Exchange48 | Mirror vs base | +1.428 | 0.319 | +0.222 |
| Exchange48 | Mirror vs Simple replies | +1.010 | 0.426 | −0.631 |
| Exchange48 | Mixture vs base | +0.830 | 0.311 | −0.341 |

The [seat records](../probes/search/evidence/random/responses.tsv.gz)
and [report](../probes/search/evidence/random/responses.txt) cover
131072 evaluation games and 6808256 replayed continuations. Preflight
counted 344064 unique rosters. Both reply arms used the same proposal
attempts. Unsupported openings numbered 23 on Simple and 13 on
Exchange48. The process used 1720.22 CPU s with 79069184 bytes peak RSS.
The executable SHA-256 was
`59282515d1fe200ba048c7f37ea48fae952a50e85065e494541d1bae97d589de`.
Reproduce at ec9d22a. Expect exit 1 after verification and compare
the complete decompressed TSV and report, excluding the timer and
exit diagnostic.

### Common opening selector

Can a single decision rule exploit the two reply models without knowing
the identity of the rival? Freeze the [previous trial](#reply-model-results)
as development. Check its exact decompressed fingerprint before fitting.
For every supported opening take each distinct proposed change once.
The target is its paired terminal score minus the incumbent's on the same
draw and seat. All hero continuations are Exchange48. Check that duplicate
actions give identical labels. This gives 22,068 Simple and 22,010
Exchange48 contrasts, with no Student32 labels.

Fit separate ridge regressions for the two development opponents with
penalty 64 and unpenalized intercept. In coefficient order use the
intercept, mirror, Simple and mixture gains in rollout win fraction,
minimum and product of the first two gains, the two pure incumbent
scores centered at 0.5, three proposal indicators, incumbent and
proposed switch indicators, incumbent and proposed Tera indicators
and whether the move stays the same. At inference average the two
predicted gains, then average that with their minimum. Keep the
incumbent at zero or below and break other ties in proposal order.
There is no rival, seed, true opposing roster or eventual result input.

Use the reply protocol with 32768 new draws per rival at 596377600
(Simple), 599654400 (Exchange48) and 602931200 (Student32). Require
540672 unique rosters across this test and the prior schedules. Retire
test draws 606208000–606208005 separately. Play all six choices on
each opening, including duplicates, and check their replay digests.
The pooled control averages all 16 simulations per action and changes
action for a gain of at least 0.25. It sees the same rollouts as the
learned policy. The original three proposals are diagnostic. Require
positive paired lower bounds against Exchange48 and the pooled control
on each rival at threshold 120 for six comparisons. The trial reports
aggregate compute. Only the two selectors have identical simulation work.
This is a transfer screen with retraining, separate from zero-shot play.

```sh
cargo build --release --offline --locked -p porygon --example random
gzip -dc probes/search/evidence/random/responses.tsv.gz |
  target/release/examples/random select > select.tsv 2> select.txt
```

### Common selector results

At f007801 the six-way screen failed. The learned selector beat the
unmodified Exchange48 opening on all three rivals, including held-out
Student32. It did not establish an advantage over simply pooling the
same simulations on any rival. Keep pooling as the ablation for further
work. The table gives paired gains and simultaneous lower bounds in
percentage points.

| Rival | Over Exchange48 | Lower | Over pooled | Lower |
| --- | ---: | ---: | ---: | ---: |
| Simple | +2.499 | +1.826 | +0.272 | −0.210 |
| Exchange48 | +1.877 | +1.271 | +0.101 | −0.396 |
| Student32 | +0.954 | +0.250 | −0.177 | −0.686 |

[Scores](../probes/search/evidence/random/select.tsv.gz) contain
196608 openings in paired order. All 1179648 terminal games replayed,
including 229 openings without a compatible sample. The trial used
23174698 live turns, 56766048 decisions and 19742 refused choices.
The shared proposals cost 40846736 simulated games. The
[report](../probes/search/evidence/random/select.txt) includes
coefficients, histograms, game digest and timing. On the shared M5 Max
with six workers the full run took 2226.54 s elapsed, 12636.47 s user
and 19.74 s system with 178126848 bytes maximum RSS. The uncompressed
scores hash to
`cc90952c30853d7098beab242c0577b22e7df63afae7e1203e47b3a2bb5cd23b`
with SHA-256. The nonzero exit follows verification and records the
failed statistical gate.

## After the first exchange

Measure support before intervening. Use an ordinary Exchange48 first
action in both seats and three independent windows of 512 paired draws.
Keep the original 131072-team opening bank. Include the earlier smoke
draws, eight at 842137600 and the three pilot windows in the overlap
check. All 543800 rosters were distinct.

Skip positions with no immediate decision, a forced singleton or more
than one attempt by the actor on the first request. Start with teams
consistent with the opening. Try up to 256 independent proposals,
sampling with replacement. Each has a separate synthetic seed, the
actor's original registration and a fair coin for Simple or Exchange48
as the opposing opening policy. Replay the first exchange. Keep a
proposal only if it reproduces the opening, own action, subsequent
player-rendered events, own request overlay, request type, ordered
menu and incumbent response. Stop at eight matches. The real opponent,
actual chance stream and registration indexes from the public tracker
are unavailable to the sampler. Different draws can reuse a candidate
roster, so eight matches need not mean eight distinct opponents.

```sh
cargo build --release --locked --offline -p porygon --example random
target/release/examples/random support > support.tsv
```

| Opponent | Start | Eligible of 1024 | ≥1 | ≥2 | ≥4 | 8 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Simple | 832307200 | 901 | 651 | 560 | 470 | 360 |
| Exchange48 | 835584000 | 932 | 508 | 382 | 275 | 198 |
| Student32 | 838860800 | 891 | 477 | 406 | 341 | 261 |

Of 2514 move menus, 940 had at least four matches. Of 210 forced
switch menus, 146 did. The [pilot](../probes/search/evidence/random/support.tsv.gz)
used 564823 proposals, 42.78 s elapsed, 41.40 CPU s and 68960256 bytes
peak RSS on one shared M5 Max worker. The uncompressed TSV SHA-256 is
`64d2bf859525bb92fb8ab7d235cfec59bab6ebdd55005a6ae408cfcbe5c0f103`.
These are support measurements only.

### Pooled choice on the next request

Freeze the pilot sampler with a four-match minimum. Leave the first
action untouched. In every retained simulation, keep the exact initial
policy on each side through all first-request retries. Play every
shown choice on the second request, once each against Simple and
Exchange48 from that request onward. Use Exchange48 for every later
decision by the actor, including retries. Share the same world and
chance stream across choices. Replay all simulated games. Choose the
highest total, breaking ties in favor of the incumbent then menu order.
For N accepted simulations require a gain of N half-points across
2N games (0.25 score) to change the action. Keep the incumbent in
every ineligible or undersupported game.

Use 32768 fresh paired draws each against Simple (845414400),
Exchange48 (848691200) and held-out Student32 (851968000).
Require 740408 unique rosters including previous tests. Replay both
the ordinary and intervened policy in both seats on every draw.
Require identical tapes when the chosen action agrees. Report all
games and require a positive paired lower bound on each rival at
99-bet threshold 60 for three comparisons with 5% family error.
The treatment spends additional simulation work. This tests transfer
to a later choice at the same format and fixed opening policy.
The shared M5 Max binary uses four workers and has SHA-256
`ff6c21f6ce256ad12675c923024d47179a9240ae5774b82a7d162bf8f9400213`.

```sh
cargo run --offline --locked --release -p porygon --example random -- follow > follow.tsv
```

### Next request results

The frozen 269ac40 policy failed the three-rival test. It improved
the ordinary opening continuation against both simulated rivals.
The interval against the unseen rival includes zero. Keep the
untouched continuation.

| Rival | Changed / 65536 | No support | Simulated games | Gain in points | Lower |
| --- | ---: | ---: | ---: | ---: | ---: |
| Simple | 9966 | 35590 | 5000568 | +1.254 | +0.924 |
| Exchange48 | 5422 | 48617 | 2565340 | +0.377 | +0.137 |
| Student32 | 7278 | 43873 | 3705192 | +0.116 | −0.174 |

All 393216 trial games and 11271100 simulations replayed. The
[report](../probes/search/evidence/random/follow.txt) preserves the
failed exit and paired histograms. The compressed
[rows](../probes/search/evidence/random/follow.tsv.gz) reproduce
all three counts, work totals and half-point sums. The uncompressed
SHA-256 is `808c79698f879c8292585dfc7a73cb8def2006c351e2726c2b41620ffa8f0154`.
Four workers took 1231.75 s elapsed and 4618.44 s of CPU, peaking
at 135184384 resident bytes. The pilot and this screen both used
the pinned generator, with all 740408 rosters distinct through
this screen.

### Transfer of the fitted reply policy

Test the [frozen reply filter](paired-search.md#restricting-sampled-replies)
at the first Random Battle move without fitting anything on this
format. A common sampler conditions the bank of 131072 whole teams
on the visible opening, player request and menu. For each seat draw
five teams with replacement and independently seeded starts, with a
maximum of 32 attempts. Require exact observation matches. Use the
player's actual overlay and the **simulated** opponent's own request
to reconstruct levels, moves, stats, ability and item for search.
Keep the common projection approximations including the donor's
unknown item marker. Pikapro plays the real game. An incomplete
five-world sample keeps the ordinary Exchange48 choice in both arms.

Compare ordinary Exchange48, guarded Paced Visits 11 and guarded
fitted replies on the same opening. Both search policies receive
copies of the same five states in order. The filter retains the OU
coefficients. Use the existing 60 ms guard. Charge each policy the
common preparation CPU plus its private search CPU, alternating
which policy runs first across draws and seats. Reject any decision
above 250 ms process CPU. Use Exchange48 for all subsequent decisions,
including retries. Simulate and replay each of the three games in
each seat regardless of agreement. Require identical tapes for equal
actions. The verifier regenerates the observation, states, public menu,
incumbent, outcomes and tape digests. It cannot recover historical
CPU or timed search choices from the actions.

Reserve every prior screen through the [second request](#next-request-results)
plus eight smoke pairs at 871628800, two 512-pair calibration windows
at 874905600 and 878182400, and 32768 pairs each against Simple,
Exchange48 and Student32 at 881459200, 884736000 and 888012800.
Use six fixed follow-up batches initially. If the first CPU ratio
misses, choose an adjusted integer budget for the one remaining
calibration from spending alone. Require fitted CPU within 5% of
Visits in calibration and each trial window. Require a positive
lower bound on the paired gain over **each** control in every
trial window with the 99-bet threshold 120 (six comparisons with
5% family error). The Exchange48 control has no search cost.
The test isolates the opening decision with a fixed continuation
and cannot qualify full-match search in this format.

Use the [staged build](../probes/search/leaf/stage.sh) with
`RUSTFLAGS="--cfg porygon_leaf"`. The staged probe directly uses
the same pinned pikapro-teams package already in its lockfile.
The normal search build and production package need no new crates.

```sh
"$engine" random-open reserve
"$engine" random-open play smoke 6 0 > "$smoke/000.tsv"
"$engine" random-open verify smoke 6 "$smoke"
```

Use the same pattern for calibration and confirmation. Trial
uses 96 blocks of 1024 pairs numbered 000 through 095 in rival order.
Store blocks in a separate directory per stage and use the same
batch count for collection and verification.

The staged executable with SHA-256
`5b43d0909a6e869285c0063f5aa4cc968f3e18e8371e80b5849ed37321715a3c`
reserved 939080 distinct rosters in 35.75 s on the shared M5 Max.
The [smoke run](../probes/search/evidence/random/visits-smoke.tsv.gz)
exercised both searches in all 16 openings and
[replayed](../probes/search/evidence/random/visits-smoke.txt)
all 48 games. It took 6.59 s elapsed and 6.49 CPU s including
startup with peak RSS 63324160 bytes.

### Search calibration

The [512 calibration pairs](../probes/search/evidence/random/visits-calibration.tsv.gz)
at e45c49b passed the spending requirement.
[Replaying all 3072 games](../probes/search/evidence/random/visits-calibration.txt)
confirmed 1024 supported decisions. Visits used 31.142 CPU s and
fitted replies 31.722 s (+1.86%). The maximum decision CPU was
56.561 ms. Collection took 67.73 s elapsed and 67.57 CPU s with
peak RSS 68009984 bytes. Verification took 7.25 s elapsed. Retire
both calibration ranges. Use six fixed batches for the fit and
three single-process workers across the trial windows.

### Opening search results

The [trial](../probes/search/evidence/random/visits-trial.txt)
cleared five of six bounds. Against Simple the 0.36 point gain over
Visits fell just short. Keep the fit experimental. Gains and lower
bounds below are in percentage points on 32768 pairs per rival.

| Rival | Fit over Exchange48 | Lower | Fit over Visits | Lower | Visits / fit CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Simple | 2.414 | 1.659 | 0.365 | −0.040 | 2192.97 / 2234.53 |
| Exchange48 | 2.542 | 1.884 | 0.600 | 0.175 | 2194.60 / 2235.82 |
| Student32 | 1.784 | 0.983 | 0.745 | 0.312 | 2192.71 / 2234.90 |

Collection on the shared M5 Max took 4859.91 s elapsed and 13757.99
CPU s at peak RSS 75087872 bytes. The guard stopped 2799 searches,
one before the first completed batch. Both arms together performed
7082952700 iterations. Unknown item reports included Scope Lens
(3041), Leppa Berry (7160) and Light Clay (63692).

The e45c49b collector printed an empty summary for each earlier
rival before the selected block. The verifier [rejected](../probes/search/evidence/random/visits-rejected.txt)
the first such header. Preserve the [original output](../probes/search/evidence/random/visits-trial.tar.gz).
To reproduce with the original engine, set `e` to
`probes/search/evidence/random`, and use two fresh directories.
Check those summaries byte for byte before omitting them.

```sh
set -eu
mkdir "$raw" "$replay"
tar -xzf "$e/visits-trial.tar.gz" -C "$raw"
i=0
while test "$i" -lt 96; do
    f=$(printf '%03d.tsv' "$i")
    n=$((i / 32 * 4))
    if test "$n" -gt 0; then
        head -n "$n" "$raw/$f" > "$raw/prefix"
        head -n "$n" "$e/visits-empty.txt" | cmp - "$raw/prefix"
    fi
    tail -n +"$((n+1))" "$raw/$f" > "$replay/$f"
    test "$(wc -l < "$replay/$f")" -eq 2050
    i=$((i+1))
done
"$engine" random-open verify trial 6 "$replay"
```

Replay verified all 589824 games in 610.74 s elapsed and 561.38
CPU s at peak RSS 57098240 bytes. Expect a nonzero exit for the
missed bound. The corrected collector dispatches a single block.
Repeated blocks 032 and 064 both began with their own header and
matched the first six fields of all 4096 original decision rows.
Those repeats have no scoring role.

## Playing the search policy through a full battle

The opening comparison measured what a fixed Exchange48 continuation
could do with one suggestion. Here each search makes its own later
decisions and faces the consequences of its earlier choices. Freeze
the OU reply model and use the same three rival policies in the same
order (Simple, Exchange48, Student32). Each draw gives the same two
teams and chance seed to ordinary Exchange48, guarded Paced Visits 11
and guarded fitted replies. Test each in both seats. Alternate search
order by draw and seat. Replay every game including refused choices.

For each nontrivial request, sample five opposing parties from the
131072-team prior. Match observed species, level, revealed moves,
starting item, ability and Tera where known. Require a lead ticket on
turn one with one revealed opponent. Draw each known set independently.
Complete the hidden bench from the team that supplied the active set,
skipping visible species numbers. This approximates team composition
and treats a disguise as the apparent species until corrected. Search
can therefore see implausible combinations and miss deductions from
absent opening effects. Only Pikapro adjudicates the actual game.
Never inspect an opponent request, team or secret slot. Record forced
actions separately and play Exchange48 on explicit search failures.

| Stage | First draw per window | Pairs per window |
| --- | --- | ---: |
| Smoke against Exchange48 | 956825600 | 8 |
| Calibration | 960102400, 963379200, 966656000 | 128 |
| Confirmation if needed | 969932800, 973209600, 976486400 | 128 |
| First trial | 979763200, 983040000, 986316800 | 2048 |
| Replication | 989593600, 992870400, 996147200 | 2048 |

Begin at six fixed follow-up batches. Require total fitted decision
CPU within 5% of Visits in each window. Include sampling, failures,
forced choices and retries. If calibration misses, adjust the batch
count once from spending alone across all rivals and require all
three confirmation windows. No score-based adjustment. Reject a
decision exceeding 250 ms process CPU or a trial window with fewer
than 90% searched actions among nontrivial requests for either arm.
Require all twelve paired lower bounds on gains over both controls
to be positive across both trials. Use the 99-bet bound at threshold
1200 for a 1% family error allowance. This measures full-game
transfer of the same weights. The opponents and format remain
experimental.

### Full battle verification

Use the same staged release procedure as for opening search. The
executable with SHA-256
`509d7a02c48eb045c22f1ed746499dc061acd68e1136af04d0d4efa87af31c55`
checked 965208 distinct rosters in 44.17 s on the shared M5 Max.
Each calibration stage has three blocks in rival order. Trial uses
192 blocks of 64 pairs, 32 per window in the order in the table.

```sh
"$engine" random-match reserve
"$engine" random-match play smoke 6 0 > "$smoke/000.tsv"
"$engine" random-match verify smoke 6 "$smoke"
```

Each row covers one game. Player 0 is Exchange48, 1 is Visits and
2 is the fit. Read the final field as a sequence of mode, displayed
menu index, observed iterations and process CPU nanoseconds.
The second digest covers the projected states in decision order.
The verifier regenerates those states, checks the menu and
deterministic fallback choices, plays against the original rival
and replays the resulting tape. It checks recorded work and clocks
for consistency. Timing and stochastic votes cannot be reproduced
from the selected actions. Replacing a menu index with 255, changing
either digest or setting CPU to 250000001 ns all failed replay.

All [48 smoke games](../probes/search/evidence/random/match-smoke.tar.gz)
[replayed](../probes/search/evidence/random/match-smoke.txt) with
391 of 409 nontrivial requests searched by Visits and 316 of 332 by
the fit. In the latter, 14 lacked complete projections and two
returned no search choice. The [work ledger](../probes/search/evidence/random/match-smoke-work.tsv)
covers 18128100 iterations. Visits used 9.643 CPU s and fitted replies
8.125 s. Collection took 25.29 s elapsed and 23.58 CPU s at peak RSS
81166336 bytes. Verification took 6.40 s elapsed and 5.96 CPU s.
Keep the six batches through the three calibration blocks.

### Full battle calibration

At 36d08d8 the [three calibration blocks](../probes/search/evidence/random/match-calibration.tar.gz)
[replayed](../probes/search/evidence/random/match-calibration.txt)
all 2304 games. Both policies searched more than 95% of nontrivial
requests on each rival. All three comparisons passed the CPU limit
using six fixed batches.

| Rival | Visits CPU s | Fitted CPU s | Difference |
| --- | ---: | ---: | ---: |
| Simple | 134.682 | 140.936 | +4.64% |
| Exchange48 | 153.055 | 157.831 | +3.12% |
| Student32 | 191.351 | 195.205 | +2.01% |

The [block ledger](../probes/search/evidence/random/match-calibration-work.tsv)
counts 822867300 iterations, 90 cutoffs and one empty sample.
Collection on one worker used 992.89 CPU s over 1051.24 s with peak
RSS 90079232 bytes. Verification took 15.99 s elapsed and 15.71 CPU s.
Exclude the three confirmation windows. Keep the executable and
budgets fixed. Run three workers. For each offset 0 through 31 rotate
the six windows left by the offset modulo six and play one block per
window, using block ID 32 times the window index plus the offset.

### Full battle result

**The six-batch fit passed eight of twelve comparisons.** It
improved on Exchange48 everywhere and on Visits in both windows
against Exchange48. Neither replication established a gain over
Visits against Simple or Student32. Gold remains open.

All 73728 [games](../probes/search/evidence/random/match-trial.tar.gz)
at 36d08d8 replayed after extraction. All agreed with the
[pinned Showdown oracle](qualification.md#random-battle-search-differential).
To reproduce, extract the archive into an empty directory and run `"$engine" random-match
verify trial 6 "$dir"` using the executable above. Expect exit 1
after all six windows. Each row gives results for 4096 games per
player. The [gains and simultaneous lower bounds](../probes/search/evidence/random/match-trial.txt)
are in percentage points. CPU seconds are for Visits and the fit.

| Rival | First draw | vs Exchange48 | vs Visits | CPU s |
| --- | ---: | ---: | ---: | ---: |
| Simple | 979763200 | +25.684 (21.989) | −0.195 (−2.871) | 2298.196 / 2393.803 |
| Exchange48 | 983040000 | +35.303 (33.044) | +4.736 (1.771) | 2492.333 / 2592.019 |
| Student32 | 986316800 | +32.031 (28.132) | +2.954 (−0.201) | 2885.152 / 2934.422 |
| Simple | 989593600 | +27.734 (24.093) | +1.855 (−0.799) | 2311.085 / 2403.035 |
| Exchange48 | 992870400 | +35.181 (32.876) | +5.859 (2.844) | 2503.304 / 2588.371 |
| Student32 | 996147200 | +33.398 (29.548) | +3.052 (−0.032) | 2905.929 / 2987.123 |

All CPU checks passed, with the fit spending 1.71–4.16% more
than Visits. Search coverage ranged from 96.50% to 97.42% of
nontrivial calls. The [work ledger](../probes/search/evidence/random/match-trial-work.tsv)
records 24880274200 iterations and 80896 stops. The second pass
kept 6766948 of 20883828 reply options. The longest charge was
64.449 ms. Three workers on the shared M5 Max took 13120.76 s
elapsed, 32563.94 CPU s and 94175232 bytes peak process RSS.
Single-worker replay took 952.01 s, 445.24 CPU s and 71860224
bytes peak RSS.

### Which replies survive search

Review the original [calibration games](#full-battle-calibration)
played by the fitted search and the 1024-game development split of
[fitted self-play](paired-search.md#self-play-archive). The first
sample includes every successfully searched normal turn. The OU
sample follows the prior diagnostic schedule of turns 1, 5, 9 and
so on with at least two choices. It rebuilt 13573 of 13838 requests.
Treat these as development data. Differences between populations
can include differences in which decisions were sampled.

Rebuild the five projected worlds with the actor's own stream. For
Random Battle the projections, selected actions and terminal tapes
must match the archived rows. Use a deterministic thousand-visit
pilot in each world, with the draw from the original decision
stream as key. These can differ from the stochastic live visits.
For OU, reuse the [capacity experiment](paired-search.md#fixed-capacity-ranking-result)
and its request keys. Its aggregate menu counts reproduced exactly
at 632389 offered and 166853 retained. Only join the actual response
after computing the menus. Use the accepted attempt on a retry.

| Rival | Decisions | Tera expected / actual | Offered / kept | Switch expected / actual | Offered / kept |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fitted teacher, OU | 13573 | 409.7 / 633 | 622 / 333 | 1169.3 / 1937 | 1935 / 1091 |
| Simple | 4773 | 63.8 / 239 | 238 / 31 | 487.7 / 82 | 10 / 8 |
| Exchange48 | 5302 | 56.9 / 245 | 241 / 40 | 628.1 / 513 | 138 / 47 |
| Student32 | 6242 | 274.7 / 197 | 190 / 73 | 691.1 / 340 | 101 / 52 |

Expected counts sum the predicted probability for the whole class.
Offered counts the actual response in at least one world. Kept
requires it to survive the follow-up filter in at least one. Match
a Tera response by move and Tera flag and a switch by species.
The [Random Battle ledger](../probes/search/evidence/pressure/random.tsv.gz)
shows that many actual switches are absent from every hypothesis.
For the [OU teacher](../probes/search/evidence/pressure/ou.tsv.gz),
the follow-up rule removes many available switches. The direction
of the forecast error reverses between opponents. The observations
do not determine which options merit more search. Estimate that
effect by changing the search in complete games.

Use a staged build with SHA-256
`9285e8079c469b73c4a85cc5c71f2db92e4d82e9fad7cd154ac9ec5cd906842d`
on the M5 Max. Set `dir` to a fresh extraction of the three
calibration blocks and use the decompressed test split from the
original fitted self-play run. The output class codes 0 through
3 denote ordinary moves, Tera moves, switches and idle actions.
Support and retained count the exact action across worlds.
The remaining columns give each class's probability, total menu
slots and retained slots.

```sh
"$engine" random-match replies "$dir" > random.tsv
"$engine" distill generation pressure test test.tsv > ou.tsv
for f in random.tsv ou.tsv; do
    jaq -sc --from tsv 'def col($j): map(.[$j]) | add;
.[1:] | group_by(.[0]/3276800|floor)[] |
[.[0][0],length, [range(1;3) as $i | (7+3*$i) as $j |
  [col($j), (map(select(.[3]==$i))|length),
   (map(select(.[3]==$i and .[5]>0))|length),
   (map(select(.[3]==$i and .[6]>0))|length)]]]' "$f"
done
```

One worker on the shared M5 Max used 147.83 CPU s over 247.99 s
for the Random Battle pass, with 82444288 bytes peak RSS. A second
reconstruction produced identical rows. The OU pass used 106.12
CPU s over 178.64 s and 21872640 bytes peak RSS.

## Narrow reply search in Random Battle

The [selection on whole matches](paired-search.md#choosing-on-match-scores)
chose a 50% cutoff with local leaders and ties retained. Test those
frozen settings without learning from Random Battle. Keep the prior,
completion rule, pilots, budgets and three opponents from the
[full games](#full-battle-verification). The earlier trial keeps its
original strict deadline.

Use fresh draws, shared chance seeds, both seats, and half credit
for a draw. Reject overlapping rosters against the prior and
previous Random Battle experiments. Each draw has six games.
Keep player 0 as Exchange48, 1 as Paced Visits 11 and 2 as Narrow.
Alternate the order of 1 and 2 by draw and seat. Use the shared
M5 Max with up to eight workers and a single process per worker.
Use the smoke for replay and mutation checks. Only a win on both
[direct holdouts](paired-search.md#training-on-entire-matches)
opens calibration. Reserve these windows exclusively for Narrow.

| Stage | First draw by opponent | Pairs per window |
| --- | --- | ---: |
| Smoke against Exchange48 | 1150156800 | 8 |
| Calibration | 1153433600, 1156710400, 1159987200 | 128 |
| Confirmation on a change | 1163264000, 1166540800, 1169817600 | 128 |
| Test A | 1173094400, 1176371200, 1179648000 | 4096 |
| Test B | 1182924800, 1186201600, 1189478400 | 4096 |

Each group of three lists Simple, Exchange48 and Student32 in
order. Apply the [symmetric decision policy](arena.md#symmetric-decision-deadlines)
to both seats. Record each submitted attempt. Sum retries using
the checked action tape before assigning the first late request.
Require the reliability limit independently for every player and
its opponent in each window. Keep the original native outcome and
the adjudication through all replays. Require at least 90% search
coverage on nontrivial requests from both searches in each test.

Require Narrow spending within 5% of Visits in **every** window
after smoke. Start at six follow-up batches. If only spending fails
calibration, sum the three windows. Reduce the budget by one if
Narrow spent more, increase it by one if it spent less and stop on
an exact tie. Require confirmation of any change. Retire unused
confirmation draws. Withhold preliminary scores.

Require positive paired lower bounds for gains over each control
in both tests against every opponent. Require this for terminal
and adjudicated results. Use the 99-bet bound at threshold 6400,
spending at most 0.00375 across the 24 endpoints. Complete both
native and pinned Showdown checks before qualification.

### Replaying the adjudicated blocks

Use a [staged release](paired-search.md) with SHA-256
`db09dc360e212240c18c3805c166d28a63e619078563be4a6116a847cdd6526a`.
The new format `gen9randombattle-match-2` adds the two search
identities to the header. Each row appends the rival's per-attempt
CPU in submission order, the adjudicated half points and a digest
of the entire preceding row. The original points are terminal half
points. Use a fresh tree for each registration. Number blocks from
zero in opponent order. Smoke has one file. Calibration and
confirmation have three each. Trial has 64 blocks of 64 draws
per opponent per test.

```sh
"$engine" random-match adjudicate reserve > windows.tsv
cmp windows.tsv probes/search/evidence/random/narrow-windows.tsv
mkdir -p panels/smoke
"$engine" random-match adjudicate play smoke 6 0 > panels/smoke/000.tsv
"$engine" random-match adjudicate verify smoke 6 panels
oracle random "$ORACLE" panels/smoke/000.tsv smoke-check
```

The native verifier reads earlier stages before opening a test,
regenerates projected states and checks the choices, response
counts, order, time sums, outcomes and row digests. Real clocks
and the stochastic search itself cannot be regenerated. A
calibration exit with `confirm_batches` permits just that batch
count on confirmation. Preserve failed blocks and unused draws.
The independent checker recognizes the version one trial and the
[registered windows](../probes/search/evidence/random/narrow-windows.tsv).
It regenerates the teams and actions and checks battle mechanics
and terminal results. It leaves the cost and adjudication decision
to the native verifier.

The registration covers 1015912 distinct displayed rosters. It
took 105.04 s elapsed and 52.44 CPU s with 96026624 bytes peak
RSS, including generation of all nine permitted player and rival
identities. The independent release checker has SHA-256
`10517036718c7c8985a02af9261ad088c4cc72a87ed068c24c4d84cf1bcd38ef`.

On the original six-batch calibration block `000.tsv` the same
checker reproduced all 768 Showdown rows byte for byte, using
19.72 CPU s over 39.65 s and 270958592 bytes peak RSS.

### Narrow deadline smoke result

All [48 games](../probes/search/evidence/random/narrow/smoke-0.tar.gz)
passed [native replay](../probes/search/evidence/random/narrow/smoke.txt)
and [Showdown](../probes/search/evidence/oracle/narrow-random-smoke.tsv.gz)
at 723836a. Extract from the parent of `smoke/`. No late requests
or refusals among 2493 decisions. Visits searched 374 of 403
nontrivial requests with 9.787 CPU s. Narrow searched 389 of 417
with 9.706 CPU s. These eight pairs against Exchange48 have no
role in estimating strength or adjusting budgets.

The [work ledger](../probes/search/evidence/random/narrow/smoke-work.tsv)
records 16279600 iterations and 116 guard stops, two with zero
iterations on the stopped call. The donor projection still reports
unmodeled items, 54 Light Clay, 10 Leppa Berry and 93 Scope Lens
messages. Collection took 48.36 s elapsed and 25.50 CPU s with
peak RSS 82296832 bytes. Native verification used 6.17 CPU s
over 13.48 s. It rejected a truncated rival clock, changed
adjudication, out-of-range choice and changed row digest.
Showdown checked 4755 random words and 2900 side requests in
2.97 s with 1.96 CPU s and 253919232 bytes peak RSS. The only
eight repeated tapes came from exchanging labels between identical
Exchange48 policies.

## Which switches the sampler can see

Of 935 actual switches on the [audited calibration
positions](#which-replies-survive-search), **all 218 switches to a
previously displayed species were offered** in at least one world.
Among the 717 switches to species absent from the public roster,
31 appeared. Only twelve of those survived the filter. On this
sample the loss before pruning was 686 switches and the loss at
pruning was 142. Neither count measures the value of responding
to a switch.

| Rival | Displayed | Offered | Kept | Unseen | Possible from active donor | Expected in five | Offered | Kept |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Simple | 9 | 9 | 7 | 73 | 73 | 2.50 | 1 | 1 |
| Exchange48 | 122 | 122 | 43 | 391 | 375 | 14.42 | 16 | 4 |
| Student32 | 87 | 87 | 45 | 253 | 247 | 9.30 | 14 | 7 |

The [switch ledger](../probes/search/evidence/pressure/support.tsv.gz)
uses the same normalized target species as the reply audit. Displayed
means the species currently appears in the public tracker, including
inactive rows. Disguise and form changes can affect this classification.
No opponent request, hidden set or target enters the proposals.
The evaluator joins the opponent's action only after checking the
entire recorded game.

Enumerate the prior tickets compatible with the public active set.
Each supplies a six-member team. For each of the six cyclic bench
offsets skip revealed species numbers and stop when the hidden slots
are full. Count the ticket and offset combinations offering the target.
With fraction `p` the expected inclusion probability on five independent
draws is `1 - (1-p)^5`. The ledger reports one for a displayed species.
Compare presence in the five projected parties with availability as
a switch in the donor's root menus. The two indicators agreed on
every switch. Every per-request offered count matched the earlier
ledger.

Of 717 unseen targets, 715 names occurred in the full prior, 695
had positive probability from the active donor and 664 of those
were missed on the realized draws. The five worlds already supplied
12520 distinct hidden species across 12795 slots, counting distinct
names within each request. Just removing duplicate species would
free 275 slots. The higher-priority question is how to use the
limited slots to represent *plausible responses*, while retaining
the observed facts and measuring calibration separately.

Use the same three extracted calibration files as for the reply
audit. Run the staged release with SHA-256
`c79e037cddea9bae8fa7b4319c524b9ee7485ffc819599e92e83584ca5fc9cb2`.

```sh
"$engine" random-match support calibration > support.tsv
gzip -dc probes/search/evidence/pressure/random.tsv.gz |
  jaq -r --from tsv --to tsv 'select(.[3]==2)|[.[0],.[1],.[2],.[5]]' > original.tsv
tail -n +2 support.tsv |
  jaq -r --from tsv --to tsv '[.[0],.[1],.[2],.[11]]' | cmp - original.tsv
```

The replay took 32.62 s elapsed and 14.89 CPU s with peak RSS
79085568 bytes on the shared M5 Max. These observations concern
the earlier player's decisions. They provide no new competitive
or transfer result.

## Learning likely switch destinations in OU

Condition on a voluntary switch. Which bench species will enter?
Use the [fitted player's self-play](paired-search.md#self-play-archive)
to learn a preference among visible alternatives. The Random
Battle [switch census](#which-switches-the-sampler-can-see) motivates
the test. No Random Battle response, result or private set supplies
a training label.

Replay the 4096 training games in seed order. Use both perspectives,
on turns congruent to one modulo four with a move request and at
least two displayed actions for the observer. Read the public
active types and displayed base stats. For the opposing bench
include all public non-fainted species except the active. Join
the selected switch using the other channel after the public
features are fixed. Count missing and ambiguous targets. A single
destination needs no ranking.

For each candidate, score the strongest and weakest type matchup
of the observer's active against the candidate, and the strongest
in the opposite direction. Use base-two exponents for both type
charts and score an immunity as −3. Add indicators for higher
base speed, higher speed with a super-effective matchup and
resisting both types. Add the candidate's base HP, defense on
the active's higher attacking stat (physical on ties), best
attacking stat and speed, each divided by 128. Do not infer
actual moves, abilities or speed order from these features.

Fit one conditional softmax over the displayed options with
the existing 24-pass optimizer, step 0.04 divided by the square
root of the pass number and ridge coefficient 0.0005. Serialize
before opening the 1024 diagnostic games. On each split require
at least 95% of all switch targets identified, lower mean log
loss than uniform on choices with alternatives and a positive
one-sided paired lower bound on the gain in multiclass Brier score.
Average the per-switch differences within each game, including
both seats. Count a game without an eligible observation as zero.
Use the 99-bet bound with threshold 400 after halving differences
to lie in [−1,1]. Report the result in original Brier units.
Report predicted and realized option counts in tenths.

```sh
"$engine" distill generation switches train.tsv test.tsv learned
```

A pass justifies a proposal experiment. A preference among known
alternatives is not an estimate of team membership, the probability
of switching or the benefit of spending search on a switch.

Use the staged release with SHA-256
`28552b0b754e09721c5d37a1ea34d9e78db9af6a75c68e7909ca9e8891ac00a9`.
Decompress `probes/search/evidence/generation/{train,test}.tsv.gz`
for the two input streams.

### OU switch preference result

The [model and option ledgers](../probes/search/evidence/pressure/destinations)
from 4fa5852 cleared the OU diagnostic. Each row identifies the
switch by its zero-based target index after exclusions. A dash
means missing or ambiguous. The two loss columns compare uniform
with the fit over all scored switches. The last column uses games
as the independent units, with the paired lower bound in parentheses.

| Split | Switches | Missed | Single target | Compared | Brier | Log loss | Mean Brier gain per game |
| --- | ---: | ---: | ---: | ---: | --- | --- | --- |
| Train | 7828 | 14 | 590 | 7224 | 0.72077 → 0.58904 | 1.32493 → 1.08023 | +0.11017 (+0.09460) |
| Diagnostic | 1967 | 2 | 114 | 1851 | 0.72050 → 0.58272 | 1.32262 → 1.06816 | +0.11553 (+0.08437) |

Calibration is imperfect. For example, on the diagnostic split
the 2036 alternatives assigned probabilities in [0.1,0.2) took
250 switches against 296.56 expected. The 524 alternatives in
[0.4,0.5) took 264 against 234.47 expected. Keep every bin in
the [report](../probes/search/evidence/pressure/destinations/results.txt).

A second replay and fit reproduced the complete directory and report
byte for byte. Truncated training and substituting the test stream
both failed before publication. On the shared M5 Max the first
pass used 6.63 CPU s over 10.67 s with peak RSS 15859712 bytes.
The second used 6.64 CPU s over 10.32 s with peak RSS 15843328
bytes.

## Targeting unseen switch responses

Use the [OU destination model](#ou-switch-preference-result) as a
proposal distribution over *possible switch responses*. Keep the
public information and all sampled sets for displayed opponents
identical. Do not train on Random Battle responses. Compare three
ways to fill the remaining slots of the same five worlds.

* Original uses the active donor and its cyclic offset as before.
* Spread keeps the first world. For each of the other four, list
  its original bench first, then 15 further benches sampled from
  the compatible active tickets with independent cyclic offsets.
  Choose the bench adding the most distinct species to the worlds
  built so far. Keep the first on ties.
* Target uses the same 65 bench proposals. Break ties on additional
  species count by the largest total estimated switch mass on
  **new** species. Break remaining ties by original proposal order.

Retain the public active, known sets, positions, displayed team
size, species exclusions and the lead constraint. Each proposed
hidden group comes from one actual prior team. Its donor has a
compatible active set. Keeping the original sampled active set
can still mix different donors. These are hypotheses and the same
limitations as [full battles](#full-battle-verification) apply.

Compute a frequency distribution on the unseen species in the
65 benches. For Target, multiply each frequency by the exponential
of its OU logit and normalize over the same support. This models
which species could enter given a switch to an unseen opponent.
It does not replace the prior probability of a Pokémon being on
the team. The frequencies give a calibration control. Report
multiclass Brier loss including switches to unrepresented species,
which receive probability zero. Use a separate random stream for
alternate benches. Keep the five original worlds when all species
are displayed. Never read the opposing command while sampling.

### Five-world coverage protocol

Use the [original calibration positions](#which-switches-the-sampler-can-see)
for replay checks. Then replay the fitted policy's 24576 games
in the [retired full trial](#full-battle-result). The archived
players and results are fixed. The first 96 blocks form A and
the other 96 form B. Each panel includes Simple, Exchange48 and
Student32 in order, 2048 paired draws per opponent. Use only
the original player's searched move requests. Verify both actions
and outcomes before joining the target. Report exact target
availability in root menus before search, including every
previously known switch. A miss in all five worlds counts as
zero even if the species occurs in another proposal.

For each draw average the differences in exact coverage over
unseen switches in both seats, assigning zero if none occur.
In each panel require a positive paired lower bound on Target's
advantage over Original and over Spread. Use threshold 1600
in the 99-bet bound, spending at most 0.0025 on four endpoints.
Require no fewer known targets represented than Original, and
lower average Brier loss than frequency alone in each panel.
Report each rival separately. A pass warrants measuring retention
after search and decision quality in fresh matched games. It
cannot change the old scores or qualify a player.

### Replaying hypothesis comparisons

The archived trial has SHA-256
`0a4dce54e9c93d5b22af3344f1d307dbcbfe950ed6d93a8831a4698b497e0905`.
Extract it into an empty `trial` directory. Use another directory
for [calibration](#full-battle-calibration). The staged executable
checks the exact calibration file identities or the ordered bytes
of an entire panel before replay. Run the three commands separately.

```sh
"$engine" random-match hypotheses calibration calibration > calibration.tsv
"$engine" random-match hypotheses a trial > a.tsv
"$engine" random-match hypotheses b trial > b.tsv
```

The independent alternative stream uses the original decision seed
XOR `0x6e2d09d10a55b9af` on the Teams stream. Build the switch
preferences and all three sets of root menus from the observer's
public tracker and own view. Resolve the actual switch and score
it after the archived battle and state digests match. No visits
or downstream win counters are involved.

Each output row gives one observed switch. `visible` records
whether it was already displayed. `pool` counts possible hidden
destinations among all 65 proposals. The three support counts
give numbers of worlds that offered the target. Frequency, model
probability and Brier losses apply to unseen targets. For visible
targets these columns are zero and excluded from scoring. The
last three columns count distinct switch actions available under
each rule. The summary counts draws even if they contain no
switches. Each support vector reports the number of targets, then
the counts offered by Original, Spread and Target, in that order.
A failed coverage gate exits with an error after writing all rows.

The staged release executable with SHA-256
`02d164c03bf38aa55b9dcbb5a2189104810baf88ac8f7b74e99c5e410459cb9f`
reproduced the original keys, visibility, support and distinct
switch counts on all [935 calibration switches](../probes/search/evidence/pressure/coverage/calibration.tsv.gz).
Swapping a block, removing a panel and substituting trial data
for calibration each failed before emitting any rows.

The [rehearsal](../probes/search/evidence/pressure/coverage/calibration.txt)
included 261 of the 717 unseen switch targets somewhere in the
65 proposals. The five selected worlds offered 31 with Original,
34 with Spread and 34 with Target. All three covered the 218
visible switches. Target's Brier loss of 1.01233 exceeded the
frequency baseline of 1.00362. These numbers check the procedure
only. On the shared M5 Max it took 20.00 s elapsed and 16.38 CPU s
with 74366976 bytes peak RSS.

### Five-world coverage results

Target recovered more unseen switches in both panels, but it
failed the coverage protocol. Its advantage over Spread was
uncertain in A and its probability estimates were worse than
frequency alone in both. Retire this rule before testing allocation
or playing new games. The archived [A](../probes/search/evidence/pressure/coverage/a.tsv.gz)
and [B](../probes/search/evidence/pressure/coverage/b.tsv.gz) rows
include all 29550 switches from 24576 fitted games.

| Panel and rival | Unseen | In proposals | Original | Spread | Target |
|---|---:|---:|---:|---:|---:|
| A Simple | 1173 | 407 | 51 | 53 | 58 |
| A Exchange48 | 6403 | 2365 | 253 | 261 | 322 |
| A Student32 | 3822 | 1357 | 154 | 164 | 207 |
| B Simple | 1161 | 402 | 41 | 40 | 57 |
| B Exchange48 | 6308 | 2318 | 259 | 267 | 322 |
| B Student32 | 3800 | 1378 | 149 | 149 | 246 |

The paired gains below weight each draw equally and include
draws without a switch. They differ from ratios of totals in
the table. Gains and lower bounds use percentage points.

| Panel | Over Original | Lower | Over Spread | Lower | Frequency Brier | Target Brier |
|---|---:|---:|---:|---:|---:|---:|
| [A](../probes/search/evidence/pressure/coverage/a.txt) | +0.947 | +0.004 | +0.820 | −0.128 | 1.00369 | 1.01208 |
| [B](../probes/search/evidence/pressure/coverage/b.txt) | +1.327 | +0.442 | +1.233 | +0.326 | 1.00361 | 1.01176 |

All three rules covered 3468 of 3468 previously displayed
targets in A and 3414 of 3415 in B. The shared miss was turn 1
of draw 996147239 as P1 against Student32. Regenerate P2 with
`gen5,620e768cc7a41261`, the seed for team key 1992294479.
Zoroark led with Illusion and Gengar was last. The actual
switch into Gengar matched the displayed active species.
The public display alone cannot establish identity. Preserve
this case and the original counts.

Only 8227 of 22667 unseen targets appeared anywhere in the
proposals. A probability forecast normalized within a finite
sample gives every omitted species zero mass. Test a distribution
over the full prior separately from which worlds enter search.
Both panels are development data for that investigation.

The same staged executable as the rehearsal took 230.00 and
231.81 elapsed seconds, 172.23 and 173.65 CPU seconds, with
99876864 and 99713024 bytes peak RSS on the shared M5 Max.

### Full-prior switch protocol

Use the [same public inputs](#replaying-hypothesis-comparisons).
Test whether retaining all prior species in the forecast
improves probability and exact support together. The two
archived panels helped motivate this experiment. They serve
as development checks and cannot confirm new strength.

1. Count each species' non-lead occurrences in the 131072
   independent teams. Remove displayed species numbers. Give
   a species with only leads half a ticket. Normalize to get
   frequency `p`. For `q`, reweight these counts by the
   exponentiated frozen OU switch preference and normalize
   again. Keep probability separate from menu size.
2. Fit a single mixture weight on the 717 unseen switches from
   the prior 768 calibration games. Minimize mean categorical
   Brier loss along `p + a(q − p)` for `0 ≤ a ≤ 1`. Count
   missing targets in the loss. Freeze this weight on both
   panels. This adapts to Random Battle. Preserve the original
   zero-shot evidence.
3. Keep the first world unchanged. Keep every displayed set
   and every active-set ticket in all five. For each remaining
   world in order, remove at most one hidden slot, starting
   with the smallest loss of covered probability. A duplicate
   has zero marginal cost. Skip removals that leave the
   roster outside the checked composition limits. Insert the
   highest-mass compatible species absent across the worlds
   only for a strict increase in covered mass. Draw its actual
   set from an independent non-lead prior ticket. Recompute
   coverage before editing the next world.
4. Compare the original five worlds, the same expansion with
   `p` only and expansion with the fitted mixture. Check
   species numbers, type counts, shared weaknesses, double
   weaknesses, Freeze-Dry weakness and level-100 counts on
   edited worlds. These are partial generator constraints.
   Hypotheses can still combine sets from different donors.
   They are never entered as actual teams.
5. Keep the [paired coverage gates](#five-world-coverage-protocol)
   with frequency expansion replacing Spread. Also report
   forecast mass on offered unseen species against empirical
   coverage. Check the original keys, visibility and root
   support against the previous audit. A pass advances to
   a distinct allocation test and then fresh games. A miss
   leaves the incumbent sampler in place.

### Replaying the full-prior forecast

Use the same input directories as in [the five-world replay](#replaying-hypothesis-comparisons).
The `prior` subcommand fits the mixing weight on the checked
calibration archive in each invocation before reading the requested
panel. For the calibration invocation it repeats the 768 games
to check the fitted forecast. No calibration rows enter A or B.

```sh
"$engine" random-match prior calibration calibration > rehearsal.tsv
"$engine" random-match prior a calibration trial > a.tsv
"$engine" random-match prior b calibration trial > b.tsv
```

For each unseen switch let `y` mark the selected species. The fit
accumulates the two sums of squared error `P` and `Q` and the sum
`E` of squared distances between the two forecasts. Clip
`(P − Q + E) / (2E)` to the unit interval. This counts the unit
error of a target outside the catalogue in both losses. Break
equal candidate scores by ascending species ID and equal removal
costs by bench order. Draw non-lead tickets from the Teams stream
with the original key XOR `0x31ecd21575cb4f19`.

The first fifteen output columns retain the five-world layout.
`pool` now counts all remaining prior species. Frequency expansion
takes the place of Spread. The next three columns sum the fitted
probability on distinct offered hidden responses in each menu.
All three sums use the same fitted distribution. The final
`actual_species` is the normalized destination from the verified
rival action. Only the scoring pass sees this label. The
calibration switch counts, missing files and changed input
digests are checked before publishing a fitted coefficient.

### Full-prior calibration

The 56b2839 staged release with SHA-256
`bad08e6d751d57b089f9dea53fdfbd765706315de48f53192d5d41724f155e11`
reproduced all earlier calibration columns byte for byte in
`hypotheses` mode. Missing input, block substitution and swapping
the trial for calibration all failed before any rows were released.

On the [rehearsal](../probes/search/evidence/pressure/prior/calibration.txt)
the fitted weight was 0.4487615527559975. Brier loss was 0.997974
for frequency and 0.997300 after fitting. The fitted forecast
assigned original, frequency-expanded and targeted menus 3.71%,
4.19% and 6.71% of hidden response mass on average. They covered
31, 26 and 44 of the 717 unseen targets respectively. All three
covered every one of 218 previously displayed switches. These
are training numbers. The run took 39.67 s elapsed and 31.06 CPU s
at peak RSS 76431360 bytes on the shared M5 Max.

Both [unseen targets missing from the prior](../probes/search/evidence/pressure/prior/calibration.tsv.gz)
were Zacian-Crowned. Regenerate draw 963379236 as P2, turn 1,
and draw 963379269 as P1, turn 3. The generated opponent set lists
Zacian with Rusted Sword. The native battle converts it to
Zacian-Crowned before the first request. The raw roster prior
indexes the starting set. An executable regression checks both
sides of this discrepancy. Keep both losses and qualify any
battle-start normalization separately.

### Full-prior coverage result

**The calibrated expansion cleared both development panels.**
On 24576 archived battles the same five-world budget covered 1482
of 22667 unseen switches (6.54%), up from 907 (4.00%) originally.
Frequency expansion covered 903 (3.98%). These are pooled counts.
The paired test weights each draw equally. This result concerns
availability before search. It establishes neither retention
nor a win-rate gain.

| Panel and rival | Unseen | Original | Frequency | Calibrated |
|---|---:|---:|---:|---:|
| [A](../probes/search/evidence/pressure/prior/a.tsv.gz) Simple | 1173 | 51 | 43 | 70 |
| A Exchange48 | 6403 | 253 | 251 | 388 |
| A Student32 | 3822 | 154 | 144 | 288 |
| [B](../probes/search/evidence/pressure/prior/b.tsv.gz) Simple | 1161 | 41 | 45 | 57 |
| B Exchange48 | 6308 | 259 | 261 | 383 |
| B Student32 | 3800 | 149 | 159 | 296 |

Paired gains and their one-sided lower bounds are in percentage
points. Brier losses compare probabilities across the catalogue.
The shared mixing weight came exclusively from calibration.

| Panel | Over Original | Lower | Over Frequency | Lower | Frequency Brier | Fitted Brier |
|---|---:|---:|---:|---:|---:|---:|
| [A](../probes/search/evidence/pressure/prior/a.txt) | +2.028 | +1.453 | +2.191 | +1.522 | 0.997928 | 0.997090 |
| [B](../probes/search/evidence/pressure/prior/b.txt) | +1.878 | +1.301 | +1.730 | +1.049 | 0.997899 | 0.996990 |

The fitted forecast assigned 6.71% and 6.70% of unseen response
probability to the calibrated menus. Observed frequencies were
6.55% and 6.53%. Agreement varies by rival. Original support,
visibility, row keys and distinct action counts matched all
29550 rows of the [earlier comparison](#five-world-coverage-results).
All three rules offered 6882 of 6883 displayed switches, with the
same Illusion miss. The 84 unseen switches with zero prior mass
were Zacian-Crowned (27 and 23) and Zamazenta-Crowned (16 and 18).

Use the [calibration executable](#full-prior-calibration) and
[replay commands](#replaying-the-full-prior-forecast). On the shared
M5 Max, A and B took 212.79 and 199.36 s elapsed, 184.63 and
176.99 CPU s with peak RSS 102121472 and 101777408 bytes.
Keep the frozen comparison intact when studying allocation.
Measure actual retained actions and visits before testing a
new player on fresh, matched-CPU games.

# Exchange ranking on mixed Gen 9 OU teams

## Frozen test

Before opening the new transfer schedule, freeze Exchange48
`d032aa91b45a22c03b8071ea1c8617015041c7266bc76b774a4c0ef94960dd58`
against epoch 64. This is a native transfer experiment. It cannot
override the three-opponent development gate or qualify external play.
Student32 is still the Sets development incumbent.

Use the [student protocol](student.md) with 16384 consecutive seed pairs
per endpoint starting at 199884800, stride 32768, in order Sets Simple,
Sets duel, Uniform Simple and Uniform duel. This uses the first half of
each aligned domain so XOR 0x5eed cannot mirror a pair. Require every
battle to verify and each roster to be distinct from training, the prior,
the two previous transfer schedules and the current development draws
listed in the evaluator. Reject the run on any collision. Keep the
one-sided mixture threshold 80 for four simultaneous comparisons within
this test. Require four strictly positive lower bounds. This tests new
draws from two training distributions, not zero-shot transfer.

## Training and screening

Use a release build of all examples and the verifier. Run from the
checkout root with target/release/examples and target/release on PATH.

```sh
f=crates/porygon/tests/fixtures
evolve exchange "$f/student32.txt" 48 >ex48
cmp ex48 "$f/exchange48.txt"
transfer screen "$f/student32.txt"
transfer exchange "$f/student32.txt"
transfer tuned ex48
lab round exchange:ex48 linear:"$f/epoch64.txt" 193331200 128 32 round
transfer frozen ex48
```

Exchange estimates damage and exposure from public types, revealed
moves and own stats. It scores whether a reserve can attack before
fainting, including the turn spent switching. It uses approximate
damage, status and move reliability features. Weather, abilities,
conditional moves, items, multihit and Tera interactions can all
invalidate estimates. The prior votes for the frozen student's action.
Only Pikapro resolves transitions. The policy has no team generator
input, access to the hidden battle or future randomness.

Fit 20 weights including the student's vote on 48 generations of 24
antithetic candidates, each playing 24 pairs per generator, both seats.
Use equal sets of opponents rotating through heuristic, epoch 64, the
student and the current mean. Start at 190054400 and end before
190057249. The top six update the mean. This adds 110592 replay-verified
games to the frozen student's experience. All exploratory screens share
768 pairs per endpoint from 186777600 with stride 32768.

## First results

At 75845ce the fixed test passed all four comparisons over 262144
replay-verified games and 274348 distinct audited rosters. Scores
include draws at half credit. The conservative Hoeffding interval
still crosses zero for Sets duel.

| Population | Opponent | Exchange48 / 32768 | Epoch 64 / 32768 | Gain, pp | Simultaneous lower, pp |
|---|---|---:|---:|---:|---:|
| Sets | Simple | 20168 | 17934 | 6.82 | 5.55 |
| Sets | Duel | 23080 | 22552 | 1.61 | 0.47 |
| Uniform | Simple | 18514 | 16857 | 5.06 | 4.01 |
| Uniform | Duel | 19611 | 18664 | 2.89 | 1.89 |

In the development round, Simple advanced at 640 pairs (+5.86 pp).
Duel and heuristic were inconclusive at 4096 (+1.21 and +1.90 pp).
The v4 pilot scored 64 vs 50 points out of 256 (+5.47 pp, descriptive
paired ±2 SE interval −1.02 to +11.96). All four screens were
inconclusive. Use the [isolated arena](arena.md) with the original
4096-team prior, offsets 0, 32, 64 and 96 from 196608000 and separate
output directories. The four screens ran concurrently.

```sh
lab exchange:ex48 linear:"$f/epoch64.txt" v4:prior 5 250 196608000 16 2 fp0
```

The timings are unmatched. This does not establish independent
competitive improvement against Foul Play.

## Structural replication protocol

Keep exactly the same Exchange48 weights. Build both rosters from
three Sets and three Uniform members each. Interleave the first three
members of each independent draw. Require both teams to validate unchanged.
Skip invalid compositions before play. Fail on any repeated roster
including the earlier frozen test, any missing game or insufficient draws.
Take the first 12288 legal pairs out of 16384 attempts starting at
203161600 for Simple and 203194368 for duel. For each pair, play both
seats with Exchange48, epoch 64, Student32 and the initial exchange
weights on Student32. Test the six paired differences against Exchange48
using threshold 120 for simultaneous one-sided 95% bounds. Require all
six positive. This tests a new composition of familiar set sources.
Simple is the only external implementation in these six endpoints.

Run `transfer hybrid "$f/exchange48.txt"`. The first three members of
the Uniform draw use the team stream with seed bit 48 toggled. The
test completed 196608 verified games over 323500 audited rosters.
Four of six comparisons passed. The command returns a failed gate.

| Opponent | Control | Exchange48 / 24576 | Control / 24576 | Gain, pp | Lower, pp |
|---|---|---:|---:|---:|---:|
| Simple | Epoch 64 | 14383 | 13179 | 4.90 | 3.47 |
| Simple | Student32 | 14383 | 14000 | 1.56 | 0.14 |
| Simple | Initial | 14383 | 14023 | 1.46 | 0.25 |
| Duel | Epoch 64 | 16032 | 15941 | 0.37 | −0.98 |
| Duel | Student32 | 16032 | 16159 | −0.52 | −1.82 |
| Duel | Initial | 16032 | 15609 | 1.72 | 0.58 |

The learned head improved over initialization against both opponents
under the mixture test. Conservative Hoeffding intervals cross zero for
both of these comparisons. The duel results prevent a broader claim.

## Counterfactual lead protocol

Freeze Lead48 (SHA-256
`7fa32a965d8ed32b6a27f898698d3fba5ef9e080973f36bad6e8bca11aaff32d`)
before testing. It changes team order at preview only. The rest of
the game uses Exchange48. Fit a regularized linear model on 16384
independent training draws from 206438400, alternating generators and
balancing seats. Run all six leads with a common battle seed and common
opponent within a draw. Use 25% epoch 64, 25% heuristic and 50%
Exchange48 with a rotating forced lead. Center the features and game
scores within each six-action group. The trainer learns which lead
does better than its five alternatives on average. Opponent features
come only from public preview, including estimated matchups against the
fastest visible base speed. No hybrid rosters were used in training.

Evaluate the first 12288 valid pairs from each of six 16384-attempt
windows starting at 219545600 with stride 32768. In order use Sets,
Uniform and hybrid, each against Simple then duel. Require roster
separation from the previous tests, training draws and intervening
development screens. Compare against epoch 64, Student32 and Exchange48
on identical draws with both seats and replay verification. Use the
same mixture with threshold 360 for 18 simultaneous one-sided lower
bounds. Report all contrasts, including regressions. Require every
bound positive for a clean sweep. Separately report whether all six
epoch 64 contrasts and all six Student32 contrasts passed within this
same family. This is a native comparison. It cannot establish strength
against Foul Play.

## Reproducing the controls

At 5f5189d, `evolve synthetic >synthetic` clones epoch 64 decisions on
1024 games against heuristic, alternating Uniform and Sets from
183500800. This yielded 26593 eligible decisions. Run
`evolve mixed synthetic 32 >s32` for the same 73728-game terminal
budget as the mixed student. Use the original revision for identical
training provenance. At 75845ce, `evolve exchange s32 48 >sx48`
repeats exchange training with this synthetic base. Neither training
run uses teacher labels from Foul Play. This control changes the
imitation corpus as well as the teacher, so it cannot isolate the
teacher effect alone.

Development points out of 1536 per arm, in endpoint order Sets
Simple, Sets duel, Uniform Simple, Uniform duel, from the
`transfer screen`, `transfer exchange` and `transfer tuned` commands
above. These shared draws were used for selection.

| Model | Sets S | Sets D | Uniform S | Uniform D |
|---|---:|---:|---:|---:|
| Epoch 64 | 848 | 1057 | 779 | 881 |
| Student32 | 913 | 1115 | 733 | 786 |
| Mixed32 | 914 | 1100 | 780 | 843 |
| Synthetic imitation | 838 | 1049 | 800 | 858 |
| Synthetic tuned | 856 | 1061 | 815 | 864 |
| Student32 initial exchange | 920 | 1048 | 812 | 869 |
| Mixed32 initial exchange | 921 | 1042 | 825 | 859 |
| Synthetic initial exchange | 905 | 1048 | 829 | 878 |
| Synthetic trained exchange | 885 | 1071 | 861 | 890 |
| Exchange48 | 948 | 1087 | 863 | 914 |

For the lead experiments use the same paths and environment.

```sh
evolve leads "$f/exchange48.txt" >leads
cmp leads "$f/lead48.txt"
lab round lead:leads exchange:ex48 209715200 128 12 lead-round
lab round lead:leads student:"$f/student32.txt" 216268800 128 32 challenge
lab lead:leads linear:"$f/epoch64.txt" v4:prior 5 250 212992000 16 2 leadfp0
transfer leads leads
```

Against Exchange48 the lead policy gained 2.25 points on Simple
(inconclusive at 1536 pairs), 3.61 on duel and 3.66 on heuristic
(both advanced at 1024 pairs). Against Student32 all three were
inconclusive at 4096 pairs (+2.19, +0.40 and +1.93). In four v4
pilot screens with the same offsets as before, Lead48 scored 46 vs
42 points out of 256 (+1.56 pp, paired ±2 SE −4.30 to +7.43).
The external pilots use different schedules and cannot compare
Lead48 directly with Exchange48. Preserve the lab incumbent.

## Lead replication results

The frozen comparison completed 589824 replay-verified battles. The
audit counted 553319 distinct rosters including exclusion sets.
Each cell below gives the gain in percentage points followed by the
simultaneous lower bound in parentheses. Each row has 24576 games per
policy. The raw paired histograms are in commit 59c6dc4.

| Teams | Opponent | Lead48 points | vs Epoch 64 | vs Student32 | vs Exchange48 |
|---|---|---:|---:|---:|---:|
| Sets | Simple | 15483 | +8.00 (+6.38) | +2.62 (+1.01) | +1.30 (−0.08) |
| Sets | Duel | 18030 | +4.67 (+3.21) | +1.14 (−0.30) | +2.94 (+1.65) |
| Uniform | Simple | 14100 | +5.03 (+3.67) | +9.19 (+7.84) | +0.66 (−0.45) |
| Uniform | Duel | 15177 | +5.04 (+3.75) | +10.09 (+8.80) | +2.11 (+1.04) |
| Hybrid | Simple | 14490 | +5.42 (+3.82) | +2.01 (+0.43) | +0.92 (−0.37) |
| Hybrid | Duel | 16810 | +3.50 (+2.02) | +2.27 (+0.82) | +2.69 (+1.48) |

All six epoch 64 contrasts passed. Five of six Student32 contrasts
passed. All three duel comparisons with Exchange48 passed but none
of the three Simple comparisons did. The 18-comparison command exits
nonzero as specified. The lead intervention changes the reserve order
as well as the lead, which can affect tie breaking. No claim isolates
lead choice alone. The Simple and duel opponents are distinct from
training, but duel shares Porygon code. Keep external qualification
separate. All inference assumes independent seed pairs and uses the
declared family for each protocol. Repeated experiments across the
campaign do not share an error budget.

## Reserve-order ablation

Run `transfer order "$f/lead48.txt"` on the frozen model. Promote
the learned lead to the front of Exchange48's speed-sorted preview,
preserving the relative order of the other five. Compare this variation
to Exchange48 (lead intervention) and Lead48 (reserve-order intervention).
Use the same six populations and stride as the lead replication, starting
at 222822400 with 4096 valid pairs per population. Use threshold 240
across twelve exploratory paired contrasts. The ablation is a diagnostic
with no promotion authority.

The 147456 verified games gave the following gains in percentage
points, in Sets, Uniform and hybrid order. Compared with Exchange48,
the learned lead with speed-sorted reserves gained +0.60, +0.44 and
+1.49 on Simple and +2.84, +2.28 and +1.55 on duel. Only Sets duel
and Uniform duel had positive simultaneous lower bounds (+0.78 and
+0.58). Compared with Lead48, changing reserve order alone shifted
scores by +0.16, −0.13 and −0.11 on Simple and +0.06, +0.18 and +0.02
on duel. No reserve-order contrast cleared the threshold. This supports
a lead-selection effect on duel. It does not prove equivalence.

## Fast and unknown leads

Freeze the next diagnostic before collecting results. For each
registration pair, play all 36 lead combinations under one common
battle seed, with independent player streams, both players using
Exchange48 after preview and the other five sorted by own Speed.
The fast response uses the fastest own Speed stat, breaking ties by
registration order. The unknown response averages uniformly over all
six leads, including the fastest. The policy sees only its own stats
and the public preview. It never observes the other lead before
selecting its own. These two responses are controlled probes of
opening choice. Neither is an independent opponent family.

Use 8192 training pairs at 452198400 alternating Sets and Uniform.
Learn three linear heads on centered within-team features from Lead48,
with the same 160 gradient steps and 0.001 regularization. Targets are
the score against fast, the mean score against unknown and their
equal mixture. Both seats contribute training rows. No hybrid training.
Use 8192 valid test pairs per population starting at 455475200 with
stride 32768, in Sets, Uniform and hybrid order. Check prior and
historical lead exclusions, generator validity and unique rosters.
Reject incomplete matrices or any replay failure.

Average both players' scores as the evaluated policy within each
draw, using complementary scores for opposite seats and half credit
for draws. A complete matrix is **one** sample. For each population
compare Lead48 to speed and the mixed head to Lead48 against both
responses. Also compare the fast head to the uniform-response head
against fast and the reverse against unknown. Test whether Lead48's
gain over speed is greater against fast than against unknown by
halving the paired difference of gains before bounding it. Use a
threshold of 420 across all 21 one-sided bounds, reporting the
interaction on the original scale. This diagnostic cannot promote
a model or establish performance against Foul Play.

### Full opening matrices

**Lead48 gains more against fast leads, and also beats speed against
unknown openings.** Both effects and the difference between them
replicated on all three populations. Using a mixed response target
did not establish an improvement over Lead48. Keep Lead48 frozen.

Each entry gives the paired gain in percentage points with its
simultaneous lower bound in parentheses.

| Policy contrast | Response | Sets | Uniform | Hybrid |
| --- | --- | ---: | ---: | ---: |
| Lead48 vs speed | Fast | +1.96 (+0.60) | +2.07 (+1.01) | +1.96 (+0.68) |
| Lead48 vs speed | Unknown | +0.79 (+0.03) | +0.73 (+0.10) | +0.80 (+0.06) |
| Difference of Lead48 gains | Fast minus unknown | +1.17 (+0.10) | +1.34 (+0.53) | +1.16 (+0.13) |
| Mixed vs Lead48 | Fast | +0.49 (−0.58) | −0.04 (−0.80) | −0.09 (−1.05) |
| Mixed vs Lead48 | Unknown | +0.08 (−0.39) | +0.09 (−0.25) | −0.43 (−0.89) |
| Fast vs unknown head | Fast | +0.76 (−0.72) | +0.85 (−0.21) | −0.18 (−1.49) |
| Unknown vs fast head | Unknown | +0.85 (+0.22) | +0.27 (−0.21) | +0.98 (+0.37) |

At 2065eba all 1179648 games passed replay. The 8192 training
matrices and 24576 evaluation matrices had distinct seed and action
checksums. There were 716263 distinct audited rosters including
exclusions. The hybrid window reached 455549131 after 204 skipped
registration pairs. Four workers on a shared macOS arm64 M5 Max used
119.91 s elapsed, 385.49 s process CPU and 109707264 bytes peak RSS.
No games with invalid registrations contributed a score.

The [archive](../probes/search/evidence/openings) preserves all three
heads, the response matrices and the paired histograms. Each matrix
is a 36-character string in P1-major order, with a digit equal to
twice the P1 score. Keep leading zeros. The checksum covers the
36 ordered action shards. Slot strings use one-based registration
indices for speed, Lead48 and, on test draws only, the fast, unknown
and mixed heads. Regenerate with the locked workspace and a fresh
output directory.

```sh
cargo build --release --locked --offline -p porygon --example transfer
target/release/examples/transfer openings "$TMPDIR/openings" || exit 1
r=probes/search/evidence/openings
gzip -dc "$r/matrices.tsv.gz" | cmp - "$TMPDIR/openings/matrices.tsv"
for file in fast.txt unknown.txt mixed.txt comparisons.tsv; do
  cmp "$TMPDIR/openings/$file" "$r/$file" || exit 1
done
```

## First voluntary switch

Freeze Lead48 with its original reserve order and Exchange48 continuation.
At the first move request where the policy chooses a switch and could
use a move, compare that switch with the choice of the same policy
when restricted to the visible moves, including Tera. Keep the full
menu, turn, request ordinal, seat, team order and seed common to both
branches. The opponent receives its own view in each game. Both
policies resume immediately after this one choice, including on any
retry after a hidden restriction.

Verify each battle by replay. Check the complete tape prefix and both
accepted decisions. Record a refused choice separately and require
identical tapes and outcomes when refused or when there is no proposal.
Keep those draws in evaluation. Use the paired menu in switch, move
order for the 36-feature, 16-unit Student head. Train once on executed
pairs with different outcomes. The switch target is one half plus half
the difference in game points, counting a draw as one half. Break
ties in favor of the original switch. No opponent identity or private
roster information enters the selector.

Train on four blocks of 16384 draws starting at 478412800 with stride
32768. Alternate Sets and Uniform by seed parity. Use the heuristic,
Exchange48, Student32 and Lead48 as opponents in order by the second
and third low bits of the seed. Play both seats. Exclude any pair with
a fast team, defined as at least three members with base Speed at least
100, from this fit. These teams can occur in previous training of the
frozen policies. Require unique species rosters across the prior, the
historical exclusions in the opening test, all four opening windows,
all switch training draws including exclusions, and the test draws.

Use four fresh blocks of 12288 valid draws per population and opponent
beginning at 481689600 with stride 32768. Use Sets, Uniform and hybrid
in order, Simple then duel within each, and both seats. Keep the first
valid pairs of each 16384-seed window. Play **three** verified games
per seat, including the learned policy independently. Require the learned
tape and outcome to equal the chosen branch in full. Exclude no draws
on the basis of outcomes. Compare the learned policy to both Lead48
and always staying at this request, overall and on the fast subset.
Use 99 bets with threshold 480 across all 24 paired one-sided bounds,
averaging within draw before forming a difference. Require all lower
bounds positive to justify replication. No external promotion.

```sh
cargo build --release --offline --locked -p porygon --example transfer
target/release/examples/transfer switches "$TMPDIR/switches"
```

Use a fresh directory. A completed screen writes the selector, per-seat
outcomes, checksums of ordered action shards per block and paired
histograms, then exits nonzero if any gate failed. The `switch` and
`stay` columns give twice the seat score. Each evaluation `model`
column encodes the choice (1 to stay, 0 otherwise) followed by twice
the score. Preserve leading zeros.

### First-switch results

**Keep Lead48.** The selector gained against both controls in all
twelve population, opponent and speed groups. Only 14 of 24 lower
bounds were positive. Against Lead48 the smallest overall gains were
on Uniform. Of the six fast subsets only Sets against duel cleared the
bound against Lead48. A positive point estimate in every cell still
leaves the transfer gate open.

Each cell gives the gain in percentage points with the simultaneous
lower bound in parentheses. The smaller groups are subsets of the
same 49152 draws per row.

| Population and opponent | Fast pairs | All vs Lead48 | All vs stay | Fast vs Lead48 | Fast vs stay |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sets Simple | 13415 | +0.287 (+0.057) | +1.729 (+1.125) | +0.231 (−0.186) | +1.573 (+0.453) |
| Sets duel | 13335 | +0.393 (+0.179) | +1.514 (+0.998) | +0.495 (+0.094) | +1.335 (+0.363) |
| Uniform Simple | 3574 | +0.122 (−0.009) | +0.517 (+0.111) | +0.126 (−0.293) | +0.336 (−1.026) |
| Uniform duel | 3667 | +0.033 (−0.094) | +0.935 (+0.594) | +0.109 (−0.338) | +1.077 (−0.034) |
| Hybrid Simple | 7805 | +0.286 (+0.102) | +0.982 (+0.468) | +0.352 (−0.055) | +1.198 (−0.026) |
| Hybrid duel | 7737 | +0.370 (+0.187) | +0.823 (+0.395) | +0.388 (−0.053) | +1.189 (+0.158) |

At 7f45104 the four training windows retained 54063 of 65536 draws,
giving 216252 verified games. Across seats, 68871 switches executed,
38 were refused and 39217 games had no eligible proposal. Only 15260
executed pairs changed the outcome and supplied a label.

All 1769472 evaluation games passed replay, including the separate
rollouts of the fitted policy. Of 589824 seat comparisons, 389998
executed the switch, 196 were refused and 199630 had no proposal.
The selector chose the move 57230 times. All 28 block checksums were
distinct. The exclusion check finished with 1437159 rosters. On a
shared macOS arm64 M5 Max the four-worker run used 235.12 s elapsed,
699.13 s process CPU and 153681920 bytes peak RSS. This compares
policy choices with an identical continuation. It does not compare
search CPU against Foul Play.

The [archive](../probes/search/evidence/switches) includes both seats
for every draw, block checksums, the selector and all score bounds.
After the expected nonzero exit compare a fresh run at the recorded
revision with the saved outputs.

```sh
r=probes/search/evidence/switches
gzip -dc "$r/pairs.tsv.gz" | cmp - "$TMPDIR/switches/pairs.tsv"
for file in blocks.tsv scores.tsv switch.txt; do
  cmp "$r/$file" "$TMPDIR/switches/$file" || exit 1
done
```

### Where the switch gain shrank

Recount each evaluation seat in [the paired rows](../probes/search/evidence/switches/pairs.tsv.gz).
For each `played` event compare stay points to switch points. A value
of 10 or more in the model column selects stay. Count a win or loss for
that override when the outcome improves or worsens, respectively. All
rows below use 98304 seats per cell, including unchanged outcomes.

| Teams | Rival | Played | Mean turn | Different outcome | Stayed | Better | Worse |
|---|---|---:|---:|---:|---:|---:|---:|
| Sets | Simple | 77963 | 4.21 | 21664 | 11079 | 1636 | 1354 |
| Sets | Duel | 77611 | 4.59 | 16580 | 12161 | 1499 | 1113 |
| Uniform | Simple | 58441 | 5.98 | 9738 | 7214 | 574 | 454 |
| Uniform | Duel | 53069 | 7.28 | 7291 | 7787 | 493 | 461 |
| Hybrid | Simple | 62317 | 4.64 | 15568 | 8702 | 1126 | 845 |
| Hybrid | Duel | 60597 | 5.10 | 11661 | 10229 | 1161 | 797 |

Uniform produced fewer and later switch opportunities against either
rival. Against Duel, 13.74% of executed Uniform interventions changed
the outcome versus 21.36% on Sets. Among the overrides which changed
the outcome, the selector was right 51.68% on Uniform versus 57.39%
on Sets. These are diagnostics conditioned on post-decision outcomes.
They suggest testing a stricter decision rule based on the information
available at the switch. They cannot identify the effect of a new rule.

## Frozen Lead48 replication

Run two new panels with the exact four policies and assigned seats from
the [lead protocol](#counterfactual-lead-protocol). Reuse the six cells
in the same order. Each cell has six blocks. Enumerate blocks across
panels from zero. For block `b` take the first 12288 valid paired draws
out of 16384 at `668467200 + 32768*b`. Audit sorted species across all
draws including the prior Lead48, order, opening and switch exclusions
and five test pairs at 665190400. Reject repeats, insufficient legal
compositions, missing games, replay drift or changed actor IDs. Run
four workers and write results in seed order.

On each of 884736 draws use both seats for every policy. Save the two
half-point counts in seat order as two digits (preserve leading zeros).
Hash ordered encoded shards per draw in column then seat order with
the contract digest and hash those digests per block. Test the three
paired gains per cell with the same 99-bet mixture at threshold 720
for 36 simultaneous one-sided 95% lower bounds. Require all twelve
lower bounds positive per control for replication against that control,
all 36 for a clean sweep. The nonzero exit for a failed sweep preserves
the scores. These are population and composition tests of the native
policies. They have no Foul Play opponent or CPU matching.

```sh
cargo build --release --locked --offline -p porygon --example transfer
target/release/examples/transfer replication "$TMPDIR/panels"
```

### Interrupted replication

The first run at 50b6862 [stopped](../probes/search/evidence/replication/aborted.txt)
in block 28 (zero based) after 28 complete blocks. The P1 Simple
decision at hybrid draw 669386385, request 43, failed canonical
replay with epoch 64 in P2. The incomplete run supplies no qualification
evidence. The [partial bounds](../probes/search/evidence/replication/aborted-bounds.txt)
are preserved for the four complete cells. The worker staging directory
was discarded by the publisher on error. The frozen transfer binary
had SHA-256 `6ffceb875a19ebef31f85f8b4e498cfcec1db40c07722a9b426cbc50c58ccedd`.
Retire the entire panel schedule from new tests. The
[original input](../probes/search/evidence/replication/imprison.json)
and [oracle check](qualification.md#hidden-struggle) isolate the
problem.

### Fresh replication protocol

After the [replay correction](battle-contract.md#recorded-decisions-and-build-identity)
at 3777ca3, repeat `transfer replication NEW_DIRECTORY` with all four
policies, compositions, seats, worker count and block sizes unchanged.
Start at 671744000 with the same stride through 674070528. Audit all
earlier exclusions plus the 29 blocks whose rosters were drawn in the
interrupted run, including the whole failed block. Retire the remaining
unused seeds from that schedule as well. No outcome from that attempt
enters a new bound. Use threshold 1440 for the 36 contrasts, allowing
for two attempts. The three control-specific replication requirements
and the clean sweep still use the same simultaneous family.

### Roster overlap and replacement panels

The [second attempt](../probes/search/evidence/replication/overlap.txt)
at 8d8f1c5 stopped before block 12 after 1,081,344 verified games.
The Sets P2 roster at 672111688 repeats the original Lead48 P2
species at 219549476. A regression test reproduces the collision.
Archive the [one complete cell](../probes/search/evidence/replication/overlap-bounds.txt)
and retire the schedule. Its binary SHA-256 was
`ca6c8d7296ad81fc6a3a3998aa156bba2c29c2fab1da384dcbf884e1eecce1e3`.

Run the same two panels starting at 688128000 through 690454528
with stride 32768. Before any play reconstruct all prior exclusions
including all 12 Sets blocks of the second attempt. Require exactly
the known overlap there. Within each new 16,384-seed window reserve
the first 12,288 composition-valid pairs with two distinct, previously
unused species rosters. Reject the whole pair if either repeats, log
those seeds, and fail before play if any block cannot fill. Only
the selected pairs reserve rosters. Keep both seats and all four
agents on every selected draw. Require threshold 2160 for the same
36 contrasts, covering all three attempts. Do not pool outcomes
from different attempts.

### Replicated transfer results

**Lead48 replicated against epoch 64 and Student32.** Against Exchange48
it passed ten of twelve comparisons. Both Sets panels against Simple
fell short. The experiment at 8a5983e exited 1 after publishing all
results. In the table each entry gives gain in percentage points
and simultaneous lower bound, first panel then second panel.

| Teams · opponent | Epoch 64 | Student32 | Exchange48 |
| --- | ---: | ---: | ---: |
| Sets · Simple | 7.171 (6.411) / 7.209 (6.443) | 1.794 (1.036) / 1.648 (0.891) | 0.450 (−0.196) / 0.448 (−0.200) |
| Sets · Duel | 4.411 (3.725) / 4.539 (3.854) | 1.230 (0.551) / 1.118 (0.440) | 2.620 (2.023) / 2.799 (2.200) |
| Uniform · Simple | 5.148 (4.520) / 5.300 (4.672) | 8.948 (8.322) / 9.280 (8.650) | 0.674 (0.159) / 0.837 (0.320) |
| Uniform · Duel | 5.429 (4.826) / 5.425 (4.823) | 10.274 (9.667) / 10.286 (9.681) | 2.283 (1.782) / 2.260 (1.759) |
| Hybrid · Simple | 5.844 (5.106) / 5.850 (5.110) | 2.064 (1.329) / 1.967 (1.231) | 0.943 (0.346) / 1.095 (0.496) |
| Hybrid · Duel | 3.265 (2.579) / 3.392 (2.709) | 2.101 (1.422) / 2.220 (1.542) | 2.473 (1.903) / 2.485 (1.919) |

The [two panels](../probes/search/evidence/replication/panels.txt)
completed 7,077,888 verified games with 141,108,692 turns and
355,313,001 decisions. All 1,769,472 new rosters were distinct
against 2,444,784 earlier rosters. No replacement pair was needed
for overlap. The [72 blocks](../probes/search/evidence/replication/blocks.tsv)
cover [884,736 scored draws](../probes/search/evidence/replication/pairs.tsv.gz).
Recounting the scores and histograms and independently inverting
the 99-bet tests reproduced all [36 bounds](../probes/search/evidence/replication/bounds.txt)
at the precision printed. For each draw take the two digits per
agent as half points, sum and divide by four. In each contiguous
73,728-row cell compare the first column of scores with each of
the next three. Use threshold 2160 for the mixture. The separate
Hoeffding intervals are unadjusted.

The four-worker run on the shared M5 Max used 958.98 s wall,
2631.30 s CPU and 405291008 bytes peak RSS. The binary SHA-256
was `c9130d1196bbce39a3faca907da49d373cd81a92b80dc1af026aa65449086fba`.
Use [the replication command](#frozen-lead48-replication) at 8a5983e.
Compare the two TSV files and bounds byte for byte. The score
evidence concerns the frozen native agents on three synthetic
team sources and two opponents, without CPU matching or a
competitive search controller.

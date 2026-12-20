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

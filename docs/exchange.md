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

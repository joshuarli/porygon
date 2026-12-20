# Distillation and terminal fine-tuning

## Fixed development replication

Freeze the 32-generation candidate from 856c58d, SHA-256
`36785b3802bfe347e1ac3b4af70cc5e5ffd52cb739678e3c0539d8cceaeca8ba`,
against the original epoch 64. Evaluate both seats of 4096 fixed pairs
per schedule with independent arena streams and verified replay. Use
a single observation-only decision per request with the native runner.
There is no wall deadline or CPU matching in this test.

| First team seed | Generator | Opponent |
|---:|---|---|
| 170393600 | Sets | SimpleHeuristics with setup and Tera |
| 170426368 | Sets | Reduced duel |
| 170459136 | Uniform | SimpleHeuristics with setup and Tera |
| 170491904 | Uniform | Reduced duel |

Require unique sorted species rosters within and across the four tests,
disjoint from the 4096-team prior, both teacher schedules, original epoch
64 draws and all three student evolution streams including rejected
draws. Any missing pair invalidates the test. Uniform tests zero-shot
transfer to unusual legal configurations in Gen 9 OU. It is a different
generator from the teacher and student training source.

Use seat-averaged paired differences with half credit for draws. Require
a positive lower bound on each of the four schedules using the existing
one-sided [transfer mixture](transfer.md) with threshold 80. Report every
endpoint. This tests native transfer only. It cannot qualify the student
against Foul Play or replace the independent benchmark gate.

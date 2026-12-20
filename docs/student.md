# Distillation and terminal fine-tuning

The 32-generation student is the local development incumbent for the
synthetic Sets population. Epoch 64 remains the external learned control.
The nonlinear model passed the three [lab screens](laboratory.md). Its
gain did not transfer to the uniform generator or to Foul Play v3.

## Reproduce the decision models

Build the release examples and verifier as in the [arena guide](arena.md).
The three fixtures are numerical parameters learned locally in this
repository on generated matches. No Foul Play source, pretrained third-party
parameters, game records or Metamon data are embedded in them. Foul Play
runs separately under its upstream license. The teacher used v3, one
search thread, 5 ms per sample and a 250 ms decision ceiling. Its timed
search is stochastic. Use the fixtures to replay the exact comparison.

```sh
export PATH="$PWD/target/release/examples:$PWD/target/release:$PATH"
f=crates/porygon/tests/fixtures
lab round student:"$f/student32.txt" linear:"$f/epoch64.txt" 150732800 128 32 round
transfer student "$f/student32.txt"
transfer mixed "$f/mixed32.txt"
```

Run the transfer commands independently. Each exits nonzero on a failed
gate after printing all results. The checkpoint hashes below bind the
frozen models. Model identities also depend on the student source.
Keep the matching build for historical evaluations.

The original 1024-game corpus consists of the two four-screen v3
schedules in the lab guide at 68812800 and 98304000, all completed
arms and blocks from both. Every decision is reconstructed from the
teacher's player view and visible action mask. The trainer checks the
original choice, order, terminal result, turns, manifest and shard
identity. It excludes preview, single-option and unencodable decisions.
Repeated teams across different opponents are intentional in training.

At 856c58d, with the original directories in lexical order, run

```sh
channel train mlp v3fixed?/?-? rv3?/?-? >imitation.txt
evolve tune imitation.txt 32 >student32.txt
```

Rebuilding just the second stage uses the committed imitation fixture,
SHA-256 `a8a40fe69a3849b04e613ee0099e8243017a64afd5949a9d5658095f192679f8`.
For the mixed checkpoint run `evolve mixed imitation.txt 32` at 4cf1e48.
Trainer source is included in provenance. Later trainer revisions can
emit the same weights with different identities.

The student uses 36 observation and action features, a linear skip
connection and 16 shared tanh units. It ranks only displayed actions,
falling back to the heuristic outside supported decisions. Fit 12 passes
of categorical cross-entropy on 23,901 choices. For the linear ablation,
`channel train linear` initializes both hidden matrices to zero. Evolution
freezes the feature layer and optimizes 52 readout coefficients with 24
antithetic candidates, 48 new pairs per epoch, both seats, and the top
six mean. Opponents rotate through heuristic, epoch 64 and the current
mean. Each 32-epoch run uses 73,728 replay-verified games. Fast teams
are excluded from evolution only. Teacher games can contain them.

## Development experiments

* At 8eaa337 the hard-label MLP scored 54.30%, the linear fit 51.37%
  and epoch 64 55.76% against Simple (111411200, 512 pairs). The lab
  rejected the MLP versus epoch 64 against heuristic and duel, both at
  114688000. Using the MLP for alternate opponent root replies in
  guided-reuse scored 174 vs 180 on Simple (121241600, 128 pairs).
* At 856c58d the tuned student beat its imitation parent on Simple,
  59.96% vs 52.05% (137625600, 512 pairs at stop). With the linear
  ablation fine-tuned on the same stream, the nonlinear student scored
  64.84% vs 53.91% (160563200, 128 pairs at stop). These are development
  screens with optional stopping. Use 128-pair blocks, at most eight
  for the parent comparison and twelve for the ablation.
* At e114fe2, `evolve tune imitation.txt 32 STREAM` for 1, 2 and 3
  offsets training teams and perturbations. All passed the Simple screen
  versus epoch 64 from 147456000 (128 × 8 maximum), at 512, 512 and 256
  pairs. They share the same imitation weights and evaluation schedule.
* In the frozen round the original stream advanced by 6.41 points on
  Simple at 640 pairs, 3.24 on duel at 1280 and 4.08 on heuristic at 1152.
  This is automatic development promotion only. On Foul Play v3 from
  144179200 it scored 44/256 vs epoch 64's 46/256. The hybrid using it
  only for guided-reuse fallback tied guided-reuse at 63/256 from
  157286400. Each external pilot used four 32-pair screens at offsets
  0, 32, 64 and 96 with 16-pair blocks. No external screen advanced.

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

## Mixed training replication

The frozen first test failed both uniform endpoints. Keep those results.
Alternate the two generators during the same 32-epoch schedule starting
at 173670400. Use the first stream only, SHA-256
`d34dbafd75d5103ecf497efa0dfca6b1116371674c9bb5278e711a612cbd4389`.
Train from the same teacher checkpoint. Before inspecting results, move
all four fixed schedules forward by 6553600 to start at 176947200.
Require the same positive simultaneous lower bounds. Include the original
tests and both generators over the entire mixed training range when
checking for repeated rosters. Report separately as adaptation. Team draws
also change, so this comparison cannot isolate the effect of the mixture.

## Results

Both tests failed. Each completed 65,536 verified battles. The first
roster audit counted 58,452 distinct rosters and the second 98,856.
The table gives points per 8192 games per arm and simultaneous one-sided
lower bounds in percentage points within each four-endpoint protocol.

| Training | Test | Student | Epoch 64 | Gain | Lower |
|---|---|---:|---:|---:|---:|
| Sets | Sets, Simple | 4996 | 4504 | +6.01 | +3.65 |
| Sets | Sets, duel | 5911 | 5642 | +3.28 | +1.13 |
| Sets | Uniform, Simple | 3921 | 4213 | −3.56 | −5.59 |
| Sets | Uniform, duel | 4215 | 4613 | −4.86 | −6.84 |
| Mixed | Sets, Simple | 4895 | 4489 | +4.96 | +2.58 |
| Mixed | Sets, duel | 5799 | 5626 | +2.11 | −0.02 |
| Mixed | Uniform, Simple | 4260 | 4292 | −0.39 | −2.34 |
| Mixed | Uniform, duel | 4428 | 4643 | −2.62 | −4.53 |

These are native runner results under the independent team-draw
assumption. The duel opponent is internal. The Sets result establishes
improvement in that population. Neither cross-generator generalization
nor superiority against multiple independent competitive agents follows.

## Search target ablation

At e1d5a6d use the isolated Foul Play environment from the arena guide,
with `PYTHONHASHSEED=1`. Use just the guided-rescue arm of each of the
four v3 screens starting at 68812800. Each replay advances with the
historical action. The offline teacher runs a fresh stochastic search
at 1 ms per sample. Its visit distribution and conditional mean backed-up
scores describe this new search. The original trees were never logged.

```sh
for i in 0 1 2 3; do
    channel "v3fixed$i"/?-0 >"player$i"
    python3 tools/foul_play_teacher.py prior 1 10000 <"player$i" >"soft$i.jsonl"
done
cat soft?.jsonl | jaq -r '[.seed,.seat,.request,.actual, (.policy|map(.action+"="+(.probability|tostring))|join(";"))]|@tsv' >visits.tsv
channel train visits visits.tsv v3fixed?/?-0 >visits.model
channel train matched visits.tsv v3fixed?/?-0 >matched.model
lab student:visits.model student:matched.model simple 1 250 124518400 128 8 visits-screen
```

The original TSV had SHA-256
`367fd477eae8795f990963e5db9547b9036d86a29861b18000875cf6ae506e7f`.
Across 256 games the teacher returned 6293 requests and 53078 action
rows. Exclude requests with unoffered Tera mass from both learners,
reject other mask mismatches and check request order, seat and action.
Both used 5912 strategic decisions. Two further screens used probabilities
raised to the fourth power then normalized, and a one-hot label on the
maximum mean value, respectively. Preserve zero entries in each mask.

| Target | Start | Pairs at rejection | Simple score | Matched historical actions |
|---|---:|---:|---:|---:|
| Visits | 124518400 | 640 | 49.38% | 54.45% |
| Sharpened | 127795200 | 768 | 50.26% | 54.62% |
| Maximum value | 131072000 | 1024 | 47.17% | 51.56% |

Each screen used its own sequential boundary. There is no correction
across experiments. These negative results apply to short relabeling
searches. The hard imitation model alone also scored just 19 vs 22
points out of 128 against v3 relative to epoch 64 (117964800 and
117964832, two blocks of 16 pairs each).

The 29 Tera mismatches included locked Outrage (68812822 P2 request 4)
and Struggle (68812862 P2 request 4). Repeat the teacher command with
`--v4` at de6ba8a to filter before aggregation. On the same requests
zero Tera mismatches remained and 5915 strategic decisions qualified.
This check establishes root mask compatibility only. The frozen student
used historical v3 decisions throughout.

# Distillation and terminal fine-tuning

The 32-generation student is the local development incumbent for the
synthetic Sets population. Epoch 64 remains the external learned control.
The nonlinear model passed the three [lab screens](laboratory.md). Its
gain did not transfer to the uniform generator or to Foul Play v3.

## Learning from the v4 development population

At 8182089 the larger teacher corpus beat the first 288 games in
all three development screens. That comparison changes the policy mix.
With the mix held fixed, all three gains were inconclusive. Fine-tuning
recovered some of the deficit against Student32. Keep Student32.
No inference about Foul Play transfer follows from these tests.

The [teaching archive](../probes/search/evidence/teacher-v4.tar.gz)
contains the 60 original development blocks (1440 synthetic action
tapes and their paired receipts) from the [projection screens](projection.md).
It excludes qualification and advice games. Reserve all these draws
for development. The archive reproduced the full model byte for byte.
The short, balanced and full fits saw respectively 7198, 5790 and
36167 eligible external decisions. Balanced uses worker zero from
each screen, retaining all teacher opponent proportions.

| Challenger vs control | First seed | Simple | Duel | Heuristic |
| --- | ---: | ---: | ---: | ---: |
| Full vs short | 271974400 | +3.85 A | +6.09 A | +5.23 A |
| Full vs balanced | 275251200 | +1.76 | +1.90 | +2.78 |
| Full vs Student32 | 278528000 | −4.41 R | −6.54 R | −4.83 R |
| Tuned vs full | 281804800 | +2.64 | +7.23 A | +5.40 A |
| Tuned vs Student32 | 285081600 | −0.44 | −1.03 | +1.12 |

Entries are percentage point differences at the [lab](laboratory.md)
stop. A and R indicate advance and reject. All other comparisons
exhausted 1024 pairs without a decision. These 51200 replayed games
are development screens, with error control per screen only.

Build the release examples at 8182089 and use a fresh DATA directory.
Run from the repository root with release examples on PATH.

```sh
export LC_ALL=C
mkdir "$DATA"
tar -xzf probes/search/evidence/teacher-v4.tar.gz -C "$DATA"
(
    cd "$DATA" || exit 1
    channel train mlp deep? values? visits? >short
    channel train mlp deep0 values0 visits0 race/broad0 race/race0 race/visits0 strata/0/?-? >balanced
    channel train mlp deep? values? visits? race/broad? race/race? race/visits? strata/?/?-? >full
    evolve tune full 32 1 >head
)
old=crates/porygon/tests/fixtures/student32.txt
lab round student:"$DATA/full" student:"$DATA/short" 271974400 128 8 "$DATA/size"
lab round student:"$DATA/full" student:"$DATA/balanced" 275251200 128 8 "$DATA/mix"
lab round student:"$DATA/full" student:"$old" 278528000 128 8 "$DATA/frozen"
lab round student:"$DATA/head" student:"$DATA/full" 281804800 128 8 "$DATA/tuned"
lab round student:"$DATA/head" student:"$old" 285081600 128 8 "$DATA/next"
```

### Teacher choice

At 96d9c56 fit the same architecture with `channel train native` or
`channel train winner` on the full archive. Use the directory order
of the full fit above. Native uses the projection seat. Winner uses
the winning player's own channel and omits drawn targets. The trainer
rejects aborted matches. External, native and winner produced 36167,
36456 and 35505 decisions respectively. Teacher selection now changes
corpus identity. External coefficients matched the earlier fit.

Compare each alternative against a fresh external fit with the same
`lab round` settings above, starts 288358400 and 291635200 respectively.
All six comparisons exhausted 1024 pairs each (24576 replayed games).
Native trailed by 0.73, 0.83 and 2.78 points against Simple, duel
and heuristic. Winner trailed by 0.78, 1.76 and 1.46 points. All were
inconclusive. Choosing the winner can confound team quality with
decision quality. Keep the external imitation control.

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

## Choosing between two policies by intervening once

At 9e744a8, change only the first encodable move-request disagreement
between Student32 and Exchange48. Resume Student32 in both games.
Alternate seats and rotate opponents every two draws through epoch 64,
heuristic, Student32 and Exchange48. Each of four windows starts at
304742400 + 32768 × window and uses 16384 seeds. Verify both tapes and
check the first executed difference against the intervention.

Of 65536 trials, 345 had no divergence and 45550 had equal outcomes.
Student32 did better in 9725 and Exchange48 in 9916. Train the existing
16-unit network on these 19641 preferred actions for 12 epochs. A single
paired realization gives a noisy label. At play time the arbiter uses
Exchange48 only when the network independently selects its action.
It can intervene repeatedly, beyond the training distribution.

Use release examples on PATH at 9e744a8. The external control is the
full v4 imitation fit from 96d9c56. Both fitted inputs are archived.

```sh
e=probes/search/evidence
evolve contrast > net
cmp net "$e/contrast.txt"
lab round arbiter:net student:crates/porygon/tests/fixtures/student32.txt 308019200 128 32 champion
lab round arbiter:net arbiter:"$e/external.txt" 311296000 128 32 imitation
```

| Control | Simple | Duel | Heuristic |
| --- | ---: | ---: | ---: |
| Student32 | +1.70 | +0.61 | +0.71 |
| Imitation arbiter | +0.74 | −0.01 | +0.46 |

All six percentage point differences were inconclusive at 4096 pairs
each. All 384 blocks of 256 games replayed. Retain Student32.

### Two-action preference training

At 39d589d, restrict both the loss and decision to the two tested
actions in Student32, Exchange48 order. The first action wins a tie.
The trial counts and all 19641 winning actions came from the same
interventions. Two fits across a source simplification produced
identical coefficients. The second fit is
`student-b741360bfc626a16fbea51af0fc8ed76cf98c2b79b43e94b951e591b52af13cb`.

```sh
evolve preference > pref
lab round preference:pref student:crates/porygon/tests/fixtures/student32.txt 314572800 128 8 pbase
lab round preference:pref arbiter:probes/search/evidence/contrast.txt 317849600 128 8 pmask
```

| Control | Simple | Duel | Heuristic |
| --- | ---: | ---: | ---: |
| Student32 | +2.49 | −0.29 | +1.27 |
| Full-mask arbiter | +0.29 | −0.20 | +0.49 |

All 24576 games replayed. No comparison passed at 1024 pairs.
Restricting the action space at both stages did little on these
draws. The second comparison changes training and inference together.
Neither experiment measures transfer against Foul Play.

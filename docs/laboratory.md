# Offline development laboratory

The laboratory is experimental. The frozen learned reference is still
[epoch 64](transfer.md), and guided remains the solver control. Development
screens advance a hypothesis to replication or reject it. They have no
authority to replace an external champion.

## Run a paired screen

Build from the primary checkout. Use the [isolated environment and prior](arena.md)
for Foul Play. The production binary has no Python dependency.

```sh
cargo build --locked --offline --release -p porygon --bins --examples
export PATH="$PWD/target/release/examples:$PWD/target/release:$PATH"
lab heuristic random simple 1 250 55705600 32 4 control
lab guided-rescue guided simple 1 250 58982400 32 4 rescue
lab guided-rescue guided v3:prior 5 250 68812800 16 2 external
```

For [native MCTS probes](projection.md) build the standalone workspace
and select a policy with `projection:METHOD`. The lab binds the extra
binary digest and supplies the method separately for each child process,
including identification. The same selector works in a population round.
After a binary change start a fresh schedule. The process clock measures
the agent's decision calls. The lab's sequential gate tests score alone.

```sh
cargo build --release --locked --offline --manifest-path probes/search/Cargo.toml --target-dir target/search
export PORYGON_SEARCH_BIN="$PWD/target/search/release/porygon-search"
lab projection:race projection:visits simple 1 250 258867200 2 2 probe
```

Use new seeds and output directories for new hypotheses. These examples
reproduce development schedules. Identical arguments resume a screen with
the same executables and model identities. Preserve those binaries before
rebuilding. The lab binds the candidate and control manifest hashes, seed
range, block shape and executable digest. Blocks alternate execution order.
Each policy plays both seats on the same teams. The verifier replays every
game, then the lab checks the receipt against each seat's checksummed shard.
Completed directories are published by rename. Interrupts can leave hidden
pending directories. They are excluded from scoring and a rerun creates a
fresh attempt. Use one coordinator per output directory.

The design follows the [paired-game motivation in Fishtest](https://github.com/official-stockfish/fishtest/issues/348).
A sample here is the difference of two seat-averaged scores against a
common opponent, in [−1,1]. The lab rejects schedules containing a
team-seed mirror. It computes the [mixture betting statistic](transfer.md)
at zero in both directions, using log space. For independent draws with
conditional mean at most zero, the positive statistic is a nonnegative
supermartingale starting at one. Ville's inequality bounds the probability
of ever crossing 40 by 2.5%. Apply the same test to negated differences.
The error budget is per screen, with at most 5% across both directions
under equality. It does not cover repeated candidate selection or searches
over many screens. Never promote on a development result. Reserve fresh
teams and control multiplicity for qualification. Parallel exploratory
blocks are separate screens. Do not combine selected early stops.

## Running adjudicated tournaments

The lab screen compares terminal outcomes. It rejects `adjudicate`.
For new guarded projection versus v11 comparisons use the
[deadline window](arena.md#verifying-a-full-deadline-window) runner.
Preregister both windows, the exact player and adapter, the seed
schedule, worker limit, cost calibration, scoring target and any
independent replay requirements. Keep previous ceiling experiments
under their original rules.

Build the two examples. Use the [v11 environment](arena.md) and
point `PORYGON_SEARCH_BIN` at the staged challenger. The command below
exercises the coordinator on 33 retired pairs. It cannot qualify a
player.

```sh
cargo build --offline --locked --release -p porygon --example transfer
cargo build --offline --locked --release --manifest-path probes/search/Cargo.toml --target-dir target/search --example window
target/search/release/examples/window target/release/examples/transfer \
  projection:guarded-fitted-replies:5 "v11:$PRIOR" 5 1101004800 33 1 costs rehearsal
```

Use `costs` for calibration. A numeric target of 35, 50, 55, 60
or 70 requires both lower bounds to clear that percentage. Both
modes enforce matched aggregate CPU and reliability. Give each
window its own directory. The first invocation binds executable
digests, the arena manifest, first seed, pair count, worker count and
target in `config`. An exclusive lock prevents overlapping coordinators.

Workers play at most 32 pairs per block. Each first attempt retains
its log. The runner checks both seats, replays commands and clock
keys, writes a digest of the block's file names and contents, then
publishes by rename. Rerun identically to reuse checked blocks.
Ctrl-C drains active blocks and exits by signal. A second Ctrl-C
can force exit. An incomplete attempt or changed block stops the
window. Keep its records and retire its schedule. The final check
replays all blocks together and applies the gates once per window.

### Interrupting a deadline window

A one-worker rehearsal on the shared M5 Max used the c236a10
search executable and the first 33 retired pairs above. SIGINT
arrived during block 0000. The coordinator refused a simultaneous
writer and exited by SIGINT after preserving 64 games. On restart
it played exactly two more games. A third run dispatched zero.
The [saved blocks](../probes/search/evidence/deadlines/resume.tar.gz)
reproduced the [same rejection](../probes/search/evidence/deadlines/resume.txt)
after extraction. Both seats replayed, all 3812 requests were on
time and 47.378243 versus 50.530981 CPU s missed the 5% gate.
No score was released. This exercises interruption and rejection
only. The original eight-block result stands.

```sh
tar -xzf probes/search/evidence/deadlines/resume.tar.gz
transfer deadline-window cf578d1fc14cfd6d9939eee141b21499c9ffa7eb0d1548150587d065c439fcd3 1101004800 33 costs blocks
```

The checker exits 1. Further tests rejected a different target,
a missing block, an altered clock file, a missing verification
record and duplicate pending data before dispatch.

## Development population

A round runs three screens against SimpleHeuristics, reduced duel and
the historical heuristic. Start on a multiple of 32768. The lab assigns
successive domains separated by 32768 and at most 16384 pairs per domain.
A candidate must cross the positive boundary against every opponent.
The local incumbent survives a rejection or inconclusive comparison.
The write-once development record identifies the winner and the manifest
for each matchup. Linear inputs are snapshotted. Preserve the binaries,
config files and policy snapshots together. Named policies are compiled
into the frozen build. A round never promotes an external champion.

```sh
lab round heuristic random 72089600 32 4 positive
lab round random heuristic 78643200 32 4 negative
lab round linear:crates/porygon/tests/fixtures/epoch64.txt heuristic 75366400 128 12 reference
lab round linear:replicas/r3.final linear:crates/porygon/tests/fixtures/epoch64.txt 81920000 128 12 challenger
```

Both controls selected heuristic. Epoch 64 advanced over heuristic at
256, 128 and 256 pairs respectively. Replica 3 had the highest Simple
score in the replication experiment. Against epoch 64 on unused schedules,
its gains were +1.53, +0.65 and +0.13 points at 1536 pairs per opponent.
All three screens were inconclusive. Retain epoch 64.

The first synthetic league experiment resumed learning from epoch 64.
It rotated heuristic, the frozen historical policy and the previous
generation, keeping the replica 1 training teams and perturbations.
At 1024 pairs each against Simple, duel and heuristic the resulting
changes versus epoch 64 were −0.59, −0.10 and +0.88 points. All three
screens were inconclusive. Another 147,456 battles with this mixture
did not establish a competitive gain. Initialization and opponent
mixture changed together, so this does not isolate either effect.

```sh
evolve league 1 league1 > league1.models
tail -1 league1.models > league1.final
lab round linear:league1.final linear:crates/porygon/tests/fixtures/epoch64.txt 85196800 128 8 league1-round
```

### Search controls

All guided variants use the same Pikapro mechanics. Simulated native
continuations see their own request and shown actions. A refused choice
can reveal a restriction. At the real root a refusal updates the played
action in history and filters sampled particles before the next request.

* `guided-order` tries the epoch 64 choice first and favors it on exact
  ties. Guided still enumerates every root action.
* `guided-prior` adds 0.05 per particle to that choice.
* `guided-rollout` changes only our continuation policy.
* `guided-opponent` changes the rival response and rival continuations.
* `guided-fallback` changes the choice when search returns no answer.
* `guided-combined` changes our continuation and fallback together.
* `guided-rescue` retains heuristic guidance and retries only when no
  existing hypothesis survives. Each lost particle gets up to 336 extra
  draws after the usual 48, stopping on the first exact match. These are
  alternative chance histories, not independent posterior samples.

Per-game Counts diagnostics distinguish strategic requests from single
choices. Coverage is searched divided by strategic. Draw, initial and
replay failures count proposals. Unknown replies count conditioning
calls. Retained counts sum across decisions. None of these is calibrated
posterior mass. Exact matching can still discard the true set.

On the 231a25b development screen against SimpleHeuristics, starting
45875200 with 128 pairs, guided scored 176/256. Order, prior, rollout,
opponent, fallback and combined scored 177, 179, 170, 154, 168 and 177.
No variant earned promotion. On the 1297e40 rescue screen, strategic
coverage rose from 2763/5223 to 3106/5295. The extra work increased
conditioning attempts from 1,148,987 to 1,462,770. The 180 to 176 score
was inconclusive. The retry budget remains opt-in.

### Recovering sampled histories

The first `loss` diagnostic identifies the first transition on which all
previously live particles failed. Regeneration may still succeed. The
trace shows the longest matching player-log prefix among the attempted
successors, then the first predicted and observed events. A tie keeps
the first attempt. This localizes disagreements without identifying the
true state or proving the cause. In the guided control at 45875200,
245/256 games logged such a loss. Both events were damage in 95 cases,
moves in 37 and Tera reveals in 30.

`guided-refresh` retains the last accepted synthetic team. On the first
draw with no survivors it keeps compatible sets and replaces contradicted
ones. It rechecks the complete team and replays from preview. In 57cfd97
only 138 of 2908 attempts succeeded. Refresh and guided tied at 184/256.

`guided-reuse` adds a single cached fork seed per frame from successful
agent simulations. It tries that seed first, including for other particles
on the same turn. A miss still requires exact matching within the 48
attempts. This correlates proposals and can bias hidden chance outcomes.
Never interpret hits as independent samples or calibrated likelihoods.

```sh
lab guided-refresh guided simple 5 250 91750400 32 4 refresh
lab guided-reuse guided-refresh simple 5 250 95027200 32 4 reuse
lab guided-reuse guided v3:prior 5 250 98304000 16 2 external-reuse
```

At 488760c the Simple comparison reproduced 186 vs 178 points in 256
games per arm. Search covered 3476/5599 vs 2579/5311 strategic requests.
For v3 run four separate screens starting at 98304000, 98304032, 98304064
and 98304096 with different output paths. All reached their caps and all
512 games replayed. The four block scores per 64 were 16/16, 17/11,
18/18 and 19/12 (reuse/guided). Overall 70/256 vs 57/256, +5.08 points.
The descriptive paired interval was −1.94 to +12.10 points using the mean
of 128 seat-averaged differences ±1.98 sample standard errors. This assumes
independent team pairs and ignores selection across development screens.
All four sequential tests were inconclusive. No promotion.

Against v3, reuse searched 3822/6401 strategic requests vs 2882/6102,
with 920262 vs 1414351 conditioning attempts and 793123 vs 594190 search
simulations. The control and candidate face different game trajectories.
A higher search rate and fewer proposals do not imply a CPU saving.
The adapter logged 38 empty damage intersections and no protocol warnings.

### External bridge versions

The unprefixed prior uses the historical adapter. `v2:prior` distinguishes
a Throat Chop failure reason from an executed move. It binds an Illusion
reveal to the public nickname for later Revival Blessing lookup and
consumes the adjacent end marker already handled by replace. `v3:prior`
also resolves cure events by singles slot or party identity and clears
Future Sight on the sender when it lands on the target. It installs
callbacks only inside the separate pinned Python process. Its identity
includes the wrapper and v2 driver fingerprint.

A discarded pilot stopped on an illegal action at 49152005. The old
diagnostic omitted the acting side. A separate failure at 49152021
reached a missing reserve during Revival Blessing. Preserve incomplete
runs separately. The corrected 8969a3e v2 development run at 49152000
used two blocks of 32 pairs per policy, 5 ms per sample and a 250 ms
ceiling. Guided scored 26/128, prior 30, fallback 31 and combined 32.
These samples do not support promotion. The clock ceiling is common,
actual spending differs and the upstream timed search can vary.

A v3 screen at 5f2e38d stopped at 68812843. The engine returned No Move
on a forced Recharge request. The 8f831bd wrapper accepts that sentinel
only when Recharge is the sole move and switching is blocked. The full
schedule restarted under the new identity. Run four separate lab screens
as in the external example, with distinct output directories and starts
68812800, 68812832, 68812864 and 68812896. Every block reached its cap.
Rescue scored 61/256 versus guided 63/256. All 512 games replayed.
There were 33 reverse damage inference failures (66 warning lines) and
no protocol warning lines. The upstream handler retains its candidate
set when the damage filter would discard every option. This discrepancy
remains open. Treat v3 as an experimental benchmark.

### Replaying damage contradictions

The `channel` example regenerates each v3 game from its receipt and
checksummed action tapes. It emits only the external seat's requests,
visible events and recorded choices. It buffers events across waits and
discards undelivered events at game end. The offline audit reconstructs
the last selected move and runs the pinned inference updates without
calling search. Use the same pinned environment and prior as the run.
Keep this output offline. It contains the external player's private team.

```sh
cargo build --locked --offline --release --example channel
target/release/examples/channel external/?-? >channel.txt
python3 tools/foul_play_audit.py prior <channel.txt >damage.jsonl
```

Repeat for each of the four 8f831bd v3 rescue screens above. The original
512 games replayed with 11, 6, 4 and 12 contradictions. The multiset of
all 33 logged damage amounts matched the live run. Rerunning the timed
opponent can change the trajectories. The audit emits visible events,
move, inferred order, fraction lost, number of candidates and distinct
rejected spreads with raw damage bounds. It relies on the pinned upstream
debug message format. Never use the absence of messages alone as proof
of a correct damage model.

Twelve contradictions involved Avalanche. For example, at 68812810,
P1 request 27, Focus Blast left Avalugg at 1/394 through Sturdy before
Avalanche knocked out Grumpig. A rejected spread implied a loss of
156.52 HP against a predicted maximum of 90. The pattern is consistent
with missing conditional power. It does not establish which component
is at fault. The other 21 contradictions cover 14 moves. Keep v3 frozen.

### V3 intervention replay

All 512 [archived games](qualification.md#v3-reference-games) passed
the Showdown comparison. Using their fixed decisions, the original
filter reproduced 33 contradictions. Changing only the [preceding-hit
input](arena.md#public-hit-audit) removed **all 12 Avalanche cases**,
including 68812810 P1 request 27. The other 21 JSON records matched
after compact serialization. V9 retained 18 of those records unchanged,
with no new contradictions. This tests inference on recorded positions.
An updated agent taking different actions can visit other positions.

| Offline pass | Games | Empty intersections | Process CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| V3 | 512 | 33 | 177.51 | 76120064 |
| V3 plus preceding hit | 512 | 21 | 230.46 | 76251136 |
| V9 | 512 | 18 | 228.80 | 76922880 |

For the other three changes, replay both policies as P2's opponent on
seeds 68812857, 68812894 and 68812907. V3 and v6 each reproduced
two critical Zamazenta Body Press contradictions at requests 12 and
16 and one Hydrapple Leaf Storm contradiction against Regigigas at
request 37. V7 left only Leaf Storm. V7 with `--slow-start` removed it.
The adapter can change the filtered sets before a later damage check.

Use the channel outputs from the archived replay, the original prior
and the [pinned environment](arena.md). The measured run used original
block order. For the regrouped archive compare sorted records, retaining
duplicates. The probe runs a subprocess per affected roll. These busy
macOS measurements exclude channel generation and do not estimate
live adapter overhead.

```sh
cat "$TMPDIR/guided.channel" "$TMPDIR/rescue.channel" > "$TMPDIR/v3.channel"
probe=target/search/release/examples/avalanche
cargo build --offline --locked --release --manifest-path probes/search/Cargo.toml --target-dir target/search --example avalanche
for a in v3 hit v9; do
  set -- --adapter "$a"
  if test "$a" = hit; then set -- --adapter v3 --avalanche "$probe"; fi
  python3 tools/foul_play_audit.py "$@" "$PRIOR" < "$TMPDIR/v3.channel" > "$TMPDIR/$a.jsonl" || exit 1
  jaq -c . "$TMPDIR/$a.jsonl" | LC_ALL=C sort > "$TMPDIR/$a.rows"
done
jaq -c 'select(.move != "avalanche")' "$TMPDIR/v3.rows" | cmp - "$TMPDIR/hit.rows"
jaq -c 'select(.move != "bodypress" and .move != "leafstorm")' "$TMPDIR/hit.rows" | cmp - "$TMPDIR/v9.rows"
```

## Independent training replicas

Three additional training streams changed both the perturbation sequence
and the training teams. Each used 147,456 replay-verified training games.
All three used the same test seeds within each opponent. The comparisons
therefore share controls. Never count them as three independent test sets.

| Training stream | Simple epoch 1 | Simple epoch 64 | Foul Play v2 epoch 64 |
|---|---:|---:|---:|
| Heuristic control | 1917 | 1917 | 85 |
| 1 | 1913 | 2231 | 93 |
| 2 | 1995 | 2331 | 95 |
| 3 | 1869 | 2377 | 92 |
| Points available per policy | 4096 | 4096 | 512 |

The final checkpoints improved over heuristic by 7.67, 10.11 and
11.23 percentage points on Simple. The simultaneous lower bounds were
+4.31, +6.82 and +8.23 points. Against v2 the gains were 1.56, 1.95
and 1.37 points with lower bounds −5.53, −5.08 and −5.45.
These are exploratory six-contrast intervals using a threshold of 120
in the existing one-sided mixture test. Only Simple replicated clearly.
The v2 run logged 160 damage-inference and 42 protocol warning lines,
including 29 party lookup warnings. The audit checked 53,714 distinct
rosters across prior, training draws, earlier transfer and development
schedules enumerated in the reader. All 30,720 games replayed.

For exact identities build the arena, trainer and verifier from 1297e40.
Build the transfer reader from cf01fca or later. The reader accepts only
the frozen experiment. Use the arena environment above with PRIOR set to
the prior path and READER set to the absolute path to that reader.
Training resumes from the last complete checkpoint in each directory.
The checkpoint checksum detects accidental corruption. Preserve the
trainer executable for resume. A new binary requires a fresh directory.

```sh
set -eu
mkdir -p replicas
for i in 1 2 3; do
    evolve replica "$i" "replicas/r$i" >"replicas/r$i.models"
    head -1 "replicas/r$i.models" >"replicas/r$i.early"
    tail -1 "replicas/r$i.models" >"replicas/r$i.final"
done
run_replica() {
    policy=$1
    if test "$policy" != heuristic; then policy="linear:replicas/$1"; fi
    out="replicas/$2-$1"
    arena "$policy" "$3" "$4" 250 "$5" "$6" "$out"
    porygon verify "$out"
}
for name in heuristic r1.early r1.final r2.early r2.final r3.early r3.final; do
    run_replica "$name" simple simple 1 52428800 2048
done
for i in 0 1 2 3 4 5 6 7; do
    for j in 0 1 2 3; do
        k=$(((i+j)%4))
        if test "$k" = 0; then name=heuristic; else name="r$k.final"; fi
        run_replica "$name" "rf$i" "v2:$PRIOR" 5 "$((62259200+i*32))" 32
    done
done
"$READER" replicas replicas
```

The measured v2 schedule ran eight blocks concurrently. External Monte
Carlo outcomes are stochastic. The reader validates identities and
recomputes scores from the new receipts.

## Fresh belief and adapter pilots

Use the [student checkpoints](student.md) for the new Sets development
incumbent and the original epoch 64 control. The lab snapshots model
files for student, hybrid (guided-reuse fallback) and opponent (alternate
root reply) experiments. Preserve fresh directories for each screen.

At dc29976 run each v3 example twice, advancing the start by 32 for
the second screen. At de6ba8a run four v4 screens concurrently with
offsets 0, 16, 32 and 48. Use the isolated [arena setup](arena.md).

```sh
lab guided-reuse guided v3:prior 5 250 108134400 16 2 first-reuse
lab guided-seeds guided v3:prior 5 250 108134464 16 2 first-seeds
f=crates/porygon/tests/fixtures
lab student:"$f/student32.txt" linear:"$f/epoch64.txt" v4:prior 5 250 180224000 8 2 first-v4
```

Each row pools 64 seat pairs. Intervals are descriptive means ± two
standard errors of paired seat averages in percentage points. Every
screen reached its cap without a sequential decision.

| Challenger vs control | Points each out of 128 | Difference | Interval |
|---|---:|---:|---:|
| Reuse vs guided, v3 | 40 vs 31 | +7.03 | −0.96 to +15.02 |
| Seeds vs guided, v3 | 26 vs 22 | +3.13 | −4.22 to +10.47 |
| Student vs epoch 64, v4 | 31 vs 23 | +6.25 | −3.83 to +16.33 |

Reuse searched 1886/3445 strategic choices vs 1294/3170, using
534741 vs 728175 attempts and 404456 vs 288936 simulations. Retaining
seeds alone reached 1866/3196 vs 1481/3240. Both used 48 attempts per
transition proposal and six-request rollouts. Different schedules
preclude attributing the score difference between rows to set retention.
The 5 ms sample budget and 250 ms ceiling (native wall time and child
CPU time) do not equalize actual compute.

V4 applies the request's Tera permission to the sampled root results
before upstream selection. It leaves the internal tree unchanged.
All 256 live games replayed. The pilot logged ten inference warnings
(including five damage guards) and three protocol warnings (two Delphox
Choice item and one Whimsicott Substitute). The 33 historical damage
contradictions remain open. Keep v3 frozen and compare on common
schedules before attributing strength changes to the adapter.

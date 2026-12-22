# A single competitive and transfer policy

Freeze `reserve-visits:10`. Use Paced Visits with two 5 ms samples
and ten fixed batches, the original 4096-team prior and the usual
forced-action shortcut. At any unsupported decision fall back to
[Lead48](exchange.md#replicated-transfer-results). An absent displayed
species makes the projection unsupported before sampling. Lead48 uses
its own lead head at preview and Exchange48 afterwards. No knowledge
of the actual opposing set, future moves or population enters the policy.
The competitive and native tests use the same selector in the same
release executable. The internal arena modules for Lead48 and Simple
are now shared with the probe. Their crate visibility changes the
driver fingerprint. Preserve the v10 Python adapter and its prior.

## Qualification plan

Reserve all rosters before measuring the challenger. Exclude the
[earlier native panels](exchange.md#roster-overlap-and-replacement-panels),
the search screens through [prior expansion](reconstruction.md)
and [joint root](joint-search.md) smoke, calibration and four reserved
test windows. Compare sorted species **as displayed** across these
sets. The [audit](../probes/search/evidence/champion/reservations.txt)
reserved 545840 new rosters against 4336487 earlier ones. Two fresh
panels test Sets, Uniform, and [interleaved teams](exchange.md#structural-replication-protocol)
against Simple then Duel. Fail on any missing battle or invalid replay.
No replacement after reservation. Use a single family of 38 comparisons
at 95% one-sided confidence, with 99-bet threshold 760.

* Against frozen v10 calibrate spending at 770048000 with 256 pairs.
  Reserve another 256 at 773324800 if confirmation is needed. Exclude
  both calibration ranges regardless of use. Require 5% actual process
  CPU matching and the arena's unchanged 250 ms wall ceiling for our
  decisions and CPU ceiling for v10. Run 1024 pairs at each of
  776601600 and 779878400 in 32-pair blocks. Require each window's
  simultaneous lower score bound above 35% and matched CPU. Use the
  five-bin histogram of paired scores after mapping [0,1] to [−1,1]
  and transform the bound back.
* For each native panel require positive paired gains over epoch 64
  and Student32 in **every** cell. Also compare with standalone Lead48
  as the search ablation. Treat its twelve comparisons as attribution
  endpoints in the same family. Native controls spend different CPU.
  They establish population transfer at bounded work, without a claim
  of equal CPU against those native policies. The challenger has a
  250 ms process CPU ceiling per call here, with wall maxima reported
  separately. These runs cannot establish deadline compliance.
* Each cell has 64 blocks, 32 pairs per block on Sets and 512 elsewhere.
  Begin at 783155200 for panel A and 786432000 for B. Offset each cell
  by 131072. Take 2048 disjoint valid pairs in one 16384-attempt window
  on Sets. Otherwise use four such windows at stride 32768, taking
  8192 per window. Skip invalid compositions and prior overlaps only
  in preflight. The [schedule](../probes/search/evidence/champion/schedule.tsv.gz)
  contains all 270336 native pairs plus 24 smoke pairs beginning at
  766771200. All four actors use each pair in both seats, for 2162688
  trial games. Award half credit for draws.

## Reproduction

```sh
cargo build --release --locked --offline -p porygon --example transfer
cargo build --release --locked --offline --manifest-path probes/search/Cargo.toml \
  --target-dir target/search --bin porygon-search
engine=target/search/release/porygon-search
plan="$TMPDIR/schedule.tsv"
target/release/examples/transfer qualification "$plan"
gzip -dc probes/search/evidence/champion/schedule.tsv.gz | cmp - "$plan"
"$engine" population play "$plan" 0 > 000.tsv
```

Collect one file per block with the zero-padded three-digit index.
Use 0–5 for smoke, 6–773 for the trial. Then run
`"$engine" population verify "$plan" trial DIRECTORY`.
The checker regenerates both sides, executes every saved choice
against the opponent and replays each game. It regenerates the three
control games per seat. A game using no search must have exactly the
same tape and outcome as Lead48. Each row contains seed, challenger
seat, four half-point scores, work, actions and a digest of the four
encoded shards and row prefix. Work lists total and maximum decision
CPU ns, maximum wall ns, searched calls, fallbacks, samples and iterations.
The letter A stands for the first displayed option, B for the second
and so on. At preview this indexes the lead with the remaining slots
in registration order. Include every call, even forced moves and
refusals. The verifier checks the clocks' internal consistency. Actual
elapsed times and donor sampling cannot be reconstructed from actions.

The [smoke archive](../probes/search/evidence/champion/smoke.tar.gz)
contains two runs on the same smoke schedule. Both replayed all
192 games. The [first build](../probes/search/evidence/champion/first-smoke.txt)
compiled separate copies of Simple and Lead48. After sharing both
modules and strengthening work and identity checks, the [frozen
build](../probes/search/evidence/champion/smoke.txt) again searched
in all 16 Sets games, one Uniform game and two hybrid games.
The latter binary SHA-256 was
`a1b1a80f64223daa13af5399a0b69c9570943e7c8aa88f0fd25185f3eab95c1f`.
Use the `smoke` subdirectory and pass `smoke` in place of `trial`
when verifying its actions. The earlier `first-smoke` directory
records the superseded binary. Its identity intentionally differs.

### External receipts

Use release revision 691762f for the challenger. Use the
[v10 environment](arena.md#matched-v10-development-baseline),
including the same prior and hit-roll helper. Use fresh output directories.
For calibration use eight blocks named x00-reserve to x07-reserve.
The optional second calibration uses y and the two score windows use
a and b. For each zero-based block b use its window start plus 32b.

```sh
PORYGON_SEARCH=reserve-visits:10 "$engine" projection "v10:$PRIOR" 5 250 \
    770048000 32 x00-reserve 2> x00-reserve.log
porygon verify x00-reserve
awk 'BEGIN{OFS="\t";print "seed","seat","winner","native_ns","rival_us"} /^projection_cpu_ns /{cpu+=$2} / turns native_wall_us=/{split($7,t,"=");print $1,$2,tolower($3),cpu,t[2];cpu=0}' x00-reserve.log > x00-reserve/cpu.tsv
```

Run `transfer challenger-cal DIRECTORY`, `transfer challenger-confirm DIRECTORY`
or `transfer challenger DIRECTORY` on the completed blocks. The checker
pins both player identities and the driver, verifies seat scores
against the shards and checks every receipt's seed, seat and winner.
Run the verifier on every block too. Count all native calls, including
retries. Keep the Foul Play microsecond records distinct from native
nanoseconds. Calibration scores cannot qualify the challenger.

### External calibration

The first 256 pairs missed CPU matching. The single reserved repeat
cleared it under the original budget. Retain both draws and advance
the unchanged 691762f policy to the two score windows in the plan.
Use two workers for both calibration and trial, rotating a and b
by block. The [first ledger](../probes/search/evidence/champion/calibration.tsv)
and [second ledger](../probes/search/evidence/champion/confirmation.tsv)
cover 1024 replayed games on the shared M5 Max. The largest process
RSS was 88309760 bytes. No calibration score counts towards Silver.

| Window | Native CPU s | V10 CPU s | Difference | Checker |
| --- | ---: | ---: | ---: | --- |
| [x](../probes/search/evidence/champion/calibration.tar.gz) | 325.171 | 344.414 | −5.59% | [Failed](../probes/search/evidence/champion/calibration.txt) |
| [y](../probes/search/evidence/champion/confirmation.tar.gz) | 354.433 | 366.317 | −3.24% | [Passed](../probes/search/evidence/champion/confirmation.txt) |

## External gate

The frozen 691762f executable cleared both external comparisons and
both CPU gates against v10. The combined score of 1954/4096 (47.71%)
is descriptive. The two separate one-sided bounds clear 35%. Neither
establishes parity. The [checker](../probes/search/evidence/champion/paired.txt)
reports each draw's two-seat score histogram and unrounded clocks.

| First draw | Score | Lower | Native CPU s | Rival CPU s | Difference |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 776601600 | 974/2048 (47.56%) | 43.50% | 1354.408 | 1409.300 | −3.89% |
| 779878400 | 980/2048 (47.85%) | 43.76% | 1331.157 | 1384.013 | −3.82% |

The [64 blocks](../probes/search/evidence/champion/paired.tar.gz)
replayed on extraction and [agreed with Showdown](qualification.md#silver-challenger-differential).
The [ledger](../probes/search/evidence/champion/paired.tsv) counts
112297 native calls, 106348 searches, 2577 fallbacks, 531689 samples
and 2341826000 donor iterations. The 233 warning lines include five
protocol warnings across four games. Two workers on the shared M5 Max
took 2818.71 s elapsed and 5561.19 CPU s, with 90505216 bytes peak
process RSS. Extract the archive to a new directory and run
`transfer challenger DIRECTORY`. Both the frozen and current checker
produced identical reports.

## Silver qualification

**Passed.** The same 691762f challenger cleared both [external
windows](#external-gate) and all 24 required native comparisons.
Every simultaneous lower bound over epoch 64 and Student32 was
positive. The narrowest was +1.427 percentage points against
Student32 on the second hybrid Duel panel. The native policies had
different compute budgets. Keep Gold open.

Each cell links to its 64 blocks. Score is the challenger's score
against Simple or Duel. Other columns show paired gains in percentage
points over each control against the same opponent, with the one-sided
lower bound in parentheses. Use the [full results](../probes/search/evidence/champion/native-results.txt)
for raw half-points, work and paired histograms.

| Panel / source / opponent | Score | Epoch 64 | Student32 | Lead48 |
| --- | ---: | ---: | ---: | ---: |
| [a/sets/simple](../probes/search/evidence/champion/native-a-sets-simple.tar.gz) | 83.84% | +29.248 (+25.742) | +22.974 (+19.397) | +22.168 (+18.610) |
| [a/sets/duel](../probes/search/evidence/champion/native-a-sets-duel.tar.gz) | 87.21% | +18.945 (+15.597) | +14.746 (+11.550) | +14.404 (+11.207) |
| [a/uniform/simple](../probes/search/evidence/champion/native-a-uniform-simple.tar.gz) | 56.89% | +5.391 (+4.513) | +9.090 (+8.207) | -0.050 (-0.152) |
| [a/uniform/duel](../probes/search/evidence/champion/native-a-uniform-duel.tar.gz) | 61.71% | +5.315 (+4.472) | +9.825 (+8.982) | -0.052 (-0.162) |
| [a/hybrid/simple](../probes/search/evidence/champion/native-a-hybrid-simple.tar.gz) | 60.38% | +6.995 (+5.946) | +2.771 (+1.734) | +0.870 (+0.503) |
| [a/hybrid/duel](../probes/search/evidence/champion/native-a-hybrid-duel.tar.gz) | 68.64% | +4.028 (+3.066) | +2.502 (+1.550) | +0.414 (+0.051) |
| [b/sets/simple](../probes/search/evidence/champion/native-b-sets-simple.tar.gz) | 85.35% | +31.250 (+27.699) | +24.707 (+21.259) | +22.803 (+19.312) |
| [b/sets/duel](../probes/search/evidence/champion/native-b-sets-duel.tar.gz) | 87.33% | +17.896 (+14.610) | +15.332 (+12.091) | +14.380 (+11.235) |
| [b/uniform/simple](../probes/search/evidence/champion/native-b-uniform-simple.tar.gz) | 56.85% | +5.106 (+4.224) | +9.108 (+8.223) | -0.052 (-0.155) |
| [b/uniform/duel](../probes/search/evidence/champion/native-b-uniform-duel.tar.gz) | 61.94% | +5.500 (+4.661) | +9.987 (+9.144) | -0.050 (-0.155) |
| [b/hybrid/simple](../probes/search/evidence/champion/native-b-hybrid-simple.tar.gz) | 60.16% | +6.781 (+5.743) | +3.041 (+2.009) | +0.949 (+0.583) |
| [b/hybrid/duel](../probes/search/evidence/champion/native-b-hybrid-duel.tar.gz) | 68.70% | +3.856 (+2.899) | +2.377 (+1.427) | +0.281 (-0.084) |

### Where search contributed

Search improved on the standalone Lead48 fallback in seven of twelve
comparisons. It ran in every Sets game. The smallest supported gain
there was +14.38 points, with a lower bound of +11.24. On hybrid
teams three of four comparisons cleared zero. On Uniform, the four
point estimates against Lead48 were slightly negative. With only
6335 of 262144 Uniform games using search, the measured transfer on
that source largely reflects the fallback. Missing support for even
one displayed species excludes the entire projection.

| Source | Challenger games | Games with search | Searched calls | Fallback calls | Forced calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sets | 16384 | 16384 (100%) | 333964 | 5431 | 6125 |
| Uniform | 262144 | 6335 (2.42%) | 15699 | 6694150 | 359066 |
| Hybrid | 262144 | 40430 (15.42%) | 266037 | 4958941 | 177279 |

The [per-block ledger](../probes/search/evidence/champion/resources.tsv)
matches the archived search, fallback, sample and iteration totals in
all 768 blocks. The 615700 searches used 3077038 samples and
12713622000 donor iterations. The [item diagnostics](../probes/search/evidence/champion/unsupported.tsv)
count 4061162 uses of the projection's unknown item marker across
repeated constructions. These are approximate planning states. The
battle engine retains the original items.

On the shared M5 Max, four workers took 4381.74 s elapsed and
17046.36 CPU s, peaking at 38797312 resident bytes per process.
Challenger decisions used 16157.969 CPU s in total and at most
86.632 ms per call. The largest observed wall time was 201.195 ms.
The native gate only capped process CPU. All 2162688 games replayed
in 642.68 s elapsed and 630.80 CPU s from the extracted archives,
with peak RSS 18251776 bytes. Extract all twelve together, using
the executable and schedule from [reproduction](#reproduction)
at 691762f. New probe sources produce a different identity.

```sh
mkdir "$native"
for archive in probes/search/evidence/champion/native-*.tar.gz
do
    tar -xzf "$archive" -C "$native"
done
"$engine" population verify "$plan" trial "$native"
```

## Completing unfamiliar opposing sets

First measure availability on retired draws. In panel a take the first
128 team pairs per source and rival in the [original schedule](../probes/search/evidence/champion/schedule.tsv.gz).
Play both seats of Lead48 against Simple and Duel. Before each
nontrivial Lead48 decision, try five worlds from each sampler with
the same fresh stream. Count a decision only if all five worlds
offer at least one mapped player action and at least one opposing
action. Keep the opponent's registration and population label out of
both samplers. The probes must not change the policy's random stream.
This measures search inputs and says nothing about score.

Keep the 4096-team Sets prior as first choice. When a displayed
species has no compatible set, try proposals from Uniform seeds
72000 through 80191. Condition them on the public moves, level,
original item, original ability, gender and Tera revelations.
Reject illegal or changed team submissions. Use Lead48 as before
when search inputs cannot be built. Require at least 80% availability
in all six cells, gains of 20 percentage points or more on both
unfamiliar sources, and at most a two-point loss on Sets before
testing against fresh native opponents.

### Five-world coverage

Build the ordinary search probe at the support check revision,
then run from the root.

```sh
gzip -dc probes/search/evidence/champion/schedule.tsv.gz > "$dir/schedule.tsv"
"$engine" population support "$dir/schedule.tsv" > "$dir/support.tsv"
```

The ordinary macOS arm64 executable had SHA-256
`bb72585b0f03cf332c37aa4a22379cb6453873b1e9a8108ded325aed71952a8d`.
The [1536 games](../probes/search/evidence/completion/support.tsv)
replayed. Both rivals in each population passed the criteria. All
decisions supported by the first sampler also passed with completion.

| Source | Nontrivial decisions | Original | Completed |
|---|---:|---:|---:|
| Sets | 10076 | 9923 | 10021 |
| Uniform | 13486 | 39 | 13345 |
| Hybrid | 10232 | 447 | 10132 |

For a missing set, start at a random index in the corresponding
Uniform pool. Try at most eight consecutive proposals with wraparound.
Keep the publicly observed moves before filling the four slots.
Respect original ownership after item or ability changes. Check the
set after completion and the entire six-member submission, rejecting
any corrections. Never complete a recorded Sketch copy. Use a
separate agent stream with bit 56 flipped to draw a fresh seed for
the paired probes, leaving Lead48's stream intact. Altering opposing
private moves, items and future chance left the rendered search
states and mapped actions unchanged in the two-seat fixture with
the first prior empty.

Across both samplers the [item ledger](../probes/search/evidence/completion/items.tsv)
contains 500548 projections of 132 items as the donor's unknown
item. Repeated attempts and worlds count separately. A usable
menu does not establish a correct simulation of any such effect.
The [model IDs and resource receipt](../probes/search/evidence/completion/support.txt)
cover one worker on the shared M5 Max, 12.53 s elapsed,
11.81 CPU s and peak process RSS 24395776 bytes.

## Transfer with completed teams

Extend the [last reservation](../probes/search/evidence/choices/windows.tsv)
through the 8192 Uniform prior draws. Use
`transfer reserve-completion schedule.tsv`. Exclude all earlier
displayed rosters as well as either seat of every reserved draw.
Take the first distinct valid pairs in each cell. Use Sets, Uniform
and hybrid in that order. For each source use Simple, then Duel.
Cell starts are 32768 draws apart within a stage.

| Stage | First draw | Pairs per cell |
|---|---:|---:|
| Smoke | 1015808000 | 4 |
| Calibration | 1019084800 | 128 |
| Confirmation | 1022361600 | 128 |
| a | 1025638400 | 2048 |
| b | 1028915200 | 2048 |

Freeze four players on each paired draw and play each against the
same rival in both seats. All three searches use the 60 ms guard
and Lead48 reserve. Use the first fitted filter, both with completion
and with just the original 4096-team prior. Compare to Paced Visits
with completion and 11 fixed batches and to standalone Lead48.
Rotate the four players' execution order by draw and seat. Begin
with six fixed follow-up batches for both filters. Calibrate against
Paced Visits on each source, combining rivals for spending only.
Require total CPU within 5% on each source for the completed filter
against completed Visits. Allow one correction to the fixed batch
count from calibration spending alone, followed by confirmation.
Use the same count for all sources. Require every game, replay and
the 250 ms process CPU ceiling on every search call.

The coverage hypothesis requires search in at least 80% of nontrivial
decisions by the completed filter in each of the twelve cells. Test
for gains over the unextended filter and Lead48 separately in the
eight Uniform and hybrid cells. These comparisons include the cost
of running search in place of fallback. Keep the matched-cost
guidance hypothesis separate. Require the same six spending checks
(three sources per panel) and positive lower bounds over completed
Visits in all twelve cells. The paired unit averages both seats,
with half credit for draws. Use threshold 2800 for the 16 transfer
and 12 guidance endpoints, spending 0.01 across the family. The
remaining Sets comparisons are descriptive.

### Reserved completion panels

The [reservation](../probes/search/evidence/completion/reservation.txt)
reproduced the exact prior windows digest through 4946895 distinct
displayed rosters. The new Uniform prior brought the count to
4955087. The [822 blocks](../probes/search/evidence/completion/schedule.tsv.gz)
added 52272 distinct rosters for a total of 5007359. The check used
279.09 CPU s over 284.55 s on the shared M5 Max with peak process
RSS 723599360 bytes. Reserve the confirmation block range even if
calibration passes immediately.

### Playing the four controllers

Use the staged [search probe](paired-search.md) and the decompressed
reservation. `population complete` accepts a follow-up batch count
and either one block to play or one stage to check. Use the staged
binary for both commands. Its header checks the schedule, players
and source revision. The external projection names are
`complete-replies:6` and `complete-visits:11` for these settings.

```sh
gzip -dc probes/search/evidence/completion/schedule.tsv.gz > "$dir/schedule.tsv"
for i in 0 1 2 3 4 5
do
    "$engine" population complete "$dir/schedule.tsv" 6 play "$i" > "$dir/00$i.tsv"
done
"$engine" population complete "$dir/schedule.tsv" 6 verify smoke "$dir"
```

Use three-digit filenames for blocks 006–029 in calibration,
030–053 in confirmation and 054–821 in the combined trial. A block
is written only after replay. Each row records two-point wins and
one-point draws for the completed filter, original filter, completed
Visits and Lead48 in order. For the three searches it also stores
the actions and seven work fields in order (total and maximum
process CPU ns, maximum elapsed ns, searches, fallbacks, samples
and iterations). Replaying checks legal actions, outcomes, bounds,
the four battle digests and agreement with Lead48 whenever a player
never searched. It checks the recorded costs without rerunning MCTS.

The staged binary SHA-256 was
`b83053f3974851d105c985cdb09b793a1ceaa285c2b2b05428bf9ac4a61f3aaa`.
All 192 [smoke games](../probes/search/evidence/completion/smoke.tar.gz)
[replayed](../probes/search/evidence/completion/smoke.txt), including
the six coverage checks. The [ledger](../probes/search/evidence/completion/smoke-work.tsv)
records 2365 searched calls, 703 fallbacks, 55302300 iterations and
one partial vote across the three search policies. One shared M5 Max
worker used 72.01 CPU s over 74.15 s with peak RSS 40255488 bytes.
Use two workers and six batches for calibration.

## Confirming the 55% target

Freeze the exact [v11 challenger](paired-search.md#v11-competitive-result),
5 ms Foul Play, prior, adapter and clocks. Use the original 569273a
staged release with `PORYGON_SEARCH=guarded-fitted-replies:5`.
Make no change to the previously calibrated work. Check the first
new draw at 1032192000 and the replication at 1035468800 against
the complete displayed roster reservation, including all completion
panels. Each window uses 320 blocks of 32 consecutive Sets pairs.
Play both seats and alternate which window runs first by block parity.
Use up to six local workers on the same shared M5 Max. No score from
the earlier comparison enters either estimate.

In each window require the native player to spend within 5% of actual
v11 process CPU, with the same 250 ms per-request ceiling and 60 ms
native search guard. Require every game, verification of the archived
actions and independent replay against Showdown. Give wins one point
and draws half a point. Require both one-sided lower bounds above 55%
using the paired 99-bet procedure with threshold 800, spending 0.0025
across the two windows. Do not combine windows or rerun incomplete
blocks to obtain a pass. The score test is separate from the Random
Battle transfer gate and from replication across budgets.

```sh
transfer reserve-platinum windows.tsv
PORYGON_SEARCH=guarded-fitted-replies:5 "$engine" projection "v11:$PRIOR" 5 250 1032192000 32 a000-fit
porygon verify a000-fit
```

Use `a000-fit` through `a319-fit` and `b000-fit` through `b319-fit`.
Advance the starting draw by 32 per block. Save the measured CPU
rows [as for v11](paired-search.md#matched-v11-comparison), then
verify each extracted block and run `transfer platinum DIRECTORY`.
The checker pins both player identities, the driver, exact draws
and their order, opponent budget and previously recorded seats.

### 55% reservation

The [two windows](../probes/search/evidence/platinum/windows.tsv)
added 40960 new displayed rosters. The [reservation receipt](../probes/search/evidence/platinum/reservation.txt)
reproduced the prior completion schedule and reached 5048319 distinct
rosters on the shared M5 Max in 301.26 s elapsed and 285.51 CPU s,
with peak RSS 724434944 bytes. The updated checker reproduced the
previous Silver and matched v11 reports byte for byte.

### Completed-team calibration

The 3762ead [calibration](../probes/search/evidence/completion/calibration.tar.gz)
[replayed](../probes/search/evidence/completion/calibration.txt)
all 6144 games. Coverage passed in each of the six cells. Spending
uses the recorded search CPU for both rivals together per source.

| Source | Completed filter CPU s | Completed Visits CPU s | Difference |
|---|---:|---:|---:|
| Sets | 285.742 | 278.902 | +2.45% |
| Uniform | 449.151 | 430.281 | +4.39% |
| Hybrid | 292.386 | 290.659 | +0.59% |

Two workers took 1284.53 s elapsed, 2372.48 CPU s and peak
process RSS 45891584 bytes. Across all three policies the
[work ledger](../probes/search/evidence/completion/calibration-work.tsv)
records 86204 searched decisions, 23623 fallbacks, 1935035900
iterations and 92 stops. One interrupted sample produced no votes.
Keep six fixed batches and retire the confirmation draws unused.
Run the first eight blocks per cell in both panels on two workers,
then complete the remaining 56 per cell with up to eight workers.

### A slow v11 request

Retire both 250 ms windows. In a033 at 1032193069 with the
challenger on P1, Foul Play needed 267471000 ns of process CPU on
request 74. That ends the test. Keep the already dispatched blocks
000 through 111 in each panel for diagnostics. Leave blocks 112
through 319 unused. No reruns, partial estimates or promotions.

All 224 dispatched blocks ended. Three requests crossed the
registered ceiling. Preserve the [14251 completed games](../probes/search/evidence/platinum/interrupted.tar.gz)
and the [original failures](../probes/search/evidence/platinum/interrupted.txt).
Each prefix stops before the failed game.

| Block | Seed | Challenger | Request | Foul Play CPU ms | Completed prefix |
| --- | ---: | --- | ---: | ---: | ---: |
| a033 | 1032193069 | P1 | 74 | 267.471 | 26 |
| a044 | 1032193430 | P2 | 31 | 259.001 | 45 |
| b042 | 1035470162 | P1 | 31 | 325.543 | 36 |

The 569273a player used the unchanged v11 settings. After extracting
the archive, run `porygon verify` in turn on each block. All
221 complete blocks and all three prefixes replayed. Expect
`transfer platinum` to reject the missing a033 receipt. The
[work ledger](../probes/search/evidence/platinum/interrupted.tsv)
includes logged native calls from interrupted games. Rival totals
here cover completed games only. The [guard ledger](../probes/search/evidence/platinum/interrupted-latency.tsv)
records 13790 cutoffs and 124 empty calls. The two batches on the
shared M5 Max took 7086.92 and 9469.74 s elapsed, 22209.11 CPU s
in all and 91668480 bytes peak process RSS.
All completed games passed [independent replay](qualification.md#interrupted-arena-blocks).

### Fresh 55% test with a 500 ms ceiling

A 5 ms search sample does not bound a whole decision. Allow 500 ms
as the safety ceiling on fresh draws, measured in process CPU for
Foul Play and elapsed time for Porygon. Keep the 60 ms internal
guard, 5 ms Foul Play samples, original 569273a staged executable
and frozen v11 identities. Keep all charging, the 5% matched CPU
requirement per panel, both seats, scoring, full native and Showdown
replay and rejection on any incomplete game. The ceiling in the
recorded rival identity is mandatory. The checker rejects a 250 ms
recording before looking at its result.

Use 384 consecutive 32-pair Sets blocks at 1038745600 and 1042022400,
labelled a000-fit through a383-fit and b000-fit through b383-fit.
Reserve after the entire earlier 55% schedule. Alternate which window
is launched first by index parity, with up to six M5 Max workers.
The two windows each need a one-sided paired lower bound above 55%
with threshold 1600, allocating another 0.00125 across the two tests
and bringing the combined 55% allocation to 0.00375. Do not pool the
windows or reuse prior results. Record every failure.

```sh
transfer reserve-endurance windows.tsv
PORYGON_SEARCH=guarded-fitted-replies:5 "$engine" projection "v11:$PRIOR" 5 500 1038745600 32 a000-fit
porygon verify a000-fit
transfer endurance trials
```

Use the [same per-game clock reduction](#confirming-the-55-target)
for every completed block. Preserve all timers, actions and identities.

## Transferring the narrower reply policy

Does the [winner selected on self-play](paired-search.md#choosing-on-match-scores)
keep its advantage against a different player? Freeze the c236a10
search executable with SHA-256
`7be7bdd7b27f027387412c3643cd5ffda10eb88cfceb76fa69384a25a5f4e30e`.
Use `guarded-narrow-replies` and `guarded-fitted-replies` with
the same batch count. The [manifest table](../probes/search/evidence/successor/ids.tsv)
binds each to the same v11 opponent, prior, driver, 5 ms samples
and [symmetric deadlines](arena.md#symmetric-decision-deadlines).
Retain the earlier 250 ms and 500 ms experiments under their original
rules.

Permit the four-pair smoke to check both roles and the paired
verifier. **Open calibration and tests only if Narrow passes both
direct holdouts against its teacher.** No alternative policy may
use this schedule. Reconstruct prior roster exclusions through
the paired policy update. Reject any collision without replacement.
Reserve the following consecutive Sets draws for both players.

| Stage | First | Pairs per player |
| --- | ---: | ---: |
| smoke | 1127219200 | 4 |
| calibration | 1130496000 | 512 |
| confirmation | 1133772800 | 512 |
| a | 1137049600 | 8192 |
| b | 1146880000 | 8192 |

Both [initial reservations](../probes/search/evidence/successor/rejected.txt)
for b failed before play. Draws 1140328184 and 1143611287
repeated a displayed roster. Beginning at 1140326400 scan up to
16 consecutive ranges of 8192 draws with a stride of 3276800
between starts. Stop at the first intact range. Retire each
failed range as a whole, excluding both rosters on every draw,
including those after the collision. The checker requires exact
agreement on the first repeat in every retired range and the
registered start of b. No game, clock or outcome from the
rejected ranges enters the comparison.

Run one [window coordinator](laboratory.md#running-adjudicated-tournaments)
per player on the shared M5 Max. Start the two together with equal
worker counts, up to four each. Use one worker per player for smoke.
Run one stage at a time. Record all first attempts, interrupted
blocks, clock outliers, search work and resource use. The checker
binds the same roster draws, seats, opponent and budget on both
sides of the comparison. It checks the native replay of every game
and every charge. Verify the extracted trials independently with
pinned Showdown before claiming transfer.

Calibrate at six batches. For each player require total CPU within
5% of its v11 opponent. Also require Narrow within 5% of its
teacher. Pool the two seat assignments for each player and its
opponent in that window. Require at most one late request per
thousand for each of the four totals. Smoke checks replay only. If either
reliability or native matching fails in calibration, stop. If only the
v11 cost checks fail, permit one common correction. Divide
the sum of the two v11 CPU totals by the sum of the two native
totals, subtract one and multiply by 20. Round to nearest with
ties away from zero and limit the magnitude to one or two batches
in that direction. Stop if the totals are equal. Add the correction
to six and require every cost and reliability gate on confirmation.
Retire unused confirmation draws. Suppress scores in all three
preliminary stages.

For each test require the same three cost checks and all four
reliability checks. For **each** of terminal and adjudicated
outcomes require a lower bound above 55% for Narrow against v11,
above 50% for its teacher against v11 and above zero for Narrow
minus its teacher. Average seats within each draw before differencing.
Use the paired 99-bet bound at threshold 6400, spending at most
0.001875 on these twelve lower bounds. The gates must pass in each
test separately.

Run the two window commands in separate processes. On smoke a
cost failure from a window is diagnostic. Require all its blocks
and a successful `successor smoke`.

```sh
transfer reserve-successor windows.tsv
export PORYGON_SEARCH_BIN="$engine"
window "$checker" projection:guarded-narrow-replies:6 "v11:$PRIOR" 5 1127219200 4 1 costs panels/smoke/narrow
window "$checker" projection:guarded-fitted-replies:6 "v11:$PRIOR" 5 1127219200 4 1 costs panels/smoke/fitted
"$checker" successor smoke panels
```

Use the identical transfer executable for `checker` throughout.
Run `successor calibration panels` and, only after a required
correction, `successor confirmation panels`. A requested correction
is printed as `confirm_batches` with a failing calibration exit.
Use `55` for Narrow's test windows and `50` for the teacher.
`successor trial panels` rechecks preliminary eligibility before
opening a and b.

The [reservation](../probes/search/evidence/successor/windows.tsv)
reached 5237357 distinct rosters, including the nonrepeating
rosters in retired ranges. The repeat at 1140328184 was in
seat one and the repeat at 1143611287 was in seat two. The first
intact range began at 1146880000. The release transfer executable
with SHA-256
`b41efaf0b7cd3c0ca97acbac0002efd06e46c073e48af96e1b334cb43f6f467a`
ran the successful check in 533.54 s with 287.97 CPU s and peak
RSS 725041152 bytes.

### Paired deadline smoke result

The [16 games](../probes/search/evidence/successor/smoke.tar.gz)
passed [native replay](../probes/search/evidence/successor/smoke.txt)
and [Showdown](../probes/search/evidence/oracle/successor-smoke.tsv.gz)
at f723c96. No late decision among 744 charges. **Neither window
matched CPU.** Both individual cost checks exited 1, while
`successor smoke` verified all blocks without releasing scores.
Keep the six-batch calibration plan conditional on the direct tests.

| Player | CPU s | v11 CPU s | Iterations | Search / fallback | Replies kept / offered |
| --- | ---: | ---: | ---: | ---: | ---: |
| Narrow | 4.043 | 4.862 | 3465400 | 159 / 15 | 802 / 5596 |
| Teacher | 4.504 | 5.160 | 3915500 | 177 / 3 | 1671 / 6198 |

Use the enclosing decision charges for matching. The
[work ledger](../probes/search/evidence/successor/smoke-work.tsv)
records the inner projection clocks. Narrow took 19.88 s elapsed,
11.72 CPU s and 80658432 bytes peak RSS. The teacher took 20.41 s,
12.44 CPU s and 80969728 bytes. Native verification took 0.02 s.
Run `oracle paired` separately on both `blocks/0000` directories
as in the [paired checks](qualification.md). The two blocks used
1223 random words and 864 side requests, taking 1.95 s elapsed and
1.52 CPU s with peak RSS 244563968 bytes. The native checker rejected
swapping the player archives, adding a clock row, removing the clock
file, adding an extra block and proceeding to trial without calibration.

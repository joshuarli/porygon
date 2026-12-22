# Sharing the decision across hidden sets

Paced Visits searches each hypothesized opponent independently.
On the [512 held-out self-play games](paired-search.md#full-policy-results),
the five unique most-visited actions disagreed at 8291 of 26016
non-preview decisions (31.87%) and 445 of 1021 previews. Exclude
425 and three roots respectively with a tie in any sample. Both
sampling noise and hidden-set variation could cause disagreement.

Reproduce by counting distinct maximizing columns across complete
five-sample menus. First verify the traces with the distillation fit.

```sh
e=probes/search/evidence
gzip -dc "$e/distill/test-traces.tsv.gz" | jaq --from tsv -s '
[.[] | .[5:][] | split("|") | select((.[3] | startswith("-"))|not) | {lead:(.[1]|startswith("team ")),roots:(.[3]|split(";")|map(split(",")|map(tonumber)))} | select(.roots|length==5)
 | .as = (.roots|map(. as $a| [range(0;length)|select($a[.] == ($a|max))]))
 | .k = (.as | add | unique | length) | .tie = any(.as[];length>1) | {lead,k,tie}]
 | group_by(.lead)[] | {preview:.[0].lead,complete:length,ties:(map(select(.tie))|length),hist:(map(select(.tie|not))|group_by(.k)|map({k:.[0].k,count:length}))}'
```

## Search and prior

Keep the upstream selection, chance, expansion, evaluation and
backpropagation routines. The [staged driver](../probes/search/leaf/shared.rs)
runs one donor iteration on a uniformly sampled hypothesis. The
five states come from the 4096-team prior, filtered on public evidence
exactly as in Paced Visits. Our root move counts and scores are common
to all five. Each state keeps its own opposing replies, evaluation
origin and child tree. Both root selectors use the total number of
iterations in the logarithmic exploration term. Both sides in deeper
nodes still know the determinization. This only enforces a common
choice at our root. The usual forced shortcut and Exchange48 fallback
remain. Incompatible root menus also fall back and are counted.

`joint-visits:N` chooses the most visited action. `prior-visits:N`
adds 8 to the cumulative score of the [distilled soft policy's](../probes/search/evidence/distill/soft.txt)
top legal action, when representable. Its contribution to the mean
is 8 divided by that action's visits. All options still receive
initial exploration. No pseudo-visits enter the result. The prior
was trained on Paced Visits play by both seats. No learned bonus is
available for preview. Both modes run two timed stages of 5 ms each
in 1000-iteration batches (100 batches maximum per stage), followed
by N fixed batches. One search covers all five states. A single-world
fixed-work test checks bit-identical visits and cumulative scores
against poke-engine with a shared seed. Multi-world tests require
restored states, independent reply lists, counted real visits,
reproducibility and isolation from unrevealed moves, items and RNG.

Build in a new ignored directory using the [staged donor procedure](paired-search.md#evaluation-inside-the-tree).
Use the existing v10 adapter and 250 ms wall ceiling. Keep the binary
fixed across modes and retain all failures. The [smoke](../probes/search/evidence/joint/smoke.tar.gz)
used four Simple pairs at 694681600 with `paced-visits:10`,
`joint-visits:9` and `prior-visits:9`. All 24 games replayed.
The [ledger](../probes/search/evidence/joint/smoke.tsv) counts real
per-state visits, prior agreement and disagreement with the final
choice and incompatible menus. The release binary SHA-256 is
`1748d3997d808aa7e293c6f47af3bba825ba9d6871167bc6d556a2c4d7279bda`.

## Spending calibration

Use 256 new pairs at 697958400 against v10 and 701235200 against
Simple. Run eight blocks of 32 pairs per opponent and arm, rotating
order by block and opponent. Start all three arms at ten fixed
batches. Compare native process CPU to Paced Visits per opponent
and to v10 process CPU separately, within 5% in each case. Simple
time is wall time. Only spending can select revised batch counts.
Keep the original data and reserve new seeds for recalibration.
All calibration draws are excluded from evaluation.

### Interrupted spending calibration

The first calibration at 0b07463 failed. A forced switch exceeded
250 ms wall time in y04-joint. The [failure](../probes/search/evidence/joint/failure.tsv)
at 701235352 P2 request 20 took 324.648 ms wall and 25.278 ms
process CPU. These clocks do not identify the cause of the gap.
The [archive](../probes/search/evidence/joint/interrupted.tar.gz)
replayed all 3057 completed games, including 49 from that block.
The [block ledger](../probes/search/evidence/joint/interrupted.tsv)
counts all logged work, including the failed game's 469.159 ms CPU.
Each cpu.tsv covers completed games only.

In the complete v10 window the two common-root arms spent 5.36%
and 7.82% more CPU than Paced Visits. Reduce both from ten to nine
fixed batches. Repeat calibration with no other policy changes at
704512000 against v10 and 707788800 against Simple. Keep two workers
and reduce concurrent work on the shared host. All earlier draws
stay retired. The 250 ms wall ceiling still applies.

### Adjusted spending

At nine fixed batches [all 3072 games](../probes/search/evidence/joint/calibration.tar.gz)
replayed. The prior arm spent 329.985420 CPU s against 347.380514 s.
Its ratio of 94.992496% fell below 95% by about 26 ms of aggregate
CPU. Reject this calibration using the unrounded totals. The
[ledger](../probes/search/evidence/joint/calibration.tsv) also records
three incompatible menus for each shared-root arm against v10. Total
CPU was 2863.35 s with peak process RSS 88948736 bytes.

| Arm | Native / v10 CPU s | Native CPU s against Simple |
| --- | ---: | ---: |
| Paced Visits | 333.029 / 347.246 | 253.954 |
| Shared root | 341.729 / 353.842 | 257.702 |
| With prior | 329.985 / 347.381 | 257.431 |

Use one independent confirmation at the same counts. Keep the
same 0b07463 executable, 256 pairs at 789708800 against v10 and
256 at 792985600 against Simple, two workers, the original rotation
and CPU gates. The [reply reservation](../probes/search/evidence/replies/windows.tsv)
also excluded these rosters from both subsequent reply windows.
If the confirmation misses, stop this schedule. Calibration scores
are ineligible for promotion.

### Confirmation and frozen screen

On the final [3072 replays](../probes/search/evidence/joint/confirmation.tar.gz)
all spending comparisons passed. The [ledger](../probes/search/evidence/joint/confirmation.tsv)
counts three incompatible menus. The shared M5 Max took 1434.65 s
elapsed, 2804.75 CPU s and 88637440 bytes maximum process RSS.

| Rival | Baseline CPU s | Joint CPU s | Prior CPU s | Rival CPU s in arm order |
| --- | ---: | ---: | ---: | --- |
| v10 | 323.806 | 338.987 | 335.718 | 339.407, 353.539, 348.637 |
| Simple | 243.106 | 240.124 | 244.215 | Unmeasured |

Freeze the 0b07463 executable with ten fixed batches for Paced
Visits and nine for the shared roots. Alternate arms in blocks
of 32 fresh pairs, two workers, 32 blocks per window. Prefixes
`a` and `b` use v10 at 711065600 and 714342400. Use `c` and `d`
for Simple at 717619200 and 720896000. Require complete mirrored
replays and the same 5% process CPU tests on each window. The
displayed-roster check covers 127352 teams including calibration.

Pool both windows per rival. Use the 99-bet lower bound with
threshold 120 for six one-sided comparisons at 5% family error.
Require the prior to beat both controls against both rivals.
Separately report joint versus baseline to isolate the common
root. This screen cannot promote a teacher. Simple has a different
budget. Run the transfer checker on all 384 directories together,
named `a00-base`, `a00-joint`, `a00-prior` through `d31-prior`,
each with its per-game `cpu.tsv`.

```sh
cargo run --offline --locked --release -p porygon --example transfer -- joint trials
```

## Stopping between shared updates

The frozen comparison failed on a10-prior after 52 complete games.
At 711065946 P1 request 11 the prior used 255782000 ns CPU and
257984584 ns wall. The original experiment remains ineligible.
The long stage could be in a single batch or the sequence of
stages. Interrupt a shared search after complete iterations using
the [same 60 ms signal](paired-search.md#interrupting-a-long-batch).
Start the clock before sampling. Poll before each group of 100
iterations, including in the timed stages. Return the completed
visits and record `projection_cutoff`. With no visits take the
existing fallback. Destruction of the trees and returning the
choice still cost time after a stop. Keep the 250 ms ceiling.

In the staged release, repeat only the two retired seeds to exercise
the earlier failures. The SHA-256 was
`eadf023999af8b79e9bed18cc6c9212c232df806f99483cdf3bc725ecbe24f06`.

```sh
PORYGON_SEARCH=prior-visits:9 "$engine" projection "v10:$PRIOR" 5 250 711065946 1 a00-prior
PORYGON_SEARCH=joint-visits:9 "$engine" projection "v10:$PRIOR" 5 250 701235352 1 b00-joint
```

All [four games](../probes/search/evidence/joint/guard.tar.gz)
replayed after extraction and passed [Showdown](../probes/search/evidence/oracle/joint-guard.tsv.gz)
on 466 draws, 230 requests and 201 choices. The
[ledger](../probes/search/evidence/joint/guard.tsv) shows 13
fallback calls for the prior. The [timing record](../probes/search/evidence/joint/guard-latency.tsv)
shows five stops in 103 decisions. Each returned 4400–8900 visits.
Peak decision CPU was 63.007 ms. The repeat used 7.41 CPU s in
8.41 s on a single worker on the shared M5 Max. Random searches
can take other paths, so the repeat alone cannot establish that
the stop prevented either failure. Seeded tests verify equality
with the donor for an interrupted single world, conservation of
visits and restoration of all five states with a prior.

## Frozen comparison outcome

The [e1dda3b archive](../probes/search/evidence/joint/screen-interrupted.tar.gz)
retains all 24564 completed games, including the 52 in a10-prior.
After extracting into an empty directory, run `porygon verify` on
each block. All 384 blocks [replayed](../probes/search/evidence/joint/screen-interrupted.txt).
The scoring command above rejects the missing `pairs.tsv` for
a10-prior. Leave the window incomplete. The guarded follow-up
cannot fill any of its missing games.

In the [block ledger](../probes/search/evidence/joint/screen-interrupted.tsv),
`p1wins` and `p2wins` count wins by the challenger in each seat.
Native counters include the interrupted decision. The a10-prior
row includes 30.710727 CPU s for complete games and 1.352104 CPU s
for the failed game. The per-game CPU rows stop before the failure.
Across the run there were 43 incompatible shared menus and 12181
fallbacks. Two workers on the shared M5 Max used 22552.50 CPU s in
11575.13 s elapsed, with peak process RSS 90341376 bytes. No score
or promotion follows from the completed subset.

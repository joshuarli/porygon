# Offline Gen 9 OU arena

## V11 and Taunt on the last affected turn

Use `v11:$PRIOR` with the v10 dependencies. Gen 9 can request a
replacement after the third taunted move but before residual effects.
The donor advances its Taunt counter at move time and accepts only
zero through two while the effect is active. Foul Play waits for
the explicit end event. In v11 the selector projects expiry only on
a copy during a forced switch, for an active Taunt counted at exactly
three with the latest move on the current turn. Both sides retain
their other effects. The channel parser continues to process the
real end event. The [scripted reproduction](qualification.md#taunt-before-a-pivot-replacement)
triggers the frozen v10 panic and clears it in v11. Earlier adapters
and the donor kernel are unchanged.

Run `tools/foul_play_audit.py --adapter v11 --transitions "$PRIOR"`
on the emitted channel and repeat with v10. The fifth request shows
`kept=false` for the projected copy and `true` under v10. Filtering
the 4096 [Silver games](challenger.md#external-gate) to the 25
channels containing 36 Taunt starts gave identical transition
reports with both versions. None reached that state. This comparison
used 10.06 CPU s for v10 and 10.12 CPU s for v11 on the shared M5 Max.

The [live smoke pair](../probes/search/evidence/oracle/taunt.tar.gz)
used Paced Visits 11 at 806093700 with v11, 5 ms samples and a
250 ms cap. Both games replayed, including 146 draws, 112 requests
and 97 choices against Showdown with `oracle paired` on the extracted
`live` directory. Neither game reached the affected request. The
live pair took 3.89 s elapsed and 3.52 CPU s with 79347712 bytes
peak RSS. Keep these retired draws out of scoring. As with v7–v10,
the channel reader accepts v11 for auditing only. Require a fresh
matched baseline before claiming strength against v11.

The guarded v10 baseline also lost its peer to an active Taunt of
duration three at 865076618 P1, request 14 for P2. The failure is
independent of the native stop policy. Keep this draw retired.
At 569273a run `guarded-paced-visits:11` on that seed against v11
with the same prior, 5 ms samples, one pair and a 250 ms cap.
Both [new games](../probes/search/evidence/oracle/taunt-retry.tar.gz)
replayed. Showdown agreed on 151 draws, 114 requests and 98 choices.
The v11 menu audit checked 49 requests with no changes or exclusions.
There was a Taunt start on Cresselia but no affected pivot request.
Replaying these new actions through `--transitions` emitted no rows
in either version. This retry cannot establish the state of the
abandoned game. Use the scripted case for that mechanism. The new
pair cost 3.42 CPU s over 4.08 s with peak RSS 77660160 bytes.

## V10 and successive Ice Face changes

Use `v10:$PRIOR` with the v9 dependencies. The v9 player can receive
two details changes for Eiscue in the same update. Its form handler
refreshes stats from the latest request at each one. That request has
only the final form. The [Ice Face reproduction](qualification.md#ice-face-restored-and-broken-in-one-update)
demonstrates the resulting assertion on both pinned simulators'
common sequence.

V10 records the player's original Ice Face stats when the face first
breaks. For a restoration followed by a second Ice Face activation
and Noice change on that player before the next request, apply the
intermediate form with those recorded stats, the event-time HP and
the same ability. Require the final request to show one active Noice
form. Leave the final change, opponents and ordinary single changes
to the pinned handler. Missing earlier stats fail closed.

Across the 4096 archived games used for the Illusion audit, 35
channels carried 37 Eiscue details changes. Run `--menus` with v9
and v10 on the complete games containing these events. All 1020
request reports matched byte for byte. Both omitted switches 5 and 6
at three possible-trapping requests, seed 68812851 P1 requests 30–32.
All selections appeared in the offered menus. These games omit
the failed v9 block.

The [live smoke archive](../probes/search/evidence/oracle/ice-smoke.tar.gz)
uses `PORYGON_SEARCH=confidence-visits:10`, 5 ms samples and a 250 ms
cap with v10. Play both seats on one pair at 465305825 for diagnosis
and four fresh pairs at 484966400. The ten games replayed. All 348
audited decisions matched the constrained menus. The new games cannot
replace a failed v9 result. Require a fresh baseline for v10. New
arena errors include the request and acting side on peer failure,
and the elapsed clock value when a native or Foul Play cap expires.

```sh
mkdir "$TMPDIR/ice-smoke" || exit 1
tar -xzf probes/search/evidence/oracle/ice-smoke.tar.gz -C "$TMPDIR/ice-smoke" || exit 1
for d in "$TMPDIR"/ice-smoke/*; do porygon verify "$d" || exit 1; done
target/release/examples/channel "$TMPDIR"/ice-smoke/* > "$TMPDIR/ice-smoke.channel" || exit 1
python3 tools/foul_play_audit.py --adapter v10 --menus "$PRIOR" < "$TMPDIR/ice-smoke.channel"
```

### V10 mixed-budget calibration

At 32fe0a4 use the v9 mixed-budget mechanism against v10. Keep both
seats on 64 Sets draws from 488243200 for calibration alone. Using
four workers rotate 10, 11 and 12 batches left by block index across
eight blocks of eight pairs each. All [384 games](../probes/search/evidence/v10-calibration)
replayed. Pick the ratio closest to one without selecting on outcomes.

| Fixed batches | Native CPU s | Rival CPU s | Ratio |
| ---: | ---: | ---: | ---: |
| 10 | 87.969605 | 89.266464 | 0.98547 |
| 11 | 94.859748 | 91.777846 | 1.03358 |
| 12 | 99.096363 | 90.608059 | 1.09368 |

Freeze ten batches, with 5 ms time limits for the first and third
hypotheses and fixed work of 4000, 3000 and 3000 iterations in the
other three. Use the unchanged 4096-team prior. Alternate 32-pair
blocks between two fresh Sets windows at 491520000 and 494796800.
Run eight blocks per window with four workers. Require all 1024
games, both seats, distinct rosters and process CPU within 5% of v10
per window. Give half credit for draws. Report a paired Hoeffding
interval with factor 160 for up to four development attempts.
No failed game can be replaced. Keep this spending control separate
from qualification and from any learned comparison.

```sh
PORYGON_SEARCH=paced-visits:10 "$s" projection "v10:$PRIOR" 5 250 "$((first+32*i))" 32 "$out" 2>"$out.log"
porygon verify "$out"
target/release/examples/v4 v10-paced pack "$raw" "$new"
```

Use `a0` through `a7` and `b0` through `b7` for the trial directories.
Assemble the CPU rows (see [the allocation procedure](paired-search.md#allocation-calibration-and-live-screen))
in seed and seat order with one header at `$raw/cpu.tsv` before packing.

### Matched v10 development baseline

The [frozen run](../probes/search/evidence/v10-paced) at 32fe0a4
scored **482/1024 (47.07%)**. Both windows matched measured
process CPU. The adjusted paired interval of 40.03–54.11% includes
parity. This trial used fresh draws and a different budget from v9.

| First seed | Native / rival CPU s | Ratio | Points / 512 | Neither, one, both wins |
| --- | --- | ---: | ---: | --- |
| 491520000 | 331.838 / 341.053 | 0.973 | 226 | 63, 160, 33 |
| 494796800 | 333.971 / 345.645 | 0.966 | 256 | 46, 164, 46 |

All games replayed both individually and from the archive.
The [block ledger](../probes/search/evidence/v10-paced.tsv)
records 28722 decisions, 27247 searches, 616 fallbacks and
616340000 iterations. Two searches stopped before five samples.
The other 859 decisions were forced. The projection reported
unmodeled Light Clay, Leppa Berry and Scope Lens. The four-worker
run took 361.63 seconds on a busy M5 Max with 1373.86 combined CPU
seconds and peak child RSS of 89587712 bytes. The [Showdown check](qualification.md#archived-arena-decisions)
matched all 1024 games and 17 alternative switches. Replaying decisions
does not regenerate searches or remeasure CPU.

```sh
target/release/examples/v4 v10-paced verify probes/search/evidence/v10-paced
```

#### V10 selector replay

All 28560 recorded Foul Play decisions fit their constrained menus.
The adapter removed 81 raw extra options. The four menus with missing
choices omitted 12 switches. All four were possible-trapping requests.
The [independent switch check](qualification.md#alternative-switches)
accepted four alternatives at each of 491520048 P1 requests 14 and 15.
It refused all three at 491520032 P2 request 14 and the single one at
491520090 P1 request 39. The 16 empty reverse checks in 13 games and
the [Comfey inference](#move-order-and-same-name-volatiles) at
494796944 (challenger P1, Foul Play P2) reproduced on the recorded
channels.

```sh
target/release/examples/channel blocks probes/search/evidence/v10-paced > "$TMPDIR/v10.channel"
python3 tools/foul_play_audit.py --adapter v10 --menus "$PRIOR" < "$TMPDIR/v10.channel" > "$TMPDIR/v10.menus"
```

## Internal actions and v9

The [Showdown replay](qualification.md#archived-arena-decisions)
checks what both players saw. A second check compares the offline
Foul Play selector with its own request. Replay each of the bounded
v4 and v8-21k channels twice, first with its original adapter and
then with v9. At each decision enumerate usable moves with and
without offered Tera, visible reserve slots or the six preview
leads with the adapter's fixed reserve order. Include switches on
maybeTrapped. Check the separate first-fainted revival choice.
For all other requests, rebuild the hypothesized states, search one
minimum donor batch in each and inspect the root both before and
after the v4 Tera filter. This checks menus independent of the
time-based visit distribution.

| Original | Requests | Samples | Raw extra | Missing switches | Missing in v9 |
| --- | ---: | ---: | ---: | ---: | ---: |
| v4 | 55994 | 103090 | 210 | 121 | 20 |
| v8 | 13942 | 25743 | 58 | 24 | 5 |

The [ledger and exceptions](../probes/search/evidence/menus) count
a request once if any sample has an extra or missing option. All
268 extra actions were `move 1 terastallize`. The v4 filter removed
them all. Every archived selection was available in at least one
sample or handled by the three revival choices. The seed, seat,
request, phase, menu size and sample count matched across passes.
The two passes together used 2630.14 CPU seconds with peak process
RSS of 83968000 bytes on the busy M5 Max.

Every first omission outside maybeTrapped across 41 games followed
Outrage. At 245760014 P1 request 3, Dragonite's Outrage into Klefki
left a stale lock hiding five switches. V9 clears the player's
lockedmove and its duration only when the current request supplies
ordinary move PP. Forced locks and recharge omit PP. The change
restored switches at all 120 affected requests. All 25 remaining
omissions came from upstream treating maybeTrapped as trapped.
That conservative choice avoids attempting a switch that could be
refused. No opponent secrets enter this correction. The [alternative
switch comparison](qualification.md#alternative-switches) distinguishes
accepted from refused attempts. A fresh check of v9-paced covered
13879 requests and 25506 samples. All 53 extra Tera options were
filtered. Every selected action was available. All six omissions
involved possible trapping. This pass used 202.41 CPU seconds and
81199104 bytes peak RSS.

Use the pinned environment below and PYTHONHASHSEED=1. Each v4
block contains 512 games in emitted order. The receipt counts
trapped, maybeTrapped, single-move and Tera flags only on move
requests. For the v8 archive substitute v8 for v4 in the first pass.

```sh
target/release/examples/channel blocks probes/search/evidence/bounded > "$out/v4.channel"
target/release/examples/channel blocks probes/search/evidence/v8-21k > "$out/v8.channel"
for a in v4 v9; do
  python3 tools/foul_play_audit.py --adapter "$a" --menus "$PRIOR" < "$out/v4.channel" > "$out/v4-$a.jsonl" || exit 1
done
```

### V9 fixed-work calibration

Keep Visits21k unchanged. Four pairs from 409600000 exercised live
play and replay. The 258 v9 decisions included one raw extra Tera
option, removed by the selector. Retire those draws. Use 32 pairs
from 412876800, both seats, 5 ms per rival sample and a 250 ms cap,
for [calibration only](../probes/search/evidence/v9-calibration).
Each invocation uses PORYGON_SEARCH=visits-21k, opponent v9:$PRIOR
and the block procedure below. The first two runs used two concurrent
16-pair blocks. The last used four concurrent eight-pair blocks.

| Prefix | Games | Native / v9 CPU seconds | Ratio | Partial | Empty intersections |
| --- | ---: | --- | ---: | ---: | ---: |
| nine | 64 | 38.198 / 38.171 | 1.001 | 0 | 0 |
| recal | 64 | 76.172 / 59.460 | 1.281 | 10 | 5 |
| host | 64 | 76.609 / 61.647 | 1.243 | 21 | 0 |

All 200 games replayed. The nine blocks include one missing Throat
Chop volatile warning. Rebuilding hit_rolls changed the library
fingerprint after the initial calibration. The second archive uses
the rebuilt helper. Native CPU per search roughly doubled on the
busy host. There is no controlled attribution to the rebuild. Fixed
work did not reliably match process CPU. Keep all three runs out of
the competitive score.

### V9 mixed-budget calibration

The rival uses one or two time-limited samples plus Python work
that can vary with CPU throughput. To retain the five-hypothesis
Visits policy without reading any rival timing, run the first and
third searches with a 5 ms wall limit. Divide N fixed batches of
1000 iterations over searches two, four and five, earlier first.
Use the donor's batch boundary for both stopping policies. Normalize
visits by actual returned iterations within each hypothesis. Keep
the 60 ms sample-start cutoff and charge process CPU across the
whole decision including cleanup and fallback.

Reuse only the calibration seeds starting at 412876800. Four workers
ran eight pairs each. The initial implementation hardcoded nine
batches. The next two accepted N explicitly. All 192 games in
[paced.tar.gz](../probes/search/evidence/v9-calibration) replayed.

| N | Prefix | Native / v9 CPU seconds | Ratio | Empty intersections |
| ---: | --- | --- | ---: | ---: |
| 9 | paced | 48.145 / 53.845 | 0.894 | 1 |
| 11 | eleven | 57.076 / 54.883 | 1.040 | 2 |
| 10 | ten | 48.452 / 50.987 | 0.9503 | 0 |

Freeze the closest ratio, N=11, for the v9-paced spending control
with manifest `d0ba656464c1fdef1f99c7447db92945d584f38d0c4b51a076af513da9bcdd1c`.
Use Sets and both seats. Alternate 16-pair blocks from 416153600 and
419430400 with four concurrent workers. Run all eight blocks per
window. Require 512 complete replays, distinct registered species
rosters in the verifier and aggregate native / v9 decision CPU in
[0.95, 1.05] **in each window**. Report the pooled paired Hoeffding
interval with factor 160 for up to four development attempts. This
is a baseline only. No score from calibration enters the estimate.

```sh
PORYGON_SEARCH=paced-visits:11 "$s" projection "v9:$PRIOR" 5 250 "$((first+16*i))" 16 "$out" 2>"$out.log"
porygon verify "$out"
target/release/examples/v4 v9-paced pack "$raw" "$new"
```

### Matched v9 development baseline

The [first frozen run](../probes/search/evidence/v9-paced) at
6551dac scored **234/512 (45.70%)**. Both windows met the spending
tolerance. The paired interval adjusted for up to four development
attempts is 35.75–55.66%. The interval includes parity. The adapter,
budget schedule and teams changed since v8.

| First seed | Native / v9 CPU seconds | Ratio | Points / 256 | Neither, one, both wins |
| --- | --- | ---: | ---: | --- |
| 416153600 | 192.670 / 192.108 | 1.003 | 121 | 24, 87, 17 |
| 419430400 | 177.490 / 182.421 | 0.973 | 113 | 36, 71, 21 |

All 512 games replayed during collection and from the archive.
The 13070 searches included one partial decision. The challenger
used 292471000 iterations and fell back on 472 requests. Peak
block RSS was 85835776 bytes. The rival logged no protocol warnings.
It had ten empty intersections across nine games, including four
Dark Pulse checks, all retained and reproduced on the recorded
channels. The native projection reported unmodeled Light Clay,
Leppa Berry and Scope Lens. Read the per-game CPU and iteration
ledgers as measurements from the run. Replaying decisions verifies
outcomes and does not remeasure time or execute the searches.

```sh
target/release/examples/v4 v9-paced verify probes/search/evidence/v9-paced
target/release/examples/channel blocks probes/search/evidence/v9-paced > "$out/channel"
python3 tools/foul_play_audit.py --adapter v9 "$PRIOR" < "$out/channel" > "$out/v9.jsonl"
```

## V8 live inference

V8 retains v7 and uses a preceding public hit to seed the damage
history for Avalanche. It also halves own speed during Slow Start.
The Rust helper runs inside the Foul Play process. Its CPU is charged
to that process. The adapter identity includes the loaded library's
bytes. A rebuild on another platform may have a different identity.
Only pinned poke-engine state strings may cross this C interface.
An invalid trigger or failed calculation stops the game.

Replay v5 and v7-3750 through both adapters in the pinned CPython
3.12 environment. Both completed all 1024 games. Empty intersections
fell from 13 to 11 and from 21 to 18 respectively. All five removed
rows concerned Avalanche. Every other JSON record was identical after
compact serialization. The Muk-Alola warning disappeared. This test
replays fixed choices. It does not demonstrate independent strength,
qualify other reverse checks or cover all combinations of speed effects.

```sh
cargo build --release --locked --offline --manifest-path probes/search/Cargo.toml --target-dir target/search --example hit_rolls --example avalanche --bin porygon-search
cargo build --release --locked --offline -p porygon --bins --example channel
python3 -m unittest discover -s tools -p 'test_foul_play*.py'
for v in v5 v7-3750; do
  target/release/examples/channel blocks "probes/search/evidence/$v" > "$out/$v.channel" || exit 1
  for a in v7 v8; do
    python3 tools/foul_play_audit.py --adapter "$a" "$PRIOR" < "$out/$v.channel" > "$out/$v.$a.jsonl" || exit 1
  done
  jaq -c 'select(.move!="avalanche")' "$out/$v.v7.jsonl" > "$out/$v.other"
  jaq -c . "$out/$v.v8.jsonl" > "$out/$v.after"
  cmp "$out/$v.other" "$out/$v.after" || exit 1
done
```

### V8 calibration

Two eight-game smoke runs used seeds 386662400 and 389939200.
Both replayed and produced no empty intersections. Retire both.
The second used the final Python callback and spent 7.234 / 6.583
native / v8 CPU seconds. Then reuse 32 pairs from 393216000 in two
concurrent 16-pair blocks, keeping the v7 settings for all other
budgets. Discard these calibration games from scoring.

| Arm | Iterations per full decision | Native / v8 CPU s | Ratio |
| --- | ---: | ---: | ---: |
| visits-22k | 22000 | 43.126 / 39.555 | 1.090 |
| visits:4000 | 20000 | 34.483 / 36.582 | 0.943 |
| visits-21k | 21000 | 34.358 / 36.120 | 0.951 |

The [archive](../probes/search/evidence/v8-calibration) contains the
second smoke test and all 192 calibration games. All 200 replayed.
The cal, low and mid prefixes denote the three rows respectively.
The low setting lacks returned iteration measurements. Use the
v7 block procedure below with opponent v8:$PRIOR. The third row
uses 4000, 4000, 5000, 4000 and 4000 iterations. Wall cutoffs,
stochastic play and host load can all affect the measured ratio.

Freeze Visits21k at the mid manifest for two fresh windows starting
396492800 and 399769600. Use eight 16-pair blocks per window, four
workers, both seats, Sets, 5 ms per rival sample and 250 ms ceilings.
Keep every outcome. Reject if either ratio leaves 0.95–1.05 or a
replay fails. Use a paired Hoeffding interval with factor 160 across
up to four development attempts. This establishes a spending control
only. Reserve fresh seeds for any claim of improvement.

### Matched v8 development baseline

At dde630d, the [first attempt](../probes/search/evidence/v8-21k)
passed both spending checks. All 512 games replayed.

| First seed | Native / v8 CPU s | Points / 256 | Neither, one, both wins |
| --- | --- | ---: | --- |
| 396492800 | 155.115 / 156.207 | 121 | 30, 75, 23 |
| 399769600 | 153.565 / 152.990 | 115 | 33, 75, 20 |

The score was 236/512 (46.09%). The paired interval across 256 seeds
was 36.14–56.05%, adjusted for four development attempts as above.
Parity remains open. There were 13321 full searches, seven partial
searches, 322 fallbacks and 279852000 iterations. Peak block RSS was
87916544 bytes. All 19 empty intersections in 11 games on nine seeds
remained in the results. Fixed-channel replay reproduced their count,
including six Thunderbolt, three Iron Head and two Dark Pulse checks.
No protocol warning was logged.

Use the mid schedule and commands from the v7 block procedure, with
PORYGON_SEARCH=visits-21k and v8:$PRIOR. Build the probe and adapter
from dde630d and the verifier from the checkout containing this
receipt. A different library fingerprint requires a new manifest.
The second command checks the frozen archive independently of packing.

```sh
target/release/examples/v4 v8-21k pack "$raw" "$new"
target/release/examples/v4 v8-21k verify probes/search/evidence/v8-21k
target/release/examples/channel blocks probes/search/evidence/v8-21k > "$out/channel"
python3 tools/foul_play_audit.py --adapter v8 "$PRIOR" < "$out/channel" > "$out/v8.jsonl"
```

## Missing sets in the reverse checks

Changing the 4096-team prior to its 16384-team extension removed ten
of 29 contradictions in the complete v8 and v9 channels. The remaining
19 had the same keys and no new keys appeared. The [case table](../probes/search/evidence/oracle/support.tsv)
reports the size of the protected trait pool when a check rejected all
entries. A dash means the larger pool no longer had an empty intersection.
Nine cleared checks involved Persian-Alola and one involved Samurott.

At 396492811 P2 request 15, Persian-Alola used Dark Pulse after
Nasty Plot. Bellibolt fell from 422 to 97 HP. The rejected maxima
were 169 and 187. All 14 prior Persian-Alola entries had Heavy-Duty
Boots and no Special Attack EVs. Life Orb recoil appeared after the
damage. The extended prior has 72 entries, including ten Timid
Life Orb sets with 252 Special Attack EVs. The same game contributed
five of the nine Persian-Alola checks.

At 416153607 P2 request 26 Samurott's Hydro Pump took 105 HP.
The nine remaining Assault Vest entries all had a Mild nature and
252 Special Attack EVs, with a modeled minimum of 130.05 before
tolerance. The extended prior also contains 16 Lonely Assault Vest
sets invested in Attack. Offline comparison with the verified starting
teams confirmed the missing offensive spreads in both examples.
The observer sees only the external player's channel. Registrations
were inspected separately after replay.

Generate the extension in a fresh directory. Use the channel command
above with v8-21k and v9-paced, respectively. Compare each audit to
the original 4096-team run on exactly the same input.

```sh
mkdir "$TMPDIR/expanded"
for start in 72000 80192; do
  porygon gen-teams "$start" 8192 "$TMPDIR/expanded" || exit 1
done
for a in v8 v9; do
  python3 tools/foul_play_audit.py --adapter "$a" "$TMPDIR/expanded" < "$TMPDIR/$a.channel" > "$TMPDIR/$a.expanded.jsonl" || exit 1
done
```

| Channel | Games | Original | Expanded | Expanded process CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| V8 | 512 | 19 | 14 | 723.22 | 161579008 |
| V9 | 512 | 10 | 5 | 719.97 | 160448512 |

These are offline measurements on a busy M5 Max. Enlarging the prior
also changes earlier filtering and the frequencies available for
sampling. A nonempty intersection does not establish correct rolls or
stronger play. Keep the original prior for all frozen opponents.

## Isolated reverse damage controls

**Three independent changes cleared ten more empty intersections on
v8.** Each used the original 4096-team prior on all 512 v8 and 512 v9
channels. Every remaining warning matched a baseline warning including
rejected rows and events. None of the three altered the ten v9 warnings.
Their effects on v8 are disjoint from the [larger prior](#missing-sets-in-the-reverse-checks).
This compares separate runs. Combining corrections may change what
survives earlier in a game.

| Control | V8 empty of 19 | V9 empty of 10 | CPU s v8 / v9 | Peak RSS bytes v8 / v9 |
| --- | ---: | ---: | ---: | ---: |
| Unaware | 15 | 10 | 217.70 / 216.42 | 76103680 / 75792384 |
| Tablets of Ruin | 16 | 10 | 181.38 / 179.58 | 76218368 / 77545472 |
| Comatose | 16 | 10 | 133.18 / 132.61 | 77299712 / 77955072 |

These are offline process costs on a busy M5 Max. The frozen adapters
and the search implementation remain unchanged. The [per-request
record](../probes/search/evidence/oracle/rolls.tsv) gives the original
maximum rolls for the observed damage class. Each boolean says whether
the same empty-intersection warning remains under that control.

* On critical hits against Unaware the pinned donor computes the
  boosted critical attacking stat before suppressing the ordinary
  boost in `src/genx/damage_calc.rs`. The control zeros only the
  positive attacking stage in a copy of the projected candidate,
  excluding Mold Breaker, Turboblaze and Teravolt. The critical maxima
  fell from 337 to 226 for Shadow Ball, 128 to 65 for Scale Shot,
  445 to 180 for Earthquake and 612 to 308 for Brave Bird. The
  ordinary maxima were unchanged.
* At 399769659 P2, Wo-Chien faced a +2 Mold Breaker Excadrill.
  The donor includes Tablets of Ruin among ignorable abilities in
  `src/genx/abilities.rs`. Pinned Showdown's `data/abilities.ts`
  applies the 0.75 Attack modifier without the breakable flag.
  Removing Mold Breaker only for that Iron Head calculation reduced
  the maximum from 280 to 210, admitting the three observed hits.
* At 399769620 P1 the opponent switched Komala into Toxic Spikes
  and immediately announced Comatose. The upstream hazard check
  inferred Heavy-Duty Boots before processing the announcement.
  All Assault Vest candidates were consequently tested as Boots.
  Ignore only Toxic Spikes in this immediate public sequence and
  retain checks for other hazards. Thunderbolt's maximum fell from
  163 to 109 with Magnet and from 136 to 91 after losing it.

In the pinned bridge environment use the same channels as for the
expanded prior and run these commands separately for `a=v8` and
`a=v9`. Roll inputs are diagnostic projections of the current
candidate, including the two active stat lines, stages, moves,
abilities, items and maxima. Repeated identical inputs collapse.

```sh
python3 tools/foul_play_audit.py --adapter "$a" --roll-inputs "$PRIOR" < "$TMPDIR/$a.channel" > "$TMPDIR/$a.inputs.jsonl"
for control in unaware tablets comatose; do
  python3 tools/foul_play_audit.py --adapter "$a" --control "$control" "$PRIOR" < "$TMPDIR/$a.channel" > "$TMPDIR/$a.$control.jsonl" || exit 1
done
```

### Reduced damage cases

Of the nine intersections unaffected by the four separate probes,
six have a reduced native test that reproduces an original maximum
and brings a hit within the upstream tolerance. This is a sufficiency
test on one candidate. It cannot establish the right live projection
or exact game mechanics. Pinned Showdown and Pikapro already agree
on the [recorded battles](qualification.md#archived-arena-decisions).
Registered sets served only to diagnose the replay offline.

| Seed and seat | Request | Move | Estimated HP lost | Donor → controlled maximum | Isolated change |
| --- | ---: | --- | ---: | ---: | --- |
| 399769672 P2 | 14 | Acrobatics | 234.02 | 292 → 268 | Double 55 for no item before the Tera floor |
| 399769707 P1 | 3 | Close Combat | 224.02 | 0 → 226 | Scrappy against mono Ghost in place of the early Tera return |
| 416153656 P2 | 6 | Outrage | 279.72 | 192 → 288 | Apply Sniper to the critical maximum |
| 419430486 P1 | 15 | Knock Off | 113.40 | 268 → 134 | Restore the publicly announced Tera Normal on Zoroark-Hisui |
| 419430498 P2 | 24 | Grassy Glide | 225.98 | 288 → 265 | Suppress the early Tera floor on a terrain-boosted priority move |
| 419430520 P1 | 5 | Ice Beam | 48.99 | 84 → 56 | Battle Bond in place of Protean at the same Special Attack |

Showdown runs the BasePower event before its Tera check in
`sim/battle-actions.ts`. The donor applies the floor at the start
of `before_move`. For Ice Beam all five projected inputs had Protean,
while the registered form was Greninja-Bond. At 419430486 the earlier
Azelf disguise had already shown Tera Normal and the switch back in
also displayed it. The projected Zoroark-Hisui had no Tera type active.

The other three cases are [Beat Up](#first-hit-attribution-and-event-order),
the Farigiraf disguise below and a later reveal. At 396492811 P1
request 3 the apparent Exeggutor knocked out full-health Wigglytuff
with Sludge Bomb. The next turn exposed Zoroark's Illusion.
Offline inspection of its registration showed Choice Specs. At
request 3 the identity was still hidden. No decision can use that later reveal.

```sh
python3 -m unittest discover -s tools -p 'test_foul_play*.py'
cargo test --release --locked --offline --manifest-path probes/search/Cargo.toml --target-dir target/search --test roll_controls -- --include-ignored --nocapture
```

## Reverse inference through Illusion

On verified v3, v4, v5, v8, v9 and v10 channels, twelve damage events were
checked against another species before a same-turn Illusion reveal.
The [two-pool trace](../probes/search/evidence/oracle/disguises.tsv)
records each event twice. On four v4 events, one v9 event and two v10
events the filter removed all 312 affected full-set entries. It rejected
the same 312 trait rows but the backup pool retained them under its
empty-intersection guard. On five events neither pool lost a row.
These are per-check counts and can include repeated spreads.

At 419430433 P2 request 18 Greninja knocked out the apparent Farigiraf
with Dark Pulse. The player channel then revealed Zoroark. The v9
adapter calls the damage filter before processing the replacement.
All 80 Farigiraf entries were removed from the team pool. Distinguish
419430486 P1 request 15, where the check already targeted Zoroark-Hisui.
On v10, Slither Wing hit the apparent Basculin at 494796903 P1
request 5. Sinistcha hit the apparent Articuno at 494796964 P1
request 10. Each was Zoroark-Hisui. Those checks emptied 36 and 31
entries respectively. This trace measures premature pruning. Whether
a later choice or outcome changed remains open.

For each [archived channel](qualification.md#archived-arena-decisions),
including both [v3 arms](qualification.md#v3-reference-games), run
`python3 tools/foul_play_audit.py --adapter "$a" --illusions "$PRIOR"`
with that channel on standard input. Use its original adapter and
the 4096-team prior. Only 118 games contained a replacement in delivered
events, so the audit replayed those games from preview. Without a
replacement there can be no trace row. The observer checks the normalized
events remaining when the move is processed, stopping at a change of
opposing active, faint, upkeep or new turn. It requires a matching
replacement immediately followed by the Illusion end in the raw
channel. Normalization consumes the end marker. The observer preserves
the original filter and measures both actual pool sizes after the call.
It misses earlier requests, earlier turns and undisclosed disguises.
The frozen live adapters are unchanged.

### Same-update guard

Run the trace again with `--control illusion`. Skip the damage check on
both pools only when the replacement names a different species from
the active at that check. Require a unique raw replacement line and
the guards above. The information arrives in the same delivered
update. Never read the next request. This conservatively discards
one unreliable observation. It cannot recover the hidden spread.

On all 118 games with replacements (17 v3, 48 v4, 10 v5, 8 v8, 15 v9
and 20 v10), the [same 24 pool rows](../probes/search/evidence/oracle/disguises.tsv)
matched through the count column. Every rejected count dropped to or
stayed at zero and every retained count equaled the original size.
The team pools kept 623 entries including 312 previously pruned.

Replace `--illusions` with `--roll-inputs` and compare with and without
the guard on those full games. The warnings fell from 17 to ten.
Only the four v4, one v9 and two v10 rows above disappeared. The ten
retained records including roll inputs were identical. In particular
419430486 P1 request 15 still warns. The three passes together used
84.71 process CPU s with a maximum peak RSS of 75530240 bytes. To
reproduce on the complete channels, leave all games in the input.
The guard is inert without a replacement. The extra games change
the total warnings and costs.

## Known Avalanche discrepancy

Both v7 contradictions at 298188926 follow direct hits on Avalugg.
The 0.0.48 Python damage interface creates a state with empty damage
history. In `src/genx/generate_instructions.rs`, `calculate_both_damage_rolls`
computes the two moves on independent clones. The Avalanche power check
in `choice_effects.rs` requires prior damage. In the synthetic Mew
control, `calculate_damage` reports maxima 28 ordinary and 42 critical
after Splash, Thunderbolt and Horn Leech alike. The most probable
full-turn branch deals 25 after Splash and 49 after either attack.
Run `python3 tools/test_foul_play_audit.py` in the pinned environment.
The test characterizes the upstream discrepancy. Update it when
qualifying a corrected dependency. A selected attack alone cannot
establish a hit. Misses, immunity and substitutes need separate controls.

### Public hit audit

An optional v7 audit uses the same pinned Rust donor to calculate
Avalanche rolls after an observed hit. The detector requires a direct
damage event on the Avalanche user from the immediately preceding
move by its target and consistent move order. It excludes attributed
residual damage and resets across switches and turn boundaries. The
probe supplies a positive damage marker on the preceding attacker
because Avalanche checks only positivity. It never estimates damage
by multiplying the final roll. In the Mew controls the maxima become
54 and 81 in both orientations. Miss, immunity, Substitute-only and
residual damage controls did not trigger the correction.

At seed 298188926 the P2 Thunderbolt and P1 Horn Leech cases both
retained candidates. Across the 512 archived v5 games, the other
11 contradictions matched v7 byte for byte. This checks only empty
intersections. It does not verify every candidate, recover the true
set or change live search. The diagnostic spawns a process per
candidate and is unsuitable for live CPU qualification.

Build from the repository root in the pinned environment below.
Use the v5 channel from the v6 instructions. Run both variants on
each consecutive 64-game partition and concatenate in input order.
The Rust example reads trusted donor state from the audit only.

```sh
cargo build --offline --locked --release --manifest-path probes/search/Cargo.toml --target-dir target/search --example avalanche
python3 tools/test_foul_play_audit.py
python3 tools/foul_play_audit.py --adapter v7 --avalanche target/search/release/examples/avalanche "$PRIOR" <"$RAW/channel" >"$RAW/hit.jsonl"
jaq -c 'select(.move != "avalanche")' "$RAW/v7.jsonl" >"$RAW/nonice"
jaq -c . "$RAW/hit.jsonl" | cmp - "$RAW/nonice"
```

Remaining cases by seed, seat and request follow. These are replay
coordinates, with no causal attribution yet.

| Move | Seed | Seat | Request |
| --- | ---: | --- | ---: |
| Beat Up | 294912011 | P1 | 47 |
| Stored Power | 294912015 | P1 | 8 |
| Ice Beam | 294912050 | P2 | 24 |
| Acrobatics | 294912053 | P1 | 9 |
| Heavy Slam | 294912065 | P2 | 3 |
| Gunk Shot | 294912083 | P2 | 13 |
| Outrage | 294912124 | P1 | 17 |
| Dark Pulse | 298188817 | P1 | 9 |
| Stored Power | 298188880 | P1 | 5 |
| Earthquake | 298188893 | P1 | 8 |
| Icicle Spear | 298188920 | P1 | 10 |

## V7 critical Body Press

The pinned poke-engine 0.0.48 critical Body Press path in
`src/genx/damage_calc.rs` reads the attacker's unboosted Defense.
For that reverse calculation only, `v7:DIR` folds positive stages
into a copy of each candidate's Defense after its spread is applied.
Preserve the donor's Unaware and Mold Breaker check. The live battle,
ordinary rolls outside this check and forward search are unchanged.
This is a narrow inference correction. Other abilities and interactions
remain unqualified.

On the archived v5 channel all three critical Body Press contradictions
disappeared (294912037 P2, 294912086 P1 and 298188906 P1).
The other 13 records matched v6 including rejected candidate sets.
This establishes consistency with at least one hypothesis in those
three cases. It does not establish that the true set survived.
Eight live projection games starting at 321126400 replayed under v7.
Keep v5 as the CPU reference until a new benchmark is qualified.

Using the channel below, compare with the same partitioning for both
versions. The audit used eight workers of 64 complete games each.

```sh
python3 tools/foul_play_audit.py --adapter v7 "$PRIOR" <"$RAW/channel" >"$RAW/v7.jsonl"
jaq -c 'select(.move != "bodypress")' "$RAW/v6.jsonl" >"$RAW/rest"
jaq -c . "$RAW/v7.jsonl" | cmp - "$RAW/rest"
PORYGON_SEARCH=visits target/search/release/porygon-search projection "v7:$PRIOR" 5 250 321126400 4 "$RAW/seven"
porygon verify "$RAW/seven"
```

## V6 protocol replay

The `v6:DIR` peer keeps v5 and restores an already active Magnet Rise or
Substitute when the pinned move handler clears it on another attempt.
The handler still records the move and spends PP. Explicit end events
clear the effect. The offline audit uses the request ID `recharge`
for the selected move, since a forced slot can be recorded even if the
user faints before acting. Treat this as a reconstruction of observed
actions. A tape does not record the internal search token.

Replaying all 512 v5 games through both protocol implementations
reproduced four Magnet Rise and two Substitute warnings on v5. All
six were absent on v6. The same 16 damage contradictions remained
byte-identical across both runs. Three involve critical Body Press
and two involve Avalanche. Eight live v6 smoke games from 301465600
completed and replayed. This evidence covers those cases only.

Use the pinned environment below. The following audit is offline.
Keep the channel and diagnostic output local to protect private team data.

```sh
v4 v5 verify probes/search/evidence/v5
channel blocks probes/search/evidence/v5 >"$RAW/channel"
for adapter in v5 v6; do
    python3 tools/foul_play_audit.py --adapter "$adapter" "$PRIOR" <"$RAW/channel" >"$RAW/$adapter.jsonl"
done
cmp "$RAW/v5.jsonl" "$RAW/v6.jsonl"
```

## V5 development baseline

The optional `v5:DIR` peer retains the pinned v4 selector, request
restrictions and inference code. It annotates an adjacent same-actor
`[still]` move following Dancer activation with its ability source.
This preserves the executed move and keeps a copied move out of
the registered moveset. The [Gardevoir fixture](projection.md) fails
under the old normalization. Existing adapters stay available.
The arena source digest changes for all new runs. Never merge different
manifest identities or use a v5 rematch to replace v4 history.

Freeze a descriptive baseline for visits on two new Sets windows at
294912000 and 298188800, each eight blocks of 16 pairs. One thread,
5 ms per Foul Play sample and 250 ms ceiling. Run all 512 games,
verify both seats and every replay, discard no draws and report
per-window process CPU ratios. Treat a native/rival decision CPU ratio
outside 0.95–1.05 in either window as unmatched. Compute a pooled
two-sided 95% Hoeffding interval across 256 seed pairs. This is a
development measurement. V5 still needs independent qualification.

At 978f7c3 the control scored **231/512 (45.12%)**, paired interval
36.63–53.61%. The windows scored 111/256 and 120/256. Native vs
Foul Play process CPU seconds were 162.415 vs 166.775 and 163.501
vs 167.248. Both passed the spending check. Agent calls and external
protocol processing have different boundaries. This busy-host run
does not establish equal deadlines, strength parity or an effect of
the adapter change. All 512 games replayed and their external channels
regenerated. The 32 inference warning lines and six protocol warnings
remain part of the result. Look at Klefki using Magnet Rise repeatedly
(294912019, challenger P2) and Tropius trying Substitute behind an
existing substitute (298188925, challenger P2). The pinned parser
removes an existing same-name volatile when processing a move.

Recheck the [archive](../probes/search/evidence/v5) using the historical
projection verifier. Its v5 mode checks the CPU tolerance and replays
both windows. It does not certify a score threshold. Timing rows come
from the local logs and cannot be reconstructed from tapes.

```sh
cargo build --release --offline --locked -p porygon --example v4
target/release/examples/v4 v5 verify probes/search/evidence/v5
```

For new play use the [projection recipe](projection.md) at 978f7c3
with the two starts above, 16 pairs per worker, stride 16, visits
and `v5:$PRIOR`. Assemble the ledger before packing.

```sh
awk 'BEGIN{OFS="\t";print "seed","seat","winner","native_ns","rival_us"}
/^projection_cpu_ns /{total+=$2}
/turns native_wall_us=/{
  split($7,c,"=")
  print $1,$2,tolower($3),sprintf("%.0f",total),c[2]
  total=0
}' "$RAW"/[ab]?.log >"$RAW/cpu.tsv"
target/release/examples/v4 v5 pack "$RAW" "$RAW/blocks"
```

At 811da16 the frozen population consists of random-v0, heuristic-v2, the 892239c
calibrated model, search-duel-v1 (4,2) and the separate GPL-3.0
[Foul Play checkout](https://github.com/pmariglia/foul-play/tree/8f541f80f91f960603673796559f796b10ccf0fb).
Use the [isolated CPython environment and calibrated model recipe](intelligence-loop.md).
Keep Foul Play outside this repository. The bridge uses upstream standard
mode, protocol updates, set sampling, state conversion, poke-engine 0.0.48
MCTS and final policy selection. It calls the single worker inline.
Generated sets and their empirical move frequencies replace live datasets.
This measures this offline configuration only.

From the primary checkout with FOUL set to the clean pinned checkout,
run the following. The profile example verifies the roster splits.
Use a fresh directory per policy and schedule. Replace heuristic with
random, search or knowledge:calibrated for the other challengers.

```sh
export PATH="$PWD/.work/tmp/fp-env/bin:$PWD/target/release:$PATH"
export PYTHONPATH="$FOUL" PYTHONHASHSEED=1
cargo build --release --locked -p porygon --bins --examples
porygon gen-teams 72000 4096 prior
target/release/examples/profile
target/release/examples/arena heuristic prior 5 250 16000000 24 bounded
target/release/examples/arena heuristic prior 20 0 17000000 8 open
porygon verify bounded
porygon verify open
target/release/examples/compare bounded/pairs.tsv
```

The first number after prior is milliseconds per Foul Play MCTS sample
(one or two samples). The second caps each decision in milliseconds,
with zero disabling the comparison cap. Native single-thread elapsed time
upper-bounds its CPU consumption. Python measures process CPU including
the inline search. Timers exclude transport and startup. The common ceiling
allows unequal spending. A 15-second worker alarm guards stalled decisions.
Python sampling resets to seed 1 at preview. Wall-clock MCTS can choose
differently across runs. Replay the captured tapes for exact outcomes.

Pikapro sends the player's log and private request with an increasing
request ID. It validates choices and replays the full canonical tape before
writing experimental shards. A protocol error, refused choice, timeout or
replay failure invalidates the run. Only a complete schedule gets pairs.tsv.
A second receipt argument to compare computes a paired difference with
the same opponent and seed schedule. Never pool the two budgets.

| Challenger | 5 ms sample, 250 ms ceiling | 20 ms sample, uncapped |
|---|---:|---:|
| Random | 0/48 | 1/16 |
| Heuristic | 7/48 | 3/16 |
| Calibrated | 6/48 | 2/16 |
| Duel | 6/48 | 1/16 |

All 256 games replayed. The paired 95% Hoeffding radii are 27.72 and
48.02 percentage points respectively before clipping. Calibrated minus
heuristic scored −2.08 points [−57.53, +53.36] and −6.25 [−100, +89.78].
These small samples establish no transfer. Foul Play warned about reverse
damage inference, Illusion and Future Sight tracking. On seed 16000021
with duel in P1 it defaulted a Moltres party lookup to the active Pokémon.
The recorded result includes that decision. Adjudication and tape replay
do not validate the opponent's inferred state.

## Belief-conditioned battle search

The native arena also accepts guided, mixed and uct as challengers and
heuristic or search in place of the prior directory for a native opponent.
Native modes ignore the sample timer. They use fixed simulation budgets.

Each challenger starts from its own registered team. It draws plausible
opposing sets by frequency from the independent prior (72000–76095),
filters by public revelations and validates the complete team. Each
particle starts a fresh Pikapro battle. At every request, including a
wait, the filter proposes opposing actions from the player channel and
re-simulates with independent chance draws. A particle must reproduce
every channel line and the own request overlay. It can try 48 times per
transition. Keep up to three survivors and try up to four new teams per
decision by replaying the observed history. This is approximate rejection
sampling. It does not recover a calibrated posterior over unseen actions,
Illusion, team order or damage rolls. A conflicting sample never supplies
a branch. Preview uses the heuristic. No particles, a single choice or
incompatible action sets trigger a counted heuristic fallback.

Pikapro resolves all actions including switches, status, setup, recovery,
hazards and Tera. The horizon is six joint requests, including interruptions.
Terminal values are signed wins. Nonterminal values estimate team resources
from public HP, survival, status, hazards and unused Tera. Each particle
receives one simulation per root matrix cell in total.

- Guided evaluates every action against the heuristic reply with common
  chance seeds, then uses heuristic continuations for both sides.
- Mixed evaluates all joint actions and runs 128 regret-matching updates
  per matrix. It samples from the mean strategy across particles.
- UCT uses separate bandits for both seats at each joint-action history,
  expanding a new edge with a policy rollout. It pools root visit shares.

These are determinizations. Future choices can differ across samples
that a real player cannot yet distinguish. No equilibrium claim follows.

### Frozen solver comparison

Run `target/release/examples/arena METHOD heuristic 1 250 19000000 256 OUT`
and `target/release/examples/arena METHOD prior 5 250 20000000 24 OUT`.
The latter also needs a heuristic control. Every method uses fresh output
directories and the same teams within each schedule. The roster checks
include both ranges. All 1,728 games replayed.

| Method | vs heuristic | Paired 95% | Searched / post-preview | Simulations | vs Foul Play |
|---|---:|---:|---:|---:|---:|
| Guided | 397/512 | .691–.860 | 5162/11021 | 1276896 | 9/48 |
| UCT | 324/512 | .548–.718 | 4636/10929 | 993185 | 9/48 |
| Mixed | 237/512 | .378–.548 | 5407/12269 | 1189100 | 5/48 |

Coverage and simulation counts refer to the heuristic opponent. Native
process CPU including adjudication, shard publication and replay was
30.58, 27.79 and 31.13 seconds respectively on the busy M5 Max. Guided
beat the heuristic head-to-head. Its paired advantage over UCT against
the heuristic was +14.26 points [−2.72, +31.23]. The heuristic scored
3/48 against Foul Play. Guided gained 12.50 points [−42.94, +67.94]
on that schedule. This comparison selected guided for fresh validation.

### Transfer and adapter limits

At 9a11151 repeat with guided and heuristic as challengers and
`search 1 250 22000000 256`. Against duel, guided scored 413/512 and
heuristic 287/512, a paired difference of +24.61 points [+7.63, +41.59].
Duel shares the heuristic continuation policy on unsupported positions.

The Foul Play schedule of four contiguous 128-pair ranges from 21000000
at 5 ms with a 250 ms ceiling is invalid. On seed 21000439 with heuristic
in P1 the opponent chose a live switch target during Revival Blessing.
Pikapro rejected it. No pooled estimate is valid.

The separately identified revive-first adapter handles this unsupported
choice by selecting the first fainted Pokémon in the player's request
when the active slot is reviving and a switch is forced. Each such action
is logged. This rule belongs to the adapter, outside upstream MCTS.
Ordinary switches still use Foul Play. Missing targets abort the run.
Run `python3 tools/test_foul_play_match.py` in the isolated environment.

### Frozen independent validation

At c5cb8e6 run guided and heuristic with the revive-first adapter on four
128-pair blocks each, starting at 29000000, 29000128, 29000256 and
29000384. Use the same prior, 5 ms per sample and 250 ms ceiling.
Validate each directory with porygon verify. Check identical receipt
headers within each challenger, then concatenate rows in increasing
seed order with just one header. Check 512 pairs per challenger and
run compare with guided first. All 2,048 games replayed, zero draws.
The prior, training, development and validation rosters were disjoint.

| Challenger | Wins per 256-game block | Overall | Paired 95% | Decision wall s | FP CPU s |
|---|---|---:|---:|---:|---:|
| Guided | 59, 58, 59, 54 | 230/1024 | .1646–.2846 | 71.571 | 694.779 |
| Heuristic | 35, 32, 32, 40 | 139/1024 | .0757–.1958 | .066 | 648.338 |

The paired gain was +8.89 points [−3.12, +20.89]. This is inconclusive.
Guided ran 2,479,346 simulations over 11,715 of 26,426 post-preview
decisions. Its remaining 14,711 decisions used fallback, including
single-choice requests. The adapter supplied three revival choices, one
against guided and two against heuristic. Foul Play also warned about
reverse inference, a Moltres party lookup and 126 conversions truncating
a fifth move named Throat Chop. Conversions can repeat within a request.
These are results against the pinned adapter with its tracking limitations.
Foul Play remains substantially ahead. CPU consumption differs sharply
under the shared limit.

## Sparse position model

The arena can replace the nonterminal score in guided rollouts. It fits
terminal win probability once per post-preview request, from the public
tracker alone. Signed features describe active and bench HP, types and
status, boosts, Tera availability and side conditions. Sixteen clipped
hidden units with no bias make the logit antisymmetric under seat reversal.
This tests sparse accumulation in the style of NNUE. It recomputes the
sum at each leaf. It has no incremental cache. Choices are evaluated by
their simulated continuations. The network has no direct action input.

Use the model and solver directories from the earlier experiments.
The league adds all 1,536 solver vs heuristic games in the order shown.
Training streams a single ordered pass, with learning rate .002. Each
model binds the runtime, feature code, weights and ordered input records.
All training records must pass terminal replay. Model size is 6,304 bytes.

```sh
porygon batch 23000000 3000 2 random train
porygon batch 24000000 3000 2 heuristic train
porygon batch 25000000 3000 2 knowledge:calibrated train
porygon batch 26000000 3000 2 search train
target/release/examples/arena fit base train
target/release/examples/arena fit league train native-guided native-mixed native-uct
target/release/examples/arena value:base heuristic 1 250 27000000 256 heuristic-base
target/release/examples/arena value:base search 1 250 28000000 256 search-base
```

Repeat each comparison with guided and value:league. Use compare with the
model receipt first and the guided receipt second. Each matchup used 256
pairs, separate from training and prior schedules.

| Leaf | Training positions | vs heuristic | Difference, paired 95% | vs duel | Difference, paired 95% |
|---|---:|---:|---:|---:|---:|
| Hand-scored | 0 | 398/512 | reference | 405/512 | reference |
| Base | 418886 | 400/512 | +.004 [−.166,+.174] | 394/512 | −.021 [−.191,+.148] |
| League | 460016 | 388/512 | −.020 [−.189,+.150] | 400/512 | −.010 [−.180,+.160] |

Neither checkpoint earned promotion. The comparison changes only the
leaf estimator. The added experience also changes training order and
the number of updates. These results cannot isolate population diversity.

## First-hit attribution and event order

The v5 archive cases at 294912011 P1 and 298188920 P1 both compare
only the first hit. Reproduce the following controls with
`python3 tools/test_foul_play_audit.py` in the pinned environment.

* Beat Up took Sableye from 118 to 96 and then 74 HP. Fezandipiti
  had used Dark Tera the previous turn. The donor's Gen 9 choice has
  zero base power and no multihit classification. With synthetic Mew
  it returns [0, 0] before Tera and the same [84, 126] as Bite after
  Dark Tera with one, two or six party members. The donor applies its
  60-power floor. Pikapro instead uses the participating ally's base
  Attack divided by ten, rounded down, plus five for each hit. The
  donor's 85–100 range cannot support this reverse check.
* Icicle Spear left Dragonite at 83% after the first hit. The critical
  marker belongs to hit two. The registered Jolly Cloyster has 289
  Attack and the Adamant Dragonite has 386 HP and 227 Defense.
  The donor halves move power for Multiscale and gives an ordinary
  maximum of 90 at full health versus 168 just below full. Pikapro
  applies Multiscale at damage modification. Halving 168 gives 84.
  The observed estimate of 65.62 fails the donor lower threshold of
  69.5875 but passes the corresponding 64.615 threshold for 84.
  This single-factor control does not validate a general roll adapter.

A separate v7 case at 340787230 P1 request 8 switches Minior in at
262 HP, changes to Meteor, takes Bullet Seed down to 123 HP and
faints on hit two. The pinned form handler reads the later request
during the earlier event. This makes the inferred first hit −123 HP.
The optional offline `--shields-down` control preserves the user's
event-time HP across that specific change and gives +139 HP. All
67 candidates still fail. The request supplies Core Defense 140,
where the registered Lonely Meteor form would have 212. Keep the
stat conversion open. No live v7 behavior changes.

```sh
target/release/examples/channel blocks probes/search/evidence/v7-4100 > "$RAW/v7-channel"
awk '/^game/{keep=$2==340787230 && $3=="P1"} keep' "$RAW/v7-channel" > "$RAW/minior"
python3 tools/foul_play_audit.py --adapter v7 "$PRIOR" < "$RAW/minior"
python3 tools/foul_play_audit.py --adapter v7 --shields-down "$PRIOR" < "$RAW/minior"
```

## V7 process CPU calibration

These macOS arm64 development runs use a single-threaded Visits
process per block, four workers on a busy host, Sets, both seats,
5 ms per v7 sample, 250 ms ceilings and the unchanged 60 ms cutoff
for starting further native samples. Freeze each setting before its
two 128-pair windows. Reject if either total process CPU ratio is
outside 0.95–1.05. Count draws as half and keep all warning games.
All draws are retired. There is no throughput or deployment claim.

**The pinned donor rounds up to 1000 iterations.** In
`src/mcts.rs`, `run_mcts_loop` checks the stopping threshold after
each batch. The original probe help described a cap incorrectly.
Visits thresholds 4400 and 4100 both cost 5000 iterations per sample.
3550 and 3750 both cost 4000. The latter pair cannot identify a
dose response. A 32-pair [calibration](../probes/search/evidence/v7-calibration)
from 337510400 using threshold 4400 spent 41.523 native versus
36.370 rival CPU seconds. It is excluded from evaluation.

| Threshold | First seeds | Native / rival CPU s by window | Points / 512 | Empty intersections |
| --- | --- | --- | ---: | ---: |
| [4100](../probes/search/evidence/v7-4100) | 340787200, 344064000 | 171.368 / 148.637, 175.059 / 151.384 | 248 | 9 |
| [3550](../probes/search/evidence/v7-3550) | 347340800, 350617600 | 129.482 / 142.221, 135.691 / 146.956 | 225 | 18 |
| [3750](../probes/search/evidence/v7-3750) | 353894400, 357171200 | 134.933 / 147.223, 137.105 / 147.797 | 234 | 21 |

All 1536 games replayed. All six windows failed matching. The
verifier exits nonzero after replay on each of these archives.
Protocol warnings also included Slowking using Chilly Reception
and a Choice item on Muk-Alola. No outcome was excluded.

Build the search probe as in [paired search](paired-search.md)
and build the v4 verifier and channel examples in release mode.
For each first seed run eight blocks i = 0 through 7, interleaving
the two windows. Name outputs a0 through a7 and b0 through b7.
Record process time by summing projection_cpu_ns lines until each
completed game summary and taking rival_us from the same summary.
Concatenate in window, seed and seat order as in the archived cpu.tsv.
Use `v4 v7-N pack RAW NEW_DIR` to pack both windows. Replaying proves
the games and seat mapping, not the original clocks.

```sh
PORYGON_SEARCH="visits:$n" "$s" projection "v7:$PRIOR" 5 250 "$((first+16*i))" 16 "$out" 2>"$out.log"
target/release/porygon verify "$out"
target/release/examples/v4 "v7-$n" verify "probes/search/evidence/v7-$n"
```

### Matched v7 development baseline

The [fourth attempt](../probes/search/evidence/v7-22k) alternates
4000, 5000, 4000, 5000 and 4000 iterations. Each sample still has
equal weight. Both windows met the frozen CPU tolerance.

| First seed | Native / rival CPU s | Points / 256 |
| --- | --- | ---: |
| 360448000 | 141.319 / 143.843 | 116 |
| 363724800 | 147.738 / 143.782 | 122 |

All 512 games replayed, including games with 23 empty intersections.
The 256 pairs scored 238/512 (46.48%). Using the paired Hoeffding
radius sqrt(log(160)/(2 × 256)) for four development attempts gives
36.53–56.44%. This adjustment covers those four looks alone. It
does not establish parity or improvement over v5 on different draws.
The probe checked each returned work count. The per-game work.tsv
sums 13102 full decisions and one four-sample decision for 288262000
iterations. Like cpu.tsv this is an observation from the run.

Use ad5e586 for the three original threshold runs. The new probe
explicitly rounds thresholds to the next multiple of 1000. For the
fourth run use the same block procedure above with these commands.
Count samples lines by length and sum projection_iterations per game
to reconstruct work.tsv from logs.

```sh
PORYGON_SEARCH=visits-22k "$s" projection "v7:$PRIOR" 5 250 "$((first+16*i))" 16 "$out" 2>"$out.log"
target/release/porygon verify "$out"
target/release/examples/v4 v7-22k verify probes/search/evidence/v7-22k
```

### Slow Start and Choice Scarf

At 353894434 P1, Regigigas entered on turn nine with Slow Start.
Muk-Alola moved first with Knock Off on turn eleven. The pinned
inference used 236 Speed for Regigigas and inferred Choice Scarf,
then retracted it after Drain Punch on turn twelve. The generated
Muk held Assault Vest and had 199 Speed. Halving the user's speed
to 118 during the observed volatile removed both the inference and
warning through turn 24. This audit isolates one speed modifier.
It leaves v7 unchanged and does not qualify rounding with stacked
modifiers. The generated opponent set is used only for diagnosis.

```sh
target/release/examples/channel blocks probes/search/evidence/v7-3750 |
  awk '/^game/{p=$2==353894434 && $3=="P1"}p' > "$TMPDIR/choice"
export PYTHONPATH="$PWD/tools:$PYTHONPATH"
for mode in '' --slow-start; do
  python3 -c 'import logging, foul_play_audit as f; logging.basicConfig(level=logging.INFO); f.main()' --adapter v7 ${mode:+"$mode"} "$PRIOR" < "$TMPDIR/choice"
done
```

## Combined reverse checks

Apply the three [isolated controls](#isolated-reverse-damage-controls)
together, with the exact original move and ability guards, to each
full channel. Keep both the prior and the live adapter unchanged.
All retained warnings matched the baseline including rejected rows
and roll inputs. The ten resolved v8 warnings were the union of the
three separate reductions. The controls resolved none on the later
channels. They cover only the four named attacks against Unaware.

| Channel | Games | Original | Combined | Combined CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| v8 | 512 | 19 | 9 | 131.77 | 77250560 |
| v9 | 512 | 10 | 10 | 131.90 | 78020608 |
| v10 | 1024 | 16 | 16 | 254.43 | 78151680 |

The v10 combined and original logs were byte-identical. V10 includes
critical Clear Smog at 491520098 P1 request 41 and critical Rock Blast
at 494796970 P2 request 12, both against Unaware with a positive
attacking stage. Neither move is one of the original four. These
examples motivate checking the stat actually used for the hit.

```sh
for a in v8 v9 v10; do
  python3 tools/foul_play_audit.py --adapter "$a" --roll-inputs --control combined "$PRIOR" < "$TMPDIR/$a.channel" > "$TMPDIR/$a.combined.jsonl" || exit 1
done
```

Use the full channels from `v8-21k`, `v9-paced` and `v10-paced`
respectively. Omit `--control combined` for the original warnings.

## Stage and Tera Ghost controls

Repeat the [combined replay](#combined-reverse-checks) with
`--control stages` or `--control scrappy` separately. The
[per-hit ledger](../probes/search/evidence/oracle/corrections.tsv)
records whether each original backup pool would still empty. Every
retained warning matched its original rejected sets and roll inputs.
The controls alter only the temporary calculation. Neither changes
the live adapter or the scoring benchmark.

| Channel | Original | Stages | Scrappy | CPU s in order | Peak RSS bytes in order |
| --- | ---: | ---: | ---: | ---: | ---: |
| v8 | 19 | 15 | 18 | 141.45 / 142.21 | 77561856 / 77676544 |
| v9 | 10 | 10 | 10 | 140.66 / 140.12 | 77496320 / 78299136 |
| v10 | 16 | 13 | 15 | 267.05 / 264.95 | 77758464 / 77512704 |

* On a critical hit against Unaware, zero the positive attacking
  stage for the move's physical or special category. Exclude the
  alternative stat, variable category, stage-dependent and ability
  bypass cases listed in `stage_input`. This recovers the same four
  v8 hits and both v10 cases above. Separately ignore Defense stages
  for Sacred Sword, Darkest Lariat and Chip Away. At 491520224 P1
  request 17 Gallade's Sacred Sword removed 44% from a Garganacl with
  +2 Defense. The original maximum was only 102 HP.
* Against Tera Ghost, pass mono Ghost to the damage calculation for
  Normal and Fighting moves with Scrappy or Mind's Eye. This avoids
  the donor's early return for Tera. It recovers the reduced v8 case
  and 491520162 P1 request 12. Flamigo's Close Combat removed 71%
  from Stantler against an original maximum of zero. This temporary
  change also hides Tera from other damage modifiers. Qualify those
  interactions before using it live.

With the [16384-team prior](#missing-sets-in-the-reverse-checks),
run the original and combined v10 audits with `--roll-inputs` on the
same full channel. Both retained 13/16 warnings. Only 491520019 P1
requests 10 and 12 changed, removing two Dark Pulse and one Outrage
warning. The remaining logs were identical. Process CPU was 986.56
and 989.62 s with 164478976 and 164823040 bytes peak RSS respectively.
The additional v10 Illusion trace used 226.50 s and 77971456 bytes.

## Tera on an Illusion user's return

At 419430486 P1 request 15, Hitmonchan used Knock Off on the
apparent Azelf. The move removed 114 of 252 HP in the oracle
and the player channel showed 55% remaining. The initial turn
had already shown Tera Normal. The later switch line explicitly
said `Azelf, tera:Normal`. Foul Play inferred Zoroark-Hisui
before the hit but supplied Normal/Ghost without Tera to the roll
calculation. It predicted maximum damage of 240 or 268. The
calculation with Tera Normal gave 120 or 134. Both candidate spreads
survived the observed roll, retaining all 29 entries in each pool.

Use the [combined replay procedure](#combined-reverse-checks)
with `--roll-inputs --control entry`. Save stderr separately. The
observer follows the opposing slot's public Tera tag at switch or
drag, resetting even on an untagged entry. Only for Zoroark or
Zoroark-Hisui missing an active Tera does it reapply the tag to a
temporary damage calculation. It uses no replacement or future
event to supply this type. The original v8, v9 and v10 adapters
and priors remain unchanged.

The [changed checks](../probes/search/evidence/oracle/tera-entry.tsv)
list both candidate pools for two v8 hits at 396492811 P1 and eleven
v9 hits at 419430486 P1. No v10 check changed. The 512, 512 and
1024 archived games yielded 19, 9 and 16 empty intersections,
respectively. Only the Knock Off warning disappeared. Comparing
on seed, seat, request and direction preserved the other 44 warnings
including delivered events and rejected rows. On the shared M5 Max
the three replays used 160.63, 161.44 and 318.36 CPU s. Maximum
process RSS was 78659584 bytes.

## Move order and same-name volatiles

The offline [transition ledger](../probes/search/evidence/oracle/protocol.tsv)
records the **Foul Play seat** and the request that delivered the
events. A Scarf row records a new inference, never a confirmed item.
A volatile row says whether an existing effect survived processing a
move of the same name, before any explicit end. These controls leave
the live adapters unchanged.

```sh
channel blocks probes/search/evidence/v10-paced > "$TMPDIR/v10.channel"
python3 tools/foul_play_audit.py --adapter v10 --transitions "$PRIOR" < "$TMPDIR/v10.channel"
python3 tools/foul_play_audit.py --adapter v10 --transitions --control order "$PRIOR" < "$TMPDIR/v10.channel"
```

On 1024 v10 games the order control removed two records. At
494796944 P2 request 7 Comfey used Giga Drain. Upstream inferred
Choice Scarf and retracted it on request 10 after a different move.
The pinned Showdown Triage hook adds three priority stages on the
heal flag. When Triage is known or still possible, skip order-based
speed and item deductions on those moves. Also skip those deductions
for a statused actor with unresolved Quick Feet. The pinned speed
check handles paralysis but misses poison. Known Quick Feet already
enters effective speed. The other 63 assignments and 25 volatile
records matched. Both runs together took 589.47 CPU s with 78430208
bytes peak process RSS on the shared M5 Max.

For the selected group replay both seats at 494796944 plus four
channels from the [reply archive](../probes/search/evidence/replies/paired.tar.gz).
Run `channel` on a03-fit, a06-fit, a27-fit and b13-fit. Keep games
642252896 P2, 642252995 P1, 642253686 P1 and 645530020 P2 respectively.
Use v10 alone, then each control separately. The same rule prevented
two additional Comfey assignments and one for badly poisoned Ursaring
using Facade. Each had a subsequent retraction. Typhlosion was
unaffected. These selected cases cannot estimate incidence.

Use `--control throat` to keep the Throat Chop effect on the user
through its own use of that move until the explicit end event.
Lycanroc-Dusk lost the effect too soon at 642253686 P1 request 12.
The same issue affected Bisharp at 412876815 P2 request 11. Run
`channel nine0` from the [calibration archive](../probes/search/evidence/v9-calibration/games.tar.gz)
and use v9 alone and with the control. The 32-game replays retained
all three Scarf assignments and removed the single warning. Replay
`channel blocks probes/search/evidence/v5` with v5 then v6 to
reproduce the earlier six losses (four Magnet Rise and two Substitute)
and zero after the v6 fix. The v9 and v5 comparisons took 18.87 and
295.33 CPU s respectively. These are protocol effects on recorded
choices. They do not measure downstream changes in strength.

## Symmetric decision deadlines

Use the following policy for **new** large search tournaments that
explicitly cite it before collection. Keep all earlier rules and
retired draws, including both the 250 ms Platinum trial and the
already reserved 500 ms comparison.

Measure the same quantity on both sides. A player has 250000000 ns
of process CPU per required decision, including all retries after
a private refusal on that request. Charge measured work even when
a request overruns, a returned attempt fails, the game has already
been adjudicated, or the search uses a fallback. A wait costs zero
and is excluded from the count. Equality meets the deadline.
Compare request numbers from the battle, independently of which
side the host calls first.

1. Finish and replay every legal game. Record the ordinary terminal
   result for **strength**. Never drop, replace, truncate or rerun
   a slow game. In each evaluation window require all games, complete
   receipts, all declared replay checks and a challenger to reference
   aggregate process CPU ratio in [0.95, 1.05]. Count both seats and
   half points for draws.
2. Independently adjudicate the first late request as a forfeit by
   the offending side. If both sides first exceed the deadline on
   the same request the adjudicated result is a draw. Later timeouts
   still count toward reliability. Publish the paired result under
   this rule as well. Require the same score gate on both measures
   for promotion so an advantage from late play cannot decide it.
3. Report each player's number of decisions, total CPU, peak CPU for
   a single decision, late decisions, affected games and first late
   request per affected game. **Reliability** requires at most one
   late decision per thousand decisions for each player separately,
   per window. Report a failed reliability gate even if the strength
   comparison passes. Automatic promotion requires both.
4. Malformed responses, crashes, missing or inconsistent clocks,
   invalid actions that cannot be resolved by the protocol,
   interrupted games and replay drift still invalidate a window.
   A watchdog cancellation is an incomplete game. A watchdog
   cannot provide the missing legal continuation.

Use the intersection of the strength and adjudicated gates. Each
is tested at the declared endpoint error level. Requiring both
cannot increase the chance of passing when either null holds.
Report both intervals and eligibility separately. Do not interpret
the two marginal bounds as a simultaneous interval for both effects.

### Auditing adjudicated v11 games

The staged search probe accepts `adjudicate` as the ceiling with a
guarded projection and the v11 adapter. Ordinary numeric ceilings
retain their earlier behavior. Use the same pinned environment and
prior as the [v11 comparison](paired-search.md#matched-v11-comparison).
Reserve four diagnostic pairs at 1064960000 after the allocation
panels to exercise the new collection path. Keep them out of training
and all strength tests.

```sh
PORYGON_SEARCH=guarded-fitted-replies:5 "$engine" projection "v11:$PRIOR" 5 adjudicate 1064960000 4 timed
porygon verify timed
transfer deadlines timed
```

The recorded rival carries `adjudicate-250000000ns` and a digest
including the deadline rules. Measure the native decision loop with
the process CPU clock around all submitted attempts. Use the adapter's
reported process CPU for the same request on its side. Publish the
ordered seed, challenger seat, request number, acting seat and elapsed
CPU ns in decisions.tsv before publishing pairs.tsv. An incomplete
block without both files is ineligible. The latter still records
terminal results. The auditor reconstructs the registered teams,
replays both seats of every draw, checks the clocks against the
submission tape, charges late work and derives both scores. It
rejects receipts bearing the earlier safety ceilings. It reports
the measured cost ratio check even for a short block. A successful
audit does not qualify that block for promotion.

The [eight diagnostic games](../probes/search/evidence/deadlines)
replayed after extraction with both the native verifier and pinned
Showdown. The auditor matched the reported CPU totals for 422 decisions.

| Player | Decisions | Process CPU s | Peak ms | Late |
|---|---:|---:|---:|---:|
| Guarded fitted five | 216 | 5.011854 | 37.240 | 0 |
| Foul Play v11 | 206 | 5.136358 | 58.655 | 0 |

The challenger took two points by both rules. Collection took 11.91 s
elapsed, 11.24 CPU s and 80265216 bytes peak process RSS. Archive
verification rejected copies with a missing, repeated or mismatched
decision row and rejected real blocks collected at both earlier
ceilings. On separate test copies, setting P1, P2 or both sides to
250000001 ns on the first request of game one kept the terminal two
points. Adjudicated points became 2, 3 and 2.5 respectively. The
P2-only case also failed aggregate CPU matching. No altered game
enters the evidence.

### Verifying a full deadline window

Freeze the pair manifest ID, starting seed, pair count and target
before play. Store consecutive blocks of 32 pairs as `0000`, `0001`
and so on. Only the last block may be short. In each window, run

```sh
transfer deadline-window "$id" "$first" "$pairs" "$target" "$dir"
```

Set the target to `costs` to suppress scores and check both players'
reliability and aggregate CPU matching. A milestone of 35, 50, 55,
60 or 70 also requires both paired lower bounds to exceed that
percentage. Use threshold 6400 for each bound. Two windows with
two scores each spend at most 0.000625 on the four lower bounds.
Upper bounds are descriptive. Run the same check separately for
each window. A preregistration must also specify independent replay
requirements and any other promotion conditions.

Reserve an eight-block rehearsal using `transfer reserve-clocks
clocks.tsv`. Exclude all previously reserved rosters through the
[two direct comparisons](paired-search.md#direct-tests-of-marginal-replies-and-search-depth).
Use the same staged c236a10 player and v11 adapter as the four-pair
diagnostic, five batches, 5 ms and `adjudicate`. The manifest is
`cf578d1fc14cfd6d9939eee141b21499c9ffa7eb0d1548150587d065c439fcd3`.
Start at 1101004800 and collect 256 pairs. Require the `costs`
check on the extracted archive and replay all games with the
native verifier and pinned Showdown. Use these draws only for
checking the tournament procedure. Exclude them from training,
selection and competitive claims.

### A real late decision in the rehearsal

**Both players passed reliability. Aggregate CPU matching failed.**
The [eight blocks](../probes/search/evidence/deadlines/window.tar.gz)
cover all [256 reserved pairs](../probes/search/evidence/deadlines/window.tsv).
The [window check](../probes/search/evidence/deadlines/window.txt)
reconstructed 28948 charges. Foul Play took 267.101 ms on request
8 as P1 at 1101004964. It forfeited that game under the deadline
rule. Play continued through request 34 and all spending counted.
The `costs` run disclosed neither competitive score.

| Player | Decisions | Late | Peak CPU ms | Total CPU s |
| --- | ---: | ---: | ---: | ---: |
| Guarded fitted replies | 14292 | 0 | 57.871 | 388.276775 |
| Foul Play v11 | 14656 | 1 | 267.101 | 431.552566 |

The challenger spent 10.03% less CPU. Keep the 5% tolerance and
retire these draws. The [work ledger](../probes/search/evidence/deadlines/window-work.tsv)
records 269476700 iterations, 1639 wall-clock stops, 14 stops
without an iteration in that call and 216 fallbacks. The 60 ms
wall guard can cut work on a shared host. These observations alone
cannot isolate the cause of the mismatch.

Use the 7d624b1 checker and the manifest ID above on a fresh
extraction. Expect exit 1 with `matched=false`. Run `porygon verify`
and `oracle paired` on each block. The [Showdown differential](../probes/search/evidence/oracle/multiclock.tsv.gz)
and native replay verified 512 games with 51259 draws, 32928
requests and 28948 accepted actions. One worker on the shared
M5 Max collected the games in 1227.64 s with 835.79 CPU s and
85590016 bytes peak RSS. The window check took 0.25 s and
Showdown took 39.99 s with 26.60 CPU s and 277987328 bytes peak RSS.

## Checking v11 move order against recorded items

Replayed all 8192 games played by the fitted challenger in the
[matched v11 trial](paired-search.md#v11-competitive-result). The
[511 Scarf claims](../probes/search/evidence/oracle/order.tsv.gz)
are keyed by seed, Foul Play seat and request **receiving** the
events. Each matches exactly one pre-turn record, the actual actor
and first move. Uncompressed SHA-256 is
`37723b4606e76ab181f475636fee68dee25ea33c5596717b776639d8ab909b03`.

| Window | Original claims | Held Scarf | Order control claims | Held Scarf |
|---|---:|---:|---:|---:|
| A | 264 | 262 | 262 | 262 |
| B | 247 | 244 | 244 | 243 |

The order control removed four errors and one correct assignment.
Ursaring had Quick Feet at 901120241, P1 request 17. Comfey had
Triage at 901120585 P1 request 5, 904397751 P1 request 14 and
904397779 P1 request 34. At 904396821 P2 request 34 Ditto had
both Triage and a Scarf. Priority alone could explain the order,
so the conservative rule did not infer the item. Both methods
mistook the item of a paralyzed Zoroark-Hisui disguised as Iron
Jugulis at 904398582 P1 request 24. The audit measures correctness
when making an assignment. It gives no recall estimate and no
evidence that changing the inference improves play.

Use the same v11 environment and extracted fitted blocks as in
the matched comparison. Generate one Foul Play channel per eight
consecutive blocks in each panel, in index order. For example:

```sh
channel "$blocks"/a0[0-7]-fit > a0.channel
python3 tools/foul_play_audit.py --adapter v11 --transitions "$PRIOR" < a0.channel
python3 tools/foul_play_audit.py --adapter v11 --transitions --control order "$PRIOR" < a0.channel
oracle order "$blocks/a00-fit" > a00.tsv
```

Run the last command on every fitted block. Only the offline
oracle sees the challenger's private overlay. The oracle checks
both seat manifests, both complete action tapes and the outcome.
For each pair of consecutive requests to the rival, require a
simultaneous move request at the earlier one and a first move by
the challenger before any switch. Read the active's held item and
ability from that earlier request, even if Illusion ends or an item
changes later. Join the Scarf records on the first three TSV
columns. Require matching species and first normalized move and
one row per key. Ignore opportunities without an assignment.
The two transition passes took 3507.61 s elapsed and 5572.59 CPU s
on two shared M5 Max workers, peak process RSS 79101952 bytes.
The 128 single-process oracle calls yielded 71182 possible joins
in 19.27 s elapsed, 8.81 CPU s and 9895936 bytes peak RSS.

For the separate Throat Chop control, retain complete games
containing the literal `|Throat Chop|` and replay those same
channels with `--transitions --control throat`. Across 415 games
(206 A and 209 B), all 22 Scarf and both Substitute transitions
matched. The control preserved the volatile during Ting-Lu's move
at 901121877 P2 request 33 and Bisharp's at 904397318 P2 request
6. The latter lost its warning on request 7. No live adapter or
benchmark changed.

## Testing v11 damage inference across switches

Use the same 16 fitted channels as for the [order check](#checking-v11-move-order-against-recorded-items).
An empty intersection is the warning that a reverse damage check
would reject every remaining possibility. Foul Play retains the
pool in that case. Count events by seed, Foul Play seat, receiving
request, direction, turn and move. Compare controls on copies of
the same complete games. No control changes v11 or its scores.

| Channel sample | Games | Empty intersections | With control | Newly empty |
|---|---:|---:|---:|---:|
| A, stages | 4096 | 128 | 111 | 0 |
| B, stages | 4096 | 112 | 96 | 0 |
| A, public Tera on entry | 142 | 35 | 29 | 0 |
| B, public Tera on entry | 150 | 17 | 17 | 0 |

The [stage comparison](../probes/search/evidence/oracle/v11-stages.tsv.gz)
cleared 30 critical hits in 24 games and three noncritical Sacred
Sword hits in three games. For the 207 warnings common to both
runs, set counts and the distinct reported maxima for the hitting
side and critical flag were unchanged. A dash in either control
column means no empty intersection at that key. It gives no set
count or new damage maximum for a successful check.

For the [return comparison](../probes/search/evidence/oracle/v11-entry.tsv.gz)
keep whole games with a literal `|Zoroark` in the original channel.
On opponent switch or drag, replace the stored type with the
public Tera tag or clear it if missing. Apply it to a copy for the
next roll only when the inferred Zoroark form lacks Tera. The
[58 changed pool checks](../probes/search/evidence/oracle/v11-restore.tsv.gz)
span five games. The six cleared warnings occurred at 901120590
P2 request 27, 901121056 P1 requests 20 (both directions) and
24, and 901121608 P1 requests 20 and 36. None of the other 46
warnings changed pool size or maxima. These games overlap the
stage sample. Do not add the results.

A separate [Illusion control](../probes/search/evidence/oracle/v11-illusion.tsv.gz)
skipped the damage check when the same active slot explicitly
ended its disguise in the event sequence. There were 42 such
events in 40 games. The original check reduced 26 team pools,
emptying 23, and reduced three Smogon pools. The skipped checks
preserved all 84 pools. Earlier changes also altered the incoming
sizes of two team pools. The number of rejected sets can be
positive even if Foul Play kept every set after the warning.
Preserving the pool does not establish the real identity or an
improvement in play.

```sh
python3 tools/foul_play_audit.py --adapter v11 --roll-inputs "$PRIOR" < a0.channel
python3 tools/foul_play_audit.py --adapter v11 --roll-inputs --control stages "$PRIOR" < a0.channel
python3 tools/foul_play_audit.py --adapter v11 --roll-inputs --control entry "$PRIOR" < a0.fox
python3 tools/foul_play_audit.py --adapter v11 --illusions "$PRIOR" < a0.fox
python3 tools/foul_play_audit.py --adapter v11 --illusions --control illusion "$PRIOR" < a0.fox
```

Retain the full-game baseline rows for the same seed and seat as
the entry replay. The entry control writes changed checks to stderr.
Join Illusion rows on the same event key plus pool. Two workers
took 3825.87 s elapsed, 6205.67 CPU s and 79527936 bytes peak RSS
for both full passes, then 235.36 s elapsed, 422.39 CPU s and
76611584 bytes peak RSS for the subset controls including the
Throat Chop replay.

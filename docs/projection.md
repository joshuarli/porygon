# Native projection against frozen Foul Play v4

**The bounded probe passed the experimental 35% score gate.** The
two seat-balanced windows at 46eef5c gave 919 wins in 2048 games
with no draws, aborts, replacements or ceiling failures. The paired
Hoeffding interval was **40.04–49.71%** after allowing for three trials.
The point estimate was **44.87%**. This measures the complete search
system on synthetic Gen 9 OU Sets against this specific offline
opponent. The two agents share a search kernel. This is evidence for
search strength, without isolating any benefit from learning.

| First seed | Wins as P1 | Wins as P2 | Pairs lost / split / won | Score |
| --- | ---: | ---: | ---: | ---: |
| 245760000 | 240 | 228 | 121 / 314 / 77 | 45.70% |
| 249036800 | 219 | 232 | 130 / 313 / 69 | 44.04% |

All 16 raw blocks passed replay. The [archived actions](../probes/search/evidence/bounded)
passed a separate full replay and roster check. The [work log](../probes/search/evidence/bounded.tsv)
has one row per game in seed and seat order. Seed, seat and winner
matched the raw receipts. The remaining fields summarize stderr,
with counts attached to the game ending at each timing line. They
are descriptive and cannot be recovered from the replay.

Eight workers ran one window at a time on macOS arm64. The challenger
used 1283.633 s of decision wall time and v4 used 1304.237 s of
process CPU time. These clocks cannot establish compute equality.
Search covered 2048 previews and 51624 of 52613 non-preview decisions
with multiple options (98.12%). Exchange48 handled the remaining 989.
There were 268325 samples in successful searches. Five decisions used
two samples, four used three, twelve used four and 53651 used five.
The donor reported 26429 unknown-item projections across repeated
hypotheses. The counts do not measure posterior accuracy.

The logs contain 148 inference warning lines, six protocol warnings
(Substitute and Choice items), 56 helper warnings for the Dancer case
below, and three separate revival selections. Warnings affected 65
games in 63 pairs. As a post hoc sensitivity check, scoring every
game in those pairs as a loss removes 45 wins and leaves 874/2048
(42.68%). This checks sensitivity to logged warnings only. Silent
errors remain possible. The predeclared score includes every game.

## Process CPU development screens

The probe uses the existing locked libc crate to read
`CLOCK_PROCESS_CPUTIME_ID` around each native agent call, including
forced actions, retries, search and fallback. A clock failure aborts
the game. Foul Play reports Python process CPU including protocol
updates. Exclude startup, prior construction, simulator and replay.
The native 250 ms ceiling still measures wall time. An equal ceiling
does not guarantee equal spending. The host was busy. Compare recorded
CPU totals descriptively and avoid throughput claims.

Each screen rotates execution order on six concurrent workers, runs
both seats against frozen v4 on the same draws for all policies and
replays every completed block. These are synthetic development draws.
No promotion, pooled estimate across schedules or reuse for final
qualification. The nominal budget is 20000 iterations per decision.
The 60 ms limit on starting new samples remains active.

| Revision | Policy | Wins | Native CPU s | Foe CPU s |
| --- | --- | ---: | ---: | ---: |
| 783bf18 | visits | 46/96 | 54.014 | 56.118 |
| 783bf18 | values | 47/96 | 53.885 | 55.624 |
| 783bf18 | deep | 46/96 | 56.427 | 58.005 |
| 883d62d | visits | 98/192 | 119.525 | 120.087 |
| 883d62d | broad | 78/192 | 122.968 | 121.488 |
| 883d62d | race | 85/192 | 117.138 | 120.750 |
| b7e02aa | visits | 142/288 | 176.564 | 180.627 |
| b7e02aa | stratified | 135/288 | 182.970 | 184.555 |

Visits pools visit fractions from five 4000-iteration samples. Values
averages the donor's per-action mean returns equally over those samples.
Deep pools visits from two 10000-iteration samples. Broad averages
returns over ten 2000-iteration samples. Race keeps the top three
actions by summed mean return after four 2000-iteration samples and
adds three fresh 4000-iteration samples with only those root actions.
Opposing replies remain unrestricted by the shortlist. Stratified
uses the visits budget with systematic draws over compatible prior
rows grouped by item, ability, Tera type and unordered moves. Each
party row gets an independent random offset per decision.

The one-win difference in the first screen did not justify promotion.
Broad and race trailed visits by 10.42 and 6.77 points respectively.
Paired Hoeffding 95% intervals on those differences were −38.14 to
+17.31 and −34.49 to +20.95 points. The 98/192 control's own interval
was 37.18–64.90%. There is no evidence of parity from this screen.
Stratified trailed by 2.43 points (paired Hoeffding interval −25.07
to +20.20). All six two-block lab comparisons were inconclusive.
Retain visits. The [per-game ledger](../probes/search/evidence/screens.tsv)
covers all 1440 replayed games. Seed, seat, policy and winner matched
the original receipts. Timing and warnings are summaries of stderr.
Foul Play time is truncated to microseconds per game. There were 127
warning lines, including damage inference and protocol discrepancies.
These development records do not replace the archived qualification tapes.

Use the isolated environment and pinned prior below. Rebuild at the
listed revision. For worker i from 0 to 5 start at 252313600 + 8i for
the first screen and 255590400 + 16i for the second. Run each policy
in table order rotated left by i positions, setting `PORYGON_SEARCH`
to the policy name. Use fresh directories and capture stderr per run.

```sh
PORYGON_SEARCH="$policy" target/search/release/porygon-search projection "v4:$PRIOR" 5 250 "$first" "$pairs" "$out" 2>"$out.log"
porygon verify "$out"
```

For b7e02aa build the [lab](laboratory.md) and probe. For each worker
i from 0 through 5 run the following once. The lab reverses execution
order on the second block. Replay and score both blocks on resume.

```sh
export PORYGON_SEARCH_BIN="$PWD/target/search/release/porygon-search"
a=projection:stratified
b=projection:visits
if test "$((i%2))" = 1; then a=projection:visits; b=projection:stratified; fi
lab "$a" "$b" "v4:$PRIOR" 5 250 "$((262144000+i*24))" 12 2 "$out" 2>"$out.log"
```

At 8182089 the advice arm permitted Exchange48 to override visits
on non-preview decisions only when its suggested action had at least
80% of the leader's pooled visit share. The [ledger](../probes/search/evidence/advice.tsv)
records 557 overrides against v4 and 320 against Simple. Results were
85 vs 94 wins against v4 (123.758 vs 128.055 native CPU seconds,
122.282 vs 126.419 rival CPU seconds) and 170 vs 168 against Simple
(80.084 vs 81.233 native CPU seconds, rival time here is **wall**
time). Each arm played 192 games per opponent. All 768 replayed.
Every individual screen was inconclusive. Retain visits. Repeat the
b7e02aa recipe with advice instead of stratified, 8 pairs per block,
16 seeds per worker and starts 265420800 for v4 and 268697600 for
`simple` (sample argument 1). Only the preceding 1440 development
games entered the [teacher study](student.md).

## First trial protocol

Use the standalone Rust search probe, native arm64 macOS, Gen 9 OU
Sets, both seats with the same team draw and chance seed. Preserve
the [v4 opponent](laboratory.md), pinned Foul Play 8f541f80,
poke-engine 0.0.48, 4096-team prior from 72000, one thread, 5 ms
per sample, 250 ms decision ceiling (process CPU for Foul Play,
wall time for the native agent). No changes to its adapter,
inference, team selection, decision rules or search budget. Exclude
pilot draws from 229376000. Two fresh contiguous windows each have
192 pairs from 232652800 and 235929600, eight blocks of 24 pairs per
window. Complete both regardless of score. No optional stopping,
replacement draws, aborted games, refused choices scored as losses
or missing pairs. A failed block invalidates the comparison.

Require each window to score at least 35% and the combined two-sided
95% Hoeffding lower bound to exceed 35%. Use one observation per
seed, the mean of the two seat scores, half credit for draws. The
radius is sqrt(ln(40)/(2 × 384)). Assume independent draws. Exclude
mask mirrors, audit unordered rosters and verify every game. A single
fixed combined test addresses the score target. This is an experimental
offline benchmark, with no matched CPU, parity, generalization or
production qualification implied.

Porygon samples three opponent registrations per decision from its
own species prior filtered by revealed moves, ability, item and Tera
type. It projects the player's own request and public board into
[MIT poke-engine v0.0.48](https://github.com/pmariglia/poke-engine/tree/bcf13823abc162a608e187b26bbf683f759f385e).
Allocate 3000 MCTS iterations per sample. Filter the root by shown
actions, pool normalized visit counts and choose the maximum.
Exchange48 handles unsupported projections. Pikapro adjudicates and
replays the games. The competitor uses the same MCTS library. No
Foul Play code, internal state or decisions are supplied to the
challenger. Neither the prior nor the learned fallback is trained
on these schedules. The donor samples chance internally, so exact
game reproduction requires tapes. Fixed work does not fix decisions.

## First trial at a540bdf

The initial pilot scored 46/96 at 229376000 before stricter move
and identifier checks. The frozen 3000-iteration trial scored
159/384 and 153/384. Its combined 312/768 (40.625%) had paired
95% Hoeffding interval 33.69–47.56%, failing the confidence gate.
All games replayed. Three output names collided with build logs before
any game was created. Moving those logs allowed the original three
blocks to start with their assigned seeds. No game was discarded.

There were 19090 searched and 449 fallback non-preview decisions
with multiple choices. Searches also covered all 768 previews. The
arena recorded 223.049 s of challenger decision wall time and 485.699 s
of rival process CPU time. The adapter emitted 82 inference and one
protocol warning lines. This evidence does not resolve those warnings.

## Second trial protocol

Increase only the per-sample budget to 7000 iterations. Keep the
same 3 samples, challenger logic, opponent, prior, timer ceilings,
two-seat schedule and scoring. Use two fresh windows starting at
239206400 and 242483200, each with eight 40-pair blocks. Finish both,
including failures. Evaluate this configuration separately from the
first. Require at least 35% per window and a combined Hoeffding lower
bound above 35%, now with radius sqrt(ln(80)/(2 × 640)) to cover
both fixed tests at 95% family confidence. No pooling across budgets.

## Replay and rerun

The standalone probe has its own workspace and lock so production
builds and historical corpus hashes stay unchanged. The search
dependency is MIT licensed. Its license is in
`probes/search/LICENSE.poke-engine`. Only synthetic decision tapes
are archived, with no external team assets, code or weights in the
blocks. The archive is experimental and excluded from training.
The verifier needs the root Cargo dependencies only. The 3k check
prints the original results and exits nonzero on the confidence gate.

```sh
cargo build --locked --offline --release -p porygon --example v4
target/release/examples/v4 3k verify probes/search/evidence/3k
target/release/examples/v4 bounded verify probes/search/evidence/bounded
```

For new simulations use the [isolated arena setup](arena.md) on
the repository root with the pinned virtual environment on PATH,
PYTHONPATH pointing at the clean Foul Play checkout, PYTHONHASHSEED=1
and the same directory of 4096 generated prior teams. Fetch the
standalone lock once with `cargo fetch --locked --manifest-path probes/search/Cargo.toml`.
The 7k challenger source was frozen at 156f52a. Use a540bdf to build
the original 3k challenger and the current verifier to check it.
The second schedule is invalid. Native decisions exceeded the 250 ms
wall ceiling at 239206507 P1, 242483350 P1 and 242483469 P2, terminating
blocks a2, b3 and b6. No aggregate or qualification result is valid
for that schedule. The following reproduces the bounded configuration
frozen at 46eef5c. Use a fresh RAW path and set PRIOR to the prior
directory.

```sh
cargo build --manifest-path probes/search/Cargo.toml --target-dir target/search --locked --offline --release
cargo build --locked --offline --release -p porygon --bins --example v4
export PATH="$PWD/target/release:$PATH"
mkdir "$RAW"
for window in a b; do
    case "$window" in
        a) first=245760000 ;;
        b) first=249036800 ;;
    esac
    for i in 0 1 2 3 4 5 6 7; do
        dir="$RAW/$window$i"
        (target/search/release/porygon-search projection "v4:$PRIOR" 5 250 \
            "$((first+i*64))" 64 "$dir" 2>"$dir.log" &&
            porygon verify "$dir" >"$dir.verify") &
    done
    wait
done
target/release/examples/v4 bounded pack "$RAW" "$RAW/blocks"
```

The verifier requires the frozen agent and opponent identities,
ordered seat receipts, replayed outcomes, turn counts and tapes.
It regenerates both rosters, checks species sets independently of
order and rejects duplicates within the draw or against the prior,
the fallback training ranges, pilot games and preceding qualification
windows. Checksums detect corruption. This is local provenance, with
no independent attestation of who selected an action. A complete
`pairs.tsv` is the arena's publication boundary. If a process is
interrupted, preserve the failed trial and retire the schedule.
The standalone probe inherits the arena's signal handling and does
not resume an interrupted match.

## Interpretation limits

The agent sees only the public tracker, own overlay, own shown
actions and a separate agent RNG. Its sampled hypothesis is an
approximation. It draws species independently, with empirical frequency
and compatibility filters. It does not calibrate likelihoods using
damage, speed order or team correlations. Public HP is converted to
a point estimate. The search estimates durations and Substitute HP.
It omits some volatiles, transformations, item effects, PP history,
pending mid-turn actions and hidden locks. Light Clay, Scope Lens and
Leppa Berry can map to the donor's unknown item. Unsupported requests
and missing prior support use the frozen tactical fallback. The root
mapping intersects donor actions with the shown menu. Pikapro handles
hidden refusals, legal transitions, termination and verification.

The projection test changes private opposing sets and future chance
seeds on both seats, then compares serialized search states, offered
actions and agent RNG consumption at preview, opening and after a
double switch. It checks the active identities from both perspectives.
It cannot establish bit-identical
final choices with the donor's unseeded internal MCTS. The replay
contract is deterministic for captured actions. V4 is the versioned
experimental benchmark. Passing a score test against it does not
qualify all external mechanics, earlier adapter versions, other
formats, a matched-CPU comparison or a learned strength improvement.

## Bounded search protocol

Keep the same external v4 prior and budgets. Allow up to five independent
samples of 4000 iterations each. Do not launch another after 60 ms of
decision wall time. Keep the 250 ms hard gate on completed decisions.
Account for public Choice lock evidence on sampled Choice items, known
Disable and Encore, changed types, recharge, and hazard and screen
durations. The published result must include work counts.

Use two new windows from 245760000 and 249036800, each eight blocks
of 64 pairs. Run all blocks with no score-based stopping. No replacement
seeds. Require each score ≥35% and the pooled 1024-pair Hoeffding lower
bound to exceed 35%, using radius sqrt(ln(120)/(2 × 1024)). Allocate
the same 1/3 of the 5% family error budget to each of the three attempts,
including the invalidated one. Use only the third schedule for this
decision. Do not infer an effect of budget alone.

### External inference counterexample

In the first window, seed 245760164 with Porygon on P1, the v4 player
log shows Gardevoir tracing Oricorio's Dancer, then copying Revelation
Dance. The adapter received a move line with `[still]` after the Dancer
activation. The search helper reported five moves and truncated the
list 28 times in one game. A future adapter must preserve the execution
event without adding the called move to the set. Keep v4 frozen.

With the original raw run, reconstruct only the external player channel
locally. It contains the external player's private requests. The archived
tapes store actions only, so they cannot reproduce diagnostic messages
or process timing.

```sh
cargo build --locked --offline --release -p porygon --example channel
target/release/examples/channel "$RAW/a2" | awk '/^game/{show=($2==245760164 && $3=="P2")} show && /Dancer|Revelation Dance/ && !/^\|request/'
```

## Search, prior size and fallback

This [development screen](../probes/search/evidence/controls) compares
the v7 spending control from e13b044 with three changes made separately.
Use the same 32 Sets pairs per arm within each opponent. Both seats
play the same team assignment. The v7 schedule starts at 367001600
and the Simple schedule at 370278400. All 512 games were decisive
and replayed from the archive. All warnings stayed in the sample.

* Visits uses the five-sample 22000-iteration schedule and Exchange48
  on unsupported decisions. The smaller prior takes only the first
  1024 of 4096 teams starting at 72000. It still conditions on every
  supported revelation. This tests pool size, not absence of inference.
* Heuristic replaces Exchange48 only at fallback. Exchange alone
  skips search. All arms use the same forced-action shortcut.

Differences are percentage points relative to Visits. The ± column
gives one paired standard error across 32 two-seat scores. Search and
fallback counts include preview and exclude forced shortcuts. Rival
seconds are process CPU for v7 and elapsed time for native Simple.

| Peer | Arm | Wins / 64 | Difference ± SE | Search / fallback | Native CPU s | Rival s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| v7 | Visits | 27 | — | 1620 / 60 | 36.332 | 34.823 |
| v7 | Smaller prior | 27 | 0.00 ± 6.74 | 1658 / 130 | 37.900 | 35.440 |
| v7 | Heuristic fallback | 22 | −7.81 ± 7.14 | 1714 / 62 | 39.137 | 35.861 |
| v7 | Exchange alone | 12 | −23.44 ± 7.44 | 0 / 1543 | 0.042 | 32.667 |
| Simple | Visits | 58 | — | 1263 / 0 | 26.416 | 0.001781 |
| Simple | Smaller prior | 53 | −7.81 ± 5.07 | 1196 / 92 | 25.647 | 0.001563 |
| Simple | Heuristic fallback | 55 | −4.69 ± 3.45 | 1219 / 12 | 25.605 | 0.001582 |
| Simple | Exchange alone | 32 | −40.63 ± 6.90 | 0 / 1234 | 0.018 | 0.000358 |

Removing search produced the largest loss against both peers and
also cut CPU sharply. These contrasts include the value of spending
more compute. Only Visits met the v7 tolerance here. The smaller
prior increased fallback use. Neither prior size nor fallback choice
has a resolved score effect. Even with shared seeds the searches can
follow different trajectories. Visits never invoked fallback against
Simple while the heuristic arm used it twelve times. Keep Visits.
Simple is a local control and cannot establish independent transfer.

Build the [standalone probe](paired-search.md#reproduction) and the porygon release binary as above.
Run one worker per arm on macOS arm64. Use a fresh directory per
combination. The ledger games.tsv contains process observations that
cannot be recovered from the tapes.

```sh
s=target/search/release/porygon-search
for arm in visits-22k small-prior heuristic-fallback exchange-only; do
  PORYGON_SEARCH="$arm" "$s" projection "v7:$PRIOR" 5 250 367001600 32 "$raw/v7-$arm" 2>"$raw/v7-$arm.log"
  PORYGON_SEARCH="$arm" "$s" projection simple 5 250 370278400 32 "$raw/simple-$arm" 2>"$raw/simple-$arm.log"
done
```

For the saved results use a fresh extraction directory. The transfer
example checks the frozen manifests, schedules, seats and outcomes.

```sh
cargo build --offline --locked --release -p porygon --example transfer
mkdir "$TMPDIR/controls"
tar -xzf probes/search/evidence/controls/matches.tar.gz -C "$TMPDIR/controls"
for d in "$TMPDIR/controls"/*; do target/release/porygon verify "$d" || exit 1; done
target/release/examples/transfer controls "$TMPDIR/controls"
```

## Active set weighting

Compare Visits22k with uniform and [fitted](reconstruction.md#calibrating-the-active-opponents-set)
set weights for the active opponent on move requests only. Keep bench,
preview, fallback, revealed constraints, 60 ms start cutoff and five
sample budgets fixed. The three-arm calibration on 16 pairs from
373555200 used respectively 17.895 / 18.728, 21.737 / 20.988 and
18.872 / 19.142 native / v7 CPU seconds. All 96 games replayed.
Retire these games from scoring.

Freeze two v7 windows of 128 pairs at 376832000 and 380108800 and a
Simple control of 128 pairs at 383385600. Use eight blocks of 16 per
window. Interleave arms at each block with three workers. The primary
development contrast is fitted minus Visits against v7, averaged
across the 256 seed pairs. Secondary contrasts are uniform minus
Visits and fitted minus uniform against v7 and all three contrasts
against Simple. Report paired standard errors, the one-sided mixture
lower bound at threshold 120 (six contrasts), actual CPU per window,
search coverage, warnings, work and memory. No early stopping. Require
a positive primary bound and native / v7 CPU within 0.95–1.05 for
both arms in each window before advancing to independent replication.
This screen cannot promote a champion. Keep all draws retired.

```sh
PORYGON_SEARCH="$arm" "$s" projection "$opponent" 5 250 "$((first+16*i))" 16 "$out" 2>"$out.log"
target/release/porygon verify "$out"
```

Use visits-22k, uniform-sets and calibrated-sets as arm values.
The opponent is v7:$PRIOR or simple. Use the pinned environment and
the same process clocks as the v7 baseline. Simple's time is elapsed.

### Active set results

**Keep Visits22k.** At c659b55 the fitted model improved held-out
set prediction, but lost three points out of 512 against v7 and
ten out of 256 against Simple. The first v7 control window spent
5.83% more CPU than its opponent. Both primary gates failed. All
2304 evaluation games and 96 calibration games replayed.

| Arm | A points, CPU s | B points, CPU s | Simple points, native CPU s |
| --- | --- | --- | --- |
| Visits | 115, 173.570 / 164.004 | 129, 162.709 / 159.363 | 219, 122.022 |
| Uniform | 114, 168.709 / 161.941 | 117, 165.693 / 162.868 | 208, 130.916 |
| Fitted | 115, 177.014 / 169.521 | 126, 159.802 / 155.608 | 209, 125.359 |

All cells have 256 games. CPU pairs are native / v7. Differences,
standard errors and simultaneous lower bounds are in percentage points.

| Opponent | Difference | Estimate | SE | Lower |
| --- | --- | ---: | ---: | ---: |
| v7 | Fitted − Visits | −0.59 | 2.44 | −9.12 |
| v7 | Uniform − Visits | −2.54 | 2.23 | −10.45 |
| v7 | Fitted − Uniform | +1.95 | 2.25 | −5.96 |
| Simple | Fitted − Visits | −3.91 | 2.26 | −12.72 |
| Simple | Uniform − Visits | −4.30 | 2.15 | −12.88 |
| Simple | Fitted − Uniform | +0.39 | 1.88 | −7.33 |

Against v7, Visits, Uniform and Fitted searched 13691 / 13609 /
13640 requests and fell back on 235 / 321 / 377. They performed
301180000 / 299352000 / 300076000 iterations. Respectively 2 / 9 /
1 decisions ended before five samples. The adapter reported 23 / 31 /
22 empty intersections and zero protocol warnings. All games count.
Peak observed RSS was 88588288 bytes per block on macOS arm64.
See [block measurements](../probes/search/evidence/priors/work.tsv)
for all arms and opponents. Block resource measurements include
startup. Process clocks and warnings are observations from the run.

Build the release porygon binary and transfer example. To check the
[archive](../probes/search/evidence/priors/matches.tar.gz), use an
empty directory. Each verify command replays 32 games. The last
command checks seed, seat, outcome, clock rows and manifest identities
and exits 1 after reporting the two failed gates.

```sh
mkdir "$out"
tar -C "$out" -xzf probes/search/evidence/priors/matches.tar.gz
for d in "$out"/*/; do target/release/porygon verify "$d" || exit 1; done
target/release/examples/transfer posterior "$out"
```

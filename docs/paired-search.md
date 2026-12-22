# Learning from repeated continuations

## Decision rule and ablation

At 5f6af6d the offline probe uses [Visits](projection.md) for every
decision. On ordinary move requests it offers a learned judge the two
highest ranked actions when the runner-up has at least 80% of the
leader's pooled visit fraction. Switches and Tera actions compete with
moves. The later action in search order wins equal visit counts, as in
Visits. The judge resolves equal logits in favor of the leader.
Unencodable pairs retain the leader. Other decisions, sampling,
fallback and search budgets stay fixed.

The [training archive](../probes/search/evidence/teacher-v4.tar.gz)
provides 576 historical Visits games against v4 across three development
screens. Only the Visits player's requests are training positions.
The replay driver reconstructs the game to check its tape. The belief
filter receives our registration, our request, public events and our
past selections. It reuses compatible hypothetical seeds and retains
at most three particles. Each particle starts with independently drawn
opposing sets. Only a surviving particle can be forked. The historical
game winner, opponent's private team and true future luck provide no
training labels.

Run Visits again at each supported decision. For each close pair, draw
eight particles with replacement, each time with a fresh hypothetical
battle seed. Within one pair both actions face the same root reply,
battle seed and policy stream. Frozen Student32 controls both sides from
their own observations, including the opponent's root reply. Stop at
a terminal result. Drop the whole row on an invalid or unfinished
branch. Chance streams can diverge after different actions consume
different draws. This estimates continuation value under Student32
and a limited belief distribution. The search engine playing both
sides would induce a different distribution.

Score a win, draw or loss as 1, 0.5 or 0 from the Visits player's
perspective. For K trials train on the soft target
`(1 + mean(score_leader − score_runner_up)) / 2` and its complement.
One uses only trial one. Eight uses all trials. Fit the same native
16-unit student for 12 epochs in both arms. Both models see every
position, including ties. This is a paired advantage estimate.
Neither judge estimates a calibrated absolute win probability.

## Reproduction

Build the pinned probe and root runner on macOS arm64. Use a fresh
scratch directory for the archive and set the prior and isolated
Foul Play environment as in [arena](arena.md).

```sh
cargo build --offline --locked --release --manifest-path probes/search/Cargo.toml --target-dir target/search
cargo build --offline --locked --release -p porygon --bins
s=target/search/release/porygon-search
e=probes/search/evidence/paired
r="$TMPDIR/paired-input"
mkdir "$r"
tar -xzf probes/search/evidence/teacher-v4.tar.gz -C "$r"
gzip -dc "$e/paired.txt.gz" > "$r/labels"
set --
for i in 0 1 2 3 4 5; do
    j=$((1-i%2))
    set -- "$@" "$r/visits$i" "$r/race/visits$i" "$r/strata/$i/0-$j" "$r/strata/$i/1-$j"
done
for mode in one eight; do
    "$s" fit-pairs "$mode" "$r/labels" "$@" > "$r/$mode"
    cmp "$r/$mode" "$e/$mode.txt"
done
```

Each frozen row records match ID and request, two zero-based visible
action indices and eight pairs of doubled scores in leader-first order.
Fit replays all tapes and regenerates all 16 terminal scores per row,
including the unused trials for One. To sample a new dataset run
`"$s" collect "$@" > "$r/new"`. The original collection used one worker
per four directories in the loop and concatenated in worker order.
The donor search uses internal random draws and a wall-clock cutoff.
The frozen rows preserve the sampled shortlist for exact refitting.

## Collected evidence

Of 12208 move requests with multiple options, 6589 had surviving
hypotheses. Search produced 2251 close pairs, all completed. Both
fits reproduced all 36016 terminal branch outcomes. Of 18008 paired
trials, the leader won 1717 comparisons, the alternative 1606 and
14685 were tied. At one trial 1840 positions tied. Eight trials
broke 632 of those ties and reversed 47 first-trial preferences.
Across the eight-trial means, 518 favored the leader, 476 favored
the alternative and 1257 tied. The eight trials can reuse sets and
multiple positions come from the same game. These counts describe
the training signal only.

## Development screen

Use six workers numbered i = 0 through 5, running each opponent
separately. For each worker rotate visits, one, eight left by i
positions and run each arm once. Use v7 with start 324403200 and
SimpleHeuristics with start 327680000. Each block uses both seats
on 16 consecutive seeds. The primary contrast is Eight minus Visits
against v7. One controls for repeated sampling and Simple checks
transfer. Reserve all draws for development.

```sh
mode=visits
if test "$arm" != visits; then mode="paired:$e/$arm.txt"; fi
PORYGON_SEARCH="$mode" "$s" projection "$peer" 5 250 "$((start+16*i))" 16 "$out" 2>"$out.log"
target/release/porygon verify "$out"
```

Use `peer=v7:$PRIOR` or `peer=simple` and a fresh output path per
block. Each arm gets up to five 4000-iteration samples per decision
with the existing 60 ms start cutoff and 250 ms native wall ceiling.
Foul Play gets 5 ms per sample and a 250 ms CPU ceiling. The host
was busy. Process CPU is descriptive, with no speed or matched
compute claim. The arena replays every game before writing its shard.

The [ledger](../probes/search/evidence/paired/games.tsv) records the
winner by seat. For each opponent and seed, score the two seats
together, then subtract the control's two-seat score on that seed.
The descriptive 95% intervals use the sample standard error of the
96 paired differences and a t multiplier of 1.985. They assume
independent team draws. There is no across-screen multiplicity
correction. A distribution-free two-sided 95% Hoeffding interval
on an individual difference extends 27.72 points either way.
This screen can detect large changes. It cannot resolve small gains.

Recompute the primary estimate and t interval in score units.

```sh
jaq --from tsv -s '
  map(select(.[0] == "v7")) | group_by(.[1]) |
  map(map((if .[4] == "Draw" then 0.5 elif .[2] == .[4] then 1 else 0 end)
          * (if .[3] == "eight" then 1 elif .[3] == "visits" then -1 else 0 end))
      | add / 2) |
  length as $n | add / $n as $m |
  (map((. - $m) * (. - $m)) | add / ($n * ($n-1)) | sqrt) as $se |
  [$n, $m, $m - 1.985*$se, $m + 1.985*$se]
' "$e/games.tsv"
```

In the ledger, native_ns sums the process clock around projection
decisions. rival_us is process CPU for Foul Play and elapsed wall
time for the native Simple opponent. Samples counts completed search
samples at successful roots. Eligible and overrides count paired
judge calls and changes to the visit leader. The control has no judge.
Contradictions counts Foul Play's empty reverse damage intersections.
No games are removed for warnings. Replaying a shard verifies its game
and outcome. It cannot reconstruct clocks, donor randomness or warnings.

| Opponent | Arm | Wins / 192 | Native CPU s | Opponent s | Changes / eligible | Contradictions |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Foul Play v7 | Visits | 93 | 129.23 | 126.64 | — | 7 |
| Foul Play v7 | One | 97 | 134.79 | 128.14 | 732 / 1584 | 11 |
| Foul Play v7 | Eight | 95 | 130.33 | 124.59 | 742 / 1454 | 11 |
| Simple | Visits | 164 | 98.08 | 0.011 | — | 0 |
| Simple | One | 164 | 98.35 | 0.008 | 494 / 1057 | 0 |
| Simple | Eight | 157 | 97.91 | 0.010 | 591 / 1114 | 0 |

All 1152 games were decisive. Each of 36 blocks passed full replay
after extraction from the [match archive](../probes/search/evidence/paired/matches.tar.gz).
Every logged seat and winner matched its published pair receipt.

```sh
mkdir "$r/matches"
tar -xzf "$e/matches.tar.gz" -C "$r/matches"
for block in "$r"/matches/*; do target/release/porygon verify "$block" || exit 1; done
```

| Paired change in percentage points | Foul Play v7 | Simple |
| --- | ---: | ---: |
| Eight minus Visits | +1.04 [−7.01, +9.09] | −3.65 [−9.19, +1.90] |
| Eight minus One | −1.04 [−8.09, +6.00] | −3.65 [−8.99, +1.70] |
| One minus Visits | +2.08 [−4.95, +9.12] | 0.00 [−5.69, +5.69] |

**Retain Visits.** Repeating the continuations produced more non-tied
targets. It did not establish better play. Eight changed the root
decision in 180 of 192 games against v7 and 168 against Simple. Low
deployment coverage is therefore unlikely to explain the result.
The filter selected just 54% of the multi-option training positions,
and Student32 plays a different continuation policy from Visits.
Either can bias labels. The descriptive v7 scores cannot establish
parity or be pooled with the historical v5 CPU baseline.

## Do Student32 preferences transfer to Visits?

Use the first Visits block from the v7 development screen above.
These 32 games on seeds 324403200–324403215 were outside the v4
training set. They remain retired for qualification. Reconstruct
the Visits player's roots and rerun the shortlist once per supported
request. At each close decision run the original eight trials twice.
Clone the sampling stream before either run. The Student32 root reply,
sampled particle, initial battle luck and initial policy stream are
the same for both actions and both arms. After the joint action,
Student32 plays both sides in one arm and Visits plays both in the
other. Each player receives its own view. This changes both players
together and does not isolate the effect of changing just one.

Visits retains the five-sample, 4000-iteration budget and 60 ms
cutoff for starting further samples. There is no external arena clock
inside a continuation. The donor has independent internal randomness.
Replaying the inputs can change the shortlist and Visits scores.
Any failed branch or tape invalidates the run. The probe writes the
comparison only after replay succeeds. Keep only successful outputs.

Build as above and extract the match archive as in the development
screen. For the historical byte-for-byte model checks use 5f6af6d
because model identities include the probe source.

```sh
"$s" transfer "$r/matches/v7-0-visits" > "$r/transfer.tsv" 2> "$r/transfer.log"
```

The recorded run split the receipt into eight consecutive two-seed
blocks with both header lines and the original shards, one process
per block. Concatenate in seed order with one header. The
[ledger](../probes/search/evidence/paired/transfer.tsv) identifies
each match and request, seed, Visits seat, public turn, surviving
particles, zero-based action indices and two strings of doubled
terminal scores. Keep leading zeros. Within each string subtract the
second digit from the first in each pair and sum over trials. Compare
the signs, counting zero separately. For a noise check split Visits
into trials 1–4 and 5–8. Each half uses fewer draws than the main
comparison, so this is only a diagnostic.

```sh
jaq -Rs '
def margin: explode | [range(0;length;2) as $i | .[$i] - .[$i+1]] | add;
def tally: [length, (map(select(.s*.v > 0))|length),
  (map(select(.s*.v < 0))|length),
  (map(select(.s==0 and .v!=0))|length),
  (map(select(.s!=0 and .v==0))|length),
  (map(select(.s==0 and .v==0))|length)];
split("\n")[1:] | map(select(length>0) | split("\t") |
  {turn:(.[3]|tonumber), p:.[4], s:(.[7]|margin), v:(.[8]|margin),
   a:(.[8][:8]|margin), b:(.[8][8:]|margin), seed:.[1]}) |
{all:tally, early:(map(select(.turn<=5))|tally), late:(map(select(.turn>5))|tally),
 particles:(group_by(.p)|map([.[0].p,tally])),
 halves:(map({s:.a,v:.b})|tally), seeds:(group_by(.seed)|length)}
' "$e/transfer.tsv"
```

Of 704 multi-option move requests, 416 had surviving particles and
123 yielded close pairs. All 3936 terminal branches completed. On a
busy macOS arm64 host the 66651 Visits continuation calls consumed
1200.9 process CPU seconds in total, excluding root ranking and
reconstruction. Of these, 63740 searched and 762 used fallback.
The rest had a single action. The initial serial attempt was
interrupted and discarded. No timing comparison is intended.

| Roots | Total | Agree | Opposite | Student alone tied | Visits alone tied | Both tied |
|---|---:|---:|---:|---:|---:|---:|
| All | 123 | 17 | 16 | 28 | 15 | 47 |
| Turns 1–5 | 43 | 9 | 9 | 11 | 7 | 7 |
| Later | 80 | 8 | 7 | 17 | 8 | 40 |
| One particle | 6 | 0 | 1 | 1 | 1 | 3 |
| Two particles | 8 | 1 | 2 | 0 | 1 | 4 |
| Three particles | 109 | 16 | 13 | 27 | 13 | 40 |

**Do not use Student32 as a proxy for Visits value labels.** Student32
gave a direction on 48 roots. Visits confirmed 17, reversed 16 and tied
on 15. Even within Visits, the two halves agreed on 13, reversed on
10 and had at least one tie on 100. Only 16 team seeds contribute and
most roots have three particles. This pilot cannot distinguish a
systematic policy mismatch from sampling noise or establish a strength
change. Retain Visits and test repeatability at the full eight trials
before training another judge.

## Repeatability on eight shared trials

Use the next development block, v7-1-visits, seeds
324403216–324403231. Follow the same two-seed partitioning and replay
checks as above. Use one shortlist and one set of eight sampled
particles, root replies and initial battle draws per decision. Run
Student32 once and Visits twice from cloned trial streams. The second
Visits call uses fresh donor search randomness. Neither call has
access to the other result. This measures repeatability conditional
on the sampled draws. It cannot measure sensitivity to replacing the
particles, the chance streams or the shortlist.

```sh
"$s" stability "$r/matches/v7-1-visits" > "$r/stability.tsv" 2> "$r/stability.log"
```

The [repeat ledger](../probes/search/evidence/paired/stability.tsv)
adds visits_repeat to the transfer columns. For each comparison score
agreement +1, opposite preferences −1 and any tie zero. Subtract the
mean of the two Student32 versus Visits scores from the Visits repeat
score. Average within each contributing seed across both seats, then
give each contributing seed equal weight. Report the sample standard
error across seed means. The analysis is exploratory. In particular,
policies that tie frequently have fewer chances to score either way.

```sh
jaq -Rs '
def sign: if .>0 then 1 elif .<0 then -1 else 0 end;
def vote: explode | [range(0;16;2) as $i | .[$i]- .[$i+1]] | add | sign;
def avg: add/length;
def tally: [length, (map(select(.>0))|length), (map(select(.<0))|length),
            (map(select(.==0))|length)];
split("\n")[1:] | map(select(length>0) | split("\t") |
  {seed:.[1], s:(.[7]|vote), a:(.[8]|vote), b:(.[9]|vote)}) |
(group_by(.seed) | map(map(.a*.b - .s*(.a+.b)/2)|avg)) as $d |
($d|length) as $n | ($d|avg) as $m |
($d|map((.-$m)*(.-$m))|add/($n*($n-1))|sqrt) as $se |
{roots:length, repeats:(map(.a*.b)|tally), student_a:(map(.s*.a)|tally),
 student_b:(map(.s*.b)|tally), seeds:$n, difference:$m, se:$se}
' "$e/stability.tsv"
```

All 32 games replayed. Of 715 multi-option requests, 353 had particles
and 138 had close pairs. All 6624 terminal branches finished. On busy
macOS arm64 the two Visits arms together used 3554.57 process CPU
seconds across 186406 continuation decisions, excluding root ranking
and reconstruction. Search ran on 179439 and fallback on 733. These
are work diagnostics only.

| Comparison | Agree | Reverse | At least one tie |
| --- | ---: | ---: | ---: |
| Visits A vs B | 39 | 8 | 91 |
| Student32 vs A | 23 | 11 | 104 |
| Student32 vs B | 23 | 8 | 107 |

The seed-weighted signed agreement difference was +0.1694 with
standard error 0.0723 across 13 contributing seeds. Seed 324403220
alone contributed 43 roots. Three seeds had no close pairs. Repeating
Visits on common draws produced more consistent directions than
substituting Student32 in this pilot. Two thirds of roots still had
a tie in at least one Visits run. Shared luck and particle choices
can inflate agreement. This supports testing Visits labels directly.
It does not establish policy improvement or generalization to fresh
belief draws. Keep the whole block out of qualification.

## First Visits-trained judges

The [development bundle](../probes/search/evidence/paired/generation1)
uses all 138 pairs in the repeat ledger. Reconstruct each observation
and rerun Visits once on the full action menu. Normalize pooled mass
over the original two actions. Reject missing combined mass. The
new search favored the original runner-up on 19 pairs. Freeze this
probability alongside the original columns because search uses donor
randomness. Verify the original columns with `cut -f1-10` and `cmp`.

Fit two 16-unit judges for 12 epochs using identical examples, ordering,
initialization and shuffles. Policy uses the frozen probability.
Value averages the two eight-trial soft preference targets from Visits.
The repeats share trial draws. Student32 only supplies the fixed root
reply and a deterministic replay check. Neither arm trains on Student32
scores. The fit checks match identity, seat, turn, particle count,
legal pair, Student32 trial replay and terminal score encoding. It
trusts the frozen Visits outcomes and mass after these checks.

```sh
g="$e/generation1"
block="$r/matches/v7-1-visits"
"$s" relabel "$e/stability.tsv" "$block" > "$r/new-targets.tsv"
cut -f1-10 "$g/targets.tsv" | cmp - "$e/stability.tsv"
for arm in value policy; do
    "$s" fit-search "$arm" "$g/targets.tsv" "$block" > "$r/$arm"
    cmp "$r/$arm" "$g/$arm.txt"
done
```

For the v7 screen use eight blocks numbered i = 0 through 7 and
four workers. Within a block rotate visits, value, policy left by i
places. For each arm choose a fresh output directory and run both
seats for four seeds. The three arms share team seeds. Retire all
32 pairs for development. The v7 peer uses its original damage API.

```sh
mode=visits
if test "$arm" != visits; then mode="paired:$g/$arm.txt"; fi
PORYGON_SEARCH="$mode" "$s" projection "v7:$PRIOR" 5 250 "$((334233600+4*i))" 4 "$out" 2>"$out.log"
target/release/porygon verify "$out"
```

Recompute arm totals, mean differences against Visits and standard
errors over paired two-seat seed scores.

```sh
jaq --from tsv -s '
def result: if .[3]=="Draw" then 0.5 elif .[1]==.[3] then 1 else 0 end;
def delta($arm): group_by(.[0]) | map(map(result * (if .[2]==$arm then 1 elif .[2]=="visits" then -1 else 0 end))|add/2) |
 length as $n | add/$n as $m | [$n,$m,(map((.-$m)*(.-$m))|add/($n*($n-1))|sqrt)];
.[1:] | {arms:(group_by(.[2]) | map([.[0][2],length,(map(result)|add),(map(.[4])|add/1e9),(map(.[5])|add/1e6),(map(.[6])|add),(map(.[7])|add)])),value:delta("value"),policy:delta("policy")}
' "$g/games.tsv"
```

| Arm | Wins / 64 | Native CPU s | Peer CPU s | Ratio | Overrides / eligible | Contradictions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Visits | 31 | 32.933 | 36.123 | 0.912 | — | 1 |
| Value | 27 | 30.935 | 34.386 | 0.900 | 224/434 | 1 |
| Policy | 26 | 38.466 | 41.483 | 0.927 | 249/562 | 2 |

All 192 games were decisive and replayed after extracting
`matches.tar.gz`. Every seat and winner matched its paired receipt.
Run `target/release/porygon verify DIR` on each of the 24 extracted
directories. Process CPU and override counts come from the original
logs. All warning cases stayed in the denominator.

**Retain Visits.** Value minus Visits was −6.25 percentage points
with paired standard error 6.64 points. Policy minus Visits was
−7.81 points with standard error 7.81 points. All three spending
ratios missed the 0.95–1.05 tolerance on busy macOS arm64. The
screen cannot establish a strength difference at matched CPU. With
only 13 contributing training seeds, two judges that change roughly
half the eligible decisions and no demonstrated improvement, neither
model qualifies to teach a second generation. Check held-out preference
prediction and spending before scaling this training recipe.

## Out-of-training preference check

Use d33a4d1 for the exact model fits above because their identities
include source bytes. With the subsequent scoring probe, replay the
123 transfer roots from v7-0-visits. The models were frozen before
this check. The development ledger was previously analyzed and is
disjoint from fitting. This is not a blind promotion holdout.

Score each action by the mean terminal score over the eight Visits
trials. Leader advantage equals leader score minus runner-up score.
An override changes the estimated score by the negative advantage.
Measure regret relative to whichever candidate has the higher sample
mean, retaining ties as zero. Average gain within each team seed
before computing the mean and its standard error across 16 seeds.

```sh
for arm in policy value; do
    "$s" score-search "$g/$arm.txt" "$e/transfer.tsv" "$r/matches/v7-0-visits" > "$r/$arm-holdout.tsv"
    cmp "$r/$arm-holdout.tsv" "$g/$arm-holdout.tsv"
    jaq --from tsv -s '
def avg: add/length;
.[1:] | (group_by(.[1]) | map(map(-.[2]*.[3])|avg)) as $d |
($d|length) as $n | ($d|avg) as $m |
{n:length, changed:(map(.[3])|add), ties:(map(select(.[2]==0))|length),
 leader_wrong:(map(select(.[2]<0))|length),
 judge_wrong:(map(select(.[2]*(1-2*.[3])<0))|length),
 regret:(map([0, -.[2]*(1-2*.[3])]|max)|avg),
 leader_regret:(map([0,-.[2]]|max)|avg),
 seeds:$n, gain:$m, se:($d|map((.-$m)*(.-$m))|add/($n*($n-1))|sqrt)}
    ' "$g/$arm-holdout.tsv"
done
```

| Rule | Overrides / 123 | Errors / 61 decisive | Mean regret per root | Seed mean gain ± SE |
| --- | ---: | ---: | ---: | ---: |
| Visit leader | 0 | 28 | 0.04675 | 0 |
| Policy | 63 | 30 | 0.04472 | −0.00554 ± 0.01068 |
| Value | 56 | 33 | 0.05488 | −0.00685 ± 0.00849 |

The other 62 roots tied. Policy slightly reduced pooled regret while
its equal-seed gain was negative. Neither judge improved both measures.
These are outcomes under the sampled continuations. They do not
estimate the impact of using the judge at every subsequent decision.
Keep both frozen models as rejected controls.

## Fresh beliefs on reversals

Reconstruct the eight roots where the two eight-trial Visits runs
both had nonzero margins with opposite signs. Start two additional
reuse filters from preview, conditioning each on the same visible
frames and own choices. For each player's agent stream XOR the match
seed with k shifted left 60 bits, k = 1 or 2 for the two filters.
Keep the original pair fixed. Use k = 3 or 4 for each eight-trial
continuation stream and also XOR the request number shifted left 32.
Root replies still come from Student32. Recheck the original
Student32 scores and all 32 source games. Missing particles yield
an unsupported result, never a draw.

```sh
"$s" redraw "$e/stability.tsv" "$r/matches/v7-1-visits" > "$r/redraw.tsv"
jaq -Rs 'def m: if .=="unsupported" then null else explode | [range(0;16;2) as $i | .[$i]- .[$i+1]]|add end; split("\n")[1:-1]|map(split("\t")|[.[1],(.[2],.[3],.[5],.[7]|m)])' "$e/redraw.tsv"
```

The [ledger](../probes/search/evidence/paired/redraw.tsv) retains
both original visits strings and the two fresh particle counts and
score strings. The command prints seed and four doubled margins.
Of 16 fresh pools, one was empty and 15 had three particles.
Those 15 completed 240 terminal branches. Visits used 338.694
process CPU seconds over 16567 decisions on busy macOS arm64.

Of eight roots, both fresh runs favored the visit leader on three.
One reversed, three had one tie and one lost support in one run.
All four jointly decisive roots came from seed 324403220. The
observations cannot justify a learned tie-break across teams. Keep
the leader on weak evidence. These selected cases also vary battle
luck and search randomness, so they do not isolate particle effects.

## Selective overrides

Keep the visit leader on disagreement. Switch to the runner-up only
when both generation-one judges choose it. This uses their decisions
alone. The recorded Visits continuation scores are evaluation labels
and cannot gate an override. The 123 roots are disjoint from fitting
but were analyzed before choosing this rule.

```sh
cat "$e"/generation1/*-holdout.tsv | jaq --from tsv -s '
def avg: add/length;
map(select(.[0]!="root")) | group_by(.[0]) |
map(if length!=2 or .[0][:3]!=.[1][:3] then error("mismatched root") else
 [.[0][1], .[0][2], .[0][3]*.[1][3]] end) |
(group_by(.[0]) | map(map(-.[1]*.[2])|avg)) as $d |
($d|length) as $n | ($d|avg) as $m |
{roots:length,changes:(map(.[2])|add),better:(map(select(.[2]==1 and .[1]<0))|length),
worse:(map(select(.[2]==1 and .[1]>0))|length),seeds:$n,gain:$m,
se:($d|map((.-$m)*(.-$m))|add/($n*($n-1))|sqrt)}
'
```

The rule changed 45 decisions. Nine improved, eleven worsened and 25
tied. The equal-seed gain over keeping the leader was −0.00314 with
standard error 0.00522 over 16 seeds. Do not promote this rule or
spend another competitive window testing it.

## Matching the first reply to Visits

The earlier experiment used Visits after a Student32 reply. To
measure the effect of the policy that would consume the labels, use
Visits22k for shortlisting, the opposing reply and both sides of
every continuation. Use the [two archived v7 windows](arena.md#matched-v7-development-baseline)
as development positions only. Reserve all 128 team seeds beginning
at 360448000 for fitting and all 128 beginning at 363724800 for
testing. Never use the archived winner to train the judge.

Reconstruct two independent Reuse filters per Visits game from
preview using the player's registration, observations and choices.
At the first move request with two nonempty pools, a close top pair
under a new Visits search and both choices available in every particle,
compare the leader to the runner-up. Continue replaying the original
tape to verify the outcome. Record request zero for no eligible root.
This selects early supported decisions and gives at most one row per
seat per team seed. The two filters can still draw the same sets.

Draw eight paired trials per filter. Within a trial use the same
hypothetical parent, battle draw, Visits reply and cloned initial
policy stream for the two choices. Across filters use independent
trial streams. Use the player's agent stream with seed XOR (k shifted
left 60 bits) for filters 1 and 2, shortlist 3, trials 4 and 5.
Each decision retains the 60 ms sample start cutoff. Each sample
retains the alternating iteration budget. Reject an unfinished branch
or a tape mismatch. Use a complete block as the unit of publication.

From the root, build the probe as above. Run a block at each offset
0, 8, …, 120 from each start with up to four concurrent workers.
Use an unused output path per block. Concatenate in increasing seed
order with one header per window. Donor search is stochastic.
The TSV records the menu indices, both lists of visits and return
sums in sample order and eight doubled score pairs per filter.
The leader score comes first. Preserve the raw rows when refitting.

```sh
"$s" reanalyze "$((first+offset))" 8 >"$out.partial" 2>"$out.log" && mv "$out.partial" "$out"
```

Measure preference agreement as the product of the signs of the
two eight-pair margins. Keep ties at zero. For the prediction test
score the difference from always keeping the visit leader, using
the mean of all 16 paired outcome differences. Average within each
team seed and report the standard error over seeds. Publish counts
for exclusions, ties and switches. Keep the two windows disjoint.
Require positive held-out evidence before a competitive screen.

### Predicting the benefit of the runner-up

Freeze one predictor before generating the second window. Fit on
360448000–360448127, evaluate once on 363724800–363724927. Use
the runner-up score minus the leader score, averaging 16 paired
trials. Keep every eligible seat equally weighted in fitting. Fit
an intercept and ten standardized features by least squares with
penalty 20 times the sum of squared slopes. Use population standard
deviations from training, with scale one for constant features.

Use the log ratio of summed visit shares, the difference of average
sample values, the difference of the worst sample values, the
population standard deviation of per-sample differences, the fraction
of samples won on value with half for ties, and the difference of
visit-weighted values. Include four differences of action indicators
for switching, using Tera, positive priority and status. Each contrast
takes the runner-up first. No filter counts, hidden sets, observations
after the choice or terminal labels enter the feature vector.

Override only if the predicted benefit exceeds 0.02. Count missing
roots and retained leaders as zero gain. Average over both seats
within each of the 128 evaluation seeds. Invert the same 99 equally
weighted bets as the transfer test for a one-sided 95% lower bound.
At null mean d the bet fractions are k / (100 × (1 + d)) for k from
1 to 99. Require a positive lower bound. Report agreement and
prediction error descriptively. A pass justifies a fresh live screen
only. The trial responses use hypothetical teams and one intervention
per eligible game.

Use the complete TSVs in training then test order.
Generation used 3083f1b and the predictor
was declared in 81860d9. The scorer reconstructs each original game
and both filters to validate feature inputs, legal candidates and
support. It checks schedule, visit budgets and score encoding. A
stochastic shortlist, the absence of an eligible root and the
counterfactual outcomes cannot be independently regenerated from the
original tape alone. Preserve the exact TSV files.

```sh
data=probes/search/evidence/paired/on-policy
"$s" learn-visits "$data/train.tsv" "$data/holdout.tsv"
```

The command reports the intercept and slopes in the feature order
above, transformed back to the original scale. It exits 1 after the
report if the test lower bound is nonpositive. The agreement statistic
averages over eligible seats within contributing seeds. The primary
benefit statistic averages over all seeds and seats.

### All-Visits results

**Keep Visits.** The [raw paired trials, resource ledgers and fitted coefficients](../probes/search/evidence/paired/on-policy)
cover every scheduled game. The two windows yielded 424 eligible
roots and 6784 pairs of completed hypothetical battles. Both scoring
builds reproduced the estimates byte for byte from the recorded rows.

| Window | Roots / 256 | Contributing seeds | Opposite / tie / same | Signed agreement ± SE | Worse / tied / better overrides |
| --- | ---: | ---: | --- | --- | --- |
| Fit | 206 | 122 | 38 / 105 / 63 | 0.11475 ± 0.04827 | 12 / 7 / 20 |
| Holdout | 218 | 122 | 35 / 119 / 64 | 0.15164 ± 0.04466 | 15 / 9 / 31 |

Agreement is positive on average, with at least one tied filter on
119 of the 218 test roots. Ridge reduced training RMSE from 0.177686
to 0.171747 versus predicting zero. Held-out RMSE rose from 0.176218
to 0.177132. Across **all 128 test seeds** the predicted overrides
gained 0.011719 (SE 0.006014) in simulated terminal score with
one-sided 95% lower bound **−0.025201**. The predeclared rule fails.
The positive point estimate cannot establish stronger live play or
a compounding improvement. No second generation was trained on it.

| Window | Decisions | Searched | Fallback | Iterations | Partial | Decision CPU s | Process CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fit | 291193 | 277440 | 4194 | 6120034000 | 286 | 6304.324 | 6338.79 | 37568512 |
| Holdout | 321657 | 303104 | 6859 | 6620201000 | 9457 | 9185.192 | 9230.16 | 34144256 |

The same cutoff more often limited work in the second window on
the busy M5 Max, including eight shortlisted roots compared with
zero during fitting. Keep these trials in the estimates. The counts
cover shortlisting, replies and continuation decisions. Forced
choices can return without a search or fallback. The unobserved
hypothetical sets, stochastic searches, partial work and restriction
to close supported pairs all limit interpretation.

## Distilling the complete Visits policy

Freeze the first generation at the [v9 spending control](arena.md#matched-v9-development-baseline).
Run Paced Visits with 11 fixed batches on **both** sides of each
fresh Sets game, including the opening. The same engine chooses the
action, replies and all continuations. No branch follows Student32.
Collect the per-sample root counts over the whole visible menu and
the terminal outcome. Retain forced decisions, unsupported roots,
short searches and refusals in the game record. Checksum the record,
replay the decisions and check the reported winner and turns.

Reserve four smoke games at 442368000. Fit on 2048 games at
445644800 and score once on 512 games at 448921600, using one game
per seed with independent agent streams. Reject shared team rosters
between draws or with the 4096-team prior. Neither actual nor sampled
hidden sets, opponent requests or the outcome enter the model.
Use the existing observation-only Student features,
16 hidden units, fixed initial weights, shuffle sequence and 12 passes.
Train two otherwise identical policies. The soft target averages the
normalized visit distributions with equal weight per completed sample.
The hard target is the action played. Fit on representable move and
forced-switch menus with at least two choices and a successful search.
Keep zeros on all shown options that received no visits. Preview has
no Student features. Report exclusions.

For each held-out game average the full teacher mass on each policy's
chosen action over eligible roots of both seats. Compare each fitted
policy to Student32 and Exchange48 on the same roots. For games with
no eligible decisions take zero difference. Use the 99-bet lower
bound at threshold 80 for four one-sided comparisons. A candidate
must beat both controls. If both pass prefer the one with more held-out
mass, breaking ties toward the soft target. Also report top-choice
agreement. This measures imitation only. Evaluate any use of the model
to allocate search on fresh games, including an allocation control
without the model, before considering a second generation.

### Replaying a distillation block

Build the search probe from the collection revision. Its identity binds
the Visits source, fallback, probe manifest, collector and runner.
One line per game holds a checksum, seed, outcome, turns, accepted
decision count and all agent calls in order. A call holds the seat,
canonical action, process nanoseconds and comma-separated visit counts
in visible slot order. Semicolons separate samples. Preview columns
correspond to lead slots 1 through 6. A leading minus marks a forced
choice or fallback and excludes any unfinished root from training.
The checksum binds the exact accepted action shard and the trace,
including retries. Verification uses the visible menu on each call,
checks sample totals and the chosen maximum, and replays to termination.
Search uses a clock and private random draws. Retain the original
traces to reproduce training.

```sh
cargo build --locked --offline --release --manifest-path probes/search/Cargo.toml --target-dir target/search --bin porygon-search
s=target/search/release/porygon-search
"$s" distill collect 442368000 4 > smoke.tsv 2> smoke.log
"$s" distill collect 445644800 32 > first.tsv 2> first.log
"$s" distill fit train.tsv test.tsv models
```

For the full run, collect blocks of 32 at each start plus 32 times the
block index. Concatenate the 64 training blocks and 16 test blocks
separately in seed order. Publish only completed blocks. An interrupted
collector discards the in-memory block. Use an absent output directory
for fitting. Both fits must read the same training corpus. The scorer
returns per-game costs, shares and agreement alongside the two models
and the four simultaneous lower bounds.

### Full-policy results

**Select the soft model for a fresh search-allocation experiment.**
At 1ccbe77 both models beat each frozen control on held-out teacher
mass. The small soft versus hard difference decided selection by the
frozen rule. There was no test of superiority between the two fits.
No game-strength comparison entered the selection.

| Policy | Mean teacher mass | Top action matches | vs Student32, lower | vs Exchange48, lower |
| --- | ---: | ---: | ---: | ---: |
| Soft | 0.298096 | 13642 (51.57%) | +0.020217, +0.007626 | +0.035426, +0.022505 |
| Hard | 0.297308 | 13610 (51.45%) | +0.019429, +0.006850 | +0.034638, +0.021736 |
| Student32 | 0.277879 | 12244 (46.29%) | | |
| Exchange48 | 0.262670 | 10433 (39.44%) | | |

The split check found 9224 distinct rosters including the prior
and smoke draw. All 2560 measured games completed and replayed.
The 101349 training and 26451 evaluation targets cover every searched
non-preview root. Coverage excludes fallback and forced actions.
The calls include retries. Unknown item projections count repeated
hypotheses. Mass averages games equally. Top action matches pool
eligible calls. Each test game contributes one paired difference.

| Split | Calls | Previews | Forced | Fallback | Samples | Iterations | Short roots | Unknown items | Decision CPU s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Train | 110996 | 4096 | 3256 | 2295 | 527212 | 2591283000 | 11 | 46868 | 2663.910 |
| Test | 28759 | 1024 | 914 | 370 | 137364 | 682625000 | 10 | 12487 | 689.969 |

Six workers interleaved four successive fit blocks and one test
block, repeating 16 times on a shared macOS arm64 M5 Max. The
collection used 588.98 s elapsed, 3367.23 s process CPU and at most
32817152 bytes child RSS. The fit and comparison used 8.09 s CPU
and 420872192 bytes peak RSS. These measurements include replay.

The [archive](../probes/search/evidence/distill) includes original
traces, block counters, per-game costs, models, decisions summarized
by game and paired estimates. On the collection revision, use a fresh
directory for uncompressed data. The smoke games are separate.

```sh
r=probes/search/evidence/distill
for split in train test; do
  gzip -dc "$r/$split-traces.tsv.gz" > "$TMPDIR/$split.tsv" || exit 1
done
"$s" distill fit "$TMPDIR/train.tsv" "$TMPDIR/test.tsv" "$TMPDIR/fit" || exit 1
for file in hard.txt soft.txt train.tsv test.tsv scores.tsv comparison.txt; do
  cmp "$TMPDIR/fit/$file" "$r/$file" || exit 1
done
```

All six outputs reproduced byte for byte. Corrupting the first
checksum rejected the fit before any output directory was published.

## Allocating the last two samples

On the first 128 training games, 6236 non-preview roots had five
samples. On 1758, the first three samples agreed on their leader
with at least 40% mean visit support. On 1684 of these both remaining
samples selected the same leader. This descriptive calculation used
the first visible slot for ties. Live selection uses the donor menu's
last maximum as in Visits.

Use `PORYGON_SEARCH=confidence-visits` to stop after those three
samples, or `distilled-visits` to additionally require agreement
from the [selected soft model](#full-policy-results). The model uses
only its own view and visible menu. It can veto an early exit.
It never replaces the search decision. Each early exit saves one
pair of fixed samples. The next non-preview decision that continues
past five samples may spend one saved pair on fresh determinizations.
Charge the pair at the sixth sample, keep the existing 60 ms cutoff
on starting another sample and discard remaining credit at the next
preview. The arena runs one game per agent at a time.

### Allocation calibration and live screen

Append `:N` to either allocation policy to use the same division of
fixed work as `paced-visits:N`. At 375e45e, the default 11 fixed
batches used in training exceeded v9 CPU by 8.69% for the unchanged
control and 9.70% for confidence alone. The learned arm spent 3.17%
more than v9. Repeating with **ten** batches put all three arms
within 5% of their respective rival. Keep the fitted model unchanged.
This is a transfer test across a small change in work per decision
within the same search policy.

The two [calibration runs](../probes/search/evidence/allocation) used
the same 32 paired seeds at 458752000 against v9 and 462028800 against
Simple. Each arm played 64 games per opponent per setting. All 768
games replayed. Retire the draws. Scores do not enter selection.

| Fixed batches | Policy | V9 window native / rival CPU s | Simple window native CPU s |
| ---: | --- | ---: | ---: |
| 11 | Visits | 45.747 / 42.089 | 30.311 |
| 11 | Confidence | 48.571 / 44.278 | 29.914 |
| 11 | Distilled | 43.848 / 42.501 | 29.228 |
| 10 | Visits | 43.790 / 43.343 | 27.558 |
| 10 | Confidence | 46.188 / 45.502 | 28.819 |
| 10 | Distilled | 48.197 / 46.180 | 28.377 |

Freeze a six-worker screen with 32 blocks in each of four windows.
Use 16 pairs per block against v9 at 465305600 and 468582400, then
32 per block against Simple at 471859200 and 475136000. Interleave
all four windows by block index. Start with Visits, confidence and
distilled in that order, rotating left by block plus window index,
both zero-based. Keep the original prior, both seats, 5 ms rival
samples and 250 ms caps. Every policy uses ten fixed batches, with
the first two fixed budgets 4000 and 3000 and the last 3000. At a
qualifying stop the last two can be reassigned once in the same game.

Require replay of all 18432 games and roster separation from the prior,
smoke, fit, validation and calibration draws. For each v9 window require
each policy's total decision CPU within 5% of the matched opponent.
On both opponents require each adaptive arm within 5% of Visits in
each window. Game length can change spending. Simple's clock is wall
time. Pool the two windows per opponent, compare seat-averaged scores
within draw with half for draws, and require the distilled arm to beat
both alternatives against both opponents using 99-bet lower bounds at
threshold 80. Reject missing or failed blocks. A pass warrants fresh
replication only. Keep training and promotion holdouts separate.

Rebuild the search binary at bafa8c5 with the [v9 setup](arena.md#internal-actions-and-v9).
For each block use `out=$root/a00-base` through `$root/d31-distilled`
with the zero-padded block index and one of `base`, `confidence` or
`distilled`. Set `mode` to `paced-visits:10`, `confidence-visits:10`
or `distilled-visits:10` respectively. Use `v9:$PRIOR` or `simple`
as the opponent. The parent logs provide per-decision CPU nanoseconds
and the rival's microseconds per game.

```sh
PORYGON_SEARCH="$mode" "$s" projection "$peer" 5 250 "$((start+size*i))" "$size" "$out" 2>"$out.log"
porygon verify "$out"
LC_ALL=C awk 'BEGIN{OFS="\t";print "seed","seat","winner","native_ns","rival_us"} /^projection_cpu_ns /{cpu+=$2} / turns native_wall_us=/{split($7,t,"=");print $1,$2,tolower($3),cpu,t[2];cpu=0}' "$out.log" >"$out/cpu.tsv"
```

After replay verification run `cargo run --release --offline --locked -p porygon --example transfer -- allocation "$root"`.
The checker regenerates the roster keys and binds the two seat outcomes
and clocks to every shard, policy, adapter, budget and seed. A nonzero
exit after the four comparisons records a failed screen.

### Allocation results

**The screen failed.** At bafa8c5 three blocks stopped early.
All 18372 completed [games and CPU receipts](../probes/search/evidence/allocation/paired.tar.gz)
replayed from the extracted archive including the 36 games in partial
blocks. No replacement games ran. The checker found 15496 distinct
rosters including prior and retired training draws, then rejected
the first missing block receipt.

| Block | Games | First failure | Cause |
| --- | ---: | --- | --- |
| a14-confidence | 3/32 | 465305825 P2 | [Eiscue assertion](arena.md#v10-and-successive-ice-face-changes) at rival request 31 |
| b04-base | 16/32 | 468582472 P1 | Native wall cap |
| b04-distilled | 17/32 | 468582472 P2 | Native wall cap |

The two wall failures occurred in the same second. Last decisions
used 40.148 and 43.381 ms of process CPU respectively. That does
not explain the 250 ms wall timeouts. The [block ledger](../probes/search/evidence/allocation/paired.tsv)
includes all attempted native work. Each `cpu.tsv` and rival clock
includes completed games only. The [failure ledger](../probes/search/evidence/allocation/failures.tsv)
separates the unfinished attempts. Across 384 blocks the six-worker
run took 2500.96 s and used 14515.10 CPU s on a busy M5 Max, with
peak child RSS 88047616 bytes.

For diagnosis only, exclude a14 and b04 in **all** arms. These
post hoc counts show no consistent advantage for the learned veto.
Several v9 CPU ratios also missed the lower spending limit of 0.95.
All three arms used ten fixed batches.

| Window | Games per arm | Points, Visits / confidence / distilled | Native CPU s, same order | Ratio to v9 |
| --- | ---: | --- | --- | --- |
| a | 992 | 466 / 474 / 457 | 668.704 / 657.492 / 655.900 | 0.947 / 0.923 / 0.941 |
| b | 992 | 469 / 444 / 442 | 654.861 / 642.747 / 664.812 | 0.956 / 0.937 / 0.959 |
| c | 2048 | 1742 / 1747 / 1743 | 1021.583 / 978.243 / 1009.827 | Simple |
| d | 2048 | 1700 / 1722 / 1730 | 981.672 / 950.056 / 952.966 | Simple |

```sh
a=probes/search/evidence/allocation
mkdir "$TMPDIR/allocation"
tar -xzf "$a/paired.tar.gz" -C "$TMPDIR/allocation"
printf '%s\n' "$TMPDIR/allocation/"* | xargs -n1 porygon verify
target/release/examples/transfer allocation "$TMPDIR/allocation"
```

Expect the last command to exit nonzero on `a14-confidence`.
Keep Visits unchanged. Retire all four windows including the
unplayed tails.

## Forecasting the Visits outcome

Use the complete self-play traces collected at 1ccbe77. Keep the
2048/512 split and the 4096-team observation prior. The 512 games
already scored imitation, so this is a development test. Replay
every seat and validate the original game checksum before accepting
its final outcome. Score both seats at all non-preview requests
except private updates after a refused action. Count unavailable
projections separately. A game with no scorable positions fails.
Draws count half. The label is the actual terminal result of Paced
Visits with 11 fixed batches on both sides.

Use one independently seeded projection per request, shared between
models, sampled before replaying the choice. Inputs are differences
between the two projected sides, including the donor evaluation,
remaining health and bulk, speed, boosts, status, screens, hazards
and offense against each surviving target. The type, speed and power
features approximate tactical pressure. They are not damage rolls.
Compare the 32-feature logistic model to both the donor's sigmoid
scale applied to its absolute evaluation and a logistic calibration
of that evaluation alone. The donor actually searches using changes
relative to the root. This test only measures position forecasts.

Each game contributes unit total weight to fitting and evaluation.
Fit without an intercept, with quadratic penalty `2I` in the normal
equations and at most ten Newton steps. Require strictly positive
paired lower bounds on both reductions in mean squared probability
error at threshold 40 in the 99-bet test. Report the standard error
across games. Freeze the model before reading the evaluation traces.
Require independent testing on fresh trajectories before live use.

```sh
e=probes/search/evidence
for set in train test; do
  gzip -dc "$e/distill/$set-traces.tsv.gz" > "$TMPDIR/$set.tsv"
done
"$s" distill value "$TMPDIR/train.tsv" "$TMPDIR/test.tsv" "$TMPDIR/value"
```

### Value calibration in self-play

At 7d15139 the [fixed model and per-game losses](../probes/search/evidence/value)
reproduced byte for byte on two fits. All 2560 games passed replay.
The trainer projected 104506 fitting requests and 27368 test requests.
It could not project 2394 and 367 respectively. Unknown item warnings
covered Light Clay, Leppa Berry and Scope Lens. Both comparisons used
the same states, including those warnings.

| Scope | Absolute donor | Recalibrated donor | Visits value |
| --- | ---: | ---: | ---: |
| 2048 training games | 0.169504 | 0.167962 | 0.149013 |
| 512 test games | 0.164264 | 0.163603 | 0.147998 |

The Brier reduction against the recalibrated donor was 0.015606
(SE 0.003647, simultaneous lower bound 0.002115). Against the raw
scale it was 0.016267 (SE 0.003931, lower bound 0.002375).
Neither comparison measures move quality.

### External value check

Freeze `value/value.txt` from the preceding fit. Use the two
[preassigned v10 windows](arena.md#v10-mixed-budget-calibration).
At each non-preview, non-retry Porygon request, draw one projected
position as above, indexing by request number. Use identical inputs
and the same two controls. Exclude the rival's requests. Score each
game separately, average the two seats within the seed, and require
positive 99-bet lower bounds at threshold 40 for both reductions in
Brier loss over the 512 pairs. Require both complete windows, full
replay and rosters disjoint from training and the prior. CPU matching
is a separate test of the competitive baseline. This transfer test
uses ten batches against Foul Play after training on eleven-batch
self-play. A pass licenses a live research screen only.

### External forecast results

All [1024 trajectories](../probes/search/evidence/value/v10) passed
replay. Of 27698 eligible Porygon requests, 27069 produced a shared
projection. The frozen weights reduced Brier loss on these requests
with equal game and seed weights. Each bound accounts for the two
predeclared controls. The gain is the control loss minus model loss.

| Predictor | Loss | Gain | Paired SE | Lower bound |
| --- | ---: | ---: | ---: | ---: |
| Absolute donor | 0.178965 | 0.022717 | 0.002780 | 0.010385 |
| Recalibrated donor | 0.176208 | 0.019960 | 0.002618 | 0.007821 |
| Frozen Visits | 0.156248 | | | |

The [archive check](arena.md#matched-v10-development-baseline)
verifies disjoint rosters including the prior, smoke, training and
test draws. The transfer replay binds projections to the Porygon
seat in each manifest. Observations and legal requests are rebuilt
before submitting the recorded joint actions. Both lower bounds
are positive. A prospective action comparison remains necessary.

```sh
target/release/examples/v4 v10-paced verify probes/search/evidence/v10-paced
"$s" distill transfer "$TMPDIR/forecast"
diff -qr "$TMPDIR/forecast" probes/search/evidence/value/v10
```

## Comparing the two leading moves

On Paced Visits, retain the root positions and opponent visit counts
from the original calls to poke-engine. Consider only the two leading
mapped actions at move or replacement requests. Require the runner-up
to have at least half the leader's support. For each projected position,
combine each candidate with every visited opponent reply. Use the
donor's instruction generator with damage branching, average the
successors using their chance masses, then weight replies by their
root visit counts. Average hypotheses equally. Count terminal outcomes
directly. Preserve the Visits choice if either candidate lacks support
on any sample, reply visits are absent, or a branch distribution fails
validation. Keep the original preview and fallback policies.

Compare the [frozen self-play forecast](#external-forecast-results)
with the recalibrated donor using the same procedure. Replace the
leader only when the runner's expected gain exceeds 0.04 times the
natural logarithm of the leader-to-runner visit ratio. This penalty
ranges from zero on ties to 2.77 percentage points at 2:1 support.
Neither version changes selection, expansion or backup inside MCTS.
The projected replies are hypothetical and simultaneous.

Calibrate `paced-visits:N`, `static-visits:N` and `forecast-visits:N`
against v10 on the same 96 fresh Sets pairs at 498073600 with ten
then eleven fixed batches. Use six workers, rotating that six-arm
order left by block number over twelve blocks of eight pairs.
Choose one common batch count minimizing the worst absolute deviation
of each policy's aggregate CPU ratio from one. Ignore calibration
outcomes. Keep the original 4096-team prior and 5 ms / 250 ms limits.

### Forecast calibration and screen

At db85323 all [1152 calibration games](../probes/search/evidence/forecast/calibration.tar.gz)
replayed. With ten batches the largest absolute deviation from
v10 spending was 1.94%, versus 3.61% with eleven. The
[ledger](../probes/search/evidence/forecast/calibration.tsv)
counts 735 learned overrides and 531 recalibrated overrides at ten
batches. These counts come from separately played games.

| Batches | Visits CPU s / v10 | Recalibrated CPU s / v10 | Learned CPU s / v10 |
| --- | --- | --- | --- |
| 10 | 114.711 / 116.976 | 121.193 / 120.789 | 123.252 / 124.383 |
| 11 | 126.299 / 121.904 | 121.107 / 118.434 | 124.163 / 122.933 |

Freeze ten batches in all arms. Use the [allocation protocol](#allocation-calibration-and-live-screen)
with v10 at 501350400 and 504627200 (512 pairs each) and Simple at
507904000 and 511180800 (1024 pairs each). Use six workers and
32 blocks per window. Interleave all four windows by block, rotating
`base`, `static` and `learn` left by the zero-based block plus window
index. The modes are `paced-visits:10`, `static-visits:10` and
`forecast-visits:10`. Keep 5 ms rival samples and 250 ms per-decision
caps. A complete screen requires 18432 verified games and distinct
rosters across draws including the prior, fit, development, allocation
and v10 schedules.

Require both alternative policies within 5% of Visits CPU in every
window. Against v10 require each policy within 5% of rival CPU per
window as well. After averaging both seats within the seed, pool
the two windows per opponent. Require positive paired 99-bet lower
bounds at threshold 80 for the forecast against both alternatives
on both opponents. A pass warrants fresh independent replication.
Reject incomplete schedules. Keep all failures.

Run `transfer forecast DIRECTORY` on the complete collection after
verifying each block. Use the directory names and CPU columns from
the allocation protocol with suffixes `base`, `static` and `learn`.
The checker expects 22992 distinct rosters across the declared
sources. It checks the original policy, rival and driver identities
against each outcome and clock row. It exits nonzero on incomplete
data, mismatched spending or any nonpositive primary lower bound.

### Forecast screen results

**Retain Paced Visits.** At db85323 all 18432 games completed and
replayed. The [archive](../probes/search/evidence/forecast/paired.tar.gz)
contains 384 blocks. The [work ledger](../probes/search/evidence/forecast/paired.tsv)
includes the original outcomes, work and resource measurements.
Every arm met the spending checks. None of the four paired lower
bounds cleared zero.

| Rival | Visits | Recalibrated | Learned | Learned vs Visits, lower (pp) | Learned vs recalibrated, lower (pp) |
| --- | ---: | ---: | ---: | ---: | ---: |
| v10, 2048 each | 935 | 880 | 933 | −0.098, −4.573 | +2.588, −1.804 |
| Simple, 4096 each | 3448 | 3398 | 3468 | +0.488, −1.678 | +1.709, −0.487 |

| Window | Visits CPU s | Recalibrated CPU s | Learned CPU s | Respective v10 CPU s |
| --- | ---: | ---: | ---: | --- |
| 501350400 | 602.029 | 621.026 | 608.472 | 617.010 / 617.836 / 617.238 |
| 504627200 | 599.093 | 615.445 | 618.472 | 609.613 / 612.718 / 620.991 |
| 507904000 | 862.099 | 880.246 | 880.971 | — |
| 511180800 | 871.078 | 892.580 | 884.252 | — |

The learned model overrode the search action 7262 times on v10 and
9945 times on Simple. One recalibrated comparison on v10 lacked a
complete reply calculation and retained the incumbent. The live
trial kept the [projection limitations](projection.md#interpretation-limits)
and all inference warnings. The six-worker run including opponents
and replay verification used 12834.83 process CPU s. Maximum
individual block peak RSS was 89620480 bytes. This rejects the
one-turn reranker. It leaves open the effect of using the terminal
model during tree search.

Build `transfer` and `porygon` from c2bc7fd. In a fresh directory,
extract the archive, run `porygon verify` on every subdirectory,
then `target/release/examples/transfer forecast DIRECTORY`. Expect 22992
distinct rosters and exit 1 with `matched=true improved=false`.
The search executable had SHA-256
`d8e357aedb74ab3579f5cbb8b31a6fce1a4b36f5c811ecc5c4e69a18c09b084c`.

## Evaluation inside the tree

The pinned donor calls its evaluation directly at the root and
nonterminal leaves. The [terminal forecast](#external-forecast-results)
distinguishes Visits outcomes better on held-out positions. The
[one-turn test](#forecast-screen-results) did not convert that
advantage to a supported win gain. Test whether the choice of
evaluator changes search when every simulation uses it.

The optional [patch](../probes/search/leaf/engine.patch) applies only
to the MIT [poke-engine](../probes/search/LICENSE.poke-engine)
source at bcf13823abc162a608e187b26bbf683f759f385e. Its added entry
point accepts an evaluator, an optional reproducibility seed and
an optional stop signal. Selection, expansion, terminal scores,
visit updates and backup remain upstream. The ordinary entry point
still uses the original evaluator and 1000-iteration stopping rule.
Only the [guarded modes](#interrupting-a-long-batch) supply a stop
signal.
Live games retain stochastic tree sampling and replay the selected
actions. The build verifies the license and exact patched source
blob, and includes that source and the revision in the probe identity.
It uses a new local directory with a separate locked dependency path.
The original checkout, default build, Foul Play and its native roll
helper are unchanged by staging.

From the root with the locked sources already cached, build in a
fresh location. The staging command uses Git, Cargo, jaq and patch.

```sh
export TMPDIR="$PWD/.work/tmp"
manifest=$(probes/search/leaf/stage.sh leaf-run) || exit 1
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cfg porygon_leaf"
cargo test --offline --locked --release --manifest-path "$manifest" --target-dir target/search-leaf --bin porygon-search --test reanalysis -- --include-ignored
cargo build --offline --locked --release --manifest-path "$manifest" --target-dir target/search-leaf --bin porygon-search
target/search-leaf/release/porygon-search --help
```

Use the same five-sample schedule as Paced Visits. The donor
returns `sigmoid(0.0125 × (leaf − root))` at nonterminal leaves.
Pass 80 times the model's logit so that the donor maps the
difference of logits to a score. This preserves its centering
at the root. The resulting search score differs from the model's
absolute probability of winning.

* `paced-visits:10` uses upstream evaluation.
* `scaled-leaf:10` uses the fitted donor slope alone.
* `value-leaf:N` uses the frozen Visits model.
* `blended-leaf:N` averages the unscaled donor evaluation and the
  transformed Visits model before the subtraction.

A preliminary build with the earlier identity scheme completed
64 smoke games on eight pairs at 543948800. Use the new identities
for calibration. Reserve 96 pairs each against v10 at 547225600 and
Simple at 550502400. Use six workers and twelve blocks of eight
pairs per opponent. Alternate opponents by block. Rotate the order
`base10`, `scale10`, `full6`, `blend6`, `full7`, `blend7` left by
block index plus opponent index starting at zero. Retain the
4096-team prior and 5 ms / 250 ms limits. Select the common learned
batch count minimizing the worst absolute fractional deviation in
native spending from Visits for each opponent and from rival CPU
for v10. Ignore outcomes. If necessary recalibrate before a screen.
Keep pilot, calibration and evaluation seeds disjoint.

### First leaf calibration

At 1efc1e6 all [2304 games](../probes/search/evidence/leaf/calibration.tar.gz)
passed replay. The [ledger](../probes/search/evidence/leaf/calibration.tsv)
shows the two six-batch alternatives came closer overall. Their
worst miss was 5.070% versus 9.304% for seven batches. In particular,
on Simple the blend spent 80.013 s to the original's 84.286 s. This
is outside the budget gate. Retain the
[earlier smoke](../probes/search/evidence/leaf/smoke.tar.gz) and its
[work counts](../probes/search/evidence/leaf/smoke.tsv) separately.

| Arm | Native / v10 CPU s | Native CPU s on Simple |
| --- | ---: | ---: |
| Visits 10 | 107.937 / 109.506 | 84.286 |
| Slope 10 | 107.203 / 108.858 | 80.861 |
| Full 6 | 110.753 / 115.108 | 80.390 |
| Blend 6 | 111.045 / 113.680 | 80.013 |
| Full 7 | 117.979 / 114.440 | 86.902 |
| Blend 7 | 111.777 / 108.428 | 86.270 |

Use an additional 128 pairs per opponent at 576716800 for v10 and
579993600 for Simple. Retain the two ten-batch controls and the two
six-batch alternatives. Use the same rotation, sixteen blocks per
opponent and pool CPU with the corresponding first 96 pairs. Require
all pooled ratios within 5% before screening. This second calibration
was selected after the first spending miss. It cannot contribute to
a strength result. On the shared M5 Max the preliminary process used
89.23 CPU s with 84721664 bytes peak RSS and the first calibration used
1902.17 CPU s with 86310912 bytes. The calibration executable SHA-256
was `61b6bff4640eeb6d14314322d7ad45988f0fcf8d0137a67c95bcef7809442350`.

### Fixed batches and odd turns

The [additional calibration](../probes/search/evidence/leaf/additional.tar.gz)
verified all 2048 games. The [block ledger](../probes/search/evidence/leaf/additional.tsv)
records 1810.24 CPU s across the six workers including verification
and peak RSS of 87015424 bytes. The pooled check failed on v10.
The full model spent 94.78% of its opponent's CPU. Do not use the
six fixed batches alone for the head-to-head test.

| Arm | Native / v10 CPU s, 448 games | Native CPU s vs Simple, 448 games |
| --- | ---: | ---: |
| Visits 10 | 271.720 / 275.534 | 192.676 |
| Slope 10 | 271.741 / 271.949 | 191.047 |
| Full 6 | 266.761 / 281.460 | 189.970 |
| Blend 6 | 271.090 / 281.432 | 189.733 |

Keep both ten-batch controls. Use `value-odd:6` and `blended-odd:6`
to add 1000 iterations on sample two when the public turn number
is odd. This keeps both timed samples untouched and needs no
additional RNG or private information. Recalibrate for 128 pairs
at 583270400 against v10 and 586547200 against Simple. Use the same
four-arm order, rotation and six workers. Keep this distinct schedule
separate from the fixed batches. Require spending within 5% of the
original on each opponent and within 5% of v10 CPU in its window.

### Blended leaf screen

At 65fc55b the [odd-turn calibration](../probes/search/evidence/leaf/odd.tar.gz)
replayed all 2048 games. The [ledger](../probes/search/evidence/leaf/odd.tsv)
shows that the full model spent 7.073% more CPU than the Visits
control in its v10 window. It failed calibration even though it
matched its own v10 opponent. The blend and both controls met every
spending check. Advance only the blend. Combined process CPU was
1672.24 s and maximum peak RSS was 89014272 bytes.

| Arm | Native / v10 CPU s, 256 games | Native CPU s vs Simple, 256 games |
| --- | ---: | ---: |
| Visits 10 | 144.649 / 145.134 | 106.907 |
| Slope 10 | 147.449 / 145.810 | 107.954 |
| Full odd 6 | 154.880 / 153.100 | 104.786 |
| Blend odd 6 | 149.743 / 145.074 | 108.178 |

Freeze the calibration executable with SHA-256
`6238dc790ff5b0ab2d0984fb90ca3fcbe94dc3229f5efb9f6e4db352e8df0e78`,
the original 4096-team prior and v10 bridge. Test `paced-visits:10`
(base), `scaled-leaf:10` (scale) and `blended-odd:6` (blend) with
six workers and the same 5 ms sample time and 250 ms cap. Use
553779200 and 557056000 against v10 and 560332800 and 563609600
against Simple. Each window has 32 blocks of 32 pairs. Interleave
windows by block and rotate the three arms left by block plus
window index, both starting at zero.

Require 24576 complete replay-verified games. Use the
[forecast checker](#forecast-calibration-and-screen) criteria including
separate 5% spending checks for every window. Pool both seats per
draw and both windows per opponent. Require positive paired 99-bet
lower bounds versus both controls on each opponent at threshold
160, allowing for both candidate evaluators. Verify each extracted
block with `porygon verify` and run `transfer leaf DIRECTORY`.
Preflight requires 32608 distinct rosters across the learning, prior,
development and screen schedules. Positive results still need fresh
replication before a new generation can use the policy.

### Blended leaf results

Keep Paced Visits. The [archive](../probes/search/evidence/leaf/paired.tar.gz)
at 65fc55b passed all 384 block replays after extraction. The checker
at a32f6ce confirmed 32608 distinct rosters and all twelve spending
checks. It rejected the strength gate. No paired lower bound cleared
zero. Each row gives wins in 4096 decisive games per arm and gains of
the blend in percentage points with simultaneous bounds in parentheses.

| Opponent | Visits | Slope | Blend | vs Visits | vs Slope |
| --- | ---: | ---: | ---: | ---: | ---: |
| v10 | 1885 | 1760 | 1782 | −2.515 (−6.025) | +0.537 (−2.914) |
| Simple | 3424 | 3397 | 3447 | +0.562 (−1.692) | +1.221 (−1.036) |

Against v10 the blend spent 2723.945 CPU seconds for 1.726 billion
iterations versus 2669.020 seconds for 2.372 billion with Visits.
The slope intervention also scored below Visits. The test cannot
separate the cost of fewer iterations from the accuracy of leaf
evaluation. The [block ledger](../probes/search/evidence/leaf/paired.tsv)
includes fallbacks, item warnings, clocks and memory. The combined
run used 3868.47 s elapsed, 22324.87 s user and 218.21 s system
on the shared M5 Max. Peak RSS for the largest process was 90374144
bytes. To check the [paired report](../probes/search/evidence/leaf/results.txt)
use the extraction and verification commands above. A nonzero exit
with matched spending and failed improvement is expected.

## Predicting replies from both players' information

A sampled search gives the simulated opponent our exact team. Test
whether concealing our unrevealed sets improves the reply distribution.
Hold the sampled opponent fixed in five paired worlds. For each world
run 1000 iterations twice with the same donor RNG seed and ordinary
evaluator. For the second search regenerate our six sets independently
from the 4096-team prior subject to the public record. Rebuild HP,
conditions, boosts and move restrictions from that record. Never use
our private menu to filter the masked search. The first search retains
the normal menu filter. This tests information available to a modeled
opponent. Both variants are approximate and neither receives the actual
opposing sets.

Replay the archived Paced Visits traces with their original manifest.
Score both seats on turns 1, 5, 9 and so on, requiring a move request
with at least two shown actions. Generate forecasts before replaying
the rival seat for the label. Identify switches by species and moves
by name and Tera use, independent of roster and move ordering. Track
the union of projected replies. If the actual action is absent its
mass is zero and it still contributes to the multiclass Brier loss.
Split top credit over ties. Record projections without support separately.

Use the 2048 self-play games for fitting. Compare raw opposing visit
shares from each search and two softmax models trained on actual
Visits actions. The control fits the Tera and switch indicators, fraction
of full worlds offering the action, pooled visit share, its square root
and scaled log, fraction of worlds leading the visits and mean score
advantage over the visited average. The second fit adds the five
corresponding search statistics from the masked worlds. Use 24 epochs
in seed order with rate 0.04 divided by the square root of the epoch
and weight penalty 0.0005. Fit only supported labels. No v10 labels
enter either model.

Require at least 90% coverage of selected requests and a forecast for
at least 98% of seed groups on every split. Compare the joint fit with
raw and calibrated full-information replies on the 512 test games and
the 512 distinct v10 seed pairs. Average scored requests within a seed.
Groups with no forecast have zero paired gain and are excluded from
descriptive means. Divide Brier differences by two for the 99-bet
bound and rescale afterwards. Require all four lower bounds positive
at threshold 80. These are development diagnostics on archived games,
with no live strength claim.

```sh
probes/search/leaf/stage.sh predict
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cfg porygon_leaf"
cargo build --offline --locked --release --manifest-path .work/tmp/predict/probes/search/Cargo.toml --target-dir target/search-leaf --bin porygon-search
for split in train test; do
  gzip -dc "probes/search/evidence/distill/$split-traces.tsv.gz" >".work/tmp/predict/$split.tsv"
done
target/search-leaf/release/porygon-search distill replies .work/tmp/predict/train.tsv .work/tmp/predict/test.tsv .work/tmp/predict/output
```

### Reply prediction results

**Three of four lower bounds passed at c64636a.** Concealing our sets
added predictive value against Visits. The extra gain against Foul
Play was smaller and uncertain. Keep the masked fit as evidence only.
The eight-feature fit using the ordinary searches reduced raw Brier
loss substantially on both opponents, so it is the cheaper candidate
for a separate policy experiment. That comparison is exploratory.

| Population | Forecasts / eligible | Actual absent | Full loss | Public loss | Calibrated full | Both |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Fit](../probes/search/evidence/replies/train.tsv.gz) | 22991 / 23870 | 284 | .725990 | .723573 | .463550 | .428604 |
| [Visits](../probes/search/evidence/replies/test.tsv.gz) | 6043 / 6175 | 83 | .727254 | .726009 | .458209 | .425407 |
| [V10](../probes/search/evidence/replies/v10.tsv.gz) | 5915 / 6179 | 64 | .728733 | .729973 | .524852 | .518202 |

| Test | Both vs full gain / lower | Both vs calibrated gain / lower |
| --- | ---: | ---: |
| Visits | .301847 / .269631 | .032802 / .006949 |
| V10 | .210532 / .178103 | .006650 / −.018906 |

Every seed group had forecasts. Preflight found 10248 distinct
rosters including the prior, smoke and v10 sets. The
[report](../probes/search/evidence/replies/comparison.txt) includes
top action agreement, probability assigned to the accepted action
and digests over the tapes, keys, labels and feature rows. The
[model](../probes/search/evidence/replies/model.txt) stores the
calibrated and joint coefficients in separate columns. On the busy
M5 Max the process used 530.77 CPU s and 89702400 bytes peak RSS.
The donor emitted 19408 Light Clay, 3536 Leppa Berry and 416 Scope
Lens warnings across repeated projections. The staged executable
SHA-256 was `639fb4e3f179a23578e2ccb48ef977c04caccb4e35c87aaa2a154d558d144d04`.
Reproduce at c64636a with the commands above. Compare all output files
after decompressing the three tables. Interchanging the two input
files failed before publication.

### Restricting sampled replies

In the staged build only, `raw-replies:N` and `fitted-replies:N`
first run 1000 ordinary iterations in each of five sampled worlds
on normal move requests. Aggregate the opponent visits across
the worlds. Use the raw distribution or the frozen full-information
column of the [reply model](../probes/search/evidence/replies/model.txt).
For each world divide each available action's probability by the
fraction of worlds offering it. Retain the shortest descending prefix
covering 85% of the resulting mass, all cutoff ties and every local
visit leader. This heuristic conditions on availability alone.

Search each original root again with its restricted opponent menu.
The first and third follow-ups have 5 ms timers. Divide N fixed
1000-iteration batches among the other three as in Paced Visits.
Each initial search has one vote and each completed follow-up has
three, distributed by normalized own visits. After 60 ms start no
further searches. An incomplete first pass uses only the votes
collected. Keep the original Paced Visits 10 for preview and forced
switches and the same Exchange48 fallback. `reply_options OLD NEW`
records the number of opponent choices before and after filtering.
The donor selection, expansion, evaluation and backup are unchanged.

[Smoke](../probes/search/evidence/replies/smoke.tar.gz) at 609484800
verified 24 games on four shared v10 pairs. The
[ledger](../probes/search/evidence/replies/smoke.tsv) counted 6959
of 9183 reply options kept with raw visits and 3641 of 13481 with
the fit. These are different live trajectories. Neither rate measures
whether the realized reply remained available.

Freeze the staged executable with SHA-256
`cd3b840b7bd51142cc34ef12110c1c0bbec020c4db565f2aac9f613036a4fe91`.
Use the [reply build](#predicting-replies-from-both-players-information)
and the v10 environment with the frozen 4096-team prior. Calibrate
`paced-visits:10`, `raw-replies:5` and `fitted-replies:5` as base,
raw and fit. Use 256 paired draws each against v10 at 612761600
and Simple at 616038400, 5 ms samples and a 250 ms cap. Alternate
windows per block of 32 pairs, rotate arms left by block plus
window index from zero and run six workers. Require native CPU
within 5% of base on each rival and within 5% of external process
CPU against v10. Count all search passes. Keep calibration separate
from strength screening.

### Reply calibration and live screen

At 3f5e33b all 3072 [calibration games](../probes/search/evidence/replies/calibration.tar.gz)
replayed. The [ledger](../probes/search/evidence/replies/calibration.tsv)
includes the extra passes and retained option counts. All spending
checks passed. Fit was 4.82% above base against v10 and 4.76% above
base against Simple. Total process CPU was 2957.16 s with peak RSS
88080384 bytes for the largest process on the shared M5 Max.

| Arm | Native / v10 CPU s, 512 games | Native CPU s vs Simple, 512 games |
| --- | ---: | ---: |
| Base | 343.894 / 355.795 | 254.575 |
| Raw | 350.631 / 356.561 | 257.988 |
| Fit | 360.462 / 370.230 | 266.692 |

Freeze all three modes and budgets, the staged binary and the prior.
Run the same rotation and six workers with four windows a through d
in order, each 32 blocks of 32 pairs. Start at 642252800 and
645529600 for v10 and 648806400 and 652083200 for Simple. Use
the [leaf screen](#blended-leaf-screen) block and CPU receipt layout.
Keep every loss and refusal. Reject any incomplete sample, failed
replay or missed CPU gate per arm and window. Use one paired score
difference per team draw, averaged over both seats, combining both
windows per opponent. Require positive simultaneous one-sided 95%
lower bounds for fit over both controls against each opponent. Use
threshold 80 for these four development comparisons. Check the
extracted archive with `transfer replies DIRECTORY`. This is a
screen. Promotion requires independent replication.

### Reply screen results

**The fit gained 9.84 percentage points against v10. The screen
failed.** On the first window it spent 5.48% more CPU than base,
above the 5% limit. Both gains against Simple were negative. All
six external spending checks passed. Keep the result as a hypothesis
about opponents that use search. The fit learned only from Visits
actions in the existing self-play archive.

| Opponent | Base points | Raw points | Fit points | Fit vs base, pp / lower | Fit vs raw, pp / lower |
| --- | ---: | ---: | ---: | ---: | ---: |
| v10 | 1928 | 1821 | 2331 | +9.839 / +6.544 | +12.451 / +9.092 |
| Simple | 3514 | 3494 | 3479 | −0.854 / −3.063 | −0.366 / −2.602 |

Each cell contains 4096 games. The paired [results](../probes/search/evidence/replies/results.txt)
use 2048 team draws per opponent. All 24576 [archived games](../probes/search/evidence/replies/paired.tar.gz)
replayed. The [work ledger](../probes/search/evidence/replies/paired.tsv)
records two passes per sampled world when the budget allowed.
Against v10 the fit retained 1148653 of 4363668 reply options.
Raw retained 3232309 of 4179843 on its own paths. The fixed
3f5e33b release ran on the shared M5 Max for 3855.66 s, consuming
22544.51 CPU s with peak process RSS 92930048 bytes.

| Window | Base CPU s | Raw CPU s | Fit CPU s | Fit vs base |
| --- | ---: | ---: | ---: | ---: |
| a | 1321.397 | 1361.915 | 1393.824 | +5.48% |
| b | 1324.239 | 1359.104 | 1360.343 | +2.73% |
| c | 940.350 | 962.940 | 979.548 | +4.17% |
| d | 958.702 | 968.911 | 1006.142 | +4.95% |

### Matched v10 replication

Test the external hypothesis separately. Preserve the failed
multi-opponent gate. Keep the original 3f5e33b staged release,
`fitted-replies:5`, `raw-replies:5`, v10 environment, 4096-team prior,
block naming, receipt format and rotating order. Give the unrestricted
control an extra 1000 iterations in its fourth world with
`paced-visits:11`. It used less CPU in both earlier windows.
No trajectory, score or action in the replication may change the
fit or the filtering rule.

Use `transfer reserve-replies NEW_FILE` to reconstruct the entire
[challenger reservation](challenger.md) and reject repeated displayed
rosters across that schedule, two reserved joint-search calibration
windows, both reply calibrations and both score windows. Use the
frozen opponent and driver and count every pass and retry. In each
window require **each** native CPU total within 5% of its v10 total,
raw and fit within 5% of unrestricted search, and fit within 5% of
raw. Use 32 pairs per block and a 250 ms cap. For the x calibration
use eight blocks beginning at 796262400. Reserve y at 799539200
for a separate spending confirmation. Calibration may assess costs
only. Use `transfer repeat-cal DIRECTORY` or
`transfer repeat-confirm DIRECTORY` on extracted receipts.

For the two untouched v10 windows use 64 blocks each at 802816000
and 806092800, labels a and b. Require complete paired replays in
both seats. Run `transfer repeat DIRECTORY`. For this replication
spend a one-sided family error budget of 0.01 on six primary
comparisons, using threshold 600 for each 99-bet lower bound.
Require the fit to beat **both** controls and exceed **50%** in
each window separately. Use a five-bin paired score histogram and
nine bins for paired differences. Upper bounds and control scores
are descriptive. Other opponents and generations require independent
evidence. Do not substitute this test for the earlier Simple result.

The [reservation](../probes/search/evidence/replies/windows.tsv)
reproduced the challenger schedule digest and ends at 4892567
distinct displayed rosters. Use two simultaneous blocks for
calibration with x00-base, x00-raw, x00-fit then rotate one place
to the left with each block.

#### Spending for the replication

The 1536 [calibration games](../probes/search/evidence/replies/replication-cal.tar.gz)
replayed and [passed every spending check](../probes/search/evidence/replies/replication-cal.txt).
On the [block ledger](../probes/search/evidence/replies/replication-cal.tsv)
the unrestricted search spent 348.778 CPU s to v10's 341.965,
raw 347.374 to 345.975, and the fit 344.668 to 356.006. Total
process CPU was 2116.80 s with peak RSS 87441408 bytes. Use the
unchanged 3f5e33b executable for both score windows and five workers
on the shared M5 Max. Alternate windows per block and rotate order
left by block plus window index from zero. Leave y unused and
excluded. Score exactly 24576 trial games.

## Direct comparison with the teacher

The first fitted filter learned opponent actions in Paced Visits
self-play. Pit the same decision rules against each other on fresh
Sets. This measures a direct matchup within one search family.
The two agents share their donor kernel. Continue to require
separate transfer against other opponents.

Use `transfer reserve-series NEW_FILE` to extend the
[reply reservation](#matched-v10-replication). The same list of
displayed species must never recur, even with a different party order.
Use four smoke pairs at 809369600. Use 256 calibration pairs at
812646400 and keep 256 more at 815923200 for a spending confirmation.
Reserve disjoint 1024-pair windows at 819200000 and 822476800.
The self-play training and test ranges at 825753600 and 829030400
remain separate. No result on a direct match can train the reply
model in this experiment.

Both players run in one process. Use `fitted-replies:5` and
`paced-visits:11`, play each seed once with each policy in seat one
and share no player state between seats. Use the same player-specific
random streams and hidden information boundary as native play.
Record both players' complete visit counts, action and process CPU
per call, including recording the visits in memory. Limit each call
to 250 ms of process CPU. Fail the block if a call exceeds the cap.
Time limits here say nothing about external wall deadlines.

Check the selected action against the largest weighted vote across
the recorded samples. On normal move decisions the filter gives
its first five samples one vote apiece, then triples each completed
follow-up. Check the first five for 1000 iterations and the fixed
follow-up batches for 2000, 2000 and 1000 at indices 1, 3 and 4.
On preview and forced switches it uses ordinary Paced Visits 10.
The teacher uses 11 throughout. Check every recorded visit against
the legal menu, replay the outcome, and bind each line to its player
assignment, driver, policy pair and seed. A fallback may include
partial work and has no requirement to choose the leading vote.

Use the [staged donor build](#evaluation-inside-the-tree) with
the commands below. A block contains up to 32 pairs. Use labels
`calibration` or `confirmation` for the corresponding eight blocks
and `a` or `b` for each 32-block trial window. Name the files
`LABEL-NN.tsv` with a two-digit zero-based index. Run
`distill series verify trial DIRECTORY` on both windows together.

```sh
engine=target/search-leaf/release/porygon-search
"$engine" distill series play smoke 0 > smoke-00.tsv
"$engine" distill series verify smoke .
```

Require the filter to spend within 5% of the teacher in each
window. Give half credit for draws. Combine both seats per draw.
Require a one-sided lower score bound over 50% in each window,
with 99-bet threshold 200 for two comparisons at 1% family error.
Calibration is for spending alone.

### Direct match smoke

The [reservation](../probes/search/evidence/series/windows.tsv)
ends at 4907935 distinct displayed rosters. The 4-pair
[smoke](../probes/search/evidence/series/smoke.tar.gz) replayed
all eight trajectories. The [report](../probes/search/evidence/series/smoke.txt)
records 6.682 CPU s for the fit and 7.190 for the teacher. This
small functional test missed 5% matching. Use the full, separate
spending calibration with two workers before any score window.
The release SHA-256 on the shared M5 Max was
`e8d8a364873a4b785ff0cdf27e8d0f822cebf93e5068c3d60daf71681621268f`.
The original run took 14.48 s and 14.11 CPU s with peak process
RSS 24985600 bytes.

### Direct match spending

All 512 [calibration games](../probes/search/evidence/series/calibration.tar.gz)
at 210b07e replayed. The [costs](../probes/search/evidence/series/calibration.txt)
missed the gate. The fit spent 345.064 CPU s to the teacher's
368.167, or 6.28% less. The run took 367.55 s and 716.04 CPU s
with peak process RSS 32456704 bytes. Use 210b07e to recheck
these and the smoke receipts because the digest includes both
the code for selecting the budget and the replay checker.

For the direct confirmation only, keep the teacher fixed and
increase the last follow-up of the filter from 1000 iterations
to 2000. This gives `fitted-replies:6` three equal fixed batches.
Use the reserved 256 pairs with two workers and require the
same cost and cap checks. The adjusted executable has SHA-256
`d95dce6115cd7f87de7d3c5048307331f44bf991f963761ca123412512ecfe2f`.
Advance that setting to both direct windows only if the confirmation
passes. Neither the coefficients nor the external replication
settings change.

The 512 [confirmation games](../probes/search/evidence/series/confirmation.tar.gz)
at 085eecc replayed. The [costs](../probes/search/evidence/series/confirmation.txt)
were 360.074 and 367.431 CPU s, a 2.00% shortfall within tolerance.
The peak per call was 60.43 and 65.78 ms respectively. The run
took 384.56 s, 730.34 CPU s and 35176448 bytes peak process RSS.
Freeze that build for the direct test. Use two workers across
1024 pairs at 819200000 and 1024 at 822476800 with the two
score and spending gates above.

### Direct search improvement

**The first fitted reply generation beat its teacher in both
windows.** All 4096 games in the
[64 blocks](../probes/search/evidence/series/trial.tar.gz) replayed.
The [report](../probes/search/evidence/series/trial.txt) gives both
players' exact spending and the paired histograms. The actor here
uses the unguarded six-batch schedule at 085eecc. Keep the guarded
five-batch v10 replication separate.

| First draw | Score | Lower | Filter CPU s | Teacher CPU s | Difference |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 819200000 | 1201/2048 (58.64%) | 55.16% | 1405.419 | 1439.294 | −2.35% |
| 822476800 | 1246/2048 (60.84%) | 57.33% | 1379.003 | 1416.525 | −2.65% |

Two workers on the shared M5 Max took 2942.00 s and 5662.34 CPU s
with 36765696 bytes peak process RSS. The longest decision in
process CPU was 68.177 ms for the filter and 73.924 ms for the
teacher. Extract both windows into a single directory and run
`distill series verify trial DIRECTORY` at 085eecc. Replaying the
extracted archive took 1.46 s and 15368192 resident bytes.

This supports one policy improvement against the search teacher
on fresh Sets. It supplies a parent for a separate self-play
experiment. Keep the direct matches out of training and require
independent opponent tests before replacing the general champion.

## Incomplete v10 comparison

The [frozen comparison](../probes/search/evidence/replies/interrupted.tar.gz)
stopped short of 24576 games. The [checker](../probes/search/evidence/replies/interrupted.txt)
rejects the first missing `pairs.tsv`, in b09-base. This block
completed 56 games before the [deadline failure](#interrupting-a-long-batch).
Block b28-fit completed eight before the [Taunt exception](qualification.md#taunt-before-a-pivot-replacement)
at 806093700. Leave both directories incomplete. All **24512**
committed games replayed after extraction, including both prefixes.
The [block ledger](../probes/search/evidence/replies/interrupted.tsv)
includes work on abandoned decisions. Across five workers the run
took 7022.67 s elapsed and 34360.44 CPU s with peak process RSS
89571328 bytes.

Window a alone passed all spending checks. For diagnosis, the fit
scored 2344/4096 (57.23%, lower 54.31%) against v10 versus 1923
for unrestricted and 1865 for raw. Its paired margins were +10.28
and +11.69 points with lower bounds +6.50 and +7.89 respectively.
Window b was incomplete. Neither window qualifies. To reproduce,
run `porygon verify` on every extracted directory, then
`transfer repeat` on their parent. Expect rejection. See the
[independent mechanics check](qualification.md#interrupted-reply-differential).

## Interrupting a long batch

The [v10 replication](#matched-v10-replication) is ineligible.
At 806093116 P1 request 23 the baseline exceeded the 250 ms wall
limit. The [native call trace](../probes/search/evidence/guard/failure.tsv)
ends at call 22 because a player can wait. That decision took
457.592 ms process CPU and 460.655 ms wall. The first timed sample
completed 1000 iterations. The next started before the cumulative
60 ms check could stop it. The donor only checks the fixed count
at multiples of 1000 and runs all 4000 without a clock check.
The trace identifies a missing stopping opportunity. It cannot
reconstruct the private tree or attribute the work to a specific
move. Keep both windows excluded.

The staged evaluator now accepts a final optional callback. The
ordinary entry point and all historical modes leave it unset.
For `guarded-paced-visits:N`, `guarded-raw-replies:N` and
`guarded-fitted-replies:N` check the original shared 60 ms wall
budget every 100 complete iterations, including at zero. Keep
the original 5 ms sample and fixed-count tests at 1000-iteration
boundaries. Never interrupt state mutation or backup. Weight by
the actual nonzero visits. A short first pass contributes visits
but cannot fit a reply distribution. An empty call adds no vote.
The external 250 ms ceiling still disqualifies a run. Time inside
one chunk, cleanup and scheduling delays can exceed the soft stop.

Build with the [staged procedure](#evaluation-inside-the-tree).
The patched blob before adding the shared module is
`877dba4e3f0428bcaa8945370f60975dd4e98749`. Tests compare both
players' visits and score bits under identical seeded sampling and
an inactive callback. Stop at 0, 100, 700, 1000, 1600, 2900 and
3000 visits and check conservation and root restoration. The direct
smoke receipt test runs the real executable in its own process so
a concurrent test cannot consume the same CPU allowance.

Use the release with SHA-256
`e7f8f6e42caea78b0f610c16764020f76dfd06bef9c29439fbac5d26a7bab537`
on the shared M5 Max. With `guarded-paced-visits:11`,
`guarded-raw-replies:5` and `guarded-fitted-replies:5`, play four
Simple pairs at 855244800 in each arm. All 24 [smoke games](../probes/search/evidence/guard/smoke.tar.gz)
replayed. The [ledger](../probes/search/evidence/guard/smoke.tsv)
and [call counts](../probes/search/evidence/guard/smoke-latency.tsv)
show no stops. One worker took 14.67 s elapsed, 14.03 CPU s and
19972096 bytes peak RSS.

Repeat the **retired** draw with the guarded baseline eight times.
This checks the limits under renewed stochastic sampling. It does
not replace the lost trajectory. All [16 games](../probes/search/evidence/guard/retired.tar.gz)
replayed with [24 stops](../probes/search/evidence/guard/retired-latency.tsv)
among 460 calls, four timed and twenty fixed. The fixed calls omitted
40800 iterations. Maximum CPU was 64.95 ms. The [ledger](../probes/search/evidence/guard/retired.tsv)
covers 36.23 s elapsed, 34.13 CPU s and 80887808 bytes peak RSS.

```sh
PORYGON_SEARCH=guarded-paced-visits:11 "$engine" projection "v10:$PRIOR" 5 250 806093116 1 retired
porygon verify retired
```

### Guarded replication

With the c0e2869 release and unchanged reply fit, restart the
[external test](#matched-v10-replication) from calibration. Keep
v10, the original 4096-team prior, 5 ms timed samples, the 250 ms
wall ceiling and the same process CPU rules. All three native
policies use the shared 60 ms guard. Freeze the smoke settings
of 11 fixed batches for the baseline and five follow-up batches
each for raw and fitted. Use the previous three-arm rotation and
32 paired draws per block. The [new reservation](../probes/search/evidence/guard/windows.tsv)
agrees byte for byte with the prefix through the direct series and
finishes at 4917159 distinct displayed rosters.

For x at 858521600 play eight blocks per policy with two workers.
Test spending only. Reserve y at 861798400 for a separate spending
confirmation if needed. For a at 865075200 and b at 868352000
use 64 blocks per policy with five workers. In **each** window
require the fitted arm's paired lower score bound above 50% and
both paired lower differences above zero along with all six cost
checks. Spend 0.005 on these six primary score comparisons using
threshold 1200. The previous replication had a 0.01 allocation,
so the two external attempts together spend at most 0.015.
Keep both score windows ineligible on any failure. No calibration
or repeated draw can supply score evidence.

```sh
transfer reserve-guard windows.tsv
transfer guard-cal calibration
transfer guard trials
```

### Guarded calibration

The c0e2869 build passed all six spending checks on the first
[1536 calibration games](../probes/search/evidence/guard/calibration.tar.gz).
All 24 blocks replayed after extraction. The
[checker](../probes/search/evidence/guard/calibration.txt) accepted
the [measured budgets](../probes/search/evidence/guard/calibration.tsv).
The [latency log](../probes/search/evidence/guard/calibration-latency.tsv)
records 32 cutoffs across 43407 decisions. Every interrupted sample
returned positive work.

| Policy | Native CPU s | V10 CPU s | Cutoffs | Max native CPU ms |
| --- | ---: | ---: | ---: | ---: |
| Guarded Visits 11 | 349.751 | 338.547 | 18 | 60.934 |
| Raw replies 5 | 336.844 | 335.439 | 12 | 60.487 |
| Fitted replies 5 | 345.680 | 349.289 | 2 | 58.168 |

Two workers took 1074.00 s elapsed and 2084.58 CPU s. Peak RSS
was 90013696 bytes. Retire x and y and keep all three policies
fixed for the 384 trial blocks.

### Guarded v10 outcome

The [guarded archive](../probes/search/evidence/guard/interrupted.tar.gz)
contains 383 complete blocks and 20 committed games in a44-base.
All 24532 games passed native replay. V10 [failed](../probes/search/evidence/guard/interrupted.txt)
the Taunt assertion at draw 865076618, request 14 for P2, with
the challenger in P1. Extract to a fresh directory, run
`porygon verify` on every child and require `transfer guard` to
reject the directory. The failed block has no completed pairs table.
Neither window supplies score evidence.

The [latency ledger](../probes/search/evidence/guard/interrupted-latency.tsv)
shows 307 guard stops on 681752 native decisions, including two stops
before the first completed batch. Maximum native decision CPU was
61.990 ms. The [block totals](../probes/search/evidence/guard/interrupted.tsv)
include work before the adapter failed. Five workers took 7137.24 s
elapsed and 34794.68 CPU s with peak process RSS 91357184 bytes.
Use the separate [v11 test](#matched-v11-comparison) for the
corrected adapter.

## Self-play with the first fitted filter

Use the [direct winner](#direct-search-improvement) as the parent in
both seats. Freeze six fixed batches, two timed follow-ups, the prior
and all fitted weights. The staged executable has SHA-256
`13ab5deb140326f20a57b1d28c67c8a3d2b035a14e7546c3bcf11a02effd2991`.
Its sampler is shared with the Random Battle experiment. On Sets the
projection and reply scores follow the same policy as the direct
match. Keep the replay identities separate as the code changed.

Use the existing [series reservation](../probes/search/evidence/series/windows.tsv)
for 4096 training games from 825753600 and 1024 held-out games from
829030400. One game per draw with both players supervised. Use 32
games per block, with indices 0–127 and 0–31 respectively. A common
recorder collects both search votes and process CPU. Reject incomplete
blocks, a call over 250 ms process CPU, any changed policy, illegal
action, incompatible vote counts or replay drift. Preserve failed
attempts and keep all score windows out of training.

```sh
"$engine" distill generation play train 0 > train-000.tsv
"$engine" distill generation play test 0 > test-000.tsv
```

After collecting every block, concatenate in numerical order within
each split. Run `distill generation verify train train.tsv` and
`distill generation verify test test.tsv`. Fit win values from the
parent's actual terminal outcomes and replies from its own actions.
Compare against the existing predictors on the parent's held-out
games. Distinguish lower prediction loss from a replicated gain in
play. Require the latter before advancing another generation.

### Predicting the next generation

Pin the self-play manifest and seeds from eca24b7 when fitting the
two models. Use a fresh staged build for the commands below. Each
command validates all rows against the parent before publishing.
The input files contain both players' original choices, vote counts
and clocks. The digest of the training set identifies the coefficients.
The test split cannot affect the training weights.

```sh
"$engine" distill generation value train.tsv test.tsv values
"$engine" distill generation replies train.tsv test.tsv forecasts
```

For win probability, compute a public projection from each eligible
observation in replay order. Weight each game equally across all
its projected positions from both seats. Use actual terminal results,
with a half for draws. Compare the frozen Visits model with a refit
of the same 32 coefficients and an expanded refit. Both use ridge
penalty 2. Add 16 interactions between existing features and the
fraction of the first ten knockouts that have occurred, capped at 1.
Use squared error. Report the donor's original estimate separately.

For replies, use the [same sampling and masking](#reply-prediction-results)
as the first fit. Forecast both directions on simultaneous moves
with multiple choices at turns 1, 5, 9 and so on, before reading
the opposing choice. Score all forecastable requests including
missing actions, which receive zero probability. Compare the parent's
frozen weights, the same eight-feature fit on the parent's own
actions and a 13-feature fit adding votes from masked states.
Use the same 24 passes and fixed learning rate schedule as before.
Report multiclass Brier loss, target probability and top-action
accuracy, sharing credit on ties. Require at least 90% of attempts
scored and no more than 2% empty games in each split. Empty games
contribute zero paired difference. Report conditional means separately.

Use one paired observation per game. For each prediction task test
refit versus frozen, expanded versus frozen and expanded versus refit.
Scale differences by the maximum possible loss (1 for values and 2
for replies) before applying the 99-bet lower bound with threshold
120 for the six tests together. Report gains in original units. Use
only the 1024 held-out games for inference. These tests measure
forecast quality on the parent's distribution. They do not count as
additional matches against any opponent.

### Self-play archive

The [training games](../probes/search/evidence/generation/train.tsv.gz)
and [held-out games](../probes/search/evidence/generation/test.tsv.gz)
passed the eca24b7 verifier after decompression. Use that revision for
the two verify commands. The [training receipt](../probes/search/evidence/generation/train.txt)
records 1982 and 2114 wins in seat order, the
[test receipt](../probes/search/evidence/generation/test.txt) 506
and 518. Neither split contained a draw. Both players ran the same
policy. These seat totals are descriptive.

| Split | Decisions | Searched | Fallback | Iterations | Player CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Train](../probes/search/evidence/generation/train-blocks.tsv) | 249096 | 237497 | 5043 | 5492434000 | 6142.245 |
| [Test](../probes/search/evidence/generation/test-blocks.tsv) | 62879 | 59976 | 1319 | 1380390000 | 1539.047 |

The remaining 8140 decisions were forced. Across repeated projections
the donor logged 111911 unknown Light Clay items, 14939 Leppa Berry
and 3687 Scope Lens. On the shared M5 Max, three overlapping jobs used
one worker for training blocks 0–79, two for 80–119 and two for the
remaining training blocks and test split. They took 4103.58, 1062.29
and 1073.67 s elapsed respectively with 7713.69 CPU s combined.
Maximum process RSS was 31408128 bytes. The longest player decision
cost 68.306 ms CPU.

### Value refit result

At 569273a the value command in [the procedure above](#predicting-the-next-generation)
used 235857 positions to estimate the [coefficients](../probes/search/evidence/generation/value/model.txt).
It scored 59520 positions on fresh games. Projecting the observations
failed 5046 times during training and 1311 times during evaluation.
The [paired comparison](../probes/search/evidence/generation/value/comparison.txt)
gave losses 0.155908 frozen, 0.155700 refit and 0.154469 expanded.
The expanded model's gain over frozen was 0.001439 with a lower
bound of −0.005347. None of the three lower bounds cleared zero.
Keep both variants out of live use. See the individual
[training](../probes/search/evidence/generation/value/train.tsv.gz)
and [test](../probes/search/evidence/generation/value/test.tsv.gz)
losses. One worker used 9.38 CPU s over 9.67 s with 150880256 bytes
peak RSS.

### Reply refit result

Using the same 569273a build, [training](../probes/search/evidence/generation/replies/train.tsv.gz)
scored 52672 of 54564 requests. The
[test split](../probes/search/evidence/generation/replies/test.tsv.gz)
scored 13334 of 13838, with all 1024 games represented. Of the scored
requests, 655 training and 142 test actions were absent from the
sampled menus. They contributed the loss for zero probability on
the actual action. Coverage passed in both splits.

| Held-out forecast | Brier loss | Probability on actual choice | Top choice accuracy |
| --- | ---: | ---: | ---: |
| Original Visits fit | 0.592908 | 0.49445 | 57.35% |
| Self-play refit | 0.563128 | 0.44361 | 57.79% |
| Self-play refit with masking | 0.543249 | 0.46320 | 59.58% |

All three [paired losses](../probes/search/evidence/generation/replies/comparison.txt)
improved. The adjusted lower bounds on gains were 0.016015 for
refit over frozen, 0.035022 for masking over frozen and 0.006084
for masking over refit. Both refits put less average probability
on the action ultimately played, despite their better squared error.
The score depends on the entire distribution, including mass assigned
to other actions. Test the [two fitted columns](../probes/search/evidence/generation/replies/model.txt)
separately in [direct matches](#direct-tests-of-the-next-generation).
No game from these splits can supply live strength evidence.
One worker used 956.69 CPU s over 1014.65 s with 165511168 bytes
peak RSS.

## Matched v11 comparison

Use [v11](arena.md#v11-and-taunt-on-the-last-affected-turn) and the
frozen prior. Start with new draws and measured clocks. Retain the
[three guarded policies](#guarded-replication) and block rotation.
The 569273a staged release used for all three has SHA-256
`74df64fbd8c3fdb84243fe258d90924761b716699ac53cae687e940c83306400`.
Each run uses the pinned 5 ms opponent and the 250 ms request cap.

```sh
PORYGON_SEARCH=guarded-paced-visits:11 "$engine" projection "v11:$PRIOR" 5 250 891289600 4 s00-base
PORYGON_SEARCH=guarded-raw-replies:5 "$engine" projection "v11:$PRIOR" 5 250 891289600 4 s00-raw
PORYGON_SEARCH=guarded-fitted-replies:5 "$engine" projection "v11:$PRIOR" 5 250 891289600 4 s00-fit
```

All 24 [smoke games](../probes/search/evidence/v11/smoke.tar.gz)
passed native verification after extraction and
[Showdown replay](../probes/search/evidence/oracle/v11-smoke.tsv.gz)
with 2194 draws, 1392 requests and 1207 submitted choices.
The [work ledger](../probes/search/evidence/v11/smoke.tsv) and
[latencies](../probes/search/evidence/v11/smoke-latency.tsv)
cover 603 decisions. None hit the stop signal. One worker used
34.92 CPU s over 36.33 s on the shared M5 Max.

Replay each directory with `channel` and run
`tools/foul_play_audit.py --adapter v11 --menus "$PRIOR"` on each
result. All 604 reported menus agreed and contained the selected
action. With `--roll-inputs` one failed check remained, in s00-fit
at 891289603 P1 request 13. Manaphy's +3 critical Ice Beam hit a
switching Skeledirge for 23%. The donor assigned critical maxima
251 and 214 to the two Unaware hypotheses and ordinary maxima 67
and 57. The original four-move control `--control unaware` does not
cover Ice Beam. The [category control](arena.md#stage-and-tera-ghost-controls)
`--control stages` cleared the contradiction on the same eight
channels. Keep the original v11 inference for all matches.

### Spending and score requirements

Run `transfer reserve-v11 windows.tsv`. The
[reservation](../probes/search/evidence/v11/windows.tsv) reproduced
the guarded v10 file as an exact prefix and reached 4926383 distinct
displayed rosters. It consumed 273.35 CPU s over 289.32 s with a
723714048 byte peak RSS on the same host. Use eight blocks of 32
pairs per arm on one worker from 894566400 for spending,
with 897843200 reserved for a second calibration. Keep score draws
separate. Require each policy's process CPU within 5% of its own
opponent's and each of the three native CPU comparisons within 5%.
Use `transfer v11-cal DIR` and if necessary `transfer v11-confirm DIR`.

Use 64 blocks of 32 pairs per policy from 901120000 and again from
904396800. For both windows require all six cost checks, complete
paired replay and the fitted policy's lower bounds above 50%
against v11 and above zero for its differences with both controls.
Use `transfer v11 DIR` with threshold 2400, spending 0.0025 across
these six primary endpoints. Together with the two v10 attempts
this spends at most 0.0175. Other score limits are descriptive.
Retire every used window and preserve failures. These rules test
one opponent, budget and team generator.

### V11 spending result

The [1536 calibration games](../probes/search/evidence/v11/calibration.tar.gz)
passed extraction, native replay and all six
[spending checks](../probes/search/evidence/v11/calibration.txt).
On the [block ledger](../probes/search/evidence/v11/calibration.tsv)
the unrestricted policy used 371.263 CPU s to v11's 359.375, raw
366.224 to 364.372 and fitted 383.151 to 387.321. The largest
native gap was fitted over raw at 4.62%. One worker used 2264.04
CPU s over 2328.18 s with peak RSS 87162880 bytes.
There were [29 stops](../probes/search/evidence/v11/calibration-latency.tsv)
across 43975 decisions. All yielded positive work. Keep the 569273a
release and budgets, retire 897843200 unused and run the two fresh
score windows with up to five workers.

### V11 competitive result

**The fitted filter cleared all six primary tests.** At matched
process CPU it beat v11 in both panels. Its advantage over Paced
Visits and the raw reply filter replicated on the same draws.
These numbers concern the 569273a release, the 5 ms opponent and
the synthetic Sets source. The three policies share the donor
search kernel. The contrast with raw measures the effect of the
learned scores *and* their effect on how many replies are searched.

| Window | Policy | Points / 4096 | Score | Paired lower | Policy CPU s | v11 CPU s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 901120000 | Paced Visits | 1908 | 46.58% | 43.53% | 2890.698 | 2809.950 |
| | Raw | 1876 | 45.80% | 42.69% | 2813.099 | 2818.664 |
| | Fitted | 2357 | **57.54%** | **54.51%** | 2838.112 | 2893.928 |
| 904396800 | Paced Visits | 1938 | 47.31% | 44.27% | 2939.437 | 2858.403 |
| | Raw | 1898 | 46.34% | 43.22% | 2816.250 | 2827.864 |
| | Fitted | 2345 | **57.25%** | **54.18%** | 2862.932 | 2933.370 |

The [paired gains](../probes/search/evidence/v11/paired.txt) over
Paced Visits were 10.96 and 9.94 percentage points (lower bounds
6.98 and 5.89). Against raw they were 11.74 and 10.91 points
(lower bounds 7.66 and 6.81). All twelve spending checks passed.
The raw filter retained 6463488 of 8341277 replies. The fitted
filter retained 2309607 of 8773832. Only the fitted lower bounds
and its paired gains were primary.

Extract the [archive](../probes/search/evidence/v11/paired.tar.gz)
into an empty directory. Run `porygon verify` on each of its 384
blocks and `transfer v11` on the directory. All 24576 games passed
native verification before and after extraction and the
[Showdown differential](qualification.md#matched-v11-differential).
The [ledger](../probes/search/evidence/v11/paired.tsv) and
[latencies](../probes/search/evidence/v11/paired-latency.tsv)
cover 691611 native decisions. Of 166 guard stops, one in the
unrestricted control produced zero iterations for that sample.
Peak call CPU was 61.233 ms. On the shared M5 Max five workers
used 34794.80 CPU s over 7098.94 s with peak process RSS
90439680 bytes. Preserve the frozen pilot through both trials.

## Sampling predicted replies

Test a change to the follow-up searches with the same frozen
coefficients in both arms. In every case run five unrestricted
preliminary searches observing only our own side and public evidence.
As in the original filter, divide each predicted probability by
the fraction of worlds offering the action. Normalize over the
actions in the current world.

For the new policy, order these actions by the common reply keys,
independent of their order in the donor. Draw a uniform offset
from the player's private random stream. In world *i* use the
fractional part of offset + *i*/5 in the local cumulative distribution.
Give the donor only that one opposing action at the root for the
follow-up. Five identical distributions would receive evenly
spaced draws. With differing legal choices each world still gets
its own distribution. The opponent has its ordinary menu again in
deeper positions. Keep the original 1 to 3 weights on preliminary
and follow-up searches. This tests whether the predicted frequency
matters beyond exclusion of unlikely replies.

Use `guarded-sampled-replies:6` against `guarded-fitted-replies:6`.
Both use the same 60 ms wall stop and 250 ms per-call CPU cap. On
guarded traces only the final sample can terminate at a fraction
of a thousand. It must still contain a positive multiple of 100
visits and respect its fixed budget if applicable. Reject incomplete
games and changed vote winners. `fit` denotes the sampler and
`base` denotes the parent in these reports.

```sh
transfer reserve-sampled windows.tsv
"$engine" distill series sampled play smoke 0 > smoke-00.tsv
"$engine" distill series sampled verify smoke .
```

All [eight smoke games](../probes/search/evidence/sampled/smoke.tar.gz)
replayed from the extracted traces. Both substitution of the older
schedule and swapping the seats within a seed were rejected. Six
batches stopped early with positive work. The
[report](../probes/search/evidence/sampled/smoke.txt) records
4.588 CPU s for the sampler and 4.610 s for its parent. The run
on one shared M5 Max worker took 11.94 s elapsed with 23707648
bytes peak RSS. The staged SHA-256 was
`35e4798101ec411958e6ac6b22ccc6b1f7a0c4c7fe54cd4137eadbb0c4d88c0a`.

Use the [reserved draws](../probes/search/evidence/sampled/windows.tsv)
with the [same direct protocol](#direct-comparison-with-the-teacher).
The extended check retained the exact v11 prefix and reached
4931511 distinct displayed rosters in 271.11 CPU s with 724860928
bytes peak RSS. Use `calibration` on one worker at 910950400 for spending and `confirmation` at
914227200 if needed. Each uses eight blocks of 32 pairs. Only
spending may change the fixed batch count before confirmation.
The score windows `a` at 917504000 and `b` at 920780800 each use
32 blocks of 32 pairs. Run `distill series sampled verify trial DIR`
on the extracted files together. Require matched CPU within 5%
and a paired lower bound above 50% in each window. Use threshold
400 for these two tests, spending 0.005. The learning and independent
opponent requirements still apply.

### Sampled reply calibration

The frozen sampler passed the [spending gate](../probes/search/evidence/sampled/calibration.txt)
at 373.317 CPU s against 377.016 for the fitted parent, 0.98% lower.
All [512 games](../probes/search/evidence/sampled/calibration.tar.gz)
replayed after extraction. The 30481 decisions included 132 stops.
Two stops returned no visits for the interrupted sample. Neither
cast a vote. The projection logged 12897 unknown Light Clay items,
611 Leppa Berry and 97 Scope Lens across repeated samples. One worker
took 821.34 s elapsed, 753.43 CPU s and 32423936 bytes peak RSS.
Keep both six-batch budgets and the 9110250 executable. Retire the
unused confirmation. Alternate the two windows by block index,
starting with one worker and using up to three more when available.

### Sampling result

The sampled policy [failed both score gates](../probes/search/evidence/sampled/trial.txt).
Both windows matched process CPU and all [4096 games](../probes/search/evidence/sampled/trial.tar.gz)
replayed after extraction. Use the 9110250 executable to verify
the original archive.

| Window | Points in 2048 games | Score | Lower | Sampled CPU s | Parent CPU s |
| --- | ---: | ---: | ---: | ---: | ---: |
| a | 1038 | 50.68% | 47.08% | 1498.681 | 1506.231 |
| b | 1004 | 49.02% | 45.52% | 1508.783 | 1509.857 |

The [block measurements](../probes/search/evidence/sampled/trial-work.tsv)
cover 5405931500 iterations and 526 stops, including three empty
samples. Across projections there were 72543 unknown Light Clay
items, 16187 Leppa Berry and 1238 Scope Lens. The first twenty
blocks took 2054.03 s on one worker. The other 44 took 1485.28 s
on three workers overlapping the first job. They used 6047.08 CPU s
combined, with peak process RSS 31899648 bytes. Keep the shortlist.

## Direct tests of the next generation

Assign separate Sets matches to the two [reply forecasts](#predicting-the-next-generation).
Both face the first fitted filter with six fixed follow-up batches
and the shared guard. Keep shortlist mass, vote weights and legal
action checks fixed across all three policies. The refit changes
only the eight coefficients fitted to the parent's self-play. The
masked model also uses the five features from a second set of five
searches. Conceal our private set from that second set of searches
using the public battle history. Its visits predict replies only.
Always charge the cost of these searches to the player.

Run `transfer reserve-children windows.tsv` to extend the
[sampled-reply schedule](#sampling-predicted-replies). The first
five new rows cover refit and the last five cover masked. Each uses
four smoke pairs, 256 calibration pairs, 256 pairs for a spending
correction if needed, then two disjoint windows of 1024 pairs.
The first draws are 924057600 and 940441600 respectively. Each
subsequent window begins 3276800 draws later. Exclude all these
rosters from other tests even when a comparison is skipped.

Require passing forecast coverage and use only training coefficients.
Test whether better prediction translates into better action selection.
Treat the direct tests separately from forecast accuracy. Check the
sum of player CPU across both seats within 5% of the parent in
calibration and in **each** scoring window. Only spending may guide
one budget correction. Require complete replay and a one-sided
lower bound above 50% in each window for each candidate. Use
threshold 1600 for the four comparisons, spending 0.0025 in total.
A direct win still needs replication against independent opponents.

The [new reservation](../probes/search/evidence/children/windows.tsv)
matched the previous schedule byte for byte through 4931511 displayed
rosters. It ended with 4941767 distinct rosters and no substitutions.
Start the refit at six follow-up batches and the masked model at
three. If the masked model overdraws with three batches, shorten
only its two timed follow-ups. Keep the shared deadline.

### Running the two fitted players

Stage the donor as for the [leaf check](#evaluation-inside-the-tree).
Use `guarded-refit-replies:6` for the first column. Use
`guarded-masked-replies:3` for the second. Each model header binds
the training observations. Both players use the same 4096-team
prior as the parent. Run the masked searches only after the five
unrestricted samples finish. For each, keep the projected opponent
and draw our team from the public evidence in the same way as for
training. Never filter the simulated private moves in that search
by our real menu. If any masked projection or search fails, discard
all masked evidence. Use the full refit if time remains. Return
completed votes when the shared budget expires.

```sh
"$engine" distill series refit play smoke 0 > "$first/smoke-00.tsv"
"$engine" distill series refit verify smoke "$first"
"$engine" distill series masked play smoke 0 > "$second/smoke-00.tsv"
"$engine" distill series masked verify smoke "$second"
```

Use a fresh directory per policy and stage. For calibration and
confirmation use indices 0 through 7, for a and b use 0 through 31
with two-digit filenames. Verify both scoring windows together
with `verify trial`. The vote receipts cover only votes used for
our actions. In the work files, `samples` and `iterations` include
the masked work. Subtract the two mask columns to recover voting
totals. The process clocks include everything.

The staged release with SHA-256
`5ebca626e7de4a0a51274145bd8fbd1b651c8513b0fce1d40edf08aa315698b2`
passed both smoke replays after extraction.

| Player | Games | Player CPU s | Parent CPU s | Total CPU s | Elapsed s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Refit](../probes/search/evidence/refit/smoke.tar.gz) | [8](../probes/search/evidence/refit/smoke.txt) | 5.572 | 5.512 | 11.32 | 12.42 | 22429696 |
| [Masked](../probes/search/evidence/masked/smoke.tar.gz) | [8](../probes/search/evidence/masked/smoke.txt) | 8.788 | 8.095 | 17.14 | 18.21 | 23904256 |

The [refit run](../probes/search/evidence/refit/smoke-work.tsv)
used 9309000 iterations. The [masked run](../probes/search/evidence/masked/smoke-work.tsv)
spent 1230000 of 13801500 iterations on forecasts alone. Of 274
attempts, 246 completed. Neither arm used any of those iterations
as player votes. Masked exceeded its parent's CPU by 8.56% here.
Use one worker per calibration. Only the reserved calibration
determines whether to adjust either budget.

### Next generation calibration

Replaying the [refit](../probes/search/evidence/refit/calibration.tar.gz)
and [masked](../probes/search/evidence/masked/calibration.tar.gz)
archives verified all 1024 games. Each run used one process with
the 2b10d4f staged executable from the smoke tests.

| Candidate | Candidate CPU s | Parent CPU s | Change | Elapsed s | Process CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Refit](../probes/search/evidence/refit/calibration.txt) | 373.697 | 369.802 | +1.05% | 758.45 | 746.49 | 32604160 |
| [Masked](../probes/search/evidence/masked/calibration.txt) | 430.621 | 390.825 | +10.18% | 837.44 | 824.47 | 31571968 |

Keep [six batches](../probes/search/evidence/refit/calibration-work.tsv)
for refit and run three workers across both trial windows. Masked
failed the cost check. Its [work ledger](../probes/search/evidence/masked/calibration-work.tsv)
records 12436 complete forecasts, 292 incomplete and 62180000
forecast iterations. The excess of 39.795 CPU s over 12728 attempts
corresponds to 1.56 ms per timed follow-up at two per attempt.
Shorten each of those two limits to 3.4 ms for the masked model
only. Keep the three fixed batches. Use two workers for confirmation
and no further correction.

### Masked confirmation

At 486ad28 the staged executable with SHA-256
`4883ab3c58e72657b888774f6a8b83368874bf41dbd525eaf488ef672ca35d9e`
[passed confirmation](../probes/search/evidence/masked/confirmation.txt)
on [512 games](../probes/search/evidence/masked/confirmation.tar.gz).
All replayed. Masked used 401.187 CPU s versus 395.961 (+1.32%).
The [ledger](../probes/search/evidence/masked/confirmation-work.tsv)
includes 64031400 iterations for the public forecasts, with 12802
complete forecasts and 151 discarded. The two workers used 800.23
CPU s in 473.20 s elapsed. Peak process RSS was 29540352 bytes.
Keep the 3.4 ms limits and two workers for both scoring windows.

### Direct refit result

Both windows of the 2b10d4f [refit trial](../probes/search/evidence/refit/trial.tar.gz)
[replayed](../probes/search/evidence/refit/trial.txt) all 1024 pairs
using the calibrated executable. CPU includes searches by each
player from both seats. The bounds use threshold 1600.

| First draw | Score | Lower | Refit CPU s | Parent CPU s |
|---:|---:|---:|---:|---:|
| 933888000 | 46.83% | 43.00% | 1490.947 | 1479.277 |
| 937164800 | 47.61% | 43.70% | 1553.487 | 1542.811 |

The [64 blocks](../probes/search/evidence/refit/trial-work.tsv)
took 2161.52 s on three workers on the shared M5 Max with 6090.24
CPU s and peak process RSS 33292288 bytes. Of 475 cutoffs, three
left no complete search. Spending matched in both windows. The
better prediction of the parent's actions failed to deliver a
stronger player. Keep the original fitted coefficients.

### Direct masked result

Both 1024-pair windows of the 486ad28 [masked trial](../probes/search/evidence/masked/trial.tar.gz)
[replayed](../probes/search/evidence/masked/trial.txt). Use the
same threshold 1600 and the confirmed two 3.4 ms follow-ups.

| First draw | Score | Lower | Masked CPU s | Parent CPU s |
|---:|---:|---:|---:|---:|
| 950272000 | 45.90% | 41.80% | 1524.478 | 1524.133 |
| 953548800 | 45.17% | 41.18% | 1463.997 | 1459.506 |

The [work ledger](../probes/search/evidence/masked/trial-work.tsv)
records 96476 complete forecasts, 1663 discarded and 482461500
nonvoting iterations. Masked ran 2063034200 voting iterations
against the parent's 2754547300. Both CPU checks passed. The two
workers used 5995.02 CPU s in 3079.69 s elapsed on the shared M5
Max, with peak process RSS 31391744 bytes. Reject this allocation.
The comparison cannot separate the change in reply predictions
from the loss of voting iterations.

## Predicting the parent's final choice

Use the [parent archive](#self-play-with-the-first-fitted-filter)
to ask how much the five initial searches tell us about the move
the parent will choose after its five more expensive searches.
Fit only on the original 4096 training games. Reuse the 1024 games
held out from fitting as a development check for this different
target. Keep all subsequent play tests separate.

Take both sides on move requests with at least two displayed
actions, five complete unrestricted samples and all five follow-ups.
Exclude retries, fallback decisions, preview and forced replacements.
Use only the five 1000-visit histograms and the menu to predict the
parent's final action. The target shares those initial votes so this
is imitation. It cannot estimate the value of an unplayed move.

Compare mean visit shares, a learned temperature using the logarithm
of total visits plus one, and a model that also uses mean, minimum,
maximum and standard deviation of the five shares, fraction of local
leads (including ties), and indicators for switching and using Tera.
Train the two softmax models on the chosen move by 24 passes in
recorded order with step 0.04 divided by the square root of the pass
number, ridge coefficient 0.0005. Give each eligible choice equal
weight in the fit. Score multiclass Brier loss by game. Count an
unsupported game as zero improvement. Require at least 95% of games
represented on both splits and report all exclusions.

For a proposed second pass, retain the smallest set covering 95% of
predicted probability including cutoff ties. Also protect each
sample's own local visit leaders within that sample. Require 95%
retention of the actual choice by the global set alone and a positive
one-sided lower bound on loss reduction against raw shares. Use the
99-bet bound at threshold 300 on each of the three contrasts for a
1% family allowance. Prefer the temperature unless the larger model
also clears the temperature. Live play must then beat the original
six-batch filter on two fresh windows at matched CPU.

### Choice prediction results

Use a staged build and unpack the [original self-play files](../probes/search/evidence/generation)
to a fresh directory. The engine checks the eca24b7 manifests and
replays both players before publishing.

```sh
d=probes/search/evidence/generation
gzip -dc "$d/train.tsv.gz" > "$tmp/train.tsv"
gzip -dc "$d/test.tsv.gz" > "$tmp/test.tsv"
"$engine" distill generation choices "$tmp/train.tsv" "$tmp/test.tsv" "$tmp/choices"
```

The staged binary with SHA-256
`252adb9aae039004d80e47f0c8b72592834db2c0260209ad1cc9673b1d24bba3`
trained on [201447 choices](../probes/search/evidence/generation/choices/train.tsv.gz).
All 1024 [held-out games](../probes/search/evidence/generation/choices/test.tsv.gz)
contributed. Their 51012 eligible decisions had 453656 displayed
actions. Ties split top choice credit equally.

| Model | Game Brier loss | Top choice | Choices retained | Options kept |
| --- | ---: | ---: | ---: | ---: |
| Raw shares | 0.675978 | 70.03% | 51010 | 430584 |
| Temperature | 0.434896 | 70.03% | 49300 | 185525 |
| Full | 0.411367 | 70.51% | 49832 | 196741 |

The [full model](../probes/search/evidence/generation/choices/model.txt)
passed all conditions. The [adjusted lower bounds](../probes/search/evidence/generation/choices/comparison.txt)
on its loss reductions were 0.246304 against raw and 0.008065
against temperature. It kept 97.69% of the actual choices using
43.37% of the options before local protections. The shared M5 Max
used 3.61 CPU s over 4.52 s with peak RSS 141410304 bytes. A repeat
reproduced all four files byte for byte. Swapping the two inputs
failed at the first seed. An existing output directory is rejected.

### Testing a smaller player menu

Freeze the full column and the parent's original reply model.
Before each of the five restricted follow-ups, apply the 95% cutoff
to our displayed actions and keep any additional local visit leaders
in that sampled world. Keep all votes, the opponent filter and the
60 ms guard unchanged. Leave retries with the parent policy.

Use `transfer reserve-choices windows.tsv` after the two refit
schedules. Draw four smoke pairs at 999424000, then 256 calibration
pairs at 1002700800. Begin with six follow-up batches. Allow one
correction from cost alone on 256 pairs at 1005977600. Require CPU
within 5% of the guarded six-batch parent in calibration and each
trial. Play both seats on 1024 pairs at 1009254400 and another
1024 at 1012531200. Require complete replay and both paired lower
bounds above 50% at threshold 1600, a combined error allowance
of 0.00125. Preserve independent opponents for further tests.

### Running the shortlist

The [reservation](../probes/search/evidence/choices/windows.tsv)
preserved all earlier rows through 4941767 distinct rosters and
ended with 4946895. The shared M5 Max took 280.00 s elapsed,
276.61 CPU s and peak RSS 725155840 bytes for the roster check.
Use the staged engine, with the model in
`probes/search/evidence/generation/choices/model.txt`. Its player
name is `guarded-choice-replies:6`.

```sh
"$engine" distill series choices play smoke 0 > "$dir/smoke-00.tsv"
"$engine" distill series choices verify smoke "$dir"
```

Use the same procedure for calibration or confirmation, with eight
blocks numbered 00 through 07. Put both score windows in a fresh
directory with files a-00 through a-31 and b-00 through b-31, each
with suffix `.tsv`. Check both using `verify trial`.

The staged binary with SHA-256
`5a4f9f4aa89e08fdbffa9ddeb4d1f1aea66e5987de1cf06087d2e97603fdcb61`
[replayed](../probes/search/evidence/choices/smoke.txt) the eight
[smoke games](../probes/search/evidence/choices/smoke.tar.gz).
The [work ledger](../probes/search/evidence/choices/smoke-work.tsv)
records 2068 of 5365 player options retained in 580 follow-ups
including 159 with just one option. The challenger used 3.760 CPU s,
the parent 3.826. One worker used 7.82 CPU s over 8.09 s, with peak
RSS 21643264 bytes. Keep six batches for two calibration workers.

### Player shortlist calibration

The c6fb4b7 [calibration archive](../probes/search/evidence/choices/calibration.tar.gz)
[replayed](../probes/search/evidence/choices/calibration.txt) all
512 games. The shortlist spent 378.248 CPU s to the parent's 379.719
(−0.39%). The [ledger](../probes/search/evidence/choices/calibration-work.tsv)
records 234969 of 539570 player options retained including 9677
single-option searches out of 61495. The two workers used 761.03
CPU s in 421.66 s elapsed with peak RSS 28753920 bytes. Freeze
both players and run two workers across the trial blocks.

### Player shortlist result

Both frozen windows [replayed](../probes/search/evidence/choices/trial.txt)
all 4096 [games](../probes/search/evidence/choices/trial.tar.gz)
with the c6fb4b7 binary used for calibration. Both spent within
1% of the parent. Scores and paired lower bounds use the player
with fewer options as the challenger.

Window | Score | Lower | Challenger CPU s | Parent CPU s
---|---:|---:|---:|---:
1009254400 | 49.95% | 46.20% | 1457.215 | 1470.068
1012531200 | 50.24% | 46.53% | 1489.195 | 1497.158

The [work ledger](../probes/search/evidence/choices/trial-work.tsv)
records 1880626 of 4376651 player options retained in 487910
follow-ups, including 77461 with a single option. All 63 cutoffs
had votes. Two workers took 3039.56 s elapsed and 5936.39 CPU s,
with peak RSS 32686080 bytes. The model predicted the parent's
actions accurately but restricting the menu failed to establish
an advantage in either window. Keep the parent's full player menu.

## Paired decisions in fitted self-play

Use the 4096 [training games](#self-play-archive) and the separate
1024 diagnostic games from eca24b7. Reserve every original draw for
development. In each seat skip 0, 2, 4 or 6 initial move requests
according to the bottom two bits of the corresponding agent stream
seed XORed before mixing with bit 59. Take the first subsequent
non-retry move with ten complete votes and a runner-up at least 80%
as popular as the winner. Use the highest menu index on a runner-up
tie. Include the original selected action even if it was later refused.
Leave missing opportunities in the denominator.

Replay all earlier attempts, including private refusals. Preserve
the other side's simultaneous input. Force either the leading attempt
or the runner-up. From any refusal or later request, run
`guarded-fitted-replies:6` in both seats until the game ends.
Use the original battle seed. For both branches start fresh player
streams with bit 61 (P1 intervention) or bit 62 (P2) flipped in the
match seed. Alternate which arm runs first by seed parity and seat.
Time-limited search and donor randomness can diverge. Measure the
change in the acting player's terminal score, counting a draw as
one half. Neither the original outcome nor a weaker rollout policy
provides the target. No hidden legality filter, opponent action,
future decision or sampled team enters the model.

Fit one ridge regression on training contrasts only. Use standardized
features, an unpenalized intercept and penalty 100. Inputs describe
the two vote shares, their spread across worlds, the change from
initial to filtered searches, and differences in switching, Tera,
positive priority and status. Switch to the runner-up on a strictly
positive prediction. Compare separately with saving Tera whenever
the leader would spend it and the runner-up would keep it. Freeze
both rules before reading any branch outcomes. Require at least 64
diagnostic overrides and a positive one-sided lower bound at threshold
400 for a rule to proceed. Average the two seat gains for each team
draw, including zeros. This spends at most 0.005 across the two tests.
This reused diagnostic split can screen ideas only. Require fresh
matched-cost trials and external transfer for promotion.

### Collecting paired attempts

Use the staged release build and the two uncompressed parent
archives. Their SHA-256 values in train and test order are
`fb3e8d16c0088979e30b298cc0cecb2d5545aa3a93899091548323ad5290ed1d`
and
`0db9a7eea8b48adf01487f492b8cf83c55ec3cf08237d71d588f1b15407f361b`.

```sh
e=probes/search/evidence/generation
gzip -dc "$e/train.tsv.gz" > train.tsv
gzip -dc "$e/test.tsv.gz" > test.tsv
"$engine" distill branches collect train 0 train.tsv > train-000.tsv
"$engine" distill branches collect test 0 test.tsv > test-000.tsv
```

Collect indices 0 through 127 for train and 0 through 31 for test.
Each block covers 32 draws and emits 64 to 128 rows, after both live
play and replay. The first three fields identify seed, seat and
request. A zero request and dash record a missing opportunity.
Otherwise the fourth field is 0 for the original attempt or 1 for
its alternative. The rest is a self-play trace containing only
new search calls, including any refusal retries by the acting
player. The decision count covers the whole game, counting accepted
choices. Recover forced inputs from the original recorded attempts.
Rebuild the same prefix for the other arm, including the opponent's
complete list at this request. Verify the original trace digest,
the continuation identity and its result on each replay. The
250 ms process CPU ceiling applies to each new call.

In a directory with just the specified blocks, concatenate in
ascending numerical order. Either split can be verified separately.
Fitting verifies them again, fits before opening the diagnostic
pairs and publishes the model and per-draw gains together.

```sh
cat train-???.tsv > a.tsv
cat test-???.tsv > b.tsv
"$engine" distill branches verify train train.tsv a.tsv
"$engine" distill branches verify test test.tsv b.tsv
"$engine" distill branches fit train.tsv a.tsv test.tsv b.tsv gains
```

The first two coefficients apply to the weighted vote shares of
the parent choice and the alternative. Next come three pairs
(initial then filtered) for the mean, standard deviation and
positive fraction of per-world differences in normalized votes.
The last four are changes in switch, Tera, positive priority and
status indicators. Differences are alternative minus original.
Score every draw even if neither seat offers a close decision.

### First paired block

The staged binary SHA-256 was
`5cb4df70f78c4ed67fe093caa9a387d42ee18cd73efc2afa8cbac6bc8bd7728a`.
The first 32 training games yielded 64 eligible decisions and 128
verified continuations. One worker on the shared M5 Max used 163.70
CPU s in 164.26 s elapsed with peak process RSS 31588352 bytes.
The block recorded 6675 searched calls, 204 fallbacks and 172734000
iterations. The split verifier consumed all 128 traces before rejecting
the short file. Swapping the first two rows triggered a key mismatch.
Use this block once as the beginning of training.

### Fitted intervention result

Both rules failed. Keep the parent's original vote winner. The
[recordings and model](../probes/search/evidence/branches) from
c9f0585 include 19766 replayed continuations over 9883 decisions.
The 357 seats without an eligible choice have one marker each.
They contribute zero to the mean. The learned rule often changed
the decision, but its diagnostic gain was close to zero. Saving
Tera alone triggered too rarely to clear the minimum count.

| Split | Eligible P1 / P2 | First better | Second better | Equal | Missing |
|---|---:|---:|---:|---:|---:|
| Train | 3940 / 3970 | 1007 | 1030 | 5873 | 282 |
| Diagnostic | 987 / 986 | 257 | 265 | 1451 | 75 |

| Diagnostic rule | Overrides | Gain pp | Paired SE pp | Lower pp |
|---|---:|---:|---:|---:|
| Ridge | 1169 | −0.146 | 0.828 | −3.353 |
| Save Tera | 43 | −0.098 | 0.195 | −1.083 |

With the parent files above, reproduce the fitted model and compare
every gain. The SHA-256 of a.tsv is
`d11e0da3c8fa9b281ddb567a522393760831a9b3184628892bdac1b04c8feeac`
and of b.tsv is
`61f74e8423a579e68946249217e1f661722304ed5101eb785068dad28b63ab01`.

```sh
e=probes/search/evidence/branches
gzip -dc "$e/train-a.tsv.gz" "$e/train-b.tsv.gz" > a.tsv
gzip -dc "$e/test.tsv.gz" > b.tsv
"$engine" distill branches fit train.tsv a.tsv test.tsv b.tsv gains > verification.txt
cmp "$e/verification.txt" verification.txt
diff -r "$e/fit" gains
```

The train blocks used 17312.74 CPU s, 18389.85 summed elapsed s
and at most 34045952 bytes process RSS. The diagnostic blocks used
4608.20 CPU s, 5394.12 summed elapsed s and 32833536 bytes peak RSS.
Groups overlapped on the shared M5 Max with up to four workers per
group. Their worker counts in start order were 1, 4, 2, 2 for train
and 3 for the diagnostic. The recorded calls account for 17270.210
and 4595.678 CPU s respectively. They consumed 16302846200 and
3862053700 iterations including partial searches. Replaying both
splits and fitting took 10.71 s elapsed and 9.26 CPU s with peak
RSS 15597568 bytes. The saved block files count complete searches
from stderr. The verification report also charges attempts that
fell back after partial work. Time guards and donor sampling make
fresh collections variable.

## Learning which replies to keep at fixed capacity

The [self-play refit](#reply-refit-result) improved Brier loss
against the fitted parent but [lost in direct play](#direct-refit-result).
Its probabilities changed both which replies we considered and how
many we searched. Separate these decisions. Freeze **the exact number
of replies per world** using the parent's existing 85% rule, including
any additional local leaders. Compare three ways of filling those slots.

* The original filter keeps its exact choices.
* The pooled refit ranks by its predicted probability divided by the
  fraction of worlds offering the reply. Keep local visit leaders
  and fill remaining slots from the top of that list.
* Learn a separate conditional ranking using the pooled eight features
  and the five corresponding search statistics in the current world.
  Keep the same leaders, fill the remaining slots from this ranking
  and break ties in both new rankings by the common reply key.

Use the [original self-play splits](#self-play-archive) once each.
On each side, take normal move requests on turns 1, 5, 9 and so on
with at least two shown actions. Repeat the five deterministic
1000-iteration initial searches from the [reply forecast](#predicting-replies-from-both-players-information).
Use the acting player's view. Form the menus and features before
reading the rival's recorded action. Train the conditional softmax
on worlds with a real choice of nonleader replies and the actual
action among them, excluding leaders from its normalization. Use
the original 24 epochs, step size and penalty, in game, seat, request
and world order. Neither fit sees any action from the diagnostic
split during training.

For every eligible request, score each rule by the fraction of five
worlds retaining the move actually played, including Tera. Missing
moves and unavailable forecasts contribute zero. Average within
a game, using zero for games with no eligible request. Require a
forecast on at least 90% of requests in each split and exact capacity
and leader preservation everywhere. Advance the conditional ranker
only for positive paired lower bounds against **both** controls on
1024 diagnostic games, using threshold 400 (0.005 across two).
This reused split is for screening. A pass would still require fresh
live matches, CPU calibration and independent replication.

### Running the fixed-capacity test

Use the staged search executable with SHA-256
`286cfa280175e1a1def6f61cdd1f7192b7632b1f5eff5f3fad10b327a43947a0`
or build it from the corresponding source. Use an absent output path.

```sh
for split in train test
do
    gzip -dc "probes/search/evidence/generation/$split.tsv.gz" > "$dir/$split.tsv"
done
"$engine" distill generation capacity "$dir/train.tsv" "$dir/test.tsv" "$dir/ranks"
```

The coefficients in `model.txt` follow the eight pooled features
in [the original fit](#predicting-replies-from-both-players-information).
The final five are local visit share, its square root, log share
floored at 0.0001 before taking the log and divided by four,
local leader indicator (always zero after removing the protected
leaders), and mean score margin. Only nonleaders compete for
remaining slots. A world contributes a training label only if there
is at least one such slot and strictly fewer slots than candidates.
The two tables give counts per game. Divide the three hit counts
by five times the number of eligible requests, including those
without a forecast. The `represented` column counts worlds offering
the played action. The `eligible` column counts opportunities for
conditional training and has no role in the score denominator.

### Fixed-capacity ranking result

The eb14084 [conditional fit](../probes/search/evidence/generation/capacity/model.txt)
trained on 84799 eligible local menus. It [cleared one of two bounds](../probes/search/evidence/generation/capacity/comparison.txt).
The original and pooled controls retained their protected local
leaders and all three policies kept the same number of replies in
every world. Do not advance the conditional fit.

| Split | Forecasts / requests | Offered | Kept | Original | Pooled | Local |
|---|---:|---:|---:|---:|---:|---:|
| [4096 training games](../probes/search/evidence/generation/capacity/train.tsv.gz) | 53555 / 54564 | 2511367 | 660326 | 76.11% | 77.19% | 77.67% |
| [1024 diagnostic games](../probes/search/evidence/generation/capacity/test.tsv.gz) | 13573 / 13838 | 632389 | 166853 | 75.94% | 77.13% | 77.81% |

On the diagnostic split 63431 of 67865 available worlds offered
the action actually played. The local ranking gained 1.87 percentage
points over the original (lower 0.95) and 0.67 over the pooled refit
(lower −0.18). These are game-weighted action retention estimates.
The run used one worker on the shared M5 Max with 595.21 CPU s,
740.46 s elapsed and peak RSS 470810624 bytes. The projection
reported 29461 unmodeled item occurrences across samples.

### Rechecking the earlier forecast

Re-running `distill generation replies` with the fixed-capacity
build at eb14084 and both original inputs reproduced every row in
the 4096 training and 1024 test reports byte for byte. All model
coefficients and metrics matched 569273a. Comparing the complete
model and comparison files failed because the two source digests
changed. Those digests include the contents of fit.rs, which also
changed. Keep the 569273a header for the original live model. The
recheck took 1474.89 s elapsed and 1181.09 CPU s with peak RSS
155860992 bytes on the shared M5 Max.

## Learning how much search an action deserves

Use the [paired continuations](#fitted-intervention-result) for
training and diagnostics only. For each eligible decision reconstruct
the acting seat's observation. Compare allocations with the same five
sampled worlds, the same 1000-visit pilot searches and the same
follow-up seeds **per world**. Use 4000 iterations in slots zero and
two and 2000 in each remaining slot. This is an equal-work proxy for
the live parent's two timers and six batches. Reuse an identical
search within a decision. No policy gets to see the other allocations'
search results. Keep the one-to-three vote weights.

| Rule | Opponent options for follow-up | Longer searches |
|---|---|---|
| Parent | Fitted 85% mass plus local visit leaders | Original slots |
| Focus | Top fitted mass, including ties | Original slots |
| Narrow | 50% mass plus local leaders | Original slots |
| Wide | 97% mass plus local leaders | Original slots |
| Uncertain | Wide when the sum of squared pooled reply probabilities is below 0.5, otherwise Narrow | Original slots |
| Budget | Parent | Two smallest gaps between first and second own pilot visit counts |

Preserve the order of all unpromoted worlds. For each allocation,
compare its votes on the **two recorded attempts**. Prefer the
original on a tie. Charge the difference in the two observed terminal
scores only if this preference changes relative to the recomputed
parent. Thus a switch to the better arm earns its avoided regret
and a switch to the worse arm pays its regret. Equal outcomes have
no influence on the target. Score all other cases, including missing
opportunities, as zero. Track how often the unrestricted winner
falls outside this pair. Do not impute its value. This restricted
comparison cannot demonstrate that the policy wins games.

Fit one standardized ridge regression per alternative on the train
split only with penalty 100 and unpenalized intercept. Predict its
marginal gain over the control from pilot vote gaps and concentration,
the fitted reply distribution, type of action and disagreement across
worlds. Use the highest strictly positive prediction or keep the
control. Freeze the weights before diagnostic reanalysis. Average
both seats per game. Report mean, paired standard error and one-sided
lower bound at threshold 1200 for each of the six contrasts on the
reused diagnostic split. Compare these allocation rules directly in
separate training matches against the same parent. Reserve independent
matched-CPU windows for any selected policy. No diagnostic or model
selection game qualifies for promotion.

### Training on entire matches

Freeze the [paired allocation definitions](#learning-how-much-search-an-action-deserves)
before opening any player comparisons. Train a discrete choice of
allocation policy on full-game scores against the guarded fitted
six-batch parent. Include Focus, Narrow, Wide, Uncertain, Budget
and the fitted regret selector, in that tie order. Use the same
assigned teams and both seats for every contender. Do not eliminate
a policy on prediction or restricted-pair accuracy. Select on wins.
The live alternatives use the original two 5 ms timers and three
fixed-work searches. Keep all player actions, fallback, preview,
replacement, initial samples and vote weights. Neither player
receives its opponent's submitted choice.

Use `transfer reserve-allocation windows.tsv`. Require the full
displayed-roster reservation through both 55% tests. Each stage
below uses consecutive Sets draws and blocks of 32 pairs, except
the four-pair smoke block. Run up to eight workers on the shared
M5 Max. Rotate which candidate starts each block. Preserve the
first attempted blocks, all measured work and failure reasons.

| Stage | First seed | Pairs per contender | Purpose |
|---|---:|---:|---|
| Smoke | 1045299200 | 4 | Replay and validate both roles |
| Calibration | 1048576000 | 256 | Six fixed batches, process CPU only |
| Confirmation | 1051852800 | 256 | Only if calibration required a change |
| Selection | 1055129600 | 1024 | Full-game training |
| Qualification A | 1058406400 | 2048 | Selected contender only |
| Qualification B | 1061683200 | 2048 | Independent replication |

Apply [symmetric deadlines](arena.md#symmetric-decision-deadlines)
on this new schedule. After smoke require reliability and matched
total CPU per contender and stage. If calibration spends over 105%
of the parent, drop one fixed batch. Below 95%, add one. Require
any changed budget to pass confirmation. Retire unused draws. Do
not inspect outcomes to choose budgets. A contender failing
confirmation, reliability, replay or matched spending cannot win
selection. Choose the highest minimum of terminal and adjudicated
scores on selection, strictly above 50%. Hold out both qualification
windows from that choice. A second improvement requires both scores'
paired lower bounds above 50% in both windows and the cost and
reliability gates. Use the 99-bet statistic at threshold 3200,
spending 0.000625 across the two qualification windows. Report
scores separately. Do not fall through to the next candidate on
a failed trial. Require independent external transfer before general
promotion.

The reservation reproduced the earlier schedule digest and reached
5097471 distinct displayed teams before allocation. Its cumulative
totals after smoke, calibration, confirmation, selection, A and B
were 5097479, 5097991, 5098503, 5100551, 5104647 and 5108743.
All 5636 draws kept the original consecutive seeds. The full audit
took 482.96 s elapsed, 339.26 CPU s and 717144064 bytes of peak RSS.

### Regret reanalysis results

The [frozen fit and measurements](../probes/search/evidence/regret)
at a3c1c82 account for all 7910 eligible training decisions and 1973
diagnostic decisions. They used 409156000 and 101717000 iterations
respectively after sharing identical searches. On the M5 Max one
process used 809.23 CPU s in 1041.81 s elapsed, with peak process
RSS 36700160 bytes. To reproduce, build the staged executable at
that revision (SHA-256
`d6f90a9faf6fd3fc309dfd15e2e0a67324c91a325760b681eb50b3e6b347f145`).
Use the verified parent and continuation files from
[the paired fit](#fitted-intervention-result).

```sh
"$engine" distill allocate train.tsv a.tsv test.tsv b.tsv regret > paired.txt
e=probes/search/evidence/regret
cmp "$e/paired.txt" paired.txt
cmp "$e/model.txt" regret/model.txt
gzip -dc "$e/train.tsv.gz" | cmp - regret/train.tsv
gzip -dc "$e/test.tsv.gz" | cmp - regret/test.tsv
```

The columns x0 to x11 are the sum of squared reply probabilities,
maximum reply probability, probability of Tera and switching,
expected support, expected frequency of leading the local visit count,
expected pilot score margin, pooled player vote margin, pooled
concentration, fraction of matching local leaders, mean local
vote margin and range of local margins. Count a tied visit leader
in every tied reply's pilot feature. Use the last highest-visit
action when measuring own agreement. The training fingerprint
includes the source of allocation.rs.

| Diagnostic allocation | Changed preference | Winner outside pair | Gain pp | SE pp | Lower pp |
|---|---:|---:|---:|---:|---:|
| Focus | 383 | 304 | +0.488 | 0.544 | −1.805 |
| Narrow | 351 | 249 | +0.488 | 0.503 | −1.632 |
| Wide | 495 | 217 | −0.439 | 0.537 | −2.640 |
| Uncertain | 334 | 185 | −0.293 | 0.463 | −2.208 |
| Budget | 121 | 115 | +0.049 | 0.297 | −1.297 |
| Regret | 231 | 190 | +0.146 | 0.417 | −1.695 |

No lower bound cleared zero. The recomputed parent chose outside
the pair 110 times. Regret chose Focus, Narrow, Wide, Uncertain,
Budget and the parent 229, 600, 94, 128, 321 and 601 times. Keep
the planned full-game comparison independent of these outcomes.

### Playing and replaying the allocations

Use the staged release with SHA-256
`7be7bdd7b27f027387412c3643cd5ffda10eb88cfceb76fa69384a25a5f4e30e`.
This is also the collector for the [v11 deadline smoke](arena.md#auditing-adjudicated-v11-games).
One directory per mode holds the smoke, spending, selection and, for
the winner, qualification blocks. Use the lower-case rule name
followed by `-replies`. The directory argument to select and qualify
contains those directories. For each collection in a fresh directory
use the stage name, a hyphen, two-digit block index and .tsv.

```sh
mkdir -p panels/focus-replies
"$engine" distill series allocate play focus-replies 6 smoke 0 > panels/focus-replies/smoke-00.tsv
"$engine" distill series allocate verify focus-replies 6 smoke panels/focus-replies
"$engine" distill series allocate play focus-replies 6 calibration 0 > panels/focus-replies/calibration-00.tsv
```

After collection, `distill series allocate select panels` verifies
each policy's smoke and calibration, any required confirmation and
eligible training blocks. `distill series allocate qualify panels`
repeats selection before checking A and B without access to other
candidates' holdouts. The score verifier checks the recorded search
votes, chosen attempts, natural battle results, code identity and
all per-decision clocks. The separate work ledger counts the
allocations from stderr. Replaying a receipt does not rerun MCTS
or measure fresh CPU.

The [smoke blocks](../probes/search/evidence/regret/smoke.tar.gz)
passed all 48 native replays with no late decision. All six
four-pair blocks fell outside matched spending. Use the declared
256-pair calibration to choose budgets. Two workers took 29.57 s
elapsed and 54.84 CPU s with 23396352 bytes peak RSS. There were
46079800 iterations across both players and two partial searches,
neither empty. In 142 complete allocation decisions the learned
player chose Focus 46 times, Narrow 56, Wide 4, Uncertain 7, Budget
9 and Parent 20.

### What one opponent reply is worth

The two-action diagnostic above cannot value a third winning move.
Here the three searches vote over every legal player action and we
play out **each distinct choice**. This measures the benefit of
spending some of the same search on a specific reply. It also measures
the cost of diverting iterations from the other replies.

Reuse the [fitted self-play archive](#self-play-archive)
as development data only. Freeze the following before collecting
these outcomes.

* For each of 4096 training and 1024 diagnostic games, consider
  both seats independently. Skip 0, 4, 8 or 12 move requests from
  the two low bits of the seat stream seed after flipping bit 53
  of the match seed. Take up to three subsequent initial move
  attempts with a choice and ten complete searches in the parent.
  Stop at the first changed decision per seat. Preserve unavailable
  probes and require at least 90% of attempted probes to complete
  on each split. Never replace a seed.
* Reconstruct the observation before submission. Project five
  worlds and give each a 1000-iteration pilot. Use the original
  fitted probabilities and retain the local visit leaders and
  85% rule, including ties. For each of Restore and Drop, choose
  the canonical opponent action that could change the most worlds.
  Break ties by higher and lower probability divided by support,
  respectively, then by the first canonical index. Restore that one
  omitted action wherever available. Drop that one retained action
  wherever at least two remain before the edit. Preserve donor
  order. The two edits are independent.
* Use 4000, 2000, 4000, 2000 and 2000 iterations, respectively,
  for the five follow-ups in all arms. Share the world, RNG seed
  and identical searches across arms. The key is SplitMix64 of the
  modified match seed XOR the request rotated left 32 and the seat
  index. Keep the parent's 1 to 3 pilot to follow-up vote weights.
  This deterministic probe approximates its two timed searches.
  It is separate from metering the deployed player.
* Hold all earlier attempts and the peer's simultaneous attempts
  fixed. After the intervention use guarded fitted replies with
  six batches on **both** seats, including retries. Use the
  [paired continuation](#paired-decisions-in-fitted-self-play)
  chance and policy streams and rotate arm order by seed plus seat
  modulo three. Score the forced move by terminal win, half draw or
  loss from the acting seat. Identical choices have exactly zero
  difference and need no duplicate game. Keep every distinct
  continuation and replay its complete trace.
* For each edit separately, regress edited minus parent terminal
  points on the full set of available proposals, including zeros.
  Use standardized ridge slopes with penalty 100 and an unpenalized
  intercept. Inputs are Tera, switch, support, pilot visit share,
  fraction leading, pilot score margin, fitted probability, its
  support correction, fraction of edited worlds, average menu
  length, reply concentration and maximum, own vote margin and
  concentration, leader agreement and mean local margin. All are
  available before follow-up search. Select the largest positive
  predicted gain, preferring Restore on a tie and keeping the
  parent on zero.
* Report always Restore, always Drop and the fitted rule. Average
  the signed changes over both seats of each original seed. Null
  and unavailable opportunities contribute zero. The stopping
  rule permits at most one nonzero contribution per seat. Use
  the paired lower bound at threshold 600 as a diagnostic. This
  reuses old development games and cannot promote a player.
  Require new games, paired bounds, symmetric deadlines and
  matched CPU for promotion.

Use the staged probe and the two self-play TSVs. Collect blocks
0 through 127 for train and 0 through 31 for test. Concatenate
each split in block order as roots.tsv and held.tsv. Fitting
recomputes every menu and vote, checks the archive against the
parent decision prefix and replays the outcomes before training.

```sh
"$engine" distill marginal collect train 0 train.tsv > train-000.tsv
"$engine" distill marginal collect test 0 test.tsv > test-000.tsv
"$engine" distill marginal fit train.tsv roots.tsv test.tsv held.tsv marginal
```

### The value of a second pass

Skipping follow-up search can save time. The value of spending that
time depends both on how likely the first move is to change and on
whether the replacement would be better. Learn those quantities
separately from the first fitted search player. Freeze this design
before collecting continuation scores.

1. Use every initial move request in the [self-play archive](#self-play-archive)
   with ten complete searches and a unique winner of the combined
   five 1000-visit pilots. Reconstruct early and final choices from
   those same visits. Preserve every unchanged choice with zero
   difference. Skip a tied pilot even if the final choice is unique.
2. For each seed and seat with disagreements, sample one of them
   using the seat stream with bit 52 of the game seed flipped.
   Continue both the full choice and the pilot winner to the end
   with the [paired protocol](#paired-decisions-in-fitted-self-play).
   Both agents are the guarded six-batch fitted parent. In particular,
   they resume immediately on a refusal. No new search is used to
   relabel the root. The target is full minus early terminal points.
3. Use the probability that the pilot winner loses the final vote
   under the [frozen choice predictor](#choice-prediction-results).
   Conditional on a change, estimate the signed benefit of full
   search by ridge regression. Weight the sampled disagreement
   by the number of disagreements on that seat. Use standardized
   slopes, penalty 1000 and an unpenalized intercept. Other features
   are mean, minimum and standard deviation of the pilot winner's
   visit share, frequency of leading, switch and Tera indicators,
   gap to second place, second-place action's frequency of leading,
   pooled concentration and total switch and Tera shares.
4. Multiply the probability of changing by the predicted benefit
   given a change. Spend the least search where this product is
   lowest. Use the first quartile over all eligible training roots,
   at zero-based sorted index floor(n/4). Stop after the pilots
   strictly below the threshold. Compare with always stopping and
   with the same quartile rule on probability of a change alone.
   Use only the signed value rule for live play.
5. For each of the 1024 diagnostic games, estimate the change from
   **one** randomly chosen eligible decision per seat. For a
   proposed stop at the sampled disagreement use early minus full
   points times the ratio of disagreements to eligible decisions on
   that seat. Otherwise use zero, including seats with no eligible
   decision. Average the seats before estimating the standard error
   and paired lower bound at threshold 600. Report how many moves
   would change on all recorded paths. This diagnostic values a
   single stop. The live trial must also measure the effect of
   spending the savings elsewhere.

Collect 128 training and 32 diagnostic blocks with the staged
probe, then concatenate in numeric order within each split. A
record for each seat gives the parent digest, number of eligible
decisions and disagreements, and sampled decision index if any.
Fitting requires every parent, both outcomes of each disagreement
sample and no extra rows.

```sh
"$engine" distill depth collect train 0 train.tsv > train-000.tsv
"$engine" distill depth collect test 0 test.tsv > test-000.tsv
"$engine" distill depth fit train.tsv a.tsv test.tsv b.tsv depth
```

### Direct tests of marginal replies and search depth

Keep the two learned policies independent of the [six-way
selection](#training-on-entire-matches). Both use the same
fitted six-batch self-play decisions and guarded six-batch
continuations. Hold that guarded teacher fixed as their opponent. A pass demonstrates
improvement relative to this teacher only. Any competing successors
still need a fresh comparison.

Run `transfer reserve-direct windows.tsv`. The [reservation](../probes/search/evidence/direct/windows.tsv)
reconstructs the earlier displayed-roster exclusions through both
allocation windows, then retires the four adjudicated v11 smoke
pairs. All 17416 further draws used both seats' rosters without
a collision or refill, reaching 5143583 distinct rosters. The
check took 341.12 s elapsed and 290.10 CPU s with 718127104
bytes peak process RSS on the shared M5 Max.

| Learned policy | Smoke | Calibration | Confirmation | A | B |
|---|---:|---:|---:|---:|---:|
| [Marginal replies](#what-one-opponent-reply-is-worth) | 1068236800 | 1071513600 | 1074790400 | 1078067200 | 1081344000 |
| [Depth](#the-value-of-a-second-pass) | 1084620800 | 1087897600 | 1091174400 | 1094451200 | 1097728000 |

Use consecutive Sets draws in blocks of 32 pairs. No additional
criterion based on the diagnostic scores selects which policies to
play. Use the [symmetric deadline rule](arena.md#symmetric-decision-deadlines)
in all stages. Keep the five pilots, parent vote weights, 60 ms
guard, preview and replacement policy, and Exchange48 fallback.
Use the parent on private retries. Marginal replies may apply
one proposal per decision. Depth may stop after the five pilots
on a unique vote winner, spending more fixed batches elsewhere.

1. Verify four smoke pairs per policy. Use six fixed batches
   for marginal replies and eleven for Depth. Keep two 5 ms
   follow-ups when continuing and divide fixed batches among
   the remaining three as usual.
2. Check reliability and match spending on 256 new pairs. If
   reliable but outside 5% of the parent's total process CPU,
   allow a single change based solely on the clocks. Increase
   or decrease the marginal player's fixed budget by one.
   For Depth add 24 times (parent CPU divided by challenger
   CPU minus one), rounded to nearest integer with ties away
   from zero and limited to four batches in either direction.
   This estimates one batch as roughly 1/24 of average cost,
   including turns with no follow-up. Confirm the new budget
   on 256 separate pairs. Reject unreliable or still unmatched
   policies. Retire unused confirmation draws.
3. For each eligible player, use 4096 fresh pairs in A and
   4096 in B. Require complete replay, aggregate CPU within 5%
   and reliable clocks in each panel. Require paired one-sided
   lower bounds above 50% for **both** terminal and adjudicated
   scores in **both** panels. Use threshold 6400 in the paired
   mixture, allocating at most 0.00125 across eight bounds.
   No pooling, replacement draws, restarts of failed games or
   promotion on a point estimate. A direct win still requires
   independent transfer before a competitive claim.

### Checking the two continuation archives

Use 8b806dc for the marginal study and 349102c for Depth.
The staged release executable SHA-256 values in the same order
are `40c54f374861f5ca46bd1e918f46ff147cf20b20d9d68dcf4368e9fe7dc9093a`
and `591684af6cb6428a575384a49ee9e62b2314ab13f6027cac9a6edcdd765ad333`.
The first build repeated the earlier six-policy diagnostic after
sharing the follow-up searches. The 7910 training rows, 1973
diagnostic rows and every fitted coefficient matched the earlier
artifacts byte for byte. The model header changed with the source
digest. This took 940.09 s elapsed and 770.51 CPU s with 37765120
bytes peak RSS.

In the first 32 training games the marginal study completed all
157 attempted probes. Restore changed 14 decisions and Drop
changed 19. Either changed the move at 29 roots and two roots
needed three distinct continuations. All 60 continuations replayed.
Depth recorded 1718 eligible decisions with 532 disagreements.
All 64 seats contributed a sampled pair. These are training
counts, with no score gate. Both studies replayed the first
block and then rejected a truncated archive. Both also rejected
a changed seat and a damaged continuation digest. Changing a
recomputed vote or swapping a Depth arm failed as well. No failed
fit published a model.

### Allocation spending result

At c236a10 the [48 calibration blocks](../probes/search/evidence/regret/calibration.tar.gz)
replayed all 3072 games after extraction. The [clock check](../probes/search/evidence/regret/calibration.txt)
found no late decisions in 187554 requests. Three required a
second attempt. The largest candidate request used 63.686 ms
of CPU across attempts. The largest parent request used 60.470 ms.
Use six batches for all six players. Retire both the calibration
and unused confirmation draws.

| Policy | Candidate CPU s | Parent CPU s | Difference |
|---|---:|---:|---:|
| Focus | 399.678 | 405.114 | −1.34% |
| Narrow | 390.019 | 395.409 | −1.36% |
| Wide | 393.413 | 384.284 | +2.38% |
| Uncertain | 408.399 | 406.147 | +0.55% |
| Budget | 392.475 | 393.041 | −0.14% |
| Regret | 389.753 | 391.469 | −0.44% |

Two workers took 2677.65 s elapsed and 4769.28 CPU s, with
33226752 bytes peak process RSS. Both the [work ledger](../probes/search/evidence/regret/calibration-work.tsv)
and the replays counted 4045596700 iterations. The traces contain
1654036 samples including those preceding a fallback. The stderr
sample summaries omit 535 such samples. The learned policy made
12576 allocation decisions, choosing the parent 2097 times, Focus
4005, Narrow 3567, Wide 803, Uncertain 1048 and Budget 1056.
Calibration used spending alone. No score from these games selects
a policy.

### Choosing on match scores

**Narrow won selection with 1098 points from 2048 games.** All
six policies matched the teacher's CPU and passed reliability. None
cleared 50% on the lower bound. This is a discrete fit on match
results. The filter coefficients are unchanged. Only the held-out
comparisons below can establish a second gain against the teacher.

| Policy | Terminal and adjudicated | Lower | Challenger CPU s | Parent CPU s |
| --- | ---: | ---: | ---: | ---: |
| Focus | 53.32% | 49.33% | 1434.129 | 1449.095 |
| Narrow | 53.61% | 49.53% | 1431.716 | 1447.743 |
| Wide | 43.75% | 39.64% | 1400.467 | 1378.092 |
| Uncertain | 50.63% | 46.65% | 1441.203 | 1440.243 |
| Budget | 50.39% | 46.56% | 1426.086 | 1422.055 |
| Regret | 52.00% | 47.92% | 1420.346 | 1424.195 |

The [192 blocks](../probes/search/evidence/regret/selection.tar.gz)
at c236a10 replayed all 12288 games. Five of 722594 decisions
needed retries. None ran late. The largest challenger and parent
charges were 60.579 and 70.394 ms. The [replay](../probes/search/evidence/regret/selection.txt)
counted 5833603 searches with 12592492000 iterations. The
[work ledger](../probes/search/evidence/regret/selection-work.tsv)
agreed on iterations and omitted 2530 samples from the sample
summaries before fallback. Regret chose Parent 7512 times, Focus
15159, Narrow 13311, Wide 3314, Uncertain 3853 and Budget 3917.

Three groups of two workers covered offsets 0–11, 12–23 and
24–31. They took 6181.67, 6262.70 and 4141.79 seconds elapsed
respectively and used 17209.04 CPU s together. Peak process RSS
was 31309824 bytes. Reproduce with the [frozen release](#playing-and-replaying-the-allocations).

```sh
mkdir panels
for stage in smoke calibration selection; do
  tar -xzf "probes/search/evidence/regret/$stage.tar.gz" -C panels
done
"$engine" distill series allocate select panels
```

The selection scores and bounds are descriptive. Keep both holdouts
at six batches, with `narrow-replies` alone facing the guarded
six-batch teacher.

### Narrow validation result

**Narrow failed the first independent window.** Keep the guarded
six-batch fitted teacher. Close both conditional transfers and
do not substitute a different selection candidate. Narrow's
selection used game results without changing the learned weights.

| Start | Points / games | Terminal and adjudicated | Lower | Narrow CPU s | Teacher CPU s |
|---|---:|---:|---:|---:|---:|
| 1058406400 | 2138 / 4096 | 52.20% | 49.25% | 2966.945 | 2983.882 |
| 1061683200 | 2212 / 4096 | 54.00% | 51.02% | 2950.775 | 2982.103 |

Both windows matched aggregate CPU. The [replay](../probes/search/evidence/regret/trial.txt)
counts 496504 decisions and five retries, no late decisions and
peak charges of 60.758 and 60.851 ms. The [ledger](../probes/search/evidence/regret/trial-work.tsv)
and replay agree on 9811966600 iterations and 10071 fallbacks.
The log summaries omit 1590 samples before fallback. The first
32 offsets used two workers and the next two groups of 16 used
one each. Their elapsed times were 4990.57, 4747.14 and 4832.04 s.
They spent 11938.18 CPU seconds in aggregate, at peak process RSS
32161792 bytes on the shared M5 Max.

After the selection replay above, extract the [trial](../probes/search/evidence/regret/trial.tar.gz).
Use the same c236a10 staged release. Both cost and replay checks
exit successfully. The joint qualification intentionally exits
nonzero after reporting both windows because A missed the bound.

```sh
tar -xzf probes/search/evidence/regret/trial.tar.gz -C panels
for window in a b; do
  "$engine" distill series allocate verify narrow-replies 6 "$window" panels/narrow-replies
done
"$engine" distill series allocate qualify panels
```

Joint verification took 14.39 s elapsed and 13.98 CPU s with
18677760 bytes peak RSS. Both independent verifications matched
the corresponding trial rows byte for byte.

### Which close action deserves protection

The [first paired fit](#fitted-intervention-result) used aggregate
votes, switch, Tera, priority and status indicators. Test whether
the observation features of the native action ranker can identify
costly pruning mistakes on the same decisions. Reuse its 36 inputs
and training implementation. Initialize new weights for both a
linear comparison and a 16-hidden-unit nonlinear comparison.
No Student32 weights or continuations enter the labels.

Reconstruct each original player channel and both accepted or
retried **attempts** using the c9f0585 [paired archive](#collecting-paired-attempts).
Rank only the two legal options. The target is whichever attempt
earned the greater terminal score under the guarded fitted
six-batch continuation on both sides. Include an example once
per half point lost by the worse attempt. Equal scores contribute
no update. Require at least 90% of training regret to be encodable.
Fit and serialize both models before opening the diagnostic split.

On the reused diagnostic split measure the change from protecting
the first move to protecting the second. Take the second only if
ranked first in both menu orders. Compare the linear model, the
nonlinear model and requiring both to agree on the switch. Keep
the original on an unencodable pair. Include zero for missing
opportunities and average both seats per seed. For each rule
require 90% diagnostic coverage, at least 64 changes and a positive
paired lower bound at threshold 600 before trying to guide search.
This measures the cost of a binary choice on known close pairs.
It cannot establish the value of actually dropping an option
from a search. Even a passing rule needs independent live tests.

```sh
"$engine" distill branches prefer train.tsv a.tsv test.tsv b.tsv preference
```

Use the training, training-pair, diagnostic and diagnostic-pair files
in the same order as `distill branches fit`. The command replays
the two original inputs per split, verifies both continuations
and records every target weight and diagnostic decision.

### Close-action ranking result

Keep the fitted parent's visit winner. None of the three choices
qualified for a live pruning test. At 741829c, the [training ledger](../probes/search/evidence/branches/preference/training.tsv.gz)
recovered all 4074 half points of regret from the 2037 decisive
pairs in 7910 close decisions. The evaluator encoded all 1973
[diagnostic decisions](../probes/search/evidence/branches/preference/diagnostic.tsv.gz).
The two continuations agreed on the terminal score on 1451 of them.

| Rule | Changes | Better | Worse | Gain pp | Paired SE pp | Lower pp |
|---|---:|---:|---:|---:|---:|---:|
| Linear | 988 | 140 | 118 | +1.074 | 0.781 | −2.018 |
| Nonlinear | 982 | 134 | 127 | +0.342 | 0.792 | −2.791 |
| Agreement | 873 | 121 | 107 | +0.684 | 0.734 | −2.202 |

The [two fitted models and report](../probes/search/evidence/branches/preference)
used the staged executable with SHA-256
`3a351c864dc417bdc8d26aebf5429381ce54ae4d12db5db48119181fe784191b`.
Verification and fitting took 47.46 s elapsed and 18.58 CPU s
with peak process RSS 27803648 bytes on the shared M5 Max.
A truncated training archive and a substituted diagnostic record
both failed before publication. The estimates compare one
intervention per seat on reused development data. They provide
no evidence of successive full-game improvements.

## Training a reply policy on paired match scores

Measure how much competitive value the search gains from spending
effort on a class of replies. Change four parameters together. Use
[the original fitted reply player](#direct-search-improvement)
with the 60 ms guard and six follow-up batches as both the starting
policy and the opponent. Keep it frozen during training. Neither
the rival's input nor its current choice is visible to the policy.
The [reply coverage audit](random-battle.md#which-replies-survive-search)
motivates the classes. Fit exclusively on fresh OU Sets games.

Given the current model's positive reply probabilities `p` over
the union of five pilot worlds, use local masses proportional to

```text
p^(1.5^c) * 4^(t * is_tera + s * is_switch) / support
```

Support is the fraction of pilots offering that reply. Only score
actions available in the current world. Retain the first 85% of
mass, cutoff ties and every local visit leader. Keep all pilot
votes. Scale the follow-up votes by `3 * 2^v`. At zero settings
this gives the parent. The four coordinates in bit order are
Tera priority, switch priority, concentration and follow-up
weight. These changes affect branch allocation and the importance
of its votes. They leave the donor search and evaluator intact.

### Paired training design

Use the 16 corners of the four-dimensional cube with coordinates
−1 and +1. A set bit means +1. Split each training window into
eight consecutive groups of equal size. For group `i` from 0 to
7 use masks `i` and `15-i` on every draw against the same parent.
Swap seats in each matchup. Within each group alternate which mask
plays first by block and group parity. Mix all eight groups at
each block offset. Use up to eight workers on the shared M5 Max.
Archive the first attempts. Run the [symmetric deadline check](arena.md#symmetric-decision-deadlines)
and check the recorded actions, vote totals and costs. Check reliability
and require total player CPU within 5% of its teacher at every
corner before fitting. Smoke only checks replay.

For each draw compute the score difference between the two masks,
averaging both seats. Multiply by the sign of the first mask for
each coordinate. Average across draws. This estimates a marginal
effect of changing the allocation over the other sign combinations
on the generator population. The signs are balanced by design.
Compute these differences separately for terminal outcomes and
deadline adjudications. Average the two estimates for learning.
Use one update in the resulting direction. Divide all four
components by the larger of 0.02 and the largest absolute component.
This limits the effect of small estimates and keeps every learned
parameter within the tested range. Do not select the highest
scoring corner or claim a gain on training games.

| Phase | First draw | Unique pairs | Games |
| --- | ---: | ---: | ---: |
| Training smoke | 1104281600 | 32 | 128 |
| Paired training | 1107558400 | 4096 | 16384 |
| Updated player smoke | 1110835200 | 4 | 8 |
| Calibration | 1114112000 | 256 | 512 |
| Confirmation only after adjustment | 1117388800 | 256 | 512 |
| Direct A | 1120665600 | 4096 | 8192 |
| Direct B | 1123942400 | 4096 | 8192 |

Reserve all windows with `transfer reserve-tuning windows.tsv`.
Require distinct displayed rosters through the deadline rehearsal.
Use six batches in calibration, adjust once by one batch in the
direction of matched cost only if needed and require confirmation
on any change. Require reliability and CPU matching within 5% in
each direct window. Use the paired 99-bet bound with threshold
6400. All four lower bounds must exceed 50%, two windows times
terminal and adjudicated score. This spends at most 0.000625.
Keep the other qualification conditions, including independent
opponents and transfer, separate from beating the teacher.

The [reservation](../probes/search/evidence/tuning/windows.tsv)
reached 5169767 distinct displayed rosters with no substitutions.
The transfer checker used 299.03 CPU s over 501.88 s with peak RSS
717586432 bytes on the shared M5 Max. Its SHA-256 was
`b1a0f8505de3cbc6132ac515194cbfebae7deb4a07aa19af6a33996a831dea17`.

### Replaying the paired policy shifts

Use the staged search release with SHA-256
`dfc1661584e6e50df1aab6faaa6d485f19eaf411532bb134c7788f336d8843b4`.
Each two-digit mask directory contains `smoke-00.tsv` or
`train-00.tsv` through `train-15.tsv`. The smoke has four draws
per mask. Each training file has 32 draws. At block offset `j`
visit groups starting at `j` modulo eight. Play the smaller mask
first when the sum of group and offset is even. Run the two masks
of a group consecutively on the same worker. The verifier checks
the schedule, recorded votes with their assigned weights, terminal
outcome, CPU charges and adjudication. A successful fit publishes
the four settings, a digest covering all training blocks and both
sets of marginal effects. The standard errors stratify differences
by the eight mask pairs.

```sh
"$engine" distill series tune play smoke 0 0 > "$root/00/smoke-00.tsv"
"$engine" distill series tune verify "$root"
"$engine" distill series tune play train 15 0 > "$root/15/train-00.tsv"
"$engine" distill series tune fit "$root" learned
```

All [128 smoke games](../probes/search/evidence/tuning/smoke.tar.gz)
[replayed](../probes/search/evidence/tuning/smoke.txt) across the
16 masks. The 8176 decisions had no late charges. Mask 03 spent
6.296 CPU s against 5.958 s, outside the 5% tolerance. This
four-pair block tests replay only. Keep all training budgets at six
batches and require every training corner to match. The [work ledger](../probes/search/evidence/tuning/smoke-work.tsv)
shows 152508200 iterations, 1387 guard stops and 19 empty calls.
One worker used 204.16 CPU s over 347.54 s with peak process RSS
24330240 bytes. Replay took 16.62 s and 5.70 CPU s.

## What spending Tera changes

The [first intervention](#fitted-intervention-result) selected a
close vote at a random depth in each game. Saving Tera applied to
only 43 of the diagnostic seats. Instead, measure the value of
Terastallizing **on the move the teacher actually selected**.
Keep the move index and target fixed. The alternative must be
shown in the player's own legal menu without Tera. It leaves the
resource available on later turns.

Use the [fitted self-play](#self-play-with-the-first-fitted-filter)
archive with its existing 4096 training and 1024 diagnostic draws.
In the training logs 7181 of 8192 seats submitted a Tera action
and none submitted it twice. Count only first attempts on normal
move requests with all five pilots and five follow-ups. Omit
fallback and forced choices. A seat with no qualifying action has
an explicit marker and contributes zero to the draw's gain.

Force the saved public prefix and the original opponent command
on that request. Run both actions to completion from the same
match seed. Reuse the [paired continuation streams](#paired-decisions-in-fitted-self-play)
and rotate branch order by seat and seed. Use the guarded
six-batch fitted policy for both seats in both continuations.
Retain the 250 ms rejection rule for interrupted or late training
labels. This is a counterfactual training set. It does not
adjudicate wins between players.

Fit the terminal score of deferring minus that of spending now,
from the acting seat. Use the same standardized ridge fit with
penalty 100 and an unpenalized intercept. The features are the
two final vote shares, the average ordinary-minus-Tera share
in pilot and follow-up searches separately, both active HP
fractions, standing fractions, whether a damaging move matches
the Tera type, the change in Tera use (always −1 here), the
reduction in maximum vulnerability to either displayed opposing
type and whether the opponent has spent Tera. The type calculation
uses the public current types and the acting player's Tera type.
It does not inspect the opponent's actual moves.

On the diagnostic split compare deferring on a positive prediction
and always deferring. Average over both seats in every draw,
including missing opportunities. Use a one-sided lower bound
at threshold 400 and at least 64 changes for each rule to merit
further testing. These reused positions cannot qualify a policy.
A new teacher would require new continuations.

```sh
"$engine" distill branches tera collect train 0 train.tsv > train-000.tsv
"$engine" distill branches tera verify train train.tsv train-pairs.tsv
"$engine" distill branches tera fit train.tsv train-pairs.tsv test.tsv test-pairs.tsv model
```

Collect 128 train and 32 test blocks in separate files. Each
block contains 32 consecutive draws. Concatenate each split in
numerical order for verification and fitting. Keep the original
votes, forced commands, native decisions, measured work, seeds,
outcomes and replay identities. Use up to eight workers on the
shared M5 Max.

The staged search executable has SHA-256
`b9979071addc1b557b4ae1a3a0638b44958388a8faf30359ede6b6cb18b3dd60`.
The first 32 training draws yielded 58 eligible choices and six
markers. Both continuations replayed for every choice. This block
took 116.43 s elapsed and 71.30 CPU s with 27082752 bytes peak
process RSS. Keep it in training. The verifier rejected an altered
request, reversed branch label, changed trace digest and incomplete
archive.

### Second-pass diagnostic result

Of 200776 eligible training decisions, 61106 changed after
the second pass. Full search won 1041 of 8053 sampled comparisons
and lost 786. On the diagnostic split it won 279 and lost 193
of 2012. All other continuations tied on terminal points.

Across 50840 eligible decisions in the 1024 diagnostic games,
the [recorded estimates](../probes/search/evidence/direct/depth/results.txt)
below measure the effect of a single early stop. Units are
percentage points. The standard errors and lower bounds use
the paired seat averages.

| Stop rule | Stops | Changed actions | Early minus full | SE | Lower |
| --- | ---: | ---: | ---: | ---: | ---: |
| Always | 50840 | 15173 | −0.978 | 0.327 | −2.296 |
| Change probability | 13064 | 867 | −0.019 | 0.076 | −0.879 |
| Signed value | 12987 | 2418 | −0.085 | 0.102 | −0.967 |

The signed rule changed 1551 more actions than the probability
rule and did not demonstrate a gain. Keep the registered signed
rule in the live comparison. It must earn enough on deeper searches
to pay for early stops elsewhere.

Recover the [paired archive, ledger and coefficients](../probes/search/evidence/direct/depth)
with the 349102c executable specified above. The compressed
training parts contain 64 blocks each. The per-position
`train.tsv.gz` and `test.tsv.gz` are outputs of fitting.

```sh
d=probes/search/evidence/direct/depth
gzip -dc "$d/train-a.tsv.gz" "$d/train-b.tsv.gz" > a.tsv
gzip -dc "$d/test-branches.tsv.gz" > b.tsv
"$engine" distill depth fit train.tsv a.tsv test.tsv b.tsv depth
```

The 160 blocks took 26890.05 worker seconds and 14800.44 CPU s
in aggregate, with peak process RSS 30605312 bytes. The replay
counted 13759774000 iterations, 17652 fallbacks and 10065 pairs
of verified continuations. Fitting and verification took 18.04 s
elapsed and 10.63 CPU s with peak RSS 60735488 bytes.

### Marginal reply result

Every probe completed, 19150 in training and 4838 in the
diagnostic split. The three searches disagreed on 3695 and 874
decisions respectively. All 7521 training and 1785 diagnostic
continuations replayed under the frozen parent. The
[archive and model](../probes/search/evidence/direct/marginal)
include the decisions for each arm and the paired outcome of
every distinct choice.

Use the 8b806dc staged executable. Decompress the two files
ending in `-branches.tsv.gz` and pass them to `distill marginal
fit` with the original parent streams as [above](#what-one-opponent-reply-is-worth).
The [results](../probes/search/evidence/direct/marginal/results.txt)
below use 1024 diagnostic games and report change from the
unchanged search in percentage points.

| Edit | Offers | Changed | Better | Worse | Mean | SE | Lower |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Restore | 4831 | 518 | 60 | 70 | −0.488 | 0.574 | −2.843 |
| Drop | 3481 | 455 | 56 | 65 | −0.439 | 0.550 | −2.678 |
| Learned | 2393 | 255 | 41 | 24 | +0.830 | 0.393 | −0.699 |

Neither constant edit helped on average. The learned choice
estimates a gain but its lower bound crosses zero. Keep the
registered full-game test separate. This development sample
cannot establish an improvement over the parent.

The 160 blocks used 18627.40 worker seconds and 10524.87 CPU s
in aggregate with peak process RSS 35536896 bytes. They recorded
1015230000 intervention iterations, 7668837400 continuation
iterations and 7652 fallbacks. Verification and fitting used
1483.30 CPU s over 2549.50 s with peak RSS 48332800 bytes.

### Playing the two direct tests

The staged engine now embeds the two verified [marginal](../probes/search/evidence/direct/marginal/model.txt)
and [depth](../probes/search/evidence/direct/depth/model.txt) models.
The release binary used here has SHA-256
`92fb6d159443219a4f10839abffd41beb3f828f051ca17224e4ee47ae03474bc`.
Use the [registered schedules](#direct-tests-of-marginal-replies-and-search-depth).
An example for the first four marginal pairs follows.

```sh
mkdir -p panels/marginal-replies
"$engine" distill series allocate play marginal-replies 6 smoke 0 > panels/marginal-replies/smoke-00.tsv
"$engine" distill series allocate verify marginal-replies 6 smoke panels/marginal-replies
```

Repeat for `depth-replies` with 11 batches. Use the same names
for `calibration`, any required `confirmation`, then `a` and
`b`. Save blocks in numeric order with at least two digits.
After replaying the cost checks use `distill series allocate
direct marginal-replies panels` or `distill series allocate
direct depth-replies panels` to verify the entire experiment
including both scoring windows. These policies are excluded
from the earlier six-way selection.

Both smoke blocks replayed exactly, with no deadline excess
in 948 decisions. [Marginal](../probes/search/evidence/direct/marginal-play/smoke.txt)
used 7.710 CPU s against 7.535 for its teacher.
[Depth](../probes/search/evidence/direct/depth-play/smoke.txt)
used 3.806 against 4.117. This small operational check does
not change either starting budget. Generation took 18.72 and
9.74 elapsed seconds and 15.51 and 8.17 CPU s on the shared
M5 Max. Peak process RSS was 24150016 and 22822912 bytes.
Each adjacent archive preserves all eight games.

### Direct policy cost checks

Both 256-pair cost checks passed at the registered budgets on
the same 2ef2b08 staged release. Keep six batches for marginal
replies and eleven for Depth. Retire both confirmation windows
unused. No scores were released. Neither cost check tests a
competitive gain.

| Policy | Candidate CPU s | Parent CPU s | Difference | Decisions | Late | Iterations |
|---|---:|---:|---:|---:|---:|---:|
| [Marginal](../probes/search/evidence/direct/marginal-play/calibration.txt) | 390.956 | 388.767 | +0.56% | 31688 | 0 | 643522800 |
| [Depth](../probes/search/evidence/direct/depth-play/calibration.txt) | 372.958 | 370.954 | +0.54% | 30033 | 0 | 572613700 |

The [marginal ledger](../probes/search/evidence/direct/marginal-play/calibration-work.tsv)
records 2567 restores, 3943 drops and 6118 unchanged menus.
The [Depth ledger](../probes/search/evidence/direct/depth-play/calibration-work.tsv)
records 3016 early stops and 8751 continuations. The two runs
took 1039.97 and 1002.50 s elapsed and 783.30 and 747.31 CPU s
with peak RSS 33374208 and 31997952 bytes on the shared M5 Max.

Extract `smoke.tar.gz` and `calibration.tar.gz` from each
adjacent evidence directory into the same `panels` directory.
Both archives replay with the [direct procedure](#playing-the-two-direct-tests)
and the following cost checks.

```sh
"$engine" distill series allocate verify marginal-replies 6 calibration panels/marginal-replies
"$engine" distill series allocate verify depth-replies 11 calibration panels/depth-replies
```

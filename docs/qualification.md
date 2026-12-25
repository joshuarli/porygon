# Qualification evidence — Gen 9 OU, pinned Pikapro vs pinned Showdown

Measured 2026-12-20 on macOS arm64, Node 26, rustc 1.100.1, 18 cores.
Donor: `bd86e0728a719207e564e6a3e05baf08c35d5f27`. Oracle:
`7aa073fb2e466ad984fa24619312f87e42543a46`, provisioned by
`probes/pikapro/scripts/provision-oracle.sh` and linked into the
donor checkout by `probes/pikapro/scripts/sync-oracle.sh`.

Upstream's `cargo conformance` fuzzer is the qualification path:
same seeds, same choices, draw-for-draw `--trace` comparison of
every log line, every `|request|`, and all four channels
(omniscient, spectator, p1, p2). The four authored fixtures from
`docs/m0-native-probe.md` are a subset of this, not the evidence
base.

## Format and backend support

| Format | Backend or adapter | Verified boundary | Status |
| --- | --- | --- | --- |
| Gen 9 OU singles | Native Pikapro bd86e07 | [Packed registrations and command replay](#registered-teams-and-submitted-commands), [one million games](#million-game-differential-results), [platform replays](platforms.md) | Experimental |
| Gen 9 OU singles | Pinned Showdown 7aa073fb | Offline validator, channels, choices and draw sites | Reference |
| Gen 9 OU singles | poke-engine | [Observation-conditioned search](projection.md) with disclosed exclusions | Experimental policy only |
| Gen 9 Random Battle | Native Pikapro bd86e07 | [Sampled battles](#native-differential-runs-and-random-battle), [agent replay](#random-battle-search-differential), [transfer](random-battle.md) | Experimental probe |
| Gen 9 Random Doubles | Native Pikapro bd86e07 | [Porygon Play](#porygon-play-compatibility): engine, page and Showdown agree on 1000 battles | Playable |
| Other combinations | All | No Porygon qualification | Unsupported |

The counts below qualify the recorded cases. Production use remains
open for every format. See the [battle contract](battle-contract.md)
for the distinction between agent inputs and privileged replay data.

## Results

| Run | Configuration | Result |
|---|---|---|
| gen9ou, 20 battles | `--trace` | 20 passed, 0 failed |
| gen9ou, 200 battles | `--legal sets --trace` | 200 passed, 0 failed |
| gen9ou, 100 battles | `--target illusion --trace` | 100 passed, 0 failed (100/100 have it) |
| gen9ou, 100 battles | `--target endless --trace` | 100 passed, 0 failed (99/100 have it) |
| gen9ou, 100 battles | `--target curse --trace` | 100 passed, 0 failed (100/100 have it) |
| gen9ou, 100 battles | `--mirror --trace` | 100 passed, 0 failed |
| gen9ou, 100 battles | `--legal uniform --trace` | 100 passed, 0 failed |
| gen9ou, 200 battles | `--choices 10 --trace` | 200 passed (307,240 probes), 0 failed |

**Earlier sample: 920 differential battles, 0 divergences.** No divergence
was found, so no failure was minimized — there is nothing to
minimize. First divergence, if any, is the next thing to record
here with its saved scenario JSON from `target/conformance/`.

## Porygon Play compatibility

[Porygon Play](play.md) shows the native engine's battles through vendored `pkmn/ps` code. The
check in `play/tests/conformance.rs` plays whole battles with random legal choices and compares
three programs after every request: the engine, the page's own observer and choice code, and
Showdown 7aa073fb. It compares the protocol text, both sides' visible state, and the list of
choices the page can build with the engine's legal choices.

Each format was measured over 1000 battles on 2026-12-22, on macOS arm64. The two Champions rows
were re-measured on 2026-12-24: `championsvgc` over 1000 battles and `championsbss` over 25
battles, both with the page compared.

| Format | Engine against Showdown | Requests | Joint choices compared | Page state | Opponent | Offered |
| --- | --- | ---: | ---: | --- | --- | --- |
| `gen9randomdoublesbattle` | Agrees | 38705 | 3685221 | Agrees | Search, Foresight, Tactician, Strategist, Ace | Yes, default |
| `gen9randombattle` | Agrees | 78741 | 505792 | Agrees | Search, Foresight, Tactician, Strategist, Ace | Yes |
| `gen9doubles` | Agrees | 53322 | 2962252 | 13 fields differ | Untested | No |
| `gen9singles` | Agrees | 105334 | 560554 | 8 fields differ | Untested | No |
| `gen9vgc` | Agrees | 37148 | 2189949 | 7 fields differ | Untested | No |
| `gen9ou` | Agrees | 87743 | 456595 | 4 fields differ | Not in Play | No |
| `championsvgc` | Agrees | 38403 | 2027877, 16 differ (below) | Agrees | Search, Foresight, Tactician, Strategist, Ace (no learned evaluator), Heuristic, Max Power, Random | Yes, default |
| `championsbss` | Agrees | 1222 | 10019 | Agrees | Same opponents | Yes |

Every choice list that was compared matched. The known limits are these:

- The page state differs only in formats with free team building. The table counts differing fields.
  Each is the species or type of an active Pokémon. The first are `gen9doubles` seed 2000280,
  `gen9singles` seed 3000599 and `gen9vgc` seed 4000145 with Minior, and `gen9ou` seed 5000410
  with Morpeko.
- Visible state is not compared for a side whose Illusion stands beside the Pokémon it copies,
  because the log alone does not tell the two apart. Random Doubles had 8 such sides.
- Champions joint choices differ 16 times in 2027877 comparisons, all one class, first at
  `championsvgc` seed 6000108 turn 3: beside an unrevealed Mega Gengar (Shadow Tag), Showdown's
  request marks the partner `maybeTrapped` and the page offers its switches, while the engine
  seat's legal set excludes them because the seat's reconstructed foe ability makes the trap
  look visible. The page matches Showdown; submitting such a switch in Play is answered by the
  battle itself (the switch is refused and a trapped request follows), so play is correct and
  only the seat's legal set — and therefore the foe agent's options against a hidden trapping
  ability — is narrower than the request. This is an upstream `pikapro` seat-reconstruction
  issue, recorded here with its seed; it is not yet reported upstream.
- The vendored Gen 9 data marks Champions' returning species `Past` and its new Mega formes
  `Future`, both illegal in Gen 9. The page's generation wrapper therefore accepts those two
  nonstandard marks as existing, so Champions species, moves and items resolve in the page.
  Species absent from the vendored data entirely would still not resolve; none was counted in
  the runs above.

Random teams were compared with Showdown's generator separately. All 20000 `sodium` seeds and all
20000 `gen5` seeds gave the same teams for `gen9randomdoublesbattle`. To repeat this, run the
first command below in a Pikapro checkout with its oracle provisioned, with and without `--sodium`.
The second command passed 1000 of 1000 battles against Showdown's full trace.

```sh
cargo run --release -p pikapro-conformance --bin random_teams -- --format gen9randomdoublesbattle --seeds 20000 --sodium
cargo conformance --format gen9randomdoublesbattle --legal sets --battles 1000 --trace --seed 1
```

`make play-conformance` runs 25 battles per format and every battle that once failed. Set
`PLAY_CONFORMANCE_BATTLES=1000` to repeat the table. That run ends in failure because it reports the
known differences above. `PLAY_CONFORMANCE_FIRST=5000410` goes straight to a reported seed.
`PLAY_CONFORMANCE_FORMAT=championsvgc` runs one format row only; with
`PLAY_CONFORMANCE_BATTLES=1000` it repeats the Champions row above in minutes.

Hidden information has its own test, `play/tests/isolation.rs`. It changes the opponent's unused
moves, Tera types and reserves, and requires the player's channel to stay identical. Its Champions
case changes the foe's unused moves, items, abilities, natures, Stat Points and reserve sets behind
identical species (a reserve's species is public at preview) and requires the player's channel to
stay identical, with no open team sheet in either channel.

## Gen 9 OU target matrix

On macOS arm64, enumerate every name in the pinned donor's
`crates/pikapro-conformance/src/view/targets.rs` Target::name match
and invoke `cargo conformance --format gen9ou --target NAME --battles 20 --jobs 1 --trace --seed 1`
from its checkout with the synchronized oracle. The run reused the built
release-tools binary. Of 90 names, 67 applied and 23 were explicitly refused.
All 1340 simulations passed, 1333 with their defining set present. Presence
does not establish execution of every interaction. The fuzzer forces sets
outside normal legality and these games are excluded from training.

- 20 of 20 defining sets present — illusion, imposter, knockoff, skillswap, trace, tera, ogerpon, revivalblessing, sleeptalk, metronome, regenerator, curse, runaway, ejectbutton, metronomepast, healblock, milkdrink, hazardmoves, futuresight, ejectpack, arceus, illusionimposter, illusiontera, transformgimmick, spreadcalled, encoreorder, wishlong, revivalragefist, formeimposter, opportunist, neutralizinggas, retaliate, abilitycopy, twoturn, selfko, dancer, ppmemory, spectralthief, dragability, priority, screens, weatherwar, substitute, itemswap, statcopy, typechange, lockin, endure, berryupdate, berrysuppress, updateitems, weathersuppress, trapping, volstack, volstack2, imprison, charge, proteancharge, gastropass, psychoshift.
- 19 of 20 defining sets present — trick, fling, struggle, endless, multihit, multihit2, pinch.
- Unavailable in this format — mega, commander, emergencyexit, octolock, leek, auraguard, newmegas, megasol, chargeredirect, commanderrevival, commandernoguard, primalweather, symbiosis, pledges, sleepclause, parentalbond, dancercopycat, bouncecharge, megaredirect, instruct, redirect, counterinstruct, calledaria.

## Native differential runs and Random Battle

The pinned donor and oracle above were run on both musl targets. The same
67 applicable OU targets used the same seeds, 20 games each and four
jobs. Both reported exactly the presence counts listed above. These are
platform replications of the schedule, not additional independent seeds.

| Platform | Native Node | Gen 9 OU targeted | Gen 9 Random Battle | Random teams |
|---|---|---:|---:|---:|
| macOS arm64 | 26 | 1340/1340 | 200/200 | untested here |
| Alpine 3.25.0 arm64 | 26.15.0 | 1340/1340 | 200/200 | 1000/1000 |
| Alpine 3.24.4 x86_64 | 26.13.1 | 1340/1340 | 200/200 | 1000/1000 |

From the primary checkout, set DONOR to the absolute pinned donor checkout.
Use the [musl linkers](platforms.md), one TARGET per architecture, and run

```sh
cargo build --manifest-path "$DONOR/Cargo.toml" --locked --offline --profile release-tools --target "$TARGET" -p pikapro-conformance --bin conformance --bin random_teams
```

Copy the two binaries to the native host. Use a network-disabled
node:26-alpine container with the provisioned oracle at
`$DONOR/tools/showdown-oracle`. The compiled absolute path must match.
Create `$DONOR/crates/pikapro-conformance` and a writable `$DONOR/target`
to capture divergences. Run from the directory containing the binaries.

```sh
./random_teams --format gen9randombattle --seeds 1000
./conformance --format gen9randombattle --legal sets --battles 200 --jobs 4 --trace --seed 1
./conformance --format gen9ou --target NAME --battles 20 --jobs 4 --trace --seed 1
```

The random-team check used Gen 5 PRNG seeds starting at zero. Showdown
threw no generator errors. The macOS random battle run used one job.
This starts Random Battle qualification at the simulator boundary.
The later [agent comparison](#random-battle-search-differential)
uses complete games without team preview. Exhaustive interactions
and competitive strength remain open.

## Archived arena decisions

All 4608 games in five Sets archives matched pinned Showdown on
macOS arm64 with Node 26.14.0. The [per-game receipts](../probes/search/evidence/oracle)
identify the exact replays. They include 456135 random words, 289778
requests including waits and 253238 recorded choices across both players.
The bounded v4 paired receipt was rebuilt from the original outcome
ledger and checked against every replay. The verifier also checks the
paired receipt for the CPU trials.

| Trial | Games | Draws | Requests | Choices | Trapped | Maybe | Locked | Recharge | Reviving | Tera offered | Replace lines |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| bounded v4 | 2048 | 202615 | 128676 | 112409 | 755 | 39 | 476 | 72 | 4 | 58502 | 52 |
| v5 | 512 | 50965 | 31666 | 27671 | 184 | 5 | 94 | 28 | 0 | 14627 | 10 |
| v8-21k | 512 | 50185 | 32054 | 28025 | 177 | 11 | 130 | 20 | 0 | 14179 | 9 |
| v9-paced | 512 | 50103 | 31914 | 27851 | 190 | 7 | 141 | 9 | 0 | 14407 | 15 |
| v10-paced | 1024 | 102267 | 65468 | 57282 | 329 | 6 | 208 | 38 | 1 | 29503 | 21 |

The native replayer reconstructs the fast generator from the recorded
battle seed and verifies each word against its bounded result. After
Showdown creates the battle and before either player joins, a preload
supplies those words to the underlying PRNG. Showdown still determines
the number, bounds and placement of draws. The pinned conformance
library compares normalized mechanics, draw sites, requests and all four
visibility channels. The preload rejects missing and surplus words.
An extra word and a modified preview flag both failed the check.

Counts from Trapped through Tera describe requests that led to choices.
Replace counts protocol lines associated with Illusion. This covers
the recorded actions and observations. The agents' internal models
and unobserved interactions need separate checks. Prescribing draws
tests mechanics under controlled chance and says nothing about
equivalence of generators.

### Alternative switches

For every maybeTrapped move request, try each visible switch on a
fresh copy before submitting the actual choice. Pikapro checks its
shown menu, submits the choice to a cloned battle and handles a
refusal by updating the acting player's overlay. The updated menu
must remove all switches. Showdown reconstructs a copy from its
serialized state and runs the side's own choice parser. An accepted
switch must select the intended slot and prevent undo. A refusal
must issue an unavailable-choice error and a new trapped request.
Check each appended switchcheck line against the native result in
order, including the choice index, player and slot. A missing line
failed before publication. Neither policy receives any probe results.

| Archive | Games with possible trapping | Accepted switches | Refused switches | Accepted for Foul Play | Refused for Foul Play |
| --- | ---: | ---: | ---: | ---: | ---: |
| bounded v4 | 18 | 51 | 78 | 24 | 34 |
| v5 | 4 | 16 | 2 | 16 | 0 |
| v8-21k | 6 | 24 | 12 | 10 | 9 |
| v9-paced | 4 | 10 | 14 | 5 | 14 |
| v10-paced | 5 | 13 | 4 | 8 | 4 |

Both engines agreed on all 224 switches. The probes field in
the per-game TSV lists seat, request number, accepted count and
refused count for each case. The verifier derives the rival seat
from the paired manifest and the match identity. Across v4 and v8,
the [menu audit](arena.md#internal-actions-and-v9) found 77 omitted
switches at 25 such requests. Matching seed, seat, request and
number of missing slots recovered all 25. At 11 requests all 34
omitted choices were legal. At 14 requests all 43 were refused.
The fresh v9 channel had six requests with 19 omissions, five
accepted at one request and 14 refused at five. The original v5
channel lacks a separate selector audit.

### V3 reference games

The original 8f831bd development tapes survived for both arms of all
four [v3 screens](laboratory.md#replaying-damage-contradictions).
The [archive](../probes/search/evidence/oracle/v3.tar.gz) groups the
eight 16-pair blocks per policy in seed order. Each group retains the
original header, outcomes and 256 individual shards. Both policies
played the **same** 128 draws in both seats. All 512 games replayed
from the extracted archive. Showdown agreed on every recorded path
and all 92 alternative switches. These are additional mechanics checks
on retired development games.

| Trial | Games | Draws | Requests | Choices | Trapped | Maybe | Locked | Recharge | Reviving | Tera offered | Replace lines | Switch accepted / refused | Rival accepted / refused |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Guided](../probes/search/evidence/oracle/v3-guided.tsv) | 256 | 22230 | 15132 | 13148 | 68 | 25 | 45 | 3 | 0 | 4861 | 9 | 9 / 65 | 9 / 57 |
| [Rescue](../probes/search/evidence/oracle/v3-rescue.tsv) | 256 | 22033 | 14914 | 12952 | 60 | 5 | 45 | 3 | 1 | 4640 | 9 | 0 / 18 | 0 / 4 |

Use the provisioning and environment below, with the production
binary and channel example built from the locked workspace. The Node
runs used two workers, 109.04 and 158.87 CPU seconds respectively,
and at most 218234880 bytes of child RSS on the same busy host.

```sh
mkdir "$TMPDIR/v3"
tar -xzf "$e/oracle/v3.tar.gz" -C "$TMPDIR/v3"
for arm in guided rescue; do
  src="$TMPDIR/v3/$arm"
  dir="$TMPDIR/cases-v3-$arm"
  target/release/porygon verify "$src" || exit 1
  target/release/examples/channel "$src" > "$TMPDIR/$arm.channel" || exit 1
  "$o" emit "$src" "$dir" || exit 1
  (cd "$dir" && printf '%s\n' *.json | xargs -P 2 -n 1 sh -c '
    nice -n 10 node --import "$PRELOAD" "$ORACLE" "$1" > "${1%.json}.partial" 2>"${1%.json}.log" &&
    mv "${1%.json}.partial" "${1%.json}.trace"' worker) || exit 1
  "$o" check "$src" "$dir" > "$dir/results.tsv" || exit 1
  cmp "$dir/results.tsv" "$e/oracle/v3-$arm.tsv" || exit 1
done
```

### Reproducing archived comparisons

Run from the repository root with a fresh writable scratch directory
and the pin above. Set CARGO_HOME to the Cargo cache containing the
donor. The example uses the same pinned MIT conformance library as
the M0 probe. It adds one development package to the search lock.
The production runner uses neither that library nor Node.

```sh
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PIKAPRO_ORACLE_TRACE=1 PIKAPRO_ORACLE_REQUESTS=1
export ORACLE="$TMPDIR/showdown-oracle/oracle.mjs" PRELOAD="$PWD/tools/oracle_draws.mjs"
probes/pikapro/scripts/provision-oracle.sh "$TMPDIR/showdown-oracle"
cargo build --locked --offline --release -p porygon --example v4
cargo build --locked --offline --release --manifest-path probes/search/Cargo.toml --target-dir target/search --example oracle
o=target/search/release/examples/oracle
e=probes/search/evidence
for trial in bounded v5 v8-21k v9-paced v10-paced; do
  case "$trial" in bounded) tag=v4;; v5) tag=v5;; v8-21k) tag=v8;; v9-paced) tag=v9;; v10-paced) tag=v10;; esac
  dir="$TMPDIR/cases-$tag"
  target/release/examples/v4 "$trial" verify "$e/$trial" || exit 1
  "$o" emit "$e/$trial" "$dir" || exit 1
  (cd "$dir" && printf '%s\n' *.json | xargs -P 4 -n 1 sh -c '
    nice -n 10 node --import "$PRELOAD" "$ORACLE" "$1" > "${1%.json}.partial" 2>"${1%.json}.log" &&
    mv "${1%.json}.partial" "${1%.json}.trace"' worker) || exit 1
  "$o" check "$e/$trial" "$dir" > "$dir/results.tsv" || exit 1
  cmp "$dir/results.tsv" "$e/oracle/$tag.tsv" || exit 1
done
```

Four workers on a busy M5 Max used 1052.48, 212.77, 183.21 and
181.76 combined user and system CPU seconds for the respective
Node runs. Peak child RSS was 232652800 bytes. The first three
archives reused the initial captures outside the 28 games with
possible trapping. Those 28 games ran again with the probe. The
listed times exclude that rerun, export and comparison. V10 ran
separately with three workers. Its Node check used 318.64 CPU
seconds and 236650496 bytes peak child RSS.

## Ice Face restored and broken in one update

The v9 [allocation screen](paired-search.md#allocation-calibration-and-live-screen)
lost Foul Play at request 31 of seed 465305825 against the P2
confidence policy. The exception required an Eiscue entry but the
P1 request listed Eiscue-Noice. The partial game has no complete
decision tape. The following controlled game on the same registered
teams reproduces that failure class. Its actions differ from the
failed game and its result is ineligible for scoring.

Lead Eiscue against Pawmot. Both use their fourth move. Switch out to
Abomasnow for Snow Warning, then back to Eiscue while Pawmot keeps
using Nuzzle. On turn three Eiscue enters in Noice form, restores
Ice Face and loses it again to the physical hit. The next request
shows only the final form. The heuristic finishes the game. Keep
the normal Foul Play preview order for the five-request P1 prefix.
A first probe put Abomasnow second, which the restricted preview
policy cannot select. The final reproduction leaves the five other
registrations in their original relative order.

Pikapro replayed the full game. Pinned Showdown agreed on all 119
chance draws, 64 requests, 56 decisions and the four projections.
The checker only emits the P1 prefix after those comparisons and
removes the chance trace from it. V9 raises its lookup assertion on
that prefix. V10 processes all five choices within the visible menus.
Use the same environment and oracle variables as above.

```sh
"$o" ice-face emit > "$TMPDIR/ice.json" || exit 1
node --import "$PRELOAD" "$ORACLE" "$TMPDIR/ice.json" > "$TMPDIR/ice.trace" || exit 1
"$o" ice-face check "$TMPDIR/ice.trace" > "$TMPDIR/ice.channel" || exit 1
python3 tools/foul_play_audit.py --adapter v9 "$PRIOR" < "$TMPDIR/ice.channel"
python3 tools/foul_play_audit.py --adapter v10 --menus "$PRIOR" < "$TMPDIR/ice.channel"
```

The SHA-256 of the generated scenario is
`5f50d639fcc13539ac29ff520d9c2b3cf720720688899add108ed45c34d5805c`.
The P1 prefix hashes to
`7c7dce04fa5831fa25081d993773812954285d51a9c75a0a3c5dbe386bf530b2`.

## Full archive comparison

`oracle batch` accepts 1–8,192 contiguous, unswapped native Sets games from
the frozen heuristic. It replays each tape and regenerates the entire shard
with that agent, checking the manifest, choices and provenance. A fresh
Showdown battle consumes precisely the recorded random words and decisions
for each game, with both teams validated. The same trace comparison as the
arena check covers requests, random draws, private and public channels,
omniscient events and the alternative switches on maybe-trapped requests.
This only exercises choices and counterfactual switches actually tested.

```sh
probes/pikapro/scripts/provision-oracle.sh
export ORACLE="$PWD/.probe-cache/showdown-oracle/oracle.mjs"
cargo build --release --offline --locked -p porygon --bin porygon
cargo build --release --offline --locked --manifest-path probes/search/Cargo.toml --target-dir target/search --example oracle
mkdir -p .work/tmp
target/release/porygon batch 593100800 1024 4 heuristic .work/tmp/pilot
target/search/release/examples/oracle batch "$ORACLE" .work/tmp/pilot 593100800 1024 .work/tmp/results
cmp .work/tmp/results/results.tsv probes/search/evidence/oracle/batch-pilot.tsv
```

The Rust probe launches `node tools/oracle_batch.mjs "$ORACLE"` once per
slice. The adapter checks the harness and lockfile hashes and resolves the
simulator from that installation. Send one compact scenario per line. Each
response begins with a status byte (0 trace, 1 error), a big-endian u32 byte
count and UTF-8 text capped at 16 MiB by the reader. Each output directory
must be new. Failed comparisons preserve the original JSON, trace or rejection
and error under the seed and return failure. A partial slice has no accepted
result. The digest binds source, pins, tapes, scenarios and trace lines except
clock lines. Counters after `failed` include only passing games.

Two independent pilot invocations on Node 26.14.0 produced identical rows
for 1,024 games including 96,373 draws, 57,070 requests, ten candidate
switches accepted and 34 refused. Wrong seed, other agent, zero count and
output reuse all failed. The single-game comparison still reproduces all
1,024 archived v10 records.

For the separate million-game test freeze seeds 589824000 through
590823999. Compare a six-worker build with a four-worker restart from
131,072 games and a fully cached run. Require identical hashes across
all 7,813 files, one million unique native records, then exact agreement
on every game in 244 slices of 4,096 and one of 576. Check each slice
against the original blocks before comparison. Retain all disagreements
without replacing seeds. Even a complete pass applies only to this corpus,
format and revision. The archive remains experimental.

### Million-game differential results

**All 1,000,000 games matched** for heuristic-v2 versus itself on the
named Gen 9 OU Sets corpus. Zero failed, aborted or were replaced.
The [245 slice receipts](../probes/search/evidence/oracle/million.tsv)
cover the exact range above. Aggregate counts matched the independent
[catalog export](intelligence-loop.md#million-game-catalog).

| Compared | Count |
| --- | ---: |
| P1 wins / P2 wins / ties | 499927 / 500073 / 0 |
| Turns / choices | 17488570 / 46100545 |
| Chance draws / player request frames | 91969708 / 54850162 |
| Move requests / Tera offered | 34977140 / 34734822 |
| Trapped / possibly trapped | 207090 / 21097 |
| Locked / recharging / reviving | 173932 / 6931 / 1 |
| Identity replacement events | 30268 |
| Alternative switches accepted / refused | 21105 / 37945 |

The native six-worker run, four-worker restart and cache reuse
produced identical [SHA-256 lists](../probes/search/evidence/oracle/million.sha256.gz)
for all 7813 blocks. The decompressed list hashes to
`8f6013f54fdcd00937cc1aee1cc7b786c784a1a3a199d2f5b5a669d338a11a02`.
Native archive verification checked a million distinct records and
replayed 7813 samples. Each separate one-worker slice matched the
original block bytes before full differential replay. Reversed teams
share a group in statistical comparisons. The million records are
not a million independent draws.

Measured on a shared Apple M5 Max (Mac17,7, 18 cores, 48 GiB),
macOS 27.3 build 26C62, rustc 1.100.1 release and Node 26.14.0.
Use the [clock ledger](../probes/search/evidence/oracle/million-times.tsv)
for per-command elapsed, user and system seconds and per-process
peak RSS from `/usr/bin/time -l`. The full run wrote 256350041 bytes
(256.35 bytes/game) in 56.37 s, consuming 223.36 CPU seconds
(0.06204 CPU hours) with peak RSS 15368192 bytes. That run averaged
17740 games, 310246 turns and 817821 decisions per elapsed second.
The four-worker differential including single-worker regeneration
of each slice and block comparison took 4114.03 s, 17808.10 CPU s
(4.947 CPU hours) and peak RSS 339132416 bytes for the largest
process. This measures this run under contention. No cross-machine
speed claim or extrapolation follows.

Rebuild both executables and the oracle at **86f7e5c** with the full
archive commands above. The recorded macOS SHA-256 hashes were
`42fd0c1beb024c6c9fd2ea89b8d916723db390ed2b97ff824ab9f68ad86d6961`
for porygon and
`bf3a907f70eea4bb5e56be6aa1170017b46c8520b4ee0074193f8c594a317d43`
for oracle. Copy the three million-game evidence files from this
revision to `$TMPDIR/receipts` before using the earlier checkout.
Use a new output directory and run from the root.

```sh
set -eu
export LC_ALL=C
export p="$PWD/target/release/porygon" o="$PWD/target/search/release/examples/oracle"
export m="$TMPDIR/million" r="$TMPDIR/receipts"
mkdir "$m"
"$p" batch 589824000 1000000 6 heuristic "$m/complete"
"$p" verify "$m/complete"
"$p" batch 589824000 131072 4 heuristic "$m/resume"
"$p" batch 589824000 1000000 4 heuristic "$m/resume"
"$p" batch 589824000 1000000 4 heuristic "$m/resume"
gzip -dc "$r/million.sha256.gz" > "$m/sha256"
for dir in complete resume; do
  (cd "$m/$dir" && shasum -a 256 -c "$m/sha256")
done
tail -n +2 "$r/million.tsv" | cut -f1,2 | xargs -P4 -n2 sh -eu -c '
  d="$m/$1"
  mkdir "$d"
  "$p" batch "$1" "$2" 1 heuristic "$d/native"
  for f in "$d/native/"*.pblock; do cmp "$f" "$m/complete/${f##*/}"; done
  "$o" batch "$ORACLE" "$d/native" "$1" "$2" "$d/result" > "$d/row"
' worker
tail -n +2 "$r/million.tsv" > "$m/expected"
cat "$m"/[0-9]*/row | cmp - "$m/expected"
```

This passes corpus-level replay qualification for the recorded
paths and additional trapped-switch probes. Preserve the experimental
designation for training. In particular one reviving request cannot
qualify the full Revival Blessing state space.

## Hidden Struggle

A player can request a Tera move that resolves as plain Struggle.
At mixed-team seed 669386385 the only P1 move with PP at request 43
was blocked by Stonjourner's Imprison. The request concealed that
disable. The player submitted `move 2 terastallize`. The native
parser resolved the command to move 2 without the gimmick, so
reformatting the resolved action failed the original replay check.
Showdown also used Struggle. It consumed no Tera and later accepted
Iron Moth's Fire Tera. The entire game matched on 125 random draws,
154 request frames and 143 choices, including five Squawkabilly
Struggles. This case covers one hybrid composition. Both teams
passed validation unchanged.

Use the [archived case](../probes/search/evidence/replication/imprison.json)
and [capture](../probes/search/evidence/replication/imprison.trace.gz)
or regenerate both with the pinned oracle and preload from the
[archive protocol](#archived-arena-decisions). Compare the normalized
streams because the raw start timestamp changes.

```sh
o=target/search/release/examples/oracle
"$o" imprison emit > "$TMPDIR/imprison.json"
cmp "$TMPDIR/imprison.json" probes/search/evidence/replication/imprison.json
node --import "$PRELOAD" "$ORACLE" "$TMPDIR/imprison.json" > "$TMPDIR/imprison.trace" || exit 1
"$o" imprison check "$TMPDIR/imprison.trace"
```

The original `transfer replication` failed before scoring this matchup.
The regression now requires tape equality including the Tera intent.
It rejects a disabled visible move, an extra zero in the index, a
shortened gimmick, trailing whitespace and a Mega command. The
[build identity rules](battle-contract.md#recorded-decisions-and-build-identity)
keep the old results replayable under their original identifiers.
Regenerate the million-game and catalog checksums at the recorded
commits. The new build produces different manifest and match IDs.

## Streaming paired comparisons

Use the same Rust checker with the pinned [batch oracle](#full-archive-comparison)
for complete arena blocks. Passing this comparison checks the recorded
game paths and the alternative switches. Run the schedule-specific
checker separately for the assigned policies, windows, costs and
number of pairs. No search calls enter the reference simulator.

```sh
o=target/search/release/examples/oracle
"$o" paired "$ORACLE" probes/search/evidence/v10-paced "$TMPDIR/v10-live"
cmp "$TMPDIR/v10-live/results.tsv" probes/search/evidence/oracle/v10.tsv
```

The new command requires both distinct seats once per seed and at
most 4096 pairs. It writes results only after the framed process
exits cleanly. On a rejected scenario or first mismatch the new
directory holds the exact JSON, returned trace or error and comparison
message for that game. Use a fresh directory per block. The existing
emit and check commands still support separate reference captures.

All 1024 v10 rows matched the separate-process archive byte for byte.
The shared M5 Max run took 20.57 s, 22.26 CPU s with peak process RSS
305889280 bytes. The individual-game output schema is unchanged.
The million-game block digest includes the checker source. Use its
[recorded revision](#million-game-differential-results) for the
original hashes.

### Reply screen differential

At 1c1e6c3 the full [reply screen](paired-search.md#reply-screen-results)
passed paired comparison. All 24576 distinct match IDs matched, across
unrestricted, raw and fitted arms against both rivals. That includes
every seat in the window that missed spending. Preserve the failed
strength gate. The [row archive](../probes/search/evidence/oracle/reply.tsv.gz)
adds a block column to the usual comparison TSV.

Across 384 blocks the checker verified 2173643 random draws, 1404502
player requests and 1219123 submitted decisions. It recorded 539
Illusion replacement events. For alternative switches both engines
accepted 766 and refused 1346, including 361 and 430 respectively
on the rival side. Two workers on the shared M5 Max took 299.85 s
elapsed and 785.62 CPU s with 304447488 bytes peak process RSS.

Extract the [blocks](../probes/search/evidence/replies/paired.tar.gz).
Run `oracle paired` on each immediate child, using a distinct output
directory with the same name. Concatenate the results in C locale
block order with a single header, prefixing each game with the
directory name. Compare with the decompressed ledger. Use the
ordinary `transfer replies` checker for the score and spending gates.

### Silver challenger differential

The same procedure on the [external challenger](challenger.md#external-gate)
matched all 4096 distinct match IDs in 64 blocks. The
[ledger](../probes/search/evidence/oracle/champion.tsv.gz) covers
403735 draws, 256646 player requests, 224165 submitted decisions
and 113 Illusion replacements. Both engines accepted 175 and refused
157 alternative switches, including 88 and 81 respectively on the
rival side. Two workers on the shared M5 Max took 53.57 s elapsed and
138.34 CPU s with 285769728 bytes peak process RSS.

### Interrupted reply differential

Independent comparison covered all 24512 completed games in
the [failed v10 repeat](paired-search.md#incomplete-v10-comparison).
Use the procedure for the [reply screen](#reply-screen-differential)
on the [382 complete blocks](../probes/search/evidence/oracle/repeat.tsv.gz).
For the [other 64 games](../probes/search/evidence/oracle/repeat-prefix.tsv.gz)
use separate directories. Copy the shards of b09-base and b28-fit
and supply **only the first line** of `pairs.tsv` from b00-base and
b00-fit respectively in each copy. This line identifies the actors.
The paired oracle checks the manifest and match ID in each shard
and requires both seats per seed. No outcomes or missing games are
reconstructed. Keep the original blocks unchanged.

All 24512 match IDs were distinct. Both engines agreed over 2446021
draws, 1572538 requests, 1379169 decisions and 616 Illusion
replacement events. They accepted 1427 alternative switches and
refused 933, including 539 and 471 respectively on the rival side.
One worker on the shared M5 Max used 714.20 s elapsed, 862.57 CPU s
including the Node process and 296583168 bytes peak process RSS.

### Guarded trial differential

Repeat the [interrupted procedure](#interrupted-reply-differential)
on the [guarded v10 archive](paired-search.md#guarded-v10-outcome).
The [383 complete blocks](../probes/search/evidence/oracle/guard.tsv.gz)
cover 24512 games. For the [20 other games](../probes/search/evidence/oracle/guard-prefix.tsv.gz)
copy the shards from a44-base with just the header from a00-base.
All 24532 match IDs were distinct. Pinned Showdown and the native
engine agreed on 2435007 draws, 1559246 requests, 1365889 accepted
commands and 587 Illusion replacements. They accepted 511 alternative
switches and rejected 1091 including 265 accepted and 600 rejected
for the rival. The two runs together took 652.41 s elapsed and
833.49 CPU s at peak process RSS 289308672 bytes. This comparison
does not repair the missing games or qualify the failed opponent.

### Guarded calibration differential

Apply the same paired check to each of the 24 blocks per adapter
after extracting the [v10](paired-search.md#guarded-calibration)
and [v11](paired-search.md#v11-spending-result) spending archives.
Each ledger contains 1536 distinct matches and no divergences.
Calibration games are excluded from scoring. The alternatives count
switches outside the recorded trajectory, with the rival's subset
in parentheses.

| Ledger | Draws | Requests | Choices | Illusion replacements | Switch accepted | Switch refused | Elapsed s | CPU s | Peak RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [v10](../probes/search/evidence/oracle/guard-cal.tsv.gz) | 151353 | 99104 | 86984 | 84 | 15 (10) | 72 (38) | 40.16 | 51.80 | 287358976 |
| [v11](../probes/search/evidence/oracle/v11-cal.tsv.gz) | 158178 | 100246 | 88174 | 24 | 0 | 8 (0) | 40.59 | 52.14 | 290242560 |

Use one worker including the Node child on the shared M5 Max.

## Taunt before a pivot replacement

In the interrupted v10 trial the adapter aborted on the ninth game
of b28-fit at 806093700, challenger P1, request 39. The donor
rejected a Taunt duration of three. The eight complete games cannot
recover the missing game's events. Eight additional pairs on the
retired seed with instrumented channels did not reproduce the crash.

The same registered teams permit a deterministic reproduction at
request **five**. Landorus uses Taunt on Vigoroth and switches to
Corviknight. Vigoroth uses Earthquake on all three turns.
Corviknight's U-turn on turn three prompts a replacement before
Taunt's end event. The original procedure and the scripted one
share a seed and failure signature. The exact sequence in the
interrupted game remains unknown.

The scripted game matched pinned Showdown on 92 draws, 66 requests
and 56 choices through the end of the battle. The checker emits
the first six P2 decisions, removing the random trace. Use the
[oracle environment](#reproducing-archived-comparisons) and
[arena setup](arena.md).

```sh
"$o" taunt emit > "$TMPDIR/taunt.json" || exit 1
node --import "$PRELOAD" "$ORACLE" "$TMPDIR/taunt.json" > "$TMPDIR/taunt.trace" || exit 1
"$o" taunt check "$TMPDIR/taunt.trace" > "$TMPDIR/taunt.channel" || exit 1
python3 tools/foul_play_audit.py --adapter v10 --menus "$PRIOR" < "$TMPDIR/taunt.channel"
python3 tools/foul_play_audit.py --adapter v11 --menus "$PRIOR" < "$TMPDIR/taunt.channel"
```

V10 produces four menu rows then raises the duration panic. The
[v11 menus](../probes/search/evidence/oracle/taunt.tsv) match the
first four byte for byte and cover every shown action at the two
remaining requests, including all five legal replacements. Each
request used two samples. Both adapters retained the ordinary
public end event in the transition replay. The emitted channel
SHA-256 is `a18acdba90af3fc0d8d3e92e0a183ed7596315e9c3804f53fc752523ac051e36`.
The Ice Face channel was unchanged after sharing the emitter.

## Registered teams and submitted commands

Use the [version one fixture](../crates/porygon/tests/fixtures/packed-v1)
with the Rust example. It uses the two original Gen 9 OU text exports
in `probes/pikapro/fixtures`. These commands assume a new scratch
directory in `$out`.

```sh
cargo build --locked --offline -p porygon --example packed
p=target/debug/examples/packed
for i in 1 2
do
  "$p" pack gen9ou "probes/pikapro/fixtures/side-$i.txt" > "$out/$i.team" || exit 1
  "$p" unpack gen9ou "$out/$i.team" > "$out/side-$i.txt" || exit 1
  cmp "probes/pikapro/fixtures/side-$i.txt" "$out/side-$i.txt" || exit 1
done
"$p" commands gen9ou 42 "$out/1.team" "$out/2.team" random heuristic > "$out/commands"
"$p" play gen9ou 42 "$out/1.team" "$out/2.team" random heuristic > "$out/live"
"$p" replay gen9ou 42 "$out/1.team" "$out/2.team" "$out/commands" > "$out/replay"
cmp "$out/live" "$out/replay"
```

For an independent comparison, build the release `oracle` example
and set `ORACLE` to the pinned Node entry point as in the
[archive instructions](#reproducing-archived-comparisons).

```sh
o=target/search/release/examples/oracle
"$o" packed emit 42 "$out/1.team" "$out/2.team" "$out/commands" > "$out/game.json"
PIKAPRO_ORACLE_TRACE=1 PIKAPRO_ORACLE_REQUESTS=1 node --import "$PWD/tools/oracle_draws.mjs" \
  "$ORACLE" "$out/game.json" > "$out/game.trace"
"$o" packed check 42 "$out/1.team" "$out/2.team" "$out/commands" "$out/game.trace"
```

The scenario preserves registration order, nicknames and shininess.
The oracle rejects metadata it cannot reproduce. It independently
validates the listed teams and consumes the native draws. Check
the spectator output against the replay with tracing enabled, then
compare native and Showdown raw logs, all four channels, requests
and alternative switches as for archived games. The fixture passed
on 69 draws, 48 requests and 42 choices with 245 spectator lines.

For the [additional comparisons](../probes/search/evidence/packed/commands.tsv)
run `porygon gen-teams 5200 64 DIR` with the pinned Sets generator.
Pack and unpack each `team-SEED.txt`. For each even seed 5200 through
5262 use that team first, the following team second and the even seed
as the match seed. Keep the same agents as above. Across all 66
registrations the native packed bytes matched Showdown's
`Teams.pack(Teams.import(text))` before validation. Repacking from
`Teams.unpack` preserved the bytes and the Gen 9 OU validator accepted
every team. The 32 additional battles passed on 2540 draws, 1704
requests and 1482 choices. This included seven trapped requests,
seven locked requests and one Illusion replacement. The one-worker
comparison took 14.18 s elapsed and 11.96 CPU s with 206438400 bytes
maximum process RSS on a shared M5 Max. The Rust client was a debug
build. These cases do not estimate throughput or policy strength.

## Random Battle search differential

For the [full battle test](random-battle.md#playing-the-search-policy-through-a-full-battle),
verify each complete stage first with the archived 36d08d8 search
build. The separate oracle accepts that build's exact policy and
rival identifiers. Use the ordinary search example build, the same
pinned Showdown tree and new output directories.

```sh
cargo build --release --offline --locked --manifest-path probes/search/Cargo.toml --example oracle --target-dir target/search
o=target/search/release/examples/oracle
e=probes/search/evidence/random
mkdir "$tmp/blocks"
tar -xzf "$e/match-calibration.tar.gz" -C "$tmp/blocks"
for f in "$tmp/blocks/"*.tsv; do
    block=${f##*/}
    "$o" random "$ORACLE" "$f" "$tmp/${block%.tsv}" || exit 1
done
```

Replay the recorded player choices against the frozen native rival
and check the original digest, including rejected attempts, score
and length. Reconstruct each team using the Gen 5 generator with
SplitMix64 of twice the draw and the next integer. Restore the
generator's shiny flags for rendering. Send only the two team seeds
to Showdown. Replay the accepted commands using the native raw
chance words. Compare the mechanics log, requests, every observation
channel and alternative switches under possible trapping. The
separate search verifier checks the projected states and work ledger.
The oracle cannot qualify a synthetic search projection or recover
historical search timing.

The [48 smoke](../probes/search/evidence/oracle/random-smoke.tsv.gz)
and [2304 calibration](../probes/search/evidence/oracle/random-calibration.tsv.gz)
games all agreed. Calibration compared 216763 chance words, 133652
requests, 115439 accepted choices and 27 Illusion replacements.
Seven alternative switches were legal and 569 were refused. All
2304 draw, seat and player keys were unique. The 128 duplicate tape
pairs were exactly the Exchange48 mirror games on shared draws.
The smoke check took 1.51 s elapsed and 1.54 CPU s. Calibration took
46.30 s elapsed and 50.56 CPU s with peak process RSS 282230784 bytes
on the shared M5 Max.

Altering a digest, a draw or an opponent prevented results from being
published. The batch process rejects mixed team sources and missing
OU validation. The [guarded OU block](#guarded-trial-differential)
a00-fit reproduced all 64 previous rows byte for byte.

The [full trial](../probes/search/evidence/oracle/random-trial.tsv.gz)
matched pinned Showdown on all 73728 games. For the same check use
`match-trial.tar.gz` and the 79fcbe3 oracle with SHA-256
`dcfd5e677b007864871b9de690da580f6d09d958bd12cd615196bfdcf5a8e930`.
Concatenate the 192 results files in numerical order with a single
header. All draw, seat and player keys were unique. Of 69632
distinct tape digests, 4096 appeared twice. Every duplicate was the
same draw with opposite seats in the two Exchange48 mirror panels.

The comparison covered 6830000 chance words, 4253348 requests,
3671596 accepted choices and 1463 Illusion replacements. Of 30249
alternative switches, 2281 were accepted and 27968 refused. One
worker took 3246.17 s elapsed and 2158.40 CPU s with 307281920
bytes peak process RSS. The [eight successful transfer comparisons](random-battle.md#full-battle-result)
and four misses stand.

## Common root differential

Use the [interrupted procedure](#interrupted-reply-differential)
with the [frozen common root archive](joint-search.md#frozen-comparison-outcome).
Check the [383 complete blocks](../probes/search/evidence/oracle/joint.tsv.gz)
with two workers. Check the [52 earlier games](../probes/search/evidence/oracle/joint-prefix.tsv.gz)
in a10-prior with just the header from a00-prior and the original
shards. The 24564 distinct match IDs cover 4096 draws of team pairs.
All agreed with pinned Showdown across 2159177 chance words,
1381634 requests, 1194128 accepted commands and 502 Illusion
replacements. Of 1519 switch probes, 673 succeeded and 846 were
trapped. These included 383 successes and 319 refusals for rivals.
Both checks together used 756.53 CPU s in 286.63 s elapsed with peak
process RSS 295141376 bytes on the shared M5 Max. The missing games
and the search deadline failure remain outside this comparison.

## Matched v11 differential

Run the [paired oracle](#silver-challenger-differential) on all
384 extracted [v11 score blocks](paired-search.md#v11-competitive-result).
The [per-match ledger](../probes/search/evidence/oracle/v11.tsv.gz)
covers 24576 distinct matches on 4096 team draws, both seats and
three native policies. All matched the reference, including 2472582
chance draws, 1580040 requests, 1385424 submitted choices and 654
Illusion replacements. The additional switch checks agreed on 857
accepted and 1179 refused attempts. Those totals include 527 and
507 respectively for Foul Play's side. Two concurrent workers on the
shared M5 Max took 355.20 s elapsed and 867.35 CPU s with peak RSS
293535744 bytes. The comparison validates the recorded battle paths
and these alternative switches. It cannot validate what either
player inferred about the opponent.

## Effect coverage on the million recorded battles

Start with the [frozen native archive](#million-game-differential-results)
at 86f7e5c. Recheck all 7813 block files against the original
SHA-256 list. Build the current `oracle` example and run the following
from the checkout. The `coverage` command needs only the native archive.
It does not run Node again.

```sh
cargo build --offline --locked --release --manifest-path probes/search/Cargo.toml \
  --target-dir target/search --example oracle
target/search/release/examples/oracle coverage "$m/complete" > "$m/effects.tsv"
```

This pass reconstructs the frozen heuristic's submitted choices and
replays the commands. It requires all one million distinct matches
in order. It checks the manifest and all 17 native counters for
each of the 245 slices against the original differential receipts
before writing the inventory. Per entry and event it reports the
number of occurrences, number of games and the first seed and turn.
The turn is zero for registration or events before turn one.
Dense IDs are meaningful only within the pinned dex.

* Registration counts the original team slots. Species on entry
  and on Terastallization can show a disguise. A replacement
  records the newly visible species.
* A move announcement can be followed by another move, a forced
  switch or a game ending without another turn marker. Read the
  public record at each slot replacement, turn change and game end.
  Record protection, failure, immunity, miss, reported damage or
  no recorded damage separately. Extra announcements without
  their own final slot record stay in `outside_turn_record`.
  Count critical and multiple hits as overlapping observations.
* A named ability or item can be shown or removed without causing
  an effect. Count explicit causes for damage, healing, field
  changes, status, stages, activations and other named events
  separately. Silent passive modifiers are invisible to this test.
  A named cause identifies a replay witness. It cannot show which
  other conditions would suppress the effect.

These records describe the synthetic heuristic population only.
The public tracker classifications are derived from matched events.
Use the original commands, draws and Showdown trace for a disputed
case. Keep the format experimental until the unobserved effects,
clause behavior and interactions have independent evidence.

### Counts and missing events

The [compressed inventory](../probes/search/evidence/oracle/effects.tsv.gz)
has 3553 rows plus header. The replay at ef8987a agreed on all 245
receipts. Uncompressed SHA-256 is
`3f384e45ce250d544ab9a245cc7683889cf63599a28fee492a9749d9643dce93`.
One process took 703.17 s elapsed, 579.06 CPU s and 135036928 bytes
peak RSS on the shared M5 Max. These are costs for deriving the
inventory from the existing recordings.

| Kind | Registered IDs | Observed events |
|---|---:|---|
| Species | 451 | 453 on entry including Mimikyu-Busted and Eiscue-Noice. No Tera events. |
| Ability | 178 | 167 shown. 82 had events other than registration or display. |
| Item | 35 | 35 shown. 10 had events other than registration, display or removal. |
| Move | 308 | 297 registered moves announced, plus Struggle. |

All 28724471 announcements balance by move. The public tracker
reported damage for 23899535, no recorded damage on a hit for
2467471, immunity for 952041, a miss for 724560, failure for 652591
and protection for 24915. Another 3358 have no separate final turn
record, including 1716 Thunder Wave and 351 Sleep Talk. Leave them
unclassified. The tracker also marked 1089335 critical and 41668
multiple-hit results.

Belly Drum, Court Change, Endeavor, Healing Wish, Mirror Coat,
Morning Sun, Rain Dance, Sacred Fire, Sunny Day, Switcheroo and
Tailwind were registered but never announced. Illusion has only
a registration row despite 30268 visible replacements. Treat these
gaps as targets for controlled fixtures. More games from the same
population cannot establish general mechanics coverage.

## Playing the eleven missing moves

Eight [controlled openings](../crates/porygon/tests/fixtures/moves-v1)
exercised all 11 moves absent from the million recorded games.
The [eight complete games](../probes/search/evidence/packed/targets.tsv)
agreed with pinned Showdown on the raw log, requests, channels and
explicit draws. Totals were 628 draws, 370 requests and 300 choices.
Keep these fixtures separate from the original inventory. Even
together these data do not cover every target, ability or interaction.

| Seed | Scripted submissions | Checked interaction |
|---|---:|---|
| 7000 | 6 | Tailwind activated Wind Rider. Belly Drum maximized Attack and consumed Sitrus Berry. Eiscue used Tera Water before Ice Face broke. |
| 7001 | 6 | Court Change transferred Sticky Web. It slowed Shiftry on entry. |
| 7002 | 6 | Luvdisc used Endeavor after Substitute. Kingdra's second Rain Dance failed. |
| 7003 | 9 | Healing Wish left Espeon without a target and restored the incoming Iron Moth to full HP. |
| 7004 | 6 | Morning Sun healed both leads, capping Iron Moth at full HP. |
| 7005 | 4 | Mirror Coat returned damage from Energy Ball. |
| 7006 | 4 | Court Change failed on an empty field. Tera Fire Entei knocked out Cinderace with Sacred Fire. |
| 7007 | 4 | Switcheroo exchanged Life Orb and Choice Band. Only Sunny Day remained enabled and repeating it failed. |

Regenerate the teams with the pinned Sets generator. The
[fixture tests](../crates/porygon/examples/packed/moves.rs) give
each generator seed and one-based slot in registration order.
Use `porygon gen-teams 6000 512 DIR` to export the source sets.
Join the six indicated set paragraphs for each player in order,
with a blank line between sets. Use `packed pack` on these sheets.
The SHA-256 values including the final newline are
`b52af24a3971283c01bde0fc7ed48627634f2dadfc121c9b4d5513bbe06983ca`
and `0c6314f67964a4c0021802a7f7d886a1961762523053501639409fc1bcc6db4e`.
Both native and Showdown validators accepted the registrations.

Use the [registration commands](#registered-teams-and-submitted-commands)
with those two teams. For example, recreate the action stream for
7003 before running the same packed emit and check with seed 7003.

```sh
cargo test --locked --offline -p porygon --example packed
src=crates/porygon/tests/fixtures/moves-v1
head -n 9 "$src/7003.commands" > "$out/opening"
"$p" commands gen9ou 7003 "$out/1.team" "$out/2.team" heuristic heuristic "$out/opening" > "$out/commands"
cmp "$out/commands" "$src/7003.commands"
```

Repeat for the other seeds with the prefix lengths above. The eight
single-worker reference invocations took 2.54 s elapsed and 2.72 CPU s
with 203800576 bytes peak process RSS. The release oracle SHA-256 was
`cf2ba97bc1295bfd3992bfa1ee1acb81f4a56d0ef510b4c2e8b2e2039cdceef1`.
The native tests also reject the attempt to select Power Whip after
Switcheroo. The Showdown request marked all three alternatives disabled.

## Interrupted arena blocks

A request can fail after the first seat of a pair has finished.
Use `oracle interrupted` for a mechanics comparison when the original
archive lacks a pair receipt. Provide a reference block with the same
frozen pair identity, the scheduled first seed and the failing seed
and challenger seat from the error log. For example, from the 250 ms
[Platinum experiment](challenger.md#a-slow-v11-request), run

```sh
oracle interrupted "$ORACLE" a044-fit a000-fit 1032193408 1032193430 P2 checked
```

Require every earlier seed in the block exactly once in each seat.
On a P2 failure also require the completed P1 game at the failing
seed. Reject gaps, duplicates, other games, mismatched manifests
and blocks that already have a receipt. The output `prefix.tsv`
records only the completed games. Keep `oracle paired` for full
blocks. Neither command can qualify an interrupted tournament.

The example compared 45 games with pinned Showdown including the
last unpaired P1 game. Changing the failure seed or seat, pointing
at the 500 ms reference, or supplying the complete a000-fit as
input failed without publishing a prefix. The regular paired check
accepted all 64 games in a000-fit.

The [full interrupted archive](challenger.md#a-slow-v11-request)
matched pinned Showdown in [14251 completed games](../probes/search/evidence/oracle/platinum.tsv.gz)
with distinct match IDs, 1424728 random draws, 925214 requests and
814812 accepted choices. Use ac42574 and the paired command on
each of the 221 complete blocks. For the remaining two prefixes
in addition to the example above, run

```sh
oracle interrupted "$ORACLE" a033-fit a000-fit 1032193056 1032193069 P1 checked-a033
oracle interrupted "$ORACLE" b042-fit a000-fit 1035470144 1035470162 P1 checked-b042
```

One worker on the shared M5 Max took 637.69 s, 567.56 CPU s
and 288882688 bytes peak RSS. These checks cover only finished
games. Preserve all three failed requests and the original
tournament decision.

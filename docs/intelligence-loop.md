# Experimental evaluation and storage

No run on this page qualifies a format or establishes competitive strength.
The pinned simulator and the search approximation have different scopes.

## Evaluation reset

All strength results through 60e5aae are invalid, including held-out
intervals and knowledge and search comparisons. The second result was
credited to the opposite agent without moving the agents. Damage estimates
also mis-scaled resistance and weakness, and search accessed hidden state.
The old KB aggregates are unverified associations pending event attribution.

For each seed, keep teams and RNG streams in their seats and swap agents.
Score wins as one and draws as half. Abort on any incomplete pair. Average
the two scores per seed and apply the two-sided Hoeffding bound to independent
seed pairs, with radius sqrt(log(40)/(2 × pairs)). This conservative 95%
interval allows arbitrary dependence within a pair. Freeze the seed range
before evaluation and keep training teams and opponents separate.

## Reproducible controls

At 1183660 build with `cargo build --locked --release -p porygon` and run
`target/release/porygon eval A B 50000 200 .` on macOS arm64. One worker,
sets teams, 2,048 requests maximum, replay every game, zero draws. These
are diagnostic seeds reused from prior work. They cannot serve as fresh
validation after tuning.

| A | B | Wins–losses | A score | Paired 95% |
|---|---|---:|---:|---:|
| random | random | 200–200 | .500 | .404–.596 |
| heuristic | random | 386–14 | .965 | .869–1 |
| search:4,2 | heuristic | 176–224 | .440 | .344–.536 |

The heuristic clears the random control. Search shows no improvement.
The first attempted search run fell back everywhere because Showdown
rejects all-zero EVs. The corrected prior uses one stat-neutral EV.
The symmetry test requires actual search on both sides.

The heuristic estimates unobserved stats using neutral nature and zero
investment. The ordinary fixed-power single-hit formula is checked against
numeric output of MIT @smogon/calc 0.12.0. Regenerate with
`npm install --ignore-scripts --prefix .work/tmp @smogon/calc@0.12.0`
and `NODE_PATH=$PWD/.work/tmp/node_modules node tools/damage-oracle.cjs`.
Compare stdout with `crates/porygon/src/calc-gen9.txt`. The chart covers
18 ordinary types and ordered dual defenders. The 384 rolls cover STAB,
immunities, weakness, resistance, burn, crits and levels 50 and 100.
Special powers, weather, items and abilities remain outside this estimator.

## Experimental storage

At 094feb9 use the same release build, Apple M5 Max, rustc 1.100.1,
eight workers and a fresh DIR per row. Run
`/usr/bin/time -lp target/release/porygon batch FIRST COUNT 8 heuristic DIR`
then `/usr/bin/time -lp target/release/porygon verify DIR`. The host was
busy. These are individual observations with no timing gate or scaling claim.

| First | Count | Wall s | User + sys s | Peak RSS bytes | File bytes | Samples replayed | Verify s |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000000 | 100000 | 5.41 | 21.39 | 15319040 | 23379847 | 782 | 1.18 |
| 2000000 | 1000000 | 56.28 | 226.61 | 16891904 | 233854325 | 7813 | 14.83 |

Both runs completed and replayed every match during generation. Verification
checked every record and replayed the first per block. The merge index uses
memory proportional to unique matches (131317760 bytes peak verification
RSS for one million). The generator holds at most 128 records per worker
plus encoding buffers. A block contains a versioned experimental magic,
a size-prefixed LZ4 stream of length-prefixed v1 shards, and a fingerprint.
Restart with the same range to reuse complete blocks. Merge by reading
blocks in one directory. Conflicting fingerprints fail. FNV fingerprints
detect accidental corruption only. Never mix these data with qualified play.

## Independent baselines and data

Search adapts [poke-engine's simultaneous move matrix and safest row](https://github.com/pmariglia/poke-engine/blob/f7b147f13637ceecc1b0d1e9172ec232af4d45d0/src/search.rs).
Each action faces the worst expected attacking reply in each of four
compatible sets sampled with replacement. Eight common chance paths per
entry sample accuracy, damage and speed ties. The reduced model repeats
attacks to the horizon or first KO. It omits switches, item effects, status
transitions and many special mechanics. Unsupported positions use the
heuristic. Pikapro alone adjudicates real games.

[Foul Play](https://github.com/pmariglia/foul-play/tree/8f541f80f91f960603673796559f796b10ccf0fb)
is the external Python benchmark candidate. Keep its GPL-3.0 implementation
in a separate checkout and process. Use a loopback Showdown server,
fixed legal teams, swapped seats and bounded decision times. It uses
poke-engine itself, so it provides an independent agent implementation
with related search assumptions. No live match has been qualified.

[Metamon](https://github.com/UT-Austin-RPL/metamon/tree/0a00a759c9a4382a2877088d828302ec294a05a5)
publishes Gen 9 OU evaluations. The [model repository](https://huggingface.co/jakegrigsby/metamon/tree/ac8e88e7da8dc2a2b85176d88f81fd8854b1445b)
lists Apache-2.0 and includes Kakuna. The [parsed replays](https://huggingface.co/datasets/jakegrigsby/metamon-parsed-replays/tree/f80c25b5fdc7ee9c288419a2e7af284704109b46)
list CC BY-NC 4.0. Gen 9 team preview appears from v3. The Hub reports
325 GB and 145 GB of repository storage respectively, including history.
No weights or replays were imported. For offline comparison isolate Python,
check individual artifact rights, preserve partial revelation and hold out
later dates, teams and opponent identities.

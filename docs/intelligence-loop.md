# Experimental evaluation and storage

No run on this page qualifies a format or establishes competitive strength.
The pinned simulator and the search approximation have different scopes.

## Evaluation reset

All strength results through 60e5aae are invalid, including held-out
intervals and knowledge and search comparisons. The second result was
credited to the opposite agent without moving the agents. Damage estimates
also mis-scaled resistance and weakness, and search accessed hidden state.
The old KB aggregates cannot distinguish move selections from executions.

For each seed, keep teams and RNG streams in their seats and swap agents.
Score wins as one and draws as half. Abort on any incomplete pair. Average
the two scores per seed. The team generator reverses a matchup at
seed XOR 0x5eed. Group those pairs together whenever both appear. With n
pairs and r rows having a reversed partner, the two-sided 95% Hoeffding
radius is sqrt(log(40) × (n + r) / (2 × n²)). Double it for differences
between policies on the same schedule. This assumes independent groups
and allows arbitrary dependence within groups. Freeze seed ranges before
evaluation and keep training teams and opponents separate.

## Reproducible controls

At d118dc1 build with `cargo build --locked --release -p porygon` and run
`target/release/porygon eval A B 50000 200 DIR` on macOS arm64. One worker,
sets teams, 2,048 requests maximum, replay every game, zero draws. These
are diagnostic seeds reused from prior work. They cannot serve as fresh
validation after tuning.

| A | B | Wins–losses | A score | Paired 95% |
|---|---|---:|---:|---:|
| random | random | 200–200 | .500 | .404–.596 |
| heuristic | random | 389–11 | .9725 | .8765–1 |
| search:4,2 | heuristic | 169–231 | .4225 | .3265–.5185 |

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

## Learning from public observations

At 892239c build the release binary and examples with
`cargo build --release --locked -p porygon --bins --examples`.
Use fresh directories and run from the repository root.

```sh
export PATH="$PWD/target/release:$PATH"
porygon eval heuristic random 50000 200 control
porygon batch 8000000 25000 8 random training
porygon kb training sets calibrated
target/release/examples/profile
porygon eval knowledge:calibrated heuristic 9000000 10000 direct
porygon eval knowledge:calibrated search:4,2 12000000 10000 candidate
porygon eval heuristic search:4,2 12000000 10000 baseline
target/release/examples/compare candidate/*.tsv baseline/*.tsv
```

The random control reproduced 389–11. Random self-play produced 1,458,142
action examples. The profile tool checks unordered species rosters across
splits. None of the 32,768 distinct training rosters appeared in either
evaluation. Each evaluation used 20,000 team slots and the two ranges
shared no roster. All three runs used the same synthetic team generator.

| Frozen policy | Opponent | Wins–losses | Score | Paired 95% |
|---|---|---:|---:|---:|
| calibrated | heuristic | 10409–9591 | .52045 | .5069–.5340 |
| calibrated | search:4,2 | 12077–7923 | .60385 | .5896–.6181 |
| heuristic | search:4,2 | 11593–8407 | .57965 | .5654–.5939 |

The head-to-head gain holds for this distribution. Against search the
paired difference was +2.42 percentage points (95% −0.436 to +5.276).
Transfer is inconclusive. These intervals are per comparison. The runs
did not equalize CPU time or isolate the two learned terms. Search shares
the heuristic fallback. No independent full-match result is available.

The first logistic model at d118dc1 scored 1945–2055 against the heuristic
after 1,000 random games from 10000 (2,000 pairs from 4000000). Training
on the 100,000 heuristic games below gave a difference of −1.025 points
against search relative to the heuristic (2,000 pairs from 6000000,
95% −7.099 to +5.049). More data alone showed no clear benefit.

The v2 model subtracts the position-only prediction before adjusting
move scores. A second term estimates direct damage error by move, shrunk
toward zero by 32 observations. It requires a matching execution by actor
and move against the original public target row. The event ledger tracks
selections, executions, indirect damage and faints separately. In training
9,627 hits lacked attribution and received no direct credit. Delayed and
ambiguous effects still need targeted validation.

The binary stream begins with `porygon-examples-2 SCHEMA` and a newline.
Each 58-byte record stores a 32-byte match ID, u32 request, byte side and
slot, byte outcome (0/1/2 for loss/draw/win), twelve feature bytes scaled
by 255 in Features order, four sampled duel estimates mapping [−1,1] to
[0,254], u16 move ID and a direct damage fraction scaled by 254. The
estimates and damage use 255 for missing values. Integers are little-endian.
Training uses full precision during replay. Sampled alternatives are
estimates, separate from observed outcomes.

On the same busy host as below, the single-worker profile for 1,024 games
from 90000 included 46,739 decisions. Team generation took 77.74 ms,
submission 62.60 ms, observation and shown actions 20.12 ms, verification
replay 169.02 ms and block storage including cloning 82.02 ms. Replay
repeats work from other stages. These timers cannot be added to infer
throughput.

### Calibrated model ablation

Freeze the 892239c model and run all four variants on the same 10,000
new pairs from 30000000. The profile tool checks all 20,000 roster slots
against earlier splits. Field 1 is the version, 2 and 3 bind schema and
corpus, 4–15 are outcome coefficients and the rest are damage corrections.

```sh
cut -d ' ' -f1-15 calibrated >logistic
printf '%s 0 0 0 0 0 0 0 0 0 0 0 0\n' "$(cut -d ' ' -f1-3 calibrated)" >zero
printf '%s %s\n' "$(cat zero)" "$(cut -d ' ' -f16- calibrated)" >damage
porygon eval knowledge:calibrated heuristic 30000000 10000 full-eval
porygon eval knowledge:damage heuristic 30000000 10000 damage-eval
porygon eval knowledge:logistic heuristic 30000000 10000 logistic-eval
porygon eval knowledge:zero heuristic 30000000 10000 zero-eval
target/release/examples/compare full-eval/*.tsv damage-eval/*.tsv
```

| Terms enabled | Wins / 20000 | Score | Paired 95% |
|---|---:|---:|---:|
| Neither | 10000 | .50000 | .4864–.5136 |
| Logistic only | 9989 | .49945 | .4859–.5130 |
| Damage only | 10305 | .51525 | .5017–.5288 |
| Both | 10336 | .51680 | .5032–.5304 |

There were no draws. Damage corrections alone reproduced most of the
observed advantage. Adding the logistic term changed 430 pair scores and
gained .155 percentage points [−2.561, +2.871]. Adding damage to logistic
gained 1.735 points [−.981, +4.451]. Neither incremental comparison
isolates a statistically clear effect. No generalized learning claim
follows. See the [full-battle arena](arena.md) for independent results.

## Experimental storage

At d118dc1 use the same release build, Apple M5 Max, rustc 1.100.1,
eight workers and a fresh DIR per row. Run
`/usr/bin/time -lp target/release/porygon batch FIRST COUNT 8 heuristic DIR`
then `/usr/bin/time -lp target/release/porygon verify DIR`. The host was
busy. These are individual observations with no timing gate or scaling claim.

| First | Count | Wall s | User + sys s | Peak RSS bytes | File bytes | Samples replayed | Verify s |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000000 | 100000 | 6.53 | 27.13 | 15925248 | 25582535 | 782 | 3.22 |
| 2000000 | 1000000 | 59.59 | 253.14 | 17022976 | 256233497 | 7813 | 33.08 |

Both runs completed and replayed every match during generation. Verification
checked every record and replayed the first per block. The merge index uses
memory proportional to unique matches (138919936 bytes peak verification
RSS for one million). The generator holds at most 128 records per worker
plus encoding buffers. A block contains a versioned experimental magic,
a size-prefixed LZ4 stream of length-prefixed v1 shards, and a fingerprint.
Restart with the same range to reuse complete blocks. Merge by reading
blocks in one directory. The first pass validates blocks and orders them by
starting seed. The second emits each match once. This fixes order-dependent
training drift when file names change. Conflicting fingerprints fail. FNV fingerprints
detect accidental corruption only. Never mix these data with qualified play.

### Standalone shard inventory

Use the native verifier before indexing. For a directory of
individual `.shard` files, `tools/kb.py build` merges into SQLite
and `query` reads the rows. Give `stats` the database path for
terminal totals only after a scored window has closed. Keep
cost-only and unfinished games out of any score query.

```sh
porygon verify games
python3 tools/kb.py build games matches.db --json
python3 tools/kb.py query matches.db 'SELECT COUNT(*), SUM(decisions) FROM shards'
python3 tools/kb.py query matches.db 'SELECT COUNT(*) FROM decisions'
python3 tools/kb.py query matches.db 'SELECT COUNT(*) FROM shard_receipts'
```

On success the build exits zero. The optional JSON object has
`db` (the path as supplied) and `indexed` (new matches only).
Zero new matches means an empty input or exact repeats. Compare
the three counts with the expected inventory. Check the input
directory if rows are missing. For compressed heuristic Sets
blocks use the [opening catalog](#rebuildable-opening-catalog).

An import takes one write transaction. It stores a SHA-256 digest
of the original bytes in `shard_receipts` keyed by match ID.
A duplicate must match this digest, the stored game fields and
every indexed decision. An invalid input or conflict rolls back
the batch and exits 2 with an error on stderr. Check the source
with the native verifier and preserve both copies of a conflict.
If a pre-receipt database has no fingerprint for a repeated match,
rebuild from the original shards into a new database. The existing
`shards` and `decisions` tables remain readable.

This inventory accepts Gen 9 OU codec 1 records up to the 32 MiB
archive block limit, with nonnegative seeds representable as SQLite
integers. It checks framing, checksums and indexed fields. Use the
[tournament checker](arena.md#verifying-a-full-deadline-window)
for identity, ordering, deadlines and eligibility. A SQLite row
alone cannot establish any of those properties.

## Independent baselines and data

Search adapts [poke-engine's simultaneous move matrix and safest row](https://github.com/pmariglia/poke-engine/blob/f7b147f13637ceecc1b0d1e9172ec232af4d45d0/src/search.rs).
Each action faces the worst expected attacking reply in each of four
compatible sets sampled with replacement. Eight common chance paths per
entry sample accuracy, damage and speed ties. The reduced model repeats
attacks to the horizon or first KO. It omits switches, item effects, status
transitions and many special mechanics. Unsupported positions use the
heuristic. Pikapro alone adjudicates real games.

[Foul Play](https://github.com/pmariglia/foul-play/tree/8f541f80f91f960603673796559f796b10ccf0fb)
runs in its own Python environment. The separate GPL-3.0 checkout supplies
the standard mode, team converter, sampler and MCTS search. No upstream
code, weights or usage datasets are bundled. The opening harness uses
one process worker, one search thread, 50 ms per sampled battle and
Python random seed 1. Wall-clock MCTS outcomes can vary. This is an
opening-only harness. The [full-match arena](arena.md) uses a separate
player-channel bridge with the same pinned engine.

Reproduce with CPython 3.12 and the checkout above at FOUL. From the repo
root, with `porygon` on PATH, run in a disposable directory for the data.

```sh
uv venv --python 3.12 .work/tmp/fp-env
PY=.work/tmp/fp-env/bin/python
uv pip install --python "$PY" requests==2.33.0 websockets==14.1 python-dateutil==2.8.0 poke-engine==0.0.48 --config-settings-package 'poke-engine:build-args=--features poke-engine/terastallization --no-default-features'
porygon gen-teams 71000 2 .work/tmp/openers
porygon gen-teams 72000 1024 .work/tmp/prior
PYTHONPATH="$FOUL" "$PY" tools/foul_play_opening.py .work/tmp/openers/team-71000.txt .work/tmp/prior phione klefki dudunsparcethreesegment ursaluna drednaw mimikyu
PYTHONPATH="$FOUL" "$PY" tools/foul_play_opening.py .work/tmp/openers/team-71001.txt .work/tmp/prior dedenne clodsire honchkrow kleavor fezandipiti camerupt
```

[Metamon](https://github.com/UT-Austin-RPL/metamon/tree/0a00a759c9a4382a2877088d828302ec294a05a5)
publishes Gen 9 OU evaluations. The [model repository](https://huggingface.co/jakegrigsby/metamon/tree/ac8e88e7da8dc2a2b85176d88f81fd8854b1445b)
lists Apache-2.0 and includes Kakuna. The [parsed replays](https://huggingface.co/datasets/jakegrigsby/metamon-parsed-replays/tree/f80c25b5fdc7ee9c288419a2e7af284704109b46)
list CC BY-NC 4.0. Gen 9 team preview appears from v3. The Hub reports
325 GB and 145 GB of repository storage respectively, including history.
The isolated offline audit used the two repository revisions linked
above. The [Minikazam configuration](https://github.com/UT-Austin-RPL/metamon/blob/0a00a759c9a4382a2877088d828302ec294a05a5/metamon/rl/pretrained.py#L639-L665)
selects epoch 40, the PAC opponent-move observation space, the v1 default
tokenizer and the default action space. The downloaded policy archive
matched its Hub SHA-256. Only archive members were inspected. No model
code was executed and native compatibility is unverified.

| Hub path | Bytes | SHA-256 |
|---|---:|---|
| minikazam/ckpts/policy_weights/policy_epoch_40.pt | 19100777 | dda9cf7752d68343992987319a96db0a4c87f011ae6fedbb0521e46f0385cc88 |
| replay_stats.tar.gz | 3529622 | 5eec16930ac04022795923f68258362ef8ec819f01a5813cc02d392a2c17e3f3 |
| gen9ou.tar.gz, bytes 0–4194303 only | 4194304 | 6b38a258e2bf71133707120bc43a0b62af3638465c5a16dc82b6daddfd05ca04 |

The statistics archive contains OU summaries for generations 1–4 only.
The Gen 9 archive is 20,391,119,136 bytes. A bounded HTTP 206 sample
contained 32 complete unrated November 2023 records with distinct battle
IDs. The 1,159 state/action pairs include 181 forced-switch states,
32 terminal states and 135 labels equal to −1. These are partial
reconstructions. Keep them out of native training and evaluation.
The dataset card specifies CC BY-NC 4.0. Preserve attribution and
noncommercial isolation. No third-party artifacts ship in Git.

To reproduce, set DATA to the parsed replay repository URL with
`/resolve/f80c25b5fdc7ee9c288419a2e7af284704109b46` appended.
Use a fresh offline research directory and bsdtar. Verify the prefix
hash above. A full archive listing would fail at the partial final member.
Only read the first 32 complete LZ4 frames.

```sh
curl -fsSL --range 0-4194303 --max-filesize 4194304 "$DATA/gen9ou.tar.gz" -o prefix
tar -tzf prefix | rg '^gen9ou/[0-9]{4}/[0-9]{2}/[a-zA-Z0-9_.-]+\.json\.lz4$' | head -32 >members
tar -xOf prefix --fast-read -T members >sample.lz4
lz4 -t sample.lz4
lz4 -dc sample.lz4 | jaq -s '[length, (map(.actions | length) | add)]'
```

The concatenated sample SHA-256 is
`6020efcde8ffccf4e5272f7e8ba1cb664faa221d1e932f0abe12cf74f66cee66`.

### Human replay and usage sources

The [PokeChamp software terms](https://github.com/Marvelrex/PokeChamp/blob/40379b6f6c613856c3f8f3d0aee6e498d5dd9885/LICENSE#L26-L27)
add a geographic restriction covering use and distribution in Japan.
The MIT heading alone is insufficient to classify the file.
Keep the software separate. Its [converter](https://github.com/Marvelrex/PokeChamp/blob/40379b6f6c613856c3f8f3d0aee6e498d5dd9885/battle_translate.py#L214-L225)
reads replay text by battle ID. The independent
[dataset card](https://huggingface.co/datasets/milkkarten/pokechamp/blob/b5820ff5d0c8d5e5cec692d55f756b6e5a66a203/README.md)
has no license field at this revision. It lists 1916868 training
and 213356 test records, 5565076532 bytes to download and 20405120199
bytes of data. Its five fields are text, month and year, game mode,
Elo and battle ID. There is no separate player request field. No
Parquet files were acquired.

[Showdown's replay API](https://github.com/smogon/pokemon-showdown-client/blob/8014667813338649b4ec981a9f095ed2c79ddf0e/WEB-API.md#L9-L24)
documents replay logs and restricts direct input log retrieval to
autogenerated team formats. A public log alone cannot establish
the [private request](https://github.com/smogon/pokemon-showdown/blob/7aa073fb2e466ad984fa24619312f87e42543a46/sim/SIM-PROTOCOL.md#L122-L128)
or a rejected choice. The [Smogon statistics index](https://www.smogon.com/stats/2024-01/chaos/)
lists four January 2024 Gen 9 OU aggregates at cutoffs 0, 1500,
1695 and 1825. The 1695 file is 6418711 bytes. Aggregate rates
may inform a dated prior. They cannot supply individual outcomes
or observed actions. Neither the index nor the replay API
description establishes reuse rights for the records. Keep all
three sources out of the synthetic catalog and its models.

For any separately licensed import, use source revision and battle
ID as provenance. Resolve repeated IDs and overlapping replay exports
across providers before splitting. Hold out later dates, rosters
and agent families. Unknown request fields remain unknown.
Check metadata without fetching the battle files by hashing the
raw files at the revisions above. The SHA-256 values are
`8c7dde403442360bd371d89a8ef7b1a5c9bb2ad08e6f48115c32fa61d0dc37fb`
for PokeChamp LICENSE,
`1ffb5c8f95b7e43af531c95c9d5727344391038dd48bfdb4e0c7f5cd222a0059`
for the dataset README.md and
`58a86a9654823cd6550c65db5e5df253254a0ffa8e12cc7f8edd181b1b1aeaec`
for Showdown client WEB-API.md.

## Rebuildable opening catalog

The offline `experimental-openings-1` catalog accepts a contiguous
archive of unswapped, heuristic-v2 Gen 9 OU Sets games. The native
exporter validates block checksums and deduplicates identical match
IDs. It regenerates both teams and the entire heuristic tape under
the recorded manifest. A mismatch, aborted game or missing seed
rejects the build. The observer records the side's own ordered preview
and its first **accepted selection** on turn one, including Tera use
or switch destination. A selected move may never execute. Reject
openings where the ordinary choice cannot be tied to request two.

```sh
cargo build --offline --locked --release -p porygon --bin porygon --example experience
mkdir -p .work/tmp
dir=.work/tmp/opening-pilot
db=.work/tmp/opening-pilot.db
target/release/porygon batch 593100800 1024 4 heuristic "$dir"
python3 tools/kb.py catalog "$dir" 593100800 1024 "$db"
python3 tools/kb.py evidence "$db"
python3 tools/kb.py team "$db" 593100800
python3 tools/kb.py decision "$db" scyther
python3 tools/kb.py weights "$db" > .work/tmp/opening-pilot.tsv
cargo test --offline --locked --release -p porygon --example experience
python3 -m unittest discover -s tools -p 'test_opening_catalog.py'
```

Use `matchup DB LEAD RIVAL` to restrict the decision report to two
Showdown species IDs. Queries run against a read-only SQLite connection.
The Python standard library streams the Rust export into a private
database beside the new destination. Publish once with a hard link
after the exact count, final receipt, successful child exit, transaction
commit and integrity check. A failed import never publishes a partial
destination. Start again from the archive. The database is disposable.
No per-turn table or database writes occur during play. The legacy
`build` and `stats` commands still use the separate standalone inventory.

One source row fixes the schema, format, team generator, policy, donor,
oracle, manifest hash, seed range and content fingerprint. A game row
identifies the original tape and outcome. Two seat rows preserve
preview order and accepted action. The `openings` view joins both
perspectives. The `species` aggregate and `weights` output count all
appearances and starts separately, in half points. Observed frequencies
and scores condition on this heuristic and team population. They do
not estimate the effect of forcing an action.

Group both seats and seeds related by XOR 0x5eed. For N observations
in G distinct groups, estimate score as total points divided by N,
counting draws as half. For each group subtract its count times that
estimate from its points. Report the square root of the sum of squared
residuals times G/(G−1), divided by N, as the clustered standard error.
A dash means fewer than two groups. The pilot above indexed all 1024
games with 2048 accepted selections and 12288 member observations.
Its fingerprint was
`152e621e6ac5ba89039e2e784bc95c02e964cb2e699354a7293afbcc92c01772`.

### Million-game catalog

At 6fc84ae use the pilot commands with 589824000, 1000000 and
six generation workers. Repeat in a separate directory by generating
131072 games with four workers, then running the same four-worker
command with the full count. Index each full archive into its own
new database. Compare the [source and outcome counts](../probes/search/evidence/experience/evidence.tsv)
and [weights](../probes/search/evidence/experience/weights.tsv) with
`evidence` and `weights`. Both catalogs contained 1000000 games,
17488570 turns and 46100545 decisions. Grouping reversals gave 507904
matchups. All 2000000 opening choices and all 12000000 species
appearances contributed. Of 450 species and forms, 392 led at least once.

For example, compare `team DB 589824059` with the
[ordered seats](../probes/search/evidence/experience/team.tsv),
`decision DB oricorio` with the [choices](../probes/search/evidence/experience/decision.tsv)
and `matchup DB oricorio glimmora` with the
[conditioned choices](../probes/search/evidence/experience/matchup.tsv).
Each conditioned switch occurred in one independent group, even though
there are two observations per switch. These data alone cannot rank
the four actions reliably.

On the busy M5 Max, rustc 1.100.1, Python 3.12.16 and SQLite 3.55.0,
`/usr/bin/time -l` around each catalog command recorded 238.57 and
240.87 wall seconds, 233.86 and 233.40 CPU seconds, and 133644288
and 133627904 bytes peak RSS. Both 351612928-byte databases hashed to
`96a1ff5717dbf1f875945ba93408a3218746a1ddf747feda08ec728c4d562d0c`
with SHA-256. The exporter hash was
`4177e2e1cc3d07c0eec5db02c58d816d6c6d09aba07b0d38ff47dfb241a9ecdd`.
SQLite file layout may change with the version. Compare the logical
exports for reproduction. The [independent simulator check](qualification.md#million-game-differential-results)
subsequently matched the complete corpus, including every request and
chance draw. That comparison used the original recorded heuristic build.
New exports after the hidden Struggle correction include a different
source digest even when the opening rows are identical.

### Roster and lead interventions

Can the [opening estimates](#million-game-catalog) help their source
policy make a better choice? Keep heuristic-v2 as the hero in every
continuation. This experimental trial does not supply labels for
Visits. Team selection changes the roster distribution. It cannot
count toward fixed-roster competitive milestones.

For species i let H be its total half points and N its observations as
a team member. Set m = (H − N)/(N + 256). For observations as the lead
use l = (H − N + 256m)/(N + 256), which returns m for an unseen lead.
Check the exact exported weights before use. Construct a placebo by
shuffling the paired coefficients across the 450 sorted species IDs
with the pinned battle RNG and seed 0x72416e6b53687566.

Freeze three windows of 8192 draws each. Use heuristic-v2 at 619315200,
Simple at 622592000 and Exchange48 at 625868800. Reserve three test
draws at 629145600. For zero-based offset j draw nine independent
Sets teams with the team stream on keys FIRST + 9j through FIRST +
9j + 8. Check all sorted rosters against the training keys including
reversals and every other evaluation roster. A collision invalidates
the trial. Use the last team for the rival. Rank the first eight before
seeing the rival. Play **every** team against the rival in both seats
with battle seed FIRST + j. Score the member sum against taking the
first roster, maximizing the sum of all base stats and maximizing the
shuffled member sum.

On the first roster also force each of the six possible leads with
the other slots in their original speed order. Check that forcing
the original lead reproduces every baseline decision and outcome.
Compare the highest l with the original fastest lead and the
highest shuffled l. All selectors take the earliest slot on ties.
The real and shuffled lookups do identical work on a shared payoff
table. This tests decisions at fixed simulation work. There is no
separate process CPU match for selected games of different lengths.

Require 688128 completed games verified by replay. Average both seats
per draw, with ties worth half. Use the one-sided 99-bet bound at
threshold 300 for 15 comparisons. The roster gate requires all nine
lower bounds above zero. The lead gate separately requires all six.
Exit nonzero on either failure and retain the completed matrices.
Each seat column lists half points for the eight teams then each of
the six leads on team zero in registration order. The digest covers
the complete tapes. All columns use zero-based indices.

```sh
cargo test --offline --locked --release -p porygon --example roster
cargo build --offline --locked --release -p porygon --example roster
target/release/examples/roster trial > scores.tsv 2> report.txt
```

#### Registered and displayed forms

The original run at 3cf9fb6 [aborted](../probes/search/evidence/experience/aborted/report.txt)
at draw 619315218 with no complete window. The
[output](../probes/search/evidence/experience/aborted/scores.tsv)
contains only its header. Species 860 is Greninja-Bond, which appears
as Greninja in the request used by the catalog. Keep this fixture.
Use the pinned `pikapro_protocol::details_species` for all lookups and
overlap checks, including Rockruff-Dusk. Do not change the registered
team used in battle. Check support for every displayed species before
playing. Retire all three original windows and exclude all 27 test
rosters. Repeat the frozen protocol starting at 632422400, 635699200
and 638976000 respectively.

#### Roster and lead results

**All nine team comparisons passed. None of the six fixed-team lead
comparisons passed.** At 16fe7cb the member estimates selected stronger
teams against all three opponents. These differences measure the
benefit of choosing from eight legal Sets rosters for heuristic-v2.
They give no evidence of better play on an assigned team or of a
change in the Foul Play benchmark.

| Rival | First | Base stats | Shuffled | Learned | Gain over first (lower) | Gain over stats (lower) | Gain over shuffled (lower) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Heuristic | 50.323% | 60.809% | 49.268% | 68.231% | +17.91 (+15.11) | +7.42 (+5.11) | +18.96 (+16.16) |
| Simple | 46.759% | 56.519% | 45.984% | 63.495% | +16.74 (+14.43) | +6.98 (+5.06) | +17.51 (+15.18) |
| Exchange48 | 36.218% | 45.288% | 33.344% | 53.174% | +16.96 (+14.13) | +7.89 (+5.43) | +19.83 (+17.01) |

Gains and simultaneous lower bounds are in percentage points. Choosing
a lead on the first team gained 0.88, 0.07 and 0.51 points respectively
over the original fastest lead. The learned lead lost 1.10 points to
shuffling against Simple. Keep the two decisions separate.

The [report](../probes/search/evidence/experience/slates.txt) includes
all paired histograms. Across the [complete payoff tables](../probes/search/evidence/experience/slates.tsv.gz)
preflight counted 1458203 distinct displayed rosters including 1015808
source rosters, 221184 retired and 27 test rosters. The trial replayed
688128 games, used 198.71 CPU s in 102.49 wall s on the busy M5 Max
and peaked at 61374464 bytes RSS. The executable SHA-256 was
`819d4b8e3c94b97474e48f445bf6c022fde9d61c0cc462911fbe56dd17d9b0e7`.
Run the [trial](#roster-and-lead-interventions) at 16fe7cb. Expect
exit 1 after verification because the lead gate failed. Compare the
decompressed table and the report through the verification digest.
Recomputing all 18 arm totals from the tables reproduced the report.
For each of 24576 draws both forced fastest-lead scores matched their
respective baseline seats.

### Learning from forced leads

Use all 24576 draws from the [roster intervention](#roster-and-lead-results)
as training data. Only the final six scores in each seat belong to
the lead interventions on the first roster. Bind the original TSV
bytes, check every seed, regenerate public preview and verify the
fastest and empirical recommendations. Average both seats, crediting
draws by half. Subtract each team's six-slot mean from scores and
features separately before fitting. This removes outcome differences
shared by the whole team. Both the original and test continuations
use heuristic-v2 with its original reserve ordering.

Fit the [16 preview features](../crates/porygon/examples/arena/lead.rs)
and an augmented fit with member and lead estimates from the million
games. Use the mean squared residual gradient divided by two and
0.001 ridge shrinkage for 160 steps from zero. Pick the largest
prediction, breaking ties by registration slot. Unseen Uniform species
receive the catalog's global zero centered prior and count as missing.
No access to opposing items, moves, actual stats or the opponent
policy. Compare on the identical team with fastest, highest empirical
lead estimate and the Lead48 choice. All five selectors share the
same table of six interventions. Also report mean squared error on
within-team differences for zero, centered empirical estimates divided
by two, fitted and augmented predictions.

Use 16384 pairs in each of six independent cells. Start at 724172800
and advance by 3276800. First Sets, then Uniform, each against Simple,
Exchange48 and the held-out Duel. Assign the challenger the first
16384 team keys and the rival the next 16384. Use the challenger
key for battle randomness and both seats. Reject any repeated displayed
roster against the source corpus, previous interventions or any arm.
Replay all 1179648 games. Use simultaneous one-sided 95% bounds
with threshold 720 for 36 paired comparisons. Test fitted against
fastest, empirical and Lead48. Test augmented against fastest, empirical
and fitted. Require all six positive lower bounds per contrast for
transfer and all 36 for a clean sweep. Preserve the table on failure.
Each row records zero-based choices and both seats' six half-point
scores, with a digest over the tapes.

```sh
cargo test --offline --locked --release -p porygon --example roster
cargo build --offline --locked --release -p porygon --example roster
gzip -dc probes/search/evidence/experience/slates.tsv.gz > "$TMPDIR/slates.tsv"
target/release/examples/roster leads "$TMPDIR/slates.tsv" > openings.tsv 2> leads.txt
```

#### Counterfactual lead results

**The fitted head beat fastest and empirical leads against Exchange48
and the held-out Duel on both populations.** Neither contrast cleared
Simple on either population. Against Lead48 only two of six lower
bounds were positive. The augmented model cleared no comparisons
with the fitted head. Keep these as heuristic-v2 opening experiments.
They supply no labels for Visits.

| Team source · rival | Fitted vs fast | Fitted vs empirical | Fitted vs Lead48 | Fitted score |
| --- | ---: | ---: | ---: | ---: |
| Sets · Simple | 0.83 (−0.66) | 0.51 (−0.95) | −0.19 (−1.38) | 48.28% |
| Sets · Exchange48 | 3.58 (1.71) | 3.05 (1.21) | 1.57 (0.07) | 38.27% |
| Sets · Duel | 5.43 (3.60) | 4.40 (2.62) | 1.80 (0.36) | 62.88% |
| Uniform · Simple | 0.60 (−0.59) | 0.53 (−0.62) | 0.66 (−0.26) | 49.46% |
| Uniform · Exchange48 | 2.32 (0.79) | 1.61 (0.13) | 0.62 (−0.58) | 44.64% |
| Uniform · Duel | 2.86 (1.37) | 2.15 (0.71) | 0.68 (−0.48) | 54.33% |

Each difference and simultaneous lower bound is in percentage points.
Centered squared error fell relative to zero against Exchange48 and
Duel and increased against Simple. Empirical lead scores had higher
error than zero in every cell. All Sets members had catalog entries.
The three Uniform cells lacked 45229, 45575 and 45385 entries out of
98304 each.

The [record](../probes/search/evidence/experience/leads.txt) at
023a2a5 contains weights, all 36 histograms and the failed overall
gate (18/36). Recounting the [seat scores](../probes/search/evidence/experience/openings.tsv.gz)
and inverting the tests reproduced every total and bound. Preflight
counted 1654811 distinct rosters. All 1179648 games replayed. The
four-worker run on the shared M5 Max used 376.91 CPU s, 161.70 wall s
and 63242240 bytes peak RSS. Binary SHA-256 was
`1973443250ed73f9af51a3a0d472e07f61159170540ef9bb0c25bf2120110fb2`.
Run the [lead command](#learning-from-forced-leads) at that revision
on the original decompressed slates. Expect exit 1 after the digest.

### Team selection at equal work

Freeze the [million-game estimates](#million-game-catalog) before
building the families. Use a pair of independent Sets parents with
twelve distinct displayed species. Copy entire members, including
their moves, ability, item, stats and Tera, without edits. The eight
choices are the two parents and six crossovers. Masks in order are
0, 63, 7, 56, 21, 42, 25 and 38. Bit i chooses the second parent's
member in slot i. Each parental member appears four times. Require
every resulting team and the independent rival to validate unchanged.
Reject the family before selection for a repeated roster or invalid
crossover. Abort on an invalid rival or insufficient valid families.

Use team keys s, s XOR 2^48 and s XOR 2^49 for the parents and rival.
Exclude every roster in the earlier catalog and intervention checks,
and four test families at 743833600. For each cell take the first
16384 valid families in 32768 attempts. Run two panels, each against
Simple, Exchange48 and Duel, starting at 747110400 with stride 3276800.
Check both panels before play. Rank without seeing the rival. Compare
three frozen tables using the identical 48 lookups, additions and
earliest-maximum selection per family.

* **Stats** uses only summed displayed base stats.
* **Shuffled** permutes the empirical member values as in the original
  intervention.
* **Learned** uses the true member table.

Meter process CPU around single-threaded selection in batches of
128 families, rotating execution order by batch and cell. Require
learned CPU within 5% of both controls in each cell. Also compare
with the better parent according to the same learned table and with
the first parent. These two restricted controls have no CPU gate.

For a common payoff table play **all eight teams** as heuristic-v2
in both seats at battle seed s against the same opponent, including
replay. This isolates the selection decision. Neither an individual
game's length nor an equal CPU limit on battle play enters that
comparison. Report 24 simultaneous paired one-sided 95% lower bounds
using the 99-bet threshold 480. Require every lower bound positive
and all clocks matched. No replacement after selection. The TSV
records zero-based choices and each seat's eight half-point scores.
The family checksum covers the sixteen tapes in mask then seat order.

```sh
cargo test --release --offline --locked --manifest-path probes/search/Cargo.toml \
    --target-dir target/search --example draft
cargo build --release --offline --locked --manifest-path probes/search/Cargo.toml \
    --target-dir target/search --example draft
target/search/release/examples/draft trial > family.tsv 2> draft.txt
```

#### Equal-work team selection results

**All 24 comparisons passed.** On two independent panels the
[million-game catalog](#million-game-catalog) gained 4.30 to 5.24
percentage points over ranking the same rosters by base stats.
Permuting the catalog values removed the advantage. Allowing the
six crossovers also beat the better parent as ranked by the catalog.
These results establish an end-to-end benefit for team construction
under heuristic-v2 play. Fixed-team play, other continuations and
Foul Play need separate evidence.

| Panel · rival | Learned score | vs stats | vs shuffled | vs learned parent | vs first |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · Simple | 59.70% | 4.97 (3.69) | 13.45 (11.90) | 5.60 (4.24) | 12.23 (10.69) |
| A · Exchange48 | 48.06% | 5.24 (3.63) | 12.94 (11.01) | 5.15 (3.41) | 12.39 (10.49) |
| A · Duel | 70.01% | 4.34 (2.84) | 12.75 (10.88) | 4.41 (2.80) | 11.94 (10.10) |
| B · Simple | 58.29% | 4.35 (3.07) | 12.35 (10.78) | 4.91 (3.53) | 11.57 (10.02) |
| B · Exchange48 | 47.34% | 5.18 (3.59) | 12.73 (10.84) | 4.91 (3.18) | 11.71 (9.80) |
| B · Duel | 70.02% | 4.30 (2.78) | 12.56 (10.70) | 4.87 (3.28) | 12.11 (10.28) |

Differences and simultaneous lower bounds in parentheses are in
percentage points. Selection CPU differed by at most 1.00% against
either full-menu control in each window. The [record](../probes/search/evidence/experience/draft.txt)
contains raw process times and histograms. All 98304 families were
reserved before scoring. Among 108494 attempts, 10190 failed the
composition screen and zero repeated a roster. The 884736 new rosters
were disjoint from 1654847 earlier ones. All 1572864 battles replayed,
covering 26267187 turns and 69629039 decisions. Recounting
[the seat scores](../probes/search/evidence/experience/family.tsv.gz)
confirmed all totals, pair histograms and 24 bounds. The CPU gate
compares the work of each selector. Both learned and control decisions
use the same continuation table.

Run the [draft trial](#team-selection-at-equal-work) at cf8b359
and compare the decompressed table, digest and scores. The M5 Max
binary SHA-256 was `c33782b527e7ffad1f970d30283a85f7e00f24fd28b49639da3cac20fdea116e`.
The four-worker run on a busy host took 183.21 s wall and 499.78 CPU s
with 105742336 bytes peak RSS. CPU measurements vary with the run.

## Matched opening actions

`kb.py compare` accepts a lead and optional rival on a read-only
[opening catalog](#rebuildable-opening-catalog). Build that catalog
from the heuristic shards. Use the [pinned revision](#million-game-catalog)
for the published source fingerprint. Rebuild the current experience
executable for comparison. Its export digest changes with source
edits, while the table layout and the recorded game manifest stay
the same. The comparisons below used the existing million-game
catalog and a second one rebuilt from a resumed archive.

```sh
cargo build --offline --locked --release -p porygon --example experience
python3 tools/kb.py compare "$db" oricorio
python3 tools/kb.py compare "$db" oricorio glimmora
python3 tools/kb.py compare "$db" lucario magnezone
```

The Rust `experience compare MANIFEST` reader accepts one seat and
one complete exported row per TSV line. It regenerates the heuristic
game, verifies replay and requires agreement with the entire catalog
row. For each shown opening choice run a new verified game with that
action proposed once. Both sides call heuristic-v2 on the same
streams throughout. Only the actor's first submission can change.
Check the previews, shown menu, initial proposal and simultaneous
opponent choice. Repeating the original proposal must recover the
identical decision tape and outcome.

Each reply names the seed, seat, original proposal, option count and
comma-separated `proposal/accepted/half-points` triples. A refusal
uses the updated private request and the normal heuristic retry.
Its score belongs to **attempting** the proposed action. A blocked
switch cannot identify the effect of switching successfully. The
final receipt binds code, manifest, rows, proposals and tapes. The
query checks row order, incumbent outcome, retries, totals and exit
status before printing results. No rollouts are written to SQLite.

* Observed count, frequency and score use accepted selections under
  the recorded policy. The frequency denominator is all queried seats.
* Attempt and matched baseline scores use only seats where the action
  was shown. Gain averages the within-seat difference. Report the
  number refused and the same group standard error as the catalog,
  clustering both seats and XOR-related seeds. A dash marks missing
  estimates. No group error is available for a single group.
* These are retrospective interventions under one simulated policy.
  Their uncertainty is descriptive. A search policy would need its
  own continuation evidence.

### Catalog comparisons

The [Oricorio comparison](../probes/search/evidence/experience/oricorio.tsv)
covered 1538 openings in 779 groups and 19994 replayed proposals,
including 331 distinct labels. Both rebuilt catalogs returned identical
reports. All 28 observed labels reproduced their original counts,
frequencies, scores and standard errors. The shared M5 Max took
5.11 s elapsed, 4.67 CPU s and 25444352 bytes peak process RSS.
The following moves were available on all queried seats. The matched
baseline scored 37.97%.

| Proposal | Observed count | Observed score | Attempt score | Gain in points | Group SE in points |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hurricane | 592 | 36.99% | 37.19% | −0.78 | 0.73 |
| Revelation Dance | 891 | 39.06% | 35.44% | −2.54 | 0.64 |
| Quiver Dance | 4 | 50.00% | 40.77% | +2.80 | 1.05 |
| Tera + Quiver Dance | 0 | — | 51.89% | +13.91 | 1.58 |

The [Glimmora subset](../probes/search/evidence/experience/oricorio-glimmora.tsv)
had eight observations and 104 attempts. The [Lucario versus Magnezone
query](../probes/search/evidence/experience/lucario-magnezone.tsv)
had four observations in two groups, 52 attempts and ten refused
switches. At seed 590719346 all five switches were displayed and
refused. Each retry selected Close Combat. The catalog search
examined many proposals. Use fresh data for a confirmatory test.

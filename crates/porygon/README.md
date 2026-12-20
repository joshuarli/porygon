# Porygon runtime

Experimental Gen 9 OU singles with the pinned Pikapro simulator.
See [evaluation](../../docs/intelligence-loop.md), the
[qualification matrix](../../docs/qualification.md) and
[platform coverage](../../docs/platforms.md).

Build with `cargo build --locked --release -p porygon`. Examples below use
the binary at `target/release/porygon` and fresh output directories.

```sh
porygon gen-teams 1 2 teams
porygon play 1 sets random single
porygon batch 10000 1000 4 random training
porygon verify training sets
porygon kb training sets model
porygon eval heuristic random 50000 200 evaluations
porygon eval search:4,2 heuristic 50000 200 evaluations
porygon eval knowledge:model heuristic 4000000 2000 evaluations
```

- `play` accepts sets or uniform and writes one replayable v1 shard.
  `batch` uses sets. Each worker publishes complete experimental LZ4
  blocks of up to 128 games. Restart with the same first seed and count.
  Completed blocks are checked and reused. Incomplete temporary files
  have no role in verification or training.
- `verify DIR [sets|uniform]` defaults to sets. It checks all record
  identities and checksums, merges duplicates by match ID and replays
  one new sample per block and each unique standalone match.
- `kb DIR MODE MODEL` replays all matches. It requires a single compatible
  manifest and writes a v2 logistic model with per-move damage corrections
  and a binary MODEL.examples
  file. Keep the two outputs together. The legacy type table is retired.
  The Python SQLite inventory only handles standalone v1 records.
- `eval A B FIRST PAIRS DIR` writes an experimental TSV receipt. Each row
  gives the seed and winning **seat** for the game with A in P1, then A
  in P2. Teams stay in their seats. A draw counts half. Reported intervals
  group reversed team matchups and assume independent groups. Keep
  training and evaluation rosters separate.
- Policies are `random`, `heuristic`, `search`, `search:BRANCH,HORIZON`
  and `knowledge:MODEL`. Attack search accepts one to four candidates
  and one to sixteen exchanges, defaulting to four and two. It samples
  opponent sets from public evidence. It cannot inspect the real state.
  Only the simulator and offline replay own full battles.

The FNV fingerprints include pinned donor and oracle revisions, format,
team source, policy, configuration, decision source and lockfile. They
are for reproducibility and accidental corruption detection. Use trusted
local files only. Experimental experience stays outside qualified datasets.

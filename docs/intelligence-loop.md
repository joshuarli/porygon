# Intelligence loop — measured baseline

Measured 2026-12-20 on macOS arm64 (18 cores), release build,
`cargo run --release -p porygon`. All numbers below are from runs
actually executed here; nothing is extrapolated.

## Throughput (heuristic vs heuristic, 8 workers, sets teams)

| Matches | Wall | Matches/s | Shard bytes | Avg bytes/match |
|---:|---:|---:|---:|---:|
| 100 | 0.34 s | 294 | 184,146 | 1,841 |
| 1,000 | 0.93 s | 1,075 | 2,014,183 | 2,014 |
| 10,000 | 12.54 s | 798 | 20,348,928 | 2,035 |

The 10,000-match run includes `play_verified` replay of every match
and team generation; the 1,000-match run was faster per match, which
is startup and cache-warming noise, not a scaling claim. Worker
counts 1/2/4/8 all produced 2,000 shards for 2,000 requested
matches. `verify` replays the decision tapes and re-checks every
shard's checksum: 1,000/1,000 passed.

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

## What is still missing

1. **Counterfactual discipline.** Type-matchup aggregates are
   associations under the generating policy. They must be labelled
   as such and never read as action values; the counterfactual
   comparison (same state, alternate action, forked rollout) is
   the follow-on, not the aggregate.
2. **Scale ladder.** 1,000 → 10,000 → 100,000 → 1,000,000 is
   unblocked mechanically (batch completes 10,000 in 12.5 s), but
   the 100k/1M runs belong after the knowledge signal is shown to
   matter, so the corpus is worth keeping.

## Donor decisions (from inspection, 2026-12-20)

- **poke-engine:** integrate for search only when needed. It is the
  only embeddable Rust search donor (MIT, Gen 9, expectiminimax and
  threaded MCTS, apply/undo). It is not a simulator of record.
- **foul-play:** defer. Python, GPL-3.0, websocket-only, needs a
  Showdown server. Useful as a design reference for opponent-set
  sampling, not as a vendored dependency.
- **Metamon:** defer. Python + torch + local Showdown server;
  strong external anchor (Gen 9 OU GXE tables) but no Rust
  inference path. Revisit only if a Python sidecar becomes
  acceptable.

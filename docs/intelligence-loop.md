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

## Strength (paired, both seats, generated teams)

| Matchup | Result | n |
|---|---:|---:|
| random vs heuristic | heuristic 104–96 | 200 |
| random vs heuristic | random 41–39 | 80 |
| random vs heuristic | heuristic 47–33 | 80 |
| random vs heuristic | heuristic 205–195 | 400 |
| random vs random | 210–190 | 400 |

The heuristic's edge over uniform random is real but small
(about 52–59% across samples; the first 80-game sample was
essentially a tie). That is expected: the heuristic scores only
direct damage, with a base-stat estimate of foe defence and no
switching strategy beyond type resistance. It is a floor, not a
result.

## Knowledge table (first loop, measured)

`porygon kb` replays each shard, reads the public tracker at every
decision, and aggregates per (attacking type, defending type):
seen, KOs, and HP-fraction lost. From the 1,000-match corpus:
331 aggregates, 54,288 observations, 3,957 KOs. Fire averages
13.0% HP lost per use and 11.9% KO rate; Normal averages 5.7% and
5.0% — plausible, and the ordering is driven by super-effective
matchups in the generating corpus.

| Matchup | Result | n |
|---|---:|---:|
| knowledge vs random | random 114–86 | 200 |
| heuristic vs knowledge | knowledge 103–97 | 200 |

**Negative result, recorded honestly:** the knowledge bonus (KO
rate × 20 + damage × 10 added to the expected-damage score) does
not move the agent. The damage score already encodes type
effectiveness, so the aggregate mostly re-weights what the
heuristic knows, and the bonus is small next to the damage term.
Knowledge-assisted play is statistically indistinguishable from
the heuristic at n=200. The loop is wired end to end — corpus →
table → agent → paired eval — but the current knowledge signal
adds nothing. The next lever is a counterfactual signal (same
state, alternate action, forked rollout) rather than a bigger
association table, and a heuristic that actually switches.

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

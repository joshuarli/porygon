# Campaign: competitive Pokémon intelligence

The Tier 3 campaign remains open. The native runner has completed one
million **experimental** battles. Zero qualify as production experience.
All strength receipts through 60e5aae are invalid. See the
[evaluation record](intelligence-loop.md), [platform checks](platforms.md)
and [differential matrix](qualification.md).

The [offline arena](arena.md) now runs full matches against Foul Play.
Guided search is the reference experimental solver. It beat the heuristic
and gained against duel. The fresh independent Foul Play comparison
remains inconclusive (+8.89 points, paired 95% −3.12 to +20.89).
The sparse network and the additional solver experience did not establish
a learned gain. Keep the earlier calibration frozen as a separate policy.
Its damage term alone reproduced most of its observed head-to-head gain.

The [frozen epoch 64 policy](transfer.md) passed its preregistered
transfer tests against the Pikapro poke-env port and offline Foul Play.
Use it as the learned reference for this generator. Keep guided search as
the solver reference. The policy has yet to improve the solver.

## Grandmaster campaign status

**Bronze remains open.** The [development lab](laboratory.md) screened
five separate search roles and one combination, three training replicas,
one warm-start league and three particle recovery experiments. Epoch 64
and guided remain the learned and solver references. Independent gains
replicated on Simple only. The revised Foul Play comparison is still
experimental. No matched-spending result or 35% milestone is established.
No autonomous background runs are required to resume.

## Next acceptance gates in priority order

1. Replicate guided-reuse on fresh schedules. It reached 59.7% strategic
   coverage vs 47.2% against v3 and scored 27.34% vs 22.27%. The interval
   includes zero. First isolate seed reuse without set retention. Compare
   against guided and refresh under fixed proposal and rollout budgets.
   Evaluate posterior calibration separately using synthetic ground truth
   outside the agent. Do not count correlated hits as independent evidence.
2. The [channel audit](laboratory.md) reproduced all 33 v3 damage
   contradictions. Start with 68812810 P1 request 27. Compare conditional
   Avalanche power against Showdown and the pinned reverse calculator.
   Check multi-hit aggregation and move order separately. Version any
   correction and replay all 512 reference games before fresh tournaments.
   Add Showdown request fixtures for failed switches, Illusion, revival
   and recharge. Compare fixed work, matched actual CPU and deadlines.
3. Use the three-opponent development round before independent validation.
   Preserve opponent-specific scores. Find disagreements between the
   solver and epoch 64 and evaluate counterfactual continuations on
   reconstructed states. Compare targeted and passive training at the same
   battle count. Reserve new team domains and a second structural holdout,
   then require positive simultaneous gains against both independent
   opponents. Do not promote any candidate from the completed screens
   or scale to 10M–100M on these results alone.
4. Validate the [Metamon sample](intelligence-loop.md) against the pinned
   tokenizer, action mapping, legal masks and revelation history. Audit
   −1 labels before use. Keep research dependencies and data isolated,
   with date, roster, opponent and archetype holdouts.
5. Both musl platforms passed the named OU matrix. Measure actual
   interaction triggers, retain the first divergence and qualify the
   new strategic arena on each target. Random Battle has generator and
   mechanics checks. Build a no-preview belief prior before agent trials.

## North star and constraints

Full pinned game-data and mechanics coverage across historical and contemporary official and community formats; explicit generation, format, ruleset revision, legality, visibility and battle type. First qualify Gen 9 OU singles (6v6, pinned Showdown rules); Gen 9 Random Battle and Gen 1 OU are next research lanes, then VGC doubles and historical formats. Do not claim all formats from data coverage alone. Support headless offline execution. Rust-first runtime, minimal dependencies, macOS arm64 and Linux musl; adopt fleet XSH/Buildlib where qualified. Forge/compiler and Crabc/runtime experiments are optional, never blockers. No cloud dependency or UI required.

## M0 — donor bake-off and contracts

The [native Pikapro probe](m0-native-probe.md) exercises two validator-approved
6v6 rosters, four real headless donor battles and same-donor replay, with
bounded legal decisions and an opponent-item observation check. It is
experimental (zero qualified battles). The bounded paired runner now swaps the
two rosters at each seed, verifies same-donor replay, and checks that its receipt
is invariant to worker count. The pinned official Showdown oracle is admitted
via `probes/pikapro/scripts/provision-oracle.sh` and all four exported replay
scenarios match on mechanics, requests and all four projections.
The macOS differential sweep now covers all 67 target families the donor
accepts for Gen 9 OU. Targeted fixtures can contain illegal sets and
must stay out of training.

- [ ] Pin upstream commits, licenses, build instructions, supported format/mechanic matrix and known defects. Record code/data/weight license and provenance separately; only incorporate compatible material.
- [ ] Evaluate [pikapro-engine](https://github.com/spedr/pikapro-engine) as leading modern candidate, [pkmn/engine](https://github.com/pkmn/engine) as compact/performance reference, [poke-engine](https://github.com/pmariglia/poke-engine) and [foul-play](https://github.com/pmariglia/foul-play) for search, [vgc-engine](https://github.com/colefoster/vgc-engine) and [battler](https://github.com/jackson-nestelroad/battler) for alternative mechanics/branching. Verify availability and actual capabilities; no donor chosen on README claims.
- [x] Use pinned [Pokémon Showdown](https://github.com/smogon/pokemon-showdown) as executable rules and data oracle (admitted via `probes/pikapro/scripts/provision-oracle.sh`; all four fixture seeds match); [pkmn/ps](https://github.com/pkmn/ps), [pkmn/smogon](https://github.com/pkmn/smogon), [pkmn/randbats](https://github.com/pkmn/randbats), [pkmn/stats](https://github.com/pkmn/stats), [damage-calc](https://github.com/smogon/damage-calc) for adapters, priors and independent damage tests.
- [ ] Compare identical legal teams, policies, workload, rules and output modes on target platforms; report coverage, divergences, turns/s, decisions/s, battles/s, branch/s, allocations, RSS, bytes/game and scaling. Include realistic lengths, worst cases and instrumentation overhead. Seed-identical only if RNG semantics match; otherwise replay explicit outcomes or compare distributions. Select production backend and fallback; do not maintain redundant engines without benefit.
- [ ] Implement versioned contract fixtures, Showdown packed team/protocol import/export and native adapter; see battle-contract.md.

## M1 — qualified vertical slice

- [ ] Deterministically compile pinned dex/rules/learnsets into dense immutable tables; hash source and output, validate IDs and generation overrides. No manual duplicate dex.
- [ ] Validate every selected team, implement legal actions and decision phases, preserve hidden info, exact damage and mechanics, seeded chance, termination, snapshots, replay. Start with simple random and heuristic agents.
- [ ] Differential test selected format vs Showdown: mechanic fixtures, legal randomized games, shrinking first divergence, unsupported-action rejection. Qualify coverage of moves/items/abilities/clauses, not just identifiers. Cross-platform replay/branch isolation; explicitly mark unresolved cases.
- [ ] Deliver a headless battle CLI, local oracle adapter and native backend; fail closed on unsupported formats, never silently train on invalid simulations.

## M2 — battle factory

- [ ] One-command local arena with manifest, pinned rules/data/engine/agent identities, team source, deterministic match IDs and independent RNG streams, paired side-swapped matches, bounded workers, time/node budgets, restart-safe shards and idempotent merge.
- [ ] In-process native agents for hot path; framed external protocol for independent agents. Agents receive only legal observations. Model/search failures and timeouts tracked separately from ordinary wins/losses; explicit adjudication.
- [ ] Store compact action streams, initial teams, outcomes, chance/seed and provenance; optional per-decision policy/value/compute targets. Immutable checksummed Zstd shards; SQLite catalog and derived indexes; Parquet export for analysis/training only as justified. No per-turn database writes in hot path. Audit storage and retention.
- [ ] Demonstrate 1,000,000 completed qualified battles locally; count failed/aborted separately. Verify reproducibility across worker counts and resumed execution, sample replay integrity and output checksums. Record exact hardware, wall time, CPU-hours, actual throughput, RSS and storage. Publish benchmark commands and evidence, no extrapolated result presented as measured.
- [ ] Optimize fixed-size branchable state, zero steady-state allocation, compact action IDs, worker-local buffers, profiling and cache locality. Compare copy vs undo and batching empirically; no unsafe optimization without invariants and tests.

## M3 — experience and knowledgebase

- [ ] Audit and import [Metamon](https://github.com/UT-Austin-RPL/metamon), [parsed replay dataset](https://huggingface.co/datasets/jakegrigsby/metamon-parsed-replays), [PokeChamp](https://github.com/Marvelrex/PokeChamp), [Showdown replays](https://replay.pokemonshowdown.com/) and [Smogon usage](https://www.smogon.com/stats/) subject to licenses and terms; distinguish observed, inferred, unknown and synthetic data. Deduplicate by source/identity; split by time/team/agent to avoid leakage. Don't download huge corpora before sizing/licensing.
- [ ] Layered knowledge: immutable game facts; raw trajectories; contextual action/outcome statistics; counterfactual estimates; learned policy/value/belief; strategy and matchup matrices. Every statistic keyed by rule revision, observation schema, agent/opponent population, sample size, uncertainty and provenance.
- [ ] CLI query for matchup, decision, team and evidence. Compare empirical action rates against matched counterfactual rollouts; do not confuse correlations with causal action values. SQLite for serving aggregates, shard streams for training. Keep rebuildable materialized indexes, not a giant mutable raw-turn table.

## M4 — classical decision engine

- [ ] Reuse Foul Play or poke-engine via adapter when qualified; implement damage/speed inference and Bayesian opponent-set beliefs, observation-safe caching, simultaneous-action MCTS with chance sampling, policy-guided search and exact tractable endgames. Never pass actual opponent secrets to policy or determinization.
- [ ] Compare equal wall-clock/CPU/node budgets against random, heuristic, imported Foul Play and other reproducible agents; calibrate value estimates. Show held-out paired win-rate gain with intervals and compute/memory accounting, not cherry-picked games. Establish frozen benchmark suite before tuning.
- [ ] First end-to-end success: million-game corpus -> rebuildable knowledgebase -> knowledge-assisted agent measurably beats its frozen no-knowledge baseline at equal compute, on held-out teams and opponent seeds. Ablate the knowledge component.

## M5 — learning and generalized strategies

- [ ] Integrate compatible pretrained Metamon models and agents; compare small native sparse/quantized value/policy/belief networks vs larger research baselines. Train optional offline tooling; native inference benchmarked. Optimize strength per CPU-second, not model size.
- [ ] Diverse league of historical champions, specialists, exploiters and independent algorithms; preserve checkpoints, payoff matrices and nontransitive matchup evidence. Use population-based training, active experiment selection, targeted counterfactuals and game-theoretic methods (OpenSpiel, information-set MCTS, CFR/PSRO) only where measured useful. Approximate exploitability honestly, no claims of exact full-game equilibrium.
- [ ] Separate human-prior and synthetic-only experiments; hold out teams, archetypes, formats and agent families. Demonstrate transfer and uncertainty calibration, not merely self-play Elo.
- [ ] Team construction: legal species, sets, items, abilities, EV/IV/nature, Tera, leads, synergy and matchup optimization; evolutionary search with independent evaluation against a population, not one opponent. Discover counterstrategies and robust metagame compositions.
- [ ] Qualify additional formats and compete against established [PokéAgent](https://pokeagentchallenge.com/) benchmarks subject to competition rules; external online participation only when authorized. Publish reproducible evidence.

## Operating posture

Tier 3 independent work may be intensive. Keep the campaign independent.
No paid compute, mass external traffic or broad fleet dependency changes
without authorization. Keep this roadmap current, record unsuccessful
experiments and prioritize thin vertical slices.

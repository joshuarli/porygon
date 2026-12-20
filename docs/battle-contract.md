# Battle computation contract v0 (draft)

Use Pokémon Showdown identifiers, packed teams, format definitions and SIM-PROTOCOL at interchange boundaries where semantics match. Do not couple internal memory layout to wire format or serialize on the native hot path. Version all persisted schemas; reject unknown required fields and unsupported capabilities explicitly. This is a design contract, not a claim of an implemented API.

## Identity and rules

A battle manifest identifies contract version, dex hash, immutable ruleset hash, source revision, engine build/version, format ID, generation, game type, team size/selection, visibility/open-sheet policy, legality, bans/clauses, RNG algorithm and seeds, and both agents and team sources. Format names alone are not stable identities. Preserve historical revisions and engine artifacts or explicit random-outcome trace for replay. Dense native IDs are snapshot-local; portable interchange uses canonical IDs.

- Dex: species/forms, stats, types, moves, abilities, items, learnsets, generation overrides, field/status mechanics and transformation rules. Data presence != behavioral implementation.
- Team: full legal configuration and ordered slots, moves, ability, item, stats/EV/IV/nature, gender/level and format-specific fields. Validate before a match. Separate submitted roster, chosen roster and lead actions.
- State: authoritative hidden state plus all pending effects, phase, counters, RNG state and terminal outcome. Only trusted simulator/replay infrastructure may read it.
- Observation: side-specific public events/history and own permitted private information, opponent revelations and uncertainty; legality and information policy determine what may be visible. Preserve unknowns rather than fill from oracle truth.
- Action: typed move (slot/target/transform), switch, preview selection, forced replacement, pass when required; legal joint tuples for multi-active formats. Stable canonical encoding tied to request/phase; reject invalid or stale choices.
- Transition: request/phase transition, ordered events with visibility, chance outcomes, terminal status; no assumption of one joint action per turn. Handle asymmetric requests, simultaneous commitments, switches, fainting, interruptions, team preview and draw conditions.

## Simulator and agent seams

Simulator operations: initialize(manifest, teams), observe(side), request(side), legal_actions(side), submit(request_id, side, action), advance when all required choices committed, outcome, snapshot/restore/clone, capability query. Native adapters can implement equivalent semantics using more efficient internal structures. Unsupported formats or snapshots fail explicitly. Snapshot must include hidden state and RNG; round-trip and clone isolation tests mandatory. Provide an observation-based generative search interface sampling plausible states, never real hidden opponent data. Simulator RNG and agent RNG are independent; never expose actual future chance stream.

Agent: decide(observation, legal action set, budget, agent RNG/context) -> action plus optional normalized policy, value, search counts, diagnostics. Value perspective and draw utility explicit. External framed protocol with handshake, version/capabilities, request ID, timeout and size limits; native in-process interface for fast agents. Test that changing unobserved opponent state leaves observations and legal request encodings invariant when rules permit. Agent adapters cannot receive omniscient logs or full snapshots.

## Trajectory

Header: stable match ID, manifest hash, side/team IDs, seed provenance, codec version. Records: decision request, committed action, observable events or explicit chance trace if needed, optional policy/value/compute targets. Footer: outcome, termination reason, length and checksum. Distinguish finished, drawn, aborted, invalid, unsupported and timed out; declare adjudication policy. Public replays are partial observations, not reconstructible omniscient trajectories. Retain source and missingness flags. Access to fully instrumented synthetic records is restricted to offline analysis/training pipelines; features must be side-observation-safe.

Specify fixed-width/varint encodings, endianness, schema evolution, bounds and checksum before freezing v1. Use immutable compressed shards and SQLite metadata/aggregates; optional Parquet conversion. Shard identity derives from manifest and match ID range, deterministic ordering independent of scheduling, atomic completion and deduplication. Keep raw experience separable from derived data.

## Qualification

Golden Showdown fixtures; native adapter round trips; legality, phase and observation invariants; exhaustive small states where practical; replay/restore/clone determinism and thread-count independence; differential fuzzing with minimal reproducers. Same seed does not ensure same random sequence across backends. Match controlled chance or compare distribution statistically with declared tolerances. Explicit support matrix per format and backend, with divergences and evidence. No training on unqualified output unless tagged experimental and excluded from qualified results.

Benchmark raw simulation, search branching and agent-in-loop separately with identical workloads and output modes. Publish version, hardware, compiler, policy, team distribution, turn cap/adjudication, trials, wall time, CPU/RSS, allocations and I/O. Validate strength via held-out paired tournaments under equal compute and confidence intervals.

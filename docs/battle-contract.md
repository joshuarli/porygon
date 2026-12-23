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

## Recorded decisions and build identity

The Gen 9 OU singles runner stores the submitted legal command. The
trusted replay adapter decodes it with the pinned protocol parser and
requires its canonical spelling. When [hidden Imprison](qualification.md#hidden-struggle)
forces Struggle, the parser can drop a requested Tera. In that case
`engine::replay_choice` restores only the same slot's exact canonical
Tera command. The active must have no usable move and both the shown
menu and the simulator's legal menu must admit the command. The
simulator resolves it. The policy receives no new information. The
normal replay comparison still requires the entire tape and outcome
to agree.

Construct manifests with `Manifest::gen9ou`. New records bind the
current source digest. This field is private, so external struct
literals must switch to the constructor. For existing records only,
`Manifest::for_replay` accepts the current build or the source digest
at 20cb295 after recomputing the complete manifest against the recorded
identifier. The previous digest, in source-list order with each UTF-8
byte count prefixed as little-endian u64, is
`8a678bbf77aeadcd0e0ad3a7f42a5a758d9a089dca40c267844ea0ca5511a531`.
Use `shard::recorded_seats` for a paired Sets receipt. Both seats must
use that build. Historical blocks cannot resume under the new writer.
The shard codec, stream mapping and contract version stay unchanged.
These checks distinguish experiment versions. They do not authenticate
untrusted files.

## Qualification

Golden Showdown fixtures; native adapter round trips; legality, phase and observation invariants; exhaustive small states where practical; replay/restore/clone determinism and thread-count independence; differential fuzzing with minimal reproducers. Same seed does not ensure same random sequence across backends. Match controlled chance or compare distribution statistically with declared tolerances. Explicit support matrix per format and backend, with divergences and evidence. No training on unqualified output unless tagged experimental and excluded from qualified results.

Benchmark raw simulation, search branching and agent-in-loop separately with identical workloads and output modes. Publish version, hardware, compiler, policy, team distribution, turn cap/adjudication, trials, wall time, CPU/RSS, allocations and I/O. Validate strength via held-out paired tournaments under equal compute and confidence intervals.

## Porygon Play sessions

[Porygon Play](play.md) serves one battle at a time to a browser on the same machine.
`play/src/contract.rs` defines the envelope, and the TypeScript types are generated from it. Battle
content stays standard Showdown text: the player's own protocol lines, `|request|` JSON and choices.

| Route | Purpose |
| --- | --- |
| `GET /api/events` | Server-sent events of the current battle, in order. Reconnecting resumes after the last event received |
| `POST /api/choice` | Answers one request with one joint choice, such as `move 1 +2, switch 4` |
| `POST /api/review` | Reviews the named battle once it is over. The opinions arrive as events |
| `POST /api/new` | Leaves the named battle and starts another |

A choice names its battle and request number. The service refuses stale, repeated and illegal
choices. When a hidden trap or disable makes a shown choice illegal, the player receives Showdown's
corrected request and nothing else. The opponent's choice stays private until both sides have
chosen, and the match seed until the battle ends.

The service listens on 127.0.0.1 only. It refuses a foreign `Host`, any `Origin` other than its
own, and API requests that the browser marks as coming from another site. Commands need a JSON body. These rules stop other websites. They do not stop other programs run by
users of the same machine.

One match seed gives independent seeds for each team, the battle and the opponent. Records use
schema 1 and the population `human-play`, described in [the Play guide](play.md#records).

## Gen 9 OU interchange v1

The [packed example](qualification.md#registered-teams-and-submitted-commands)
accepts two registered, six-member teams in submission order. The
format argument must be `gen9ou`. The sheet form is the canonical
Showdown export produced by the pinned adapter, permitting CRLF and
trailing spaces. Packed input must be a single canonical line.
Both have a 65536 byte limit. Reject lossy conversions, hidden power
metadata, Gigantamax and Dynamax levels. Keep the submitted sets
separate from the team's played form returned by the validator.
Names and display fields go through the renderer.

The `commands` output contains both players' submissions, for trusted
offline work only. Each line starts with `>p1 ` or `>p2 ` followed
by a canonical Showdown command. Reconstruct the requests from the
registered teams and the u64 match seed. Require submissions for
each non-waiting seat in P1 then P2 order, checking the displayed and
simulator menus. Reject extra or missing lines, a stream over 262144
bytes or a battle over the native request cap. This stream carries
neither a manifest nor a checksum. Keep it with the original teams,
seed and engine revision. It cannot establish the provenance of a
third-party replay.

`play` verifies the native record, then runs the commands back through
the protocol reader and compares the decisions and terminal state.
`play` and `replay` release the complete spectator channel only on
success. The explicit team files, private submissions, match seed and
draw trace remain outside each agent's observation.

The optional final argument to `commands` is a file containing an
exact prefix of that same command stream. Validate and replay each
submission before asking either native agent to complete the game.
A prefix may end between seats, between turns or at the terminal
result. Each agent starts its own RNG stream on its first unscripted
choice. Earlier private choices remain confined to their seats.
Return only a complete, verified command stream that starts with
the supplied submissions. A prefix need not be generated by either
agent. The suffix is a continuation experiment, with no claim to
reconstruct the agent RNG of a different game.

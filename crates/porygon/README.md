# Porygon runtime

The production candidate runtime, replacing the M0 probe. The probe
(`probes/pikapro/`) remains as the differential-fuzz fixture harness;
this crate is what the battle factory runs.

## Design

- **Engine:** pinned Pikapro (`bd86e072`), Gen 9 OU only. No other
  simulator is in the hot path; Showdown is the offline oracle only.
- **Contract:** versioned (`CONTRACT_VERSION = 1`). A manifest pins
  format, donor, oracle, contract, codec, team source, RNG streams,
  and budgets. Match identity is a pure function of the manifest and
  the seed: `match_id = SHA-256(manifest_hash || seed || side_assignment)`,
  so the same inputs always produce the same match, and shards can be
  resumed or regenerated without a registry.
- **Seeds:** 64-bit, split into independent streams (battle, agent P1,
  agent P2, team generation) by domain separation. `Seed::ShowdownGen5`
  is used only where Showdown replay needs it; the runtime itself uses
  `Seed::Fast`.
- **Agents:** native in-process only. Every decision sees only
  `Observation` (spectator event projection + own request JSON + legal
  actions). The `Battle` object is never handed to an agent.
- **Shards:** one file per match, checksummed (FNV-1a over the payload),
  written atomically (tmp + rename), with a manifest header. A shard
  with a bad checksum or a torn write is rejected, never partially
  trusted. Shards are ordered by match ID, independent of worker count.
- **Knowledgebase:** Python stdlib `sqlite3` over shard headers, kept
  out of the hot path. See `docs/intelligence-loop.md`.

## Commands

```sh
cargo run --release -p porygon -- gen-teams SEED COUNT OUT_DIR
cargo run --release -p porygon -- play SEED TEAMS_DIR POLICY OUT_DIR
cargo run --release -p porygon -- batch FIRST_SEED COUNT WORKERS POLICY OUT_DIR
cargo run --release -p porygon -- eval POLICY_A POLICY_B TEAMS_DIR SEEDS OUT_DIR
cargo run --release -p porygon -- verify OUT_DIR
```

## Status

Experimental. Nothing here is qualified against Showdown beyond the
four fixture seeds in `docs/m0-native-probe.md`; the upstream
conformance fuzzer is the qualification path (see
`docs/qualification.md`).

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
No Porygon agent support is claimed for a format without preview.
Exhaustive interactions and competitive strength remain open.

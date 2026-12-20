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

This covers the donor's named target families on this host. Exhaustive
move, ability and item combinations, Linux differential runs and competitive
strength remain separate questions. See [platforms](platforms.md) and
[evaluation](intelligence-loop.md).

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

**Total: 920 differential battles, 0 divergences.** No divergence
was found, so no failure was minimized — there is nothing to
minimize. First divergence, if any, is the next thing to record
here with its saved scenario JSON from `target/conformance/`.

## What this does not cover

- **Platforms:** only macOS arm64 was run. Linux musl and Linux
  x86_64 are unqualified. The engine is integer-only by design
  (`#![deny(clippy::float_arithmetic)]`), which is the reason to
  expect portability, but expectation is not evidence.
- **Formats:** only `gen9ou`. The donor claims 128k+ battles across
  eight formats upstream; that evidence is upstream's, not ours,
  until we run it here.
- **Mechanics breadth:** 8 target classes sampled above. The
  donor's fuzzer covers 685 Gen 9 moves, 317 abilities and 338
  items; a claim of full coverage needs the full target sweep, not
  this sample.
- **Strength:** differential agreement says nothing about policy
  quality. See `docs/intelligence-loop.md`.

## Next

- Full target sweep for `gen9ou` (every `Target` the format
  expresses), then `gen9randombattle` and `gen9singles`.
- Cross-platform: build and run the same conformance set on Linux
  musl and x86_64; record toolchain and results here.
- Then, and only then, promote the donor from "experimental" to
  "qualified candidate" in the roadmap.

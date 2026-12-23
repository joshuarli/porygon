# Platform qualification

At 892239c, rustc 1.100.1 on macOS arm64 built both Linux musl
targets. The same 512 heuristic matches (sets seeds 80000–80511) produced
identical SHA-256 hashes for all four compressed blocks on three platforms.

| Target | Build | Tests | Execution |
|---|---|---|---|
| `aarch64-apple-darwin` | release | 16 passed | M5 Max, 4 workers |
| `x86_64-unknown-linux-musl` | static PIE | 16 passed | Threadripper Alpine 3.25.0, 2 workers |
| `aarch64-unknown-linux-musl` | static | 16 passed | native arm64 ctrs Alpine 3.22.8, 2 workers |

Use `cargo build --release --locked --offline -p porygon --target TARGET`
and the corresponding `cargo test --release --no-run` with identical options.
For x86_64 set `RUSTFLAGS="-C linker=rust-lld"` to exclude the host
compiler-driver-only mold argument. For arm64 use the Zig wrapper generated
by `probes/pikapro/scripts/cross-build.sh musl` via
`CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER`. The wrapper removes
duplicate startup objects and a Cortex-A53 erratum flag rejected by Zig.
The workaround remains unverified on affected hardware.

Execute both test binaries natively, run
`porygon batch 80000 512 2 heuristic DIR`, then `porygon verify DIR`
and compare `sha256sum DIR/*.pblock`. Verification checked all 512 and
replayed four samples per platform. Repeat after decision or storage
changes. The [differential matrix](qualification.md) covers both native
Linux architectures as well as macOS. These tests exercise the donor.
The native strategic arena now has the additional evidence below. The
live Python bridge and learning runs remain macOS-only.

## Strategic arena on Linux musl

At 82721a4 with rustc 1.100.1, both native Linux targets passed all
12 arena and v4 verifier tests, including the 512-registration test,
and all 27 search unit tests. Both reproduced the full 512-game v8
replay from macOS, including the score of 236 and both archived CPU
decisions. Those clocks were measured on macOS.

Each target ran guided-reuse and guided-seeds against Simple on the same
16 pairs starting at 403046400. All 64 action shards and both paired
receipts matched macOS byte for byte. Each then ran Visits21k against
Simple on eight pairs from 406323200. All three hosts replayed every
one of the 48 captured stochastic games and both deterministic runs.
See the [games and checksums](../probes/search/evidence/platforms/arena.tar.gz)
and [work counts](../probes/search/evidence/platforms/work.tsv).

| Host | Visits searches | Fallbacks | Partial searches | Iterations |
| --- | ---: | ---: | ---: | ---: |
| macOS arm64, M5 Max | 283 | 15 | 0 | 5943000 |
| Alpine 3.25.0 arm64, ctrs | 278 | 15 | 0 | 5838000 |
| Alpine 3.25.0 x86_64, Threadripper | 283 | 15 | 6 | 5915000 |

The x86_64 search unit tests used Alpine 3.24.4 to mount the frozen
v7-22k fixture at its compiled path. The games ran on Alpine 3.25.0.
Light Clay and Leppa Berry triggered the existing unsupported item
diagnostics. Six x86_64 searches stopped before five samples at the
60 ms sample start check. Different games, CPU contention and a
stochastic donor preclude a speed or strength comparison here.

Use the linkers above for each musl target. For the arm64 wrapper
use Zig 0.17.1 and set CARGO_HOME and CARGO_TARGET_DIR explicitly.
The arm64 linker warned that it ignored a deprecated optimization
setting. Build on macOS and execute the binaries on each target.
The release tests need the source fixture at
`$CARGO_MANIFEST_DIR/evidence/v7-22k` for the search probe.

```sh
cargo build --release --locked --offline -p porygon --target "$target" --bin porygon --example arena --example v4
cargo test --release --locked --offline -p porygon --target "$target" --example arena --example v4 --no-run
cargo build --release --locked --offline --manifest-path probes/search/Cargo.toml --target "$target" --bin porygon-search
cargo test --release --locked --offline --manifest-path probes/search/Cargo.toml --target "$target" --bin porygon-search --no-run
./arena-test --include-ignored --test-threads=1
./v4-test --test-threads=1
./search-test --include-ignored --test-threads=1
./v4 v8-21k verify v8-21k
./arena guided-reuse simple 5 0 403046400 16 guided-reuse
./arena guided-seeds simple 5 0 403046400 16 guided-seeds
PORYGON_SEARCH=visits-21k ./porygon-search projection simple 5 0 406323200 8 projection
```

For independent replay, extract the archive into an empty directory.
Run `porygon verify` on native/guided-reuse, native/guided-seeds and
each of the three projection directories. To compare newly generated
deterministic files, run `sha256sum -c` with the corresponding archived
checksum file from inside the new game directory.

## Mid-turn restoration on three targets

Run the [snapshot integration test](../crates/porygon/tests/snapshot.rs)
and the [packed team example](qualification.md#registered-teams-and-submitted-commands)
with the same pins and musl linkers as above.

```sh
cargo test --locked --offline -p porygon --test snapshot --example packed -- --nocapture
cargo test --locked --offline --release -p porygon --target "$target" --test snapshot --example packed --no-run
cargo build --locked --offline --release -p porygon --target "$target" --example packed
```

On macOS arm64 use the native tests. On Alpine 3.25.0 arm64 under
ctrs and Alpine 3.25.0 x86_64 on Threadripper run each test executable
with `--test-threads=1 --nocapture`. All five tests passed on all
three platforms. Run pack and unpack on both original registrations
and commands, play and replay at seed 42 as in the qualification
instructions. On each target the packed registrations, submitted
commands and spectator output agreed byte for byte with the fixture,
and unpack reproduced the original sheets.

For each generator, use match seeds 5300–5363 with the standard team
streams, Random P1 and Heuristic P2. At each submission clone the
entire donor battle including RNG and pending choices. Reject an
illegal team order or bench slot, try another legal command where
possible and complete that branch. Discard it, restore the clone
and submit the recorded command. Compare state, pending requests,
visible menus, events including random draws and terminal outcome
with an independently constructed reference after every commitment.
Also reverse the submission order on every simultaneous request,
checking that the waiting player's observation is unchanged.

| Generator | Decisions restored | Preview | Replacements | Other legal branches | With draws | Reverse order | Draws on recorded path after initialization |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sets | 3267 | 128 | 491 | 3165 | 2471 | 1401 | 5431 |
| Uniform | 4422 | 128 | 432 | 4185 | 3350 | 2000 | 7220 |

The counts agree across the three targets. This tests full in-memory
clones. Copying only the exposed state would omit pending actions and
future randomness.

### Persistent checkpoints for registered teams

Use the [registered battle interface](qualification.md#registered-teams-and-submitted-commands)
to stop at a submitted choice and resume in another process. A
checkpoint is **private**. It embeds both validated packed teams,
the battle seed and all choices submitted so far, including any
unresolved choice. The header records the format, checkpoint version,
replay build, pending request and next seat. The checksum covers
the complete body and detects accidental changes. It provides no
authentication. Never give an agent this file or an opponent's script.

Restoration replays the prefix with the same RNG and checks the
pending request before accepting the continuation. Work grows with
the prefix length. This interface saves the simulator and requires
the remaining choices. Separate agent memory and search RNG streams
are outside this file. The command parser applies the 256 KiB limit
to the combined prefix and suffix. Finished games use ordinary replay.

```sh
cargo build --locked --offline -p porygon --example packed
p=target/debug/examples/packed
f=crates/porygon/tests/fixtures/packed-v1
d=$(mktemp -d "$TMPDIR/packed.XXXXXXXX")
head -n 3 "$f/commands" > "$d/first"
tail -n +4 "$f/commands" > "$d/rest"
"$p" save gen9ou 42 "$f/1.team" "$f/2.team" "$d/first" > "$d/position"
"$p" resume gen9ou "$d/position" "$d/rest" > "$d/log"
cmp "$f/spectator" "$d/log"
```

The third submission leaves P2 pending at request 2. Both musl builds
restored the 1414-byte macOS checkpoint and independently generated
the same bytes. Its SHA-256 is
`b4cad12786f4b074389afbef73fdd268a3b320d25af453c77da1f38248507f32`.
All three logs matched the original spectator fixture. The six packed
tests on each target covered all 42 boundaries before a choice, wrong
builds, versions, turns and seats, malformed choices, altered teams,
oversized scripts, and attempts to save a finished game.

For the [32 extra packed games](qualification.md#registered-teams-and-submitted-commands)
on macOS, run `save` and `resume` as separate processes once
before every submitted choice. Use an empty prefix for the first.
All 1482 continuations reproduced the previously captured logs.
The rebuilt `oracle packed` commands also reproduced the same
scenario bytes and comparisons with the saved Showdown traces.

## Porygon Play

Measured on 2026-12-23 with rustc 1.100.1 and `ace` as the opponent, on the revision that made it
the default. The Linux programs were built on macOS and executed on the Mac in Alpine 3.23 containers with
`--network none`, x86_64 under emulation.

| Target | Program | Tests |
| --- | ---: | --- |
| `aarch64-apple-darwin` | 7267648 bytes | Passed, with four whole browser battles |
| `aarch64-unknown-linux-musl` | 7177784 bytes | Passed |
| `x86_64-unknown-linux-musl` | 8066512 bytes | Passed under emulation |

Eight pairs of `ace:heuristic` from seed 9500 in each format gave the same choices, move for move, on all three.

The revision that made `strategist` the default, earlier that day, also passed on the Threadripper. On Linux its
service listened on 127.0.0.1 only, sent page files identical to the build and exited with status 143 on SIGTERM.
The build measurements below are from that revision. No browser was run on Linux.

To repeat this, set the linkers as above, build the page with `make play-build`, then run:

```sh
cargo build --release --locked --manifest-path play/Cargo.toml --target-dir play/target --target "$target"
cargo test --release --locked --manifest-path play/Cargo.toml --target-dir play/target --target "$target" --no-run
```

| Measurement | Value |
| --- | ---: |
| Build from a fresh clone, sources already downloaded, network blocked | 10.0 s |
| Repeated `make play-build` | 0.41 s |
| Page script, plain and gzip | 1409674 and 315080 bytes |

One choice in Random Doubles took this long under the default limit of one second, over
15 mirrored pairs against `heuristic` from seed 7301, one game at a time:

| Opponent and host | CPU, mean | Median | p95 | Longest |
| --- | ---: | ---: | ---: | ---: |
| `ace`, M5 Max, macOS, measured apart | 4.4 ms | 4.9 ms | 8.0 ms | 10.3 ms |
| `strategist`, M5 Max, macOS | 107 ms | 133 ms | 209 ms | 229 ms |
| `strategist`, M5 Max, arm64 Linux container | 115 ms | 142 ms | 223 ms | 263 ms |
| `strategist`, Threadripper, x86_64 Linux container | 192 ms | 233 ms | 374 ms | 467 ms |
| `tactician`, M5 Max, macOS | 31 ms | 38 ms | 60 ms | 79 ms |
| `tactician`, M5 Max, arm64 Linux container | 40 ms | 48 ms | 75 ms | 96 ms |
| `tactician`, Threadripper, x86_64 Linux container | 53 ms | 63 ms | 101 ms | 125 ms |

The `ace` row is the slowest of three runs on a quiet Mac, without a time limit, over 50 pairs from seed 9851. In Random
Battle the same runs had a p95 of 2.7 ms. For the other rows the Mac also ran other work, but had idle cores. The 32-thread Threadripper was busy, and that moves its
figures. The `strategist` row is the slowest of three runs at a load of 11 to 20, where its p95 was 341 to
374 ms and `tactician` beside it had 109 to 111 ms. An earlier run at a load of 22 to 27 had a p95 of
568 ms and a longest choice of 710 ms. The planner checks its limit after it has
tried every remaining action pair against one drawn world, so a choice can run over by that work. With a limit of 50 ms the longest overrun on macOS
was 0.8 ms for `tactician`, 3.1 ms for `foresight` and 2.4 ms for `search`. For `tactician` it was
1.3 ms on arm64 Linux and 2.1 ms on x86_64 Linux. For `strategist` it was 1.9 ms on macOS, 10.5 ms on
arm64 Linux in one choice of 376, and 3.5 ms on x86_64 Linux. To repeat a row:

```sh
PLAY_STRENGTH_THREADS=1 PLAY_STRENGTH_PAIRS=15 PLAY_STRENGTH_SEED=7301 \
  PLAY_STRENGTH_MATCHES="strategist@1000:heuristic strategist@50:heuristic" \
  cargo test --release --test strength -- --ignored --nocapture
```

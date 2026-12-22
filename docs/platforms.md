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

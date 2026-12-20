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
The strategic arena, Python bridge and learning runs remain macOS-only.

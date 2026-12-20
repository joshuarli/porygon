# Platform qualification

Measured 2026-12-20 on a macOS arm64 host (Apple clang 21,
rustc 1.100.1, zig 0.17.1). The host cannot execute Linux binaries,
so build success and test compilation are the evidence available
here; runtime execution on Linux targets is still unmeasured.

## Targets

| Target | Build | Tests | Notes |
|---|---|---|---|
| `aarch64-apple-darwin` (host) | ✅ release | ✅ 7 lib tests pass | Primary development target |
| `x86_64-unknown-linux-gnu` | ✅ release | ⚠ compiled, not executed (host cannot run x86-64 Linux ELF) | Via `zig cc` wrapper (`probes/pikapro/scripts/cross-build.sh`) |
| `aarch64-unknown-linux-musl` | ✅ release, statically linked | ⚠ compiled, not executed (host cannot run aarch64 Linux ELF) | Via `zig cc` wrapper; see musl notes below |

## Why `zig cc` wrappers are needed

The host's `clang` cannot link Linux ELF binaries: its `ld` rejects
GNU linker flags (`--as-needed`, `--gc-sections`, ...). The
`cross-build.sh` script generates two wrappers under
`.probe-cache/cargo/` and builds both Linux targets through them.
No vendoring, no registry access: `cargo build --offline` with
the pinned donor only.

## musl notes

`aarch64-unknown-linux-musl` links statically (no dynamic loader,
no libc dependency). The wrapper drops three things rustc normally
passes:

- `-Wl,--fix-cortex-a53-843419`: zig's bundled lld rejects it.
- `-nostartfiles` and rustc's self-contained `crt1.o`/`crti.o`/
  `crtbegin.o`: zig supplies its own crt1.o; keeping both defines
  `_start` twice.

The resulting binary is a plain static ELF. Whether the Cortex-A53
erratum workaround matters for this workload is unknown — the
binary was not run on Linux hardware, so this is a build
qualification, not a runtime one.

## Conformance spot-check (host)

The upstream differential fuzzer was re-run on the host after the
runtime changes: `cargo conformance --format gen9ou --battles 20
--trace` → **20 passed, 0 failed**. This is a regression check that
the donor checkout still conforms; it does not qualify the Linux
builds.

## Still open

- Run the `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-musl`
  binaries on actual Linux hosts: `cargo test` (host execution),
  a `porygon batch` run, and a `cargo conformance` spot-check on
  each. Until then, "qualified on Linux" would be a claim without
  evidence, and the roadmap does not make it.
- Linux x86_64-musl (the roadmap's second target) has not been
  built at all; only aarch64-musl has.

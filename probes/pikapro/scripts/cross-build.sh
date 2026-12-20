#!/usr/bin/env bash
# Cross-build the porygon runtime for Linux targets from a macOS host.
#
# The host's clang cannot link Linux ELF binaries (its `ld` rejects
# GNU linker flags), so both targets link through `zig cc` via
# wrapper scripts. The wrappers live in the checkout-local
# `.probe-cache/` (git-ignored) and are (re)created by this script.
#
# musl notes (aarch64-unknown-linux-musl): rustc's self-contained
# crt1.o/crti.o/crtbegin.o and `-nostartfiles` duplicate zig's own
# crt1.o (`_start`), and `-Wl,--fix-cortex-a53-843419` is rejected
# by zig's bundled lld. The wrapper drops all three; the result is
# a statically linked aarch64 binary.
#
# Usage:
#   probes/pikapro/scripts/cross-build.sh [x86_64|musl|all]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export CARGO_HOME="${CARGO_HOME:-$ROOT/.probe-cache/cargo}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.probe-cache/target}"
mkdir -p "$CARGO_HOME"
command -v zig >/dev/null || { echo "cross-build: zig not on PATH" >&2; exit 1; }

X86_WRAPPER="$CARGO_HOME/zig-x86_64.sh"
MUSL_WRAPPER="$CARGO_HOME/zig-musl.sh"
cat > "$X86_WRAPPER" <<'EOF'
#!/bin/sh
exec zig cc -target x86_64-linux-gnu "$@"
EOF
cat > "$MUSL_WRAPPER" <<'EOF'
#!/bin/sh
out=""
for a in "$@"; do
  case "$a" in
    -Wl,--fix-cortex-a53-843419|-nostartfiles) ;;
    */self-contained/crt1.o|*/self-contained/crti.o|*/self-contained/crtbegin.o|*/self-contained/crtend.o|*/self-contained/crtn.o) ;;
    *) out="$out '$a'" ;;
  esac
done
eval "exec zig cc -target aarch64-linux-musl $out"
EOF
chmod +x "$X86_WRAPPER" "$MUSL_WRAPPER"

build() {
  local target="$1" wrapper="$2"
  echo "cross-build: $target via $wrapper"
  case "$target" in
    x86_64-unknown-linux-gnu) export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$wrapper" ;;
    aarch64-unknown-linux-musl) export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="$wrapper" ;;
    *) echo "cross-build: unhandled target $target" >&2; return 1 ;;
  esac
  cargo build --release --offline -p porygon --target "$target"
  file "$CARGO_TARGET_DIR/$target/release/porygon"
}

case "${1:-all}" in
  x86_64) build x86_64-unknown-linux-gnu "$X86_WRAPPER" ;;
  musl)   build aarch64-unknown-linux-musl "$MUSL_WRAPPER" ;;
  all)    build x86_64-unknown-linux-gnu "$X86_WRAPPER"; build aarch64-unknown-linux-musl "$MUSL_WRAPPER" ;;
  *) echo "cross-build: unknown target $1 (x86_64|musl|all)" >&2; exit 1 ;;
esac

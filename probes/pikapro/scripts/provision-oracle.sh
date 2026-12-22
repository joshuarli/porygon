#!/bin/sh
# Provision the pinned, simulator-only Showdown oracle for the M0 donor probe.
#
# The blocker this resolves: the donor's tools/showdown-oracle pins
# pokemon-showdown to a Git commit (7aa073fb...) and ts-chacha20 1.2.0.
# `npm ci` alone does not work, because the package's `postinstall`
# (`node node_modules/pokemon-showdown/build`) runs `npm ci` again if
# ts-chacha20 is unresolvable -- and a plain install never builds `dist/`,
# so `oracle.mjs` cannot require `pokemon-showdown`. The build also must
# not be run through the package's postinstall: it is not reproducible
# from a frozen lock.
#
# The working sequence, verified 2026-12-20 on macOS arm64 / Node 26:
#   1. `npm ci --ignore-scripts` installs the exact locked closure
#      (184 packages), including ts-chacha20 1.2.0 and esbuild 0.25.12.
#   2. `node node_modules/pokemon-showdown/build` transpiles the pinned
#      TypeScript into dist/ with that locked esbuild. ts-chacha20 is
#      already resolvable, so the build's own `npm ci` fallback never fires.
#   3. Copy the donor's *.mjs helpers next to node_modules: oracle.mjs
#      resolves `pokemon-showdown` relative to its own location.
#
# Nothing here is vendored: the helper files come from the pinned
# pikapro checkout that `cargo fetch` already fetched, and every npm
# package comes from the donor's frozen package-lock.json. The install
# tree is checkout-local and git-ignored. Node >= 22.18 is required
# (Showdown's build rejects older versions).
#
# Usage:
#   probes/pikapro/scripts/provision-oracle.sh [DEST]
#   DEST defaults to .probe-cache/showdown-oracle
#
# After provisioning, run the four-seed comparison:
#   cargo run --locked --offline --features oracle \
#     --manifest-path probes/pikapro/Cargo.toml -- scenario SEED > scenario.json
#   PIKAPRO_ORACLE_REQUESTS=1 node "$DEST/oracle.mjs" scenario.json > showdown.trace
#   cargo run --locked --offline --features oracle \
#     --manifest-path probes/pikapro/Cargo.toml -- compare SEED showdown.trace
# The oracle must exit 0; a non-zero exit (2 = choice error, 3 = team
# rejected, 4 = Showdown threw) invalidates the capture.
set -eu

DEST="${1:-.probe-cache/showdown-oracle}"
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
# Cargo names the checkout directory after the commit's first 7 hex digits.
for DONOR in "${CARGO_HOME:-$ROOT/.probe-cache/cargo}"/git/checkouts/pikapro-engine-*/bd86e07; do
  [ -f "$DONOR/tools/showdown-oracle/package-lock.json" ] && break
done
ORACLE_DIR="$DONOR/tools/showdown-oracle"

if [ -z "$DONOR" ] || [ ! -f "$ORACLE_DIR/package-lock.json" ]; then
  echo "provision-oracle: pinned donor checkout not found; run" >&2
  echo "  cargo fetch --locked --manifest-path probes/pikapro/Cargo.toml" >&2
  echo "first" >&2
  exit 1
fi
if [ "$(git -C "$DONOR" rev-parse HEAD)" != bd86e0728a719207e564e6a3e05baf08c35d5f27 ] ||
   ! git -C "$DONOR" diff --quiet HEAD -- tools/showdown-oracle; then
  echo "provision-oracle: expected clean pinned donor files" >&2
  exit 1
fi

command -v node >/dev/null || { echo "provision-oracle: node not on PATH" >&2; exit 1; }
command -v npm >/dev/null || { echo "provision-oracle: npm not on PATH" >&2; exit 1; }
node -e 'const [maj] = process.versions.node.split(".").map(Number); if (maj < 22) { console.error("provision-oracle: Node >= 22.18 required, have " + process.version); process.exit(1); }'

mkdir -p "$DEST"
DEST="$(cd "$DEST" && pwd)"
cp "$ORACLE_DIR/package.json" "$ORACLE_DIR/package-lock.json" "$DEST/"
cd "$DEST"
# --ignore-scripts: the package postinstall re-runs `npm ci` and builds;
# both steps are done explicitly below, against the frozen lock only.
# --offline is not forced: the first run warms the npm cache; later runs
# succeed from cache alone (verified with --offline).
npm ci --ignore-scripts --no-audit --no-fund
node node_modules/pokemon-showdown/build
cp "$ORACLE_DIR"/*.mjs "$DEST/"

# Fail closed: the pinned commit and a built dist/ must both be present.
grep -q '7aa073fb2e466ad984fa24619312f87e42543a46' package-lock.json \
  || { echo "provision-oracle: lock does not pin Showdown 7aa073fb" >&2; exit 1; }
[ -f node_modules/pokemon-showdown/dist/sim/battle-stream.js ] \
  || { echo "provision-oracle: dist/sim/battle-stream.js missing after build" >&2; exit 1; }
[ -f node_modules/ts-chacha20/package.json ] \
  || { echo "provision-oracle: ts-chacha20 missing from install" >&2; exit 1; }

echo "provision-oracle: ready at $DEST (pokemon-showdown 7aa073fb, ts-chacha20 1.2.0)"

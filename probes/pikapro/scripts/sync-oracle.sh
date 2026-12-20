#!/usr/bin/env bash
# Point the pinned pikapro checkout's tools/showdown-oracle at the
# provisioned install so upstream `cargo conformance` finds it.
# CARGO_MANIFEST_DIR-relative: ../../tools/showdown-oracle from
# crates/pikapro-conformance. The checkout is git-ignored cache; this
# script only replaces that one directory with a symlink to the
# provisioned tree. Run provision-oracle.sh first.
set -euo pipefail
DEST="${1:-.probe-cache/showdown-oracle}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
DEST="$(cd "$ROOT/$DEST" 2>/dev/null && pwd || true)"
[ -n "$DEST" ] && [ -d "$DEST/node_modules/pokemon-showdown/dist" ] || {
  echo "sync-oracle: provision first: probes/pikapro/scripts/provision-oracle.sh" >&2; exit 1; }
DONOR="$(ls -d "$ROOT/.probe-cache/cargo/git/checkouts/pikapro-engine-"*/bd86e07 2>/dev/null | head -1 || true)"
[ -n "$DONOR" ] || { echo "sync-oracle: pinned donor checkout not found; run cargo fetch first" >&2; exit 1; }
rm -rf "$DONOR/tools/showdown-oracle"
ln -s "$DEST" "$DONOR/tools/showdown-oracle"
echo "sync-oracle: $DONOR/tools/showdown-oracle -> $DEST"

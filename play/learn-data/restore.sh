#!/bin/sh
set -eu

[ $# -eq 1 ] || { printf 'usage: %s DIR\n' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"

while IFS='	' read -r kind name hash _; do
  case $kind in
    kind) continue ;;
    tape)
      out=$1/$name.tape
      zstd -q -d -f "$here/tapes/$hash.tape.zst" -o "$out"
      ;;
    net)
      out=$1/$name
      cp "$here/nets/$hash.net" "$out"
      ;;
    *)
      printf 'unknown kind in the manifest: %s\n' "$kind" >&2
      exit 1
      ;;
  esac
  sum=$(sha256sum "$out")
  [ "${sum%% *}" = "$hash" ] || { printf 'wrong content: %s\n' "$out" >&2; exit 1; }
done <"$here/manifest.tsv"

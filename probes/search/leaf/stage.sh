#!/bin/sh
set -eu

usage='Usage: probes/search/leaf/stage.sh NAME
Copy the current probe and patched, pinned donor to a new .work/tmp/NAME.
Run with RUSTFLAGS="--cfg porygon_leaf" and the staged Cargo manifest.
Example: probes/search/leaf/stage.sh leaf-trial'
case ${1:-} in
    --help|-h) printf '%s\n' "$usage"; exit 0 ;;
    ''|.*|-*|*[!a-zA-Z0-9_-]*) printf '%s\n' "$usage" >&2; exit 2 ;;
esac
if test "$#" != 1; then printf '%s\n' "$usage" >&2; exit 2; fi
root=$(git rev-parse --show-toplevel)
cd "$root"
git check-ignore -q .work/tmp/ || { printf '%s\n' 'Expected ignored .work/tmp/' >&2; exit 1; }
export TMPDIR="$root/.work/tmp"
dst="$TMPDIR/$1"
mkdir -p "$TMPDIR"
mkdir "$dst"
probe="$dst/probes/search"
mkdir -p "$probe/evidence/distill" "$probe/evidence/value" "$dst/poke-engine" "$dst/crates"
cargo metadata --format-version 1 --locked --offline --filter-platform "$(rustc --print host-tuple)" \
    --manifest-path probes/search/Cargo.toml > "$dst/deps.json"
manifest=$(jaq -er '.packages[] | select(.name=="poke-engine") | .manifest_path' "$dst/deps.json")
pin=bcf13823abc162a608e187b26bbf683f759f385e
git -C "${manifest%/*}" archive "$pin" Cargo.toml LICENSE src > "$dst/donor.tar"
tar -xf "$dst/donor.tar" -C "$dst/poke-engine"
cmp "$dst/poke-engine/LICENSE" probes/search/LICENSE.poke-engine
patch -s -F 0 -d "$dst/poke-engine" -p1 < probes/search/leaf/engine.patch
if test "$(git hash-object --no-filters "$dst/poke-engine/src/mcts.rs")" != 877dba4e3f0428bcaa8945370f60975dd4e98749; then
    printf '%s\n' 'Patched MCTS source differs from the reviewed blob' >&2
    exit 1
fi
mkdir "$dst/poke-engine/src/mcts"
cp probes/search/leaf/shared.rs "$dst/poke-engine/src/mcts/"
printf '\npub mod shared;\n' >> "$dst/poke-engine/src/mcts.rs"
cp Cargo.toml Cargo.lock "$dst/"
cp -R crates/porygon "$dst/crates/"
cp -R probes/pikapro "$dst/probes/"
cp -R probes/search/Cargo.toml probes/search/Cargo.lock probes/search/src probes/search/leaf \
    probes/search/examples probes/search/tests "$probe/"
cp -R probes/search/evidence/v7-22k probes/search/evidence/v10-paced "$probe/evidence/"
cp probes/search/evidence/distill/soft.txt "$probe/evidence/distill/"
cp probes/search/evidence/value/value.txt "$probe/evidence/value/"
mkdir "$probe/evidence/replies" "$probe/evidence/experience"
cp probes/search/evidence/experience/weights.tsv "$probe/evidence/experience/"
cp probes/search/evidence/replies/model.txt "$probe/evidence/replies/"
mkdir "$probe/evidence/regret"
cp probes/search/evidence/regret/model.txt "$probe/evidence/regret/"
mkdir -p "$probe/evidence/random"
cp probes/search/evidence/random/narrow-windows.tsv "$probe/evidence/random/"
mkdir -p "$probe/evidence/pressure/destinations"
cp probes/search/evidence/pressure/destinations/model.txt "$probe/evidence/pressure/destinations/"
mkdir -p "$probe/evidence/generation/replies"
cp probes/search/evidence/generation/replies/model.txt "$probe/evidence/generation/replies/"
mkdir "$probe/evidence/generation/choices"
cp probes/search/evidence/generation/choices/model.txt "$probe/evidence/generation/choices/"
for name in marginal depth; do
    mkdir -p "$probe/evidence/direct/$name"
    cp "probes/search/evidence/direct/$name/model.txt" "$probe/evidence/direct/$name/"
done
patch -s -F 0 -d "$probe" -p1 < probes/search/leaf/dependency.patch
printf '%s\n' "$probe/Cargo.toml"

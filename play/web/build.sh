#!/bin/sh
# Bundles the page into dist/, unless nothing it is built from has changed.
set -eu

cd -- "$(dirname -- "$0")"
vendor=../../vendor/pkmn-ps
files=$(find index.html src style tsconfig.vendor.json build.sh bundle.mjs package.json pnpm-lock.yaml \
    pnpm-workspace.yaml "$vendor" -type f)
files=$(printf '%s\n' "$files" | LC_ALL=C sort)
inputs=$(printf '%s\n' "$files" | xargs sha256sum)
inputs=$(printf '%s\n' "$inputs" | sha256sum)
built=$(cat .built 2>/dev/null) || built=
if test -f dist/index.html && test "$built" = "$inputs"; then
    exit 0
fi

for tool in node pnpm; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "build.sh: building the page needs $tool" >&2
        exit 1
    }
done
pnpm install --frozen-lockfile --prefer-offline --reporter=silent || {
    echo "build.sh: pnpm could not install the packages in pnpm-lock.yaml" >&2
    exit 1
}
rm -rf dist.new
mkdir dist.new
trap 'rm -rf dist.new' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
node bundle.mjs page dist.new
cp index.html dist.new/
{
    echo "app.js contains code and data from pkmn/ps (https://github.com/pkmn/ps):"
    echo
    cat "$vendor/LICENSE"
} >dist.new/licenses.txt
rm -rf .built dist
mv dist.new dist
echo "$inputs" >.built

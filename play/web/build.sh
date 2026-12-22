#!/bin/sh
# Bundles the page into dist/, unless nothing it is built from has changed.
set -eu

cd -- "$(dirname -- "$0")"
vendor=../../vendor/pkmn-ps
inputs=$(find index.html src style tsconfig.vendor.json build.sh ../tool.sh ../tools.lock "$vendor" -type f |
    LC_ALL=C sort | xargs sha256sum | sha256sum)
if test -f dist/index.html && test "$(cat .built 2>/dev/null)" = "$inputs"; then
    exit 0
fi

rm -rf dist.new
mkdir dist.new
trap 'rm -rf dist.new' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
sh ../tool.sh esbuild src/main.ts --tsconfig=tsconfig.vendor.json --bundle --minify --format=esm \
    --target=es2022 --log-level=warning --outfile=dist.new/app.js
sh ../tool.sh esbuild style/app.css --bundle --minify --log-level=warning --outfile=dist.new/app.css
cp index.html dist.new/
{
    echo "app.js contains code and data from pkmn/ps (https://github.com/pkmn/ps):"
    echo
    cat "$vendor/LICENSE"
} >dist.new/licenses.txt
rm -rf .built dist
mv dist.new dist
echo "$inputs" >.built

#!/bin/sh
# Recreates this directory's upstream files from the pinned revision, or with --check compares them.
set -eu

repository=https://github.com/pkmn/ps
revision=4b3cd9db67dc772b6ec4e8dd3d6d69e5ee47d424
generation=9

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
mode=${1:-write}
case "$mode" in
write | --check) ;;
*)
    echo "usage: update.sh [--check]" >&2
    exit 2
    ;;
esac
command -v jaq >/dev/null || { echo "update.sh: jaq is required" >&2; exit 1; }

root=$(git -C "$here" rev-parse --show-toplevel)
mkdir -p "$root/.work/tmp"
work=$(mktemp -d "$root/.work/tmp/pkmn-ps.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

git init -q "$work/source"
git -C "$work/source" fetch -q --depth 1 "${PKMN_PS_REPOSITORY:-$repository}" "$revision"
git -C "$work/source" -c advice.detachedHead=false checkout -q FETCH_HEAD
test "$(git -C "$work/source" rev-parse HEAD)" = "$revision"

while read -r path; do
    case "$path" in '' | '#'*) continue ;; esac
    mkdir -p "$work/tree/$(dirname "$path")"
    case "$path" in
    dex/data/aliases.json) cp "$work/source/$path" "$work/tree/$path" ;;
    dex/data/*) jaq -c "{\"$generation\": .[\"$generation\"]}" "$work/source/$path" >"$work/tree/$path" ;;
    *) cp "$work/source/$path" "$work/tree/$path" ;;
    esac
done <"$here/files.txt"

for patch in "$here"/patches/*.patch; do
    test -e "$patch" || continue
    GIT_CEILING_DIRECTORIES="$work" git -C "$work/tree" apply "$patch"
done

if test "$mode" = --check; then
    while read -r path; do
        case "$path" in '' | '#'*) continue ;; esac
        cmp "$work/tree/$path" "$here/$path"
    done <"$here/files.txt"
    echo "vendor/pkmn-ps matches $revision"
else
    cp -R "$work/tree/." "$here/"
fi

#!/bin/sh
# Runs a tool pinned in tools.lock, downloading it once into the user cache.
set -eu

usage='usage: tool.sh NAME [ARGUMENT...]'
name=${1:?$usage}
shift
fail() {
    echo "tool.sh: $1" >&2
    exit 1
}

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case "$(uname -m)-$(uname -s)" in
arm64-Darwin) host=aarch64-darwin ;;
aarch64-Linux | arm64-Linux) host=aarch64-linux ;;
x86_64-Linux) host=x86_64-linux ;;
*) fail "no pinned tools for $(uname -s) $(uname -m)" ;;
esac
pin=$(awk -v name="$name" -v host="$host" '$1 == name && $2 == host' "$here/tools.lock")
test -n "$pin" || fail "$name is not pinned for $host"
read -r _ _ digest size member url <<END
$pin
END

cache=${XDG_CACHE_HOME:-${HOME:?HOME is required}/.cache}/porygon/tools
tool=$cache/$digest
if ! test -x "$tool/$member"; then
    mkdir -p "$cache"
    stage=$(mktemp -d "$cache/.stage.XXXXXX")
    trap 'rm -rf "$stage"' EXIT
    trap 'exit 129' HUP
    trap 'exit 130' INT
    trap 'exit 143' TERM
    echo "Downloading $name..." >&2
    curl -fsSL --proto '=https' --max-time 300 --max-filesize "$size" -o "$stage/archive" "$url" ||
        fail "cannot download $url"
    printf '%s  %s\n' "$digest" "$stage/archive" | sha256sum -c - >/dev/null 2>&1 ||
        fail "$url does not match its pinned digest"
    mkdir "$stage/tree"
    tar -xzf "$stage/archive" -C "$stage/tree"
    test -x "$stage/tree/$member" || fail "$url does not contain $member"
    mv "$stage/tree" "$tool" 2>/dev/null || test -x "$tool/$member" || fail "cannot install $tool"
    rm -rf "$stage"
    trap - EXIT HUP INT TERM
fi
exec "$tool/$member" "$@"

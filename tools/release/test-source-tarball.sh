#!/usr/bin/env bash
# The source archive holds the drivers, every file of them, and a checkout without them is refused.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
"$repo/tools/release/source-tarball.sh" "$T/src.tar.gz" >/dev/null
tar -tzf "$T/src.tar.gz" | grep -v '/$' | sed 's#^src/##' | sort >"$T/have"
git -C "$repo/tools/m27/kext" ls-files | sed 's#^#tools/m27/kext/#' | sort >"$T/want"
missing=$(comm -13 "$T/have" "$T/want")
[ -z "$missing" ] || { echo "not in the source archive:" >&2; echo "$missing" >&2; exit 1; }
[ "$(wc -l <"$T/want")" -gt 100 ] || { echo "hardly any drivers in this checkout" >&2; exit 1; }
git clone -q "$repo" "$T/bare"
if "$T/bare/tools/release/source-tarball.sh" "$T/no.tar.gz" >/dev/null 2>"$T/said"; then echo "an archive was made without the drivers" >&2; exit 1; fi
grep -q 'git submodule update --init' "$T/said" || { cat "$T/said" >&2; exit 1; }
echo "source archive: ok ($(wc -l <"$T/want" | tr -d ' ') driver files)"

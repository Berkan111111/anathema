#!/usr/bin/env bash
# The whole source of this checkout in one archive, the drivers' submodule included. The archives GitHub makes from a
# tag leave submodules out.
#
#   tools/release/source-tarball.sh OUT.tar.gz
set -euo pipefail
out=${1:?usage: source-tarball.sh OUT.tar.gz}
case $out in /*) ;; *) out=$PWD/$out ;; esac
repo=$(cd "$(dirname "$0")/../.." && pwd)
[ -f "$repo/tools/m27/kext/README.md" ] || { echo "The drivers are missing (tools/m27/kext is empty). Run: git submodule update --init" >&2; exit 1; }
pin=$(git -C "$repo" rev-parse HEAD:tools/m27/kext)
[ "$(git -C "$repo/tools/m27/kext" rev-parse HEAD)" = "$pin" ] || { echo "source-tarball: tools/m27/kext is not at the commit this checkout pins. Run: git submodule update" >&2; exit 1; }
top=$(basename "$out" .tar.gz)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
git -C "$repo" archive --prefix="$top/" HEAD | tar -x -C "$T"
git -C "$repo/tools/m27/kext" archive --prefix="$top/tools/m27/kext/" HEAD | tar -x -C "$T"
mkdir -p "$(dirname "$out")"
tar -czf "$out" -C "$T" "$top"
echo "$out: $(tar -tzf "$out" | wc -l | tr -d ' ') files, drivers at $pin"

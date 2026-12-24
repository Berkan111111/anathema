#!/bin/bash
# tests changes.sh on a throwaway repository
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cd "$T"
git init -q
git() { command git -c user.name=t -c user.email=t@invalid -c commit.gpgsign=false "$@"; }
git commit -q --allow-empty -m base
rc=0
# check "parts that must run" file...
check() {
	local want=$1 f got; shift
	git reset -q --hard "$(git rev-list --max-parents=0 HEAD)"
	for f in "$@"; do mkdir -p "$(dirname "$f")"; echo x >"$f"; git add "$f"; done
	git commit -q --allow-empty -m change
	got=$(GITHUB_OUTPUT= bash "$H/changes.sh" HEAD~1 | sed -n 's/=true$//p' | tr '\n' ' ')
	[ "${got% }" = "$want" ] || { echo "FAIL $*: got '${got% }', wanted '$want'" >&2; rc=1; }
}
check "" docs/a.md README.md
check "" tools/m27/gui/src/main.rs
check "host" tools/release/x.sh
check "host" THIRD_PARTY_CRATES.txt
check "host" some/new/file
check "host" crates/anathema-kc/src/lib.rs
check "host swift flash" crates/anathema-mediapack/src/lib.rs
check "host flash" crates/anathema-update/src/lib.rs
check "flash" installers/windows/build.ps1
check "flash" tools/m27/gui/stub/Cargo.toml
check "host swift flash" crates/anathema-flash/src/lib.rs
check "host flash" tools/flash/tui-e2e.py
check "swift flash" installers/macos/Package.swift
check "swift" apps/companion/Package.swift
check "host kexts" tools/m27/kext/AnathemaEM/AnathemaEM.cpp
check "host swift flash kexts" .github/workflows/mac.yml
check "host swift flash kexts" tools/ci/build-kexts.sh
# the drivers as a submodule: what changed inside the new pin decides
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=protocol.file.allow GIT_CONFIG_VALUE_0=always
git reset -q --hard "$(git rev-list --max-parents=0 HEAD)"; git clean -qfdx
git init -q "$T.kext" && (cd "$T.kext" && git commit -q --allow-empty -m base)
git submodule -q add "$T.kext" tools/m27/kext 2>/dev/null; git commit -q -m mounted
(cd "$T.kext" && mkdir -p AnathemaEM && echo x >AnathemaEM/a.cpp && git add . && git commit -q -m change)
git -C tools/m27/kext pull -q; git commit -qam pin
got=$(GITHUB_OUTPUT= bash "$H/changes.sh" HEAD~1 | sed -n 's/=true$//p' | tr '\n' ' ')
[ "${got% }" = "host kexts" ] || { echo "FAIL a new pin of the drivers: got '${got% }'" >&2; rc=1; }
rm -rf "$T.kext"
got=$(GITHUB_OUTPUT= bash "$H/changes.sh" | grep -c '=true$')
[ "$got" = 4 ] || { echo "FAIL without a base everything runs" >&2; rc=1; }
[ $rc = 0 ] && echo "changes: ok"
exit $rc

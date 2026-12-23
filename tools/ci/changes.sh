#!/bin/bash
# Which parts of the Mac workflow have to run: writes host=, swift=, flash= and kexts= (true or false).
#
#   changes.sh [BASE]      BASE: the commit to compare HEAD with. Without one, everything runs.
#
# Each part lists what it can do without, so a file nobody thought of makes it run.
set -euo pipefail

files=
all=true
if [ -n "${1:-}" ] && git cat-file -e "$1^{commit}" 2>/dev/null; then
	files=$(git diff --name-only --no-renames "$1" HEAD)
	all=false
fi

# a changed CI file runs everything: it may change how a part is tested
if grep -qE '^(\.github/workflows/mac\.yml|tools/ci/)' <<<"$files"; then all=true; fi

# part NAME REGEX: true if a changed file matches
only() { if $all || grep -qE "$2" <<<"$files"; then echo "$1=true"; else echo "$1=false"; fi; }
# part NAME REGEX: true if a changed file does not match
unless() { if $all || { [ -n "$files" ] && grep -qvE "$2" <<<"$files"; }; then echo "$1=true"; else echo "$1=false"; fi; }

{
	# the cargo tests read files all over tools/ and THIRD_PARTY*, so only what they can't read is left out
	unless host '^(docs/|apps/|installers/|\.github/|tools/m27/(gui|online)/|LICENSE$)|^(([^/]+/)*)(README|HANDOFF|PROGRESS|FAQ|ARCHITECTURE|CONTRIBUTING|SECURITY|CODE_OF_CONDUCT|AGENTS)\.md$'
	only swift '^(installers/macos/|apps/companion/|crates/anathema-flash/|Cargo\.(toml|lock)$|rust-toolchain|LICENSE$|THIRD_PARTY\.md$)'
	only flash '^(crates/anathema-flash/|tools/flash/|Cargo\.(toml|lock)$|rust-toolchain)'
	only kexts '^tools/m27/kext/'
} | tee -a "${GITHUB_OUTPUT:-/dev/null}"

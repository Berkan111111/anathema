#!/usr/bin/env bash
# Moves tools/m27/kext, with its history and authors, into the drivers' repository and mounts it back as a submodule.
# Can be run again on any later main: the history is split the same way every time, so a second run only adds to it.
#
#   tools/release/move-drivers.sh DRIVERS_CLONE            from a clean main checkout that still has the folder
#
#   tools/release/move-drivers.sh DRIVERS_CLONE --pin COMMIT
#                                                          the drivers have it already (their pull request): only the
#                                                          change here, pinned to COMMIT, which must hold the folder as is
#
# Makes the branch agent/move-drivers in DRIVERS_CLONE (from its origin/main) and one commit on top of this checkout.
# Pushes nothing. The drivers' pull request has to be merged with a merge commit, never squashed. After that:
#   git -C tools/m27/kext fetch && git -C tools/m27/kext checkout <the merge commit>
#   git commit -am "drivers: pin the merged commit"
set -euo pipefail
die() { echo "move-drivers: $*" >&2; exit 1; }
drivers=$(cd "${1:?usage: move-drivers.sh DRIVERS_CLONE}" && pwd)
main=$(git rev-parse --show-toplevel)
here=$main/tools/release/move-drivers
url=https://github.com/summythq/anathema-drivers.git
gpl=${GPL2:-/usr/share/common-licenses/GPL-2}
cd "$main"
[ -f "$gpl" ] || die "the text of the GPL, version 2, for thirdparty-net: set GPL2=FILE"
[ -z "$(git status --porcelain)" ] || die "this checkout has changes"
[ -z "$(git -C "$drivers" status --porcelain)" ] || die "$drivers has changes"
[ "$(git cat-file -t HEAD:tools/m27/kext)" = tree ] || die "tools/m27/kext has been moved already"
# the last commit that changed the folder: the same on every branch that holds these files
base=$(git log -1 --format=%h HEAD -- tools/m27/kext)

echo "splitting the history of tools/m27/kext (a minute or two)"
split=$(git subtree split --prefix=tools/m27/kext HEAD 2>/dev/null)
git branch -q -f move-drivers-split "$split"
[ "$(git rev-parse "$split^{tree}")" = "$(git rev-parse HEAD:tools/m27/kext)" ] || die "the split does not hold the folder as it is"

if [ "${2:-}" = --pin ]; then
    pin=$(git -C "$drivers" rev-parse "${3:?--pin needs a commit}^{commit}")
    git -C "$drivers" fetch -q "$main" move-drivers-split
else
    git -C "$drivers" fetch -q origin
    git -C "$drivers" fetch -q "$main" move-drivers-split
    git -C "$drivers" checkout -q -B agent/move-drivers origin/main
    if ! git -C "$drivers" merge -q --no-commit --no-ff --allow-unrelated-histories FETCH_HEAD >/dev/null 2>&1; then
        # the first time both have a README.md and a .gitignore: driver-side.py settles those, anything else stops here
        other=$(git -C "$drivers" diff --name-only --diff-filter=U | grep -vxE 'README\.md|\.gitignore' || true)
        [ -z "$other" ] || die "conflicts in $drivers: $other"
    fi
    python3 -I "$here/driver-side.py" "$drivers" "$here" "$gpl"
    [ -z "$(git -C "$drivers" diff --name-only --diff-filter=U)" ] || die "conflicts left in $drivers"
    git -C "$drivers" commit -q -m "take in anathema's own drivers from the main repository (tools/m27/kext at $base), with their history"
    pin=$(git -C "$drivers" rev-parse HEAD)
fi
# nothing of the folder may change on the way
[ -z "$(git -C "$drivers" diff --name-only --diff-filter=MDT "$split" "$pin" -- $(git ls-tree --name-only "$split" | grep -vxE 'README\.md|\.gitignore'))" ] || die "a moved file differs"

python3 -I "$here/main-side.py"
git rm -r -q tools/m27/kext
# untracked build output would keep the folder, and a submodule wants it empty or gone
rm -rf tools/m27/kext
printf '[submodule "tools/m27/kext"]\n\tpath = tools/m27/kext\n\turl = %s\n' "$url" > .gitmodules
git add -A .gitmodules .github AGENTS.md CONTRIBUTING.md THIRD_PARTY.md crates docs tools
git update-index --add --cacheinfo "160000,$pin,tools/m27/kext"
git commit -q -m "drivers: tools/m27/kext is now the anathema-drivers submodule"
git branch -q -D move-drivers-split
mkdir -p tools/m27/kext # empty, as a clone without the submodule has it
echo "drivers: $drivers, pinned at $pin"
echo "main:    $(git rev-parse HEAD)"

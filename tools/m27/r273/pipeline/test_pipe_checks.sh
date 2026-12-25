#!/bin/bash
# The checks that search a program's output for something that must stop the build: each gets a bad input 300 times and
# must refuse 300 times, and a good one must pass. `list | grep -q X` under pipefail failed this now and then: grep ends
# at the first match, the writer gets SIGPIPE, and the check reads "not found". No disk is touched: the lines are cut
# out of the scripts and run here with stand-ins for findmnt and mount.
#
#   test_pipe_checks.sh [ROUNDS]
set -euo pipefail
N=${1:-300}
P=$(cd "$(dirname "$0")" && pwd); R=$(cd "$P/../../../.." && pwd)
T=$(mktemp -d); trap 'rm -r "$T"' EXIT
rc=0
# lines FILE FROM TO: the lines of FILE from the first that matches FROM to the next that matches TO
lines() {
	local got
	got=$(awk -v a="$2" -v b="$3" '!on && $0 ~ a {on=1} on && !done {print; if ($0 ~ b) done=1}' "$R/$1")
	[ -n "$got" ] || { echo "FAIL $1: no line matches $2" >&2; exit 1; }
	printf '%s\n' "$got"
}
# check NAME BODY: BODY runs with KIND=bad (must exit 1 every time) and KIND=good (must exit 0)
check() {
	local i no=0 r
	printf 'set -euo pipefail\nT=%q\nsay() { tr x x < "$1"; }\ndie() { echo "REFUSED $*"; exit 1; }\n%s\n' "$T" "$2" > "$T/check.sh"
	for ((i = 0; i < N; i++)); do
		r=0; KIND=bad bash "$T/check.sh" > "$T/said" 2>/dev/null || r=$?
		[ $r != 1 ] || no=$((no + 1))
	done
	r=0; KIND=good bash "$T/check.sh" > "$T/said" 2>&1 || r=$?
	if [ $no = "$N" ] && [ $r = 0 ]; then echo "ok $1: $no of $N refused, the good one passes"; return; fi
	echo "FAIL $1: $no of $N refused, the good one gave $r: $(tail -n 1 "$T/said")"; rc=1
}
# `say` writes in small pieces, like findmnt and mount: cat splices a file into the pipe in one go and never sees SIGPIPE.
# Long lists with the bad entry first, so that the writer still has much to say when grep has seen enough
other() { awk -v f="$1" 'BEGIN {for (i = 0; i < 20000; i++) printf f "\n", i}'; }
{ echo "kexts selected: 96 (with code: 77)"; echo "UNRESOLVED symbols (20001):"; } > "$T/head"
other "   __ZN5Apple%dEv ['com.apple.iokit.IOUSBHostFamily']" > "$T/rest"
cat "$T/head" "$T/rest" > "$T/good.log"
{ cat "$T/head"; echo "   __ZN24AppleMobileFileIntegrity22AMFIEntitlementGetBoolEP5ucredPKcPb ['com.apple.driver.AppleKeyStore']"; cat "$T/rest"; } > "$T/aks.log"
{ cat "$T/head"; echo "   _ours ['com.apple.driver.X', 'net.summyt.anathema.amfi']"; cat "$T/rest"; } > "$T/ours.log"
{ cat "$T/good.log"; echo "   _ours ['net.summyt.anathema.amfi']"; } > "$T/last.log"
{ echo "# a comment"; echo "anfb=1"; other "arg%d=1"; } > "$T/active.txt"
{ echo "# a comment"; echo; other "# arg%d=1"; } > "$T/comments.txt"
{ echo "/dev/sdz1"; other "/dev/mapper/v%d"; } > "$T/mounted.txt"
other "/dev/mapper/v%d" > "$T/elsewhere.txt"
{ echo "/dev/disk9s1 on /T/mnt (apfs, local)"; other "/dev/disk8s%d on /Volumes/x (apfs, local)"; } > "$T/mount.txt"
other "/dev/disk8s%d on /Volumes/x (apfs, local)" > "$T/mount-other.txt"

NEED=$(lines tools/m27/r273/pipeline/config.sh '^need_resolved[(][)]' '^}')
kclog() { printf 'S=$T/s; mkdir -p "$S"\nif [ $KIND = bad ]; then cp "$T/%s" "$S/kcbuild.log"; else cp "$T/good.log" "$S/kcbuild.log"; fi\n' "$1"; }
for s in 70-stick.sh 70-stick-portable.sh; do
	check "$s, AppleKeyStore's question" "$NEED
$(kclog aks.log)
$(lines tools/m27/r273/pipeline/$s 'AMFIEntitlementGetBoolEP5ucredPKcPb' .)"
done
OURS=$(lines tools/m27/r273/pipeline/70-stick-portable.sh '^[^#]*net.*summyt.*unresolved symbols in our kexts' .)
check "70-stick-portable.sh, our kexts" "$NEED
$(kclog ours.log)
$OURS"
check "70-stick-portable.sh, our kexts, last of a long list" "$NEED
$(kclog last.log)
$OURS"
check "a kcbuild log that isn't there" "$NEED
S=\$T/none; [ \$KIND = bad ] || { S=\$T/s; cp \"\$T/good.log\" \"\$S/kcbuild.log\"; }
$OURS"
check "pack-from-bundle.sh, the stick's cmdline.txt" "dist=\$T/dist; mkdir -p \"\$dist\"
if [ \$KIND = bad ]; then cp \"\$T/active.txt\" \"\$dist/stick-cmdline.txt\"; else cp \"\$T/comments.txt\" \"\$dist/stick-cmdline.txt\"; fi
$(lines tools/m27/gui/image/pack-from-bundle.sh 'grep -v .*stick-cmdline.txt' 'has an active line')"
check "write_stick.sh, mounted" "DEV=/dev/sdz NAME=sdz
findmnt() { if [ \$KIND = bad ]; then say \"\$T/mounted.txt\"; else say \"\$T/elsewhere.txt\"; fi; }
$(lines tools/m27/r273/usb/write_stick.sh '^[^#]*findmnt -rno SOURCE' 'is mounted .findmnt')"
check "write_stick.sh, swap" "DEV=/dev/sdz NAME=sdz
awk() { if [ \$KIND = bad ]; then say \"\$T/mounted.txt\"; else say \"\$T/elsewhere.txt\"; fi; }
$(lines tools/m27/r273/usb/write_stick.sh '^[^#]*proc/swaps' 'die .swap on')"
check "mk_helper_mac.sh, still mounted" "MNT=/T/mnt
mount() { if [ \$KIND = bad ]; then say \"\$T/mount.txt\"; else say \"\$T/mount-other.txt\"; fi; }
$(lines tools/m27/r273/pipeline/mk_helper_mac.sh '^is_mounted[(][)]' '^}')
if is_mounted; then exit 1; fi"
[ $rc = 0 ] && echo "pipe checks ok"
exit $rc

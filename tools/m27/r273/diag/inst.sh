#!/bin/sh
#INST-M27
# throwaway: adds the icon services probe to an overlay of the target. MiB 1 = tar of the probe files.
exec > /dev/console 2>&1
say() { echo "inst: $*"; }
say "start $(date)"
INST="$1"
R=$(echo "$INST" | /usr/bin/sed "s#/dev/disk#/dev/rdisk#")
MP=/Volumes/M27
i=0
while [ ! -d "$MP/." ] && [ $i -lt 30 ]; do /usr/sbin/diskutil mount M27 2>&1; /bin/sleep 4; i=$((i + 1)); done
[ -d "$MP" ] || { say "FAIL M27 not mounted"; say "DONE FAIL"; exit 1; }
/usr/sbin/diskutil enableOwnership "$MP" 2>&1
/bin/dd if="$R" bs=1m skip=1 count=@LEN@ 2>/dev/null | /usr/bin/tar -xpf - -C "$MP" 2>&1 | /usr/bin/tail -5
/usr/sbin/chown root:wheel "$MP/Library/LaunchDaemons/com.anathema.icdiag.plist" "$MP/usr/local/bin/icdiag.sh"
/bin/chmod 644 "$MP/Library/LaunchDaemons/com.anathema.icdiag.plist"; /bin/chmod 755 "$MP/usr/local/bin/icdiag.sh"
# stderr of the icon jobs into files (this overlay only)
for f in "$MP/System/Library/LaunchAgents/com.apple.iconservices.iconservicesagent.plist" "$MP/System/Library/LaunchDaemons/com.apple.iconservices.iconservicesd.plist" "$MP/System/Library/LaunchDaemons/com.apple.iconservices.iconservicesagent.plist"; do
	b=$(/usr/bin/basename "$f" .plist)
	/usr/bin/plutil -replace StandardErrorPath -string "/tmp/icdiag.$b.err" "$f" && say "stderr -> /tmp/icdiag.$b.err for $b"
	# m27aot trace of every import call these binaries make (to that stderr file, not the console), this overlay only
	/usr/bin/plutil -replace EnvironmentVariables -json '{"M27AOT_TRACE":"0 10000000","M27AOT_TRACE_STDERR":"1"}' "$f" && say "trace env set for $b"
done
/bin/sync
say "listing"; /bin/ls -la "$MP/usr/local/bin" "$MP/Library/LaunchDaemons" | /usr/bin/grep -i -E "icdiag|total"
say "DONE $(date)"
exit 0

#!/bin/sh
# throwaway icon services probe (never shipped): runs as a root LaunchDaemon on an overlay of the full4 target
exec > /dev/console 2>&1
P() { /usr/bin/sed 's/^/icdiag: /'; }
# T secs cmd...: run with a watchdog so a hung tool cannot stall the probe
T() {
	s=$1; shift
	o=$(/usr/bin/mktemp /tmp/icd.out.XXXXXX)   # unique: the render test's T runs in a subshell with the same $$ as the sample T calls
	"$@" > $o 2>&1 &
	pid=$!
	( /bin/sleep $s; /bin/kill -9 $pid 2>/dev/null ) &
	w=$!
	wait $pid 2>/dev/null
	rc=$?
	/bin/kill $w 2>/dev/null
	P < $o
	[ $rc -ge 128 ] && echo "icdiag: (rc $rc, killed after ${s}s?)"
	[ -n "$SHOWRC" ] && echo "icdiag: (rc $rc)"
	/bin/rm -f $o
}
TR() { SHOWRC=1; T "$@"; SHOWRC=; }   # T that always prints the exit status
echo "icdiag: start $(/bin/date)"
n=0
until /usr/bin/pgrep -x Dock >/dev/null; do /bin/sleep 10; n=$((n + 1)); [ $n -gt 180 ] && break; done
echo "icdiag: Dock is up $(/bin/date), settling 150 s"
/bin/sleep 150
echo "icdiag: ==== probe $(/bin/date)"
echo "icdiag: -- processes"
T 20 /bin/sh -c '/bin/ps -axo pid,ppid,user,etime,time,stat,args | /usr/bin/grep -i -E "icon|Dock|Finder|WindowServer|launchservicesd|lsd" | /usr/bin/grep -v grep'
echo "icdiag: -- launchd state"
T 30 /bin/launchctl print system/com.apple.iconservices.iconservicesd
T 30 /bin/launchctl print system/com.apple.iconservices.iconservicesagent
T 30 /bin/launchctl asuser 501 /bin/launchctl print gui/501/com.apple.iconservices.iconservicesagent
echo "icdiag: -- caches"
T 20 /bin/ls -laR /Library/Caches/com.apple.iconservices.store
T 20 /bin/sh -c '/bin/ls -laR /private/var/folders/*/*/C/com.apple.iconservices /private/var/folders/*/*/C/com.apple.iconservicesagent 2>&1'
echo "icdiag: -- m27aot logs"
T 20 /bin/sh -c '/usr/bin/tail -80 /tmp/m27aot.log; ls -la /tmp/m27aot.log /tmp/icdiag.* 2>&1'
echo "icdiag: -- stderr/trace files of the icon jobs (before the render test)"
T 30 /bin/sh -c 'for f in /tmp/icdiag.*.err; do echo "== $f lines $(/usr/bin/wc -l < "$f") bytes $(/usr/bin/stat -f %z "$f")"; /usr/bin/head -20 "$f" | /usr/bin/cut -c1-300; done'
echo "icdiag: -- metal devices (JXA)"
cat > /tmp/icd.metal.js <<'EOF'
ObjC.import('Foundation');
ObjC.import('Metal');
try {
  var all = $.MTLCopyAllDevices();
  console.log('MTLCopyAllDevices count=' + all.count);
  for (var i = 0; i < all.count; i++) console.log(' device ' + ObjC.unwrap(all.objectAtIndex(i).name));
} catch (e) { console.log('MTLCopyAllDevices threw ' + e); }
try {
  var d = $.MTLCreateSystemDefaultDevice();
  console.log('MTLCreateSystemDefaultDevice = ' + (d && !d.isNil() ? ObjC.unwrap(d.name) : 'nil'));
} catch (e) { console.log('MTLCreateSystemDefaultDevice threw ' + e); }
EOF
T 60 /usr/bin/osascript -l JavaScript /tmp/icd.metal.js
echo "icdiag: -- icon render test as the user (JXA), with samples taken while it runs"
cat > /tmp/icd.render.js <<'EOF'
ObjC.import('AppKit');
ObjC.import('Foundation');
function now() { return Date.now(); }
var ws = $.NSWorkspace.sharedWorkspace;
var paths = ['/System/Applications/Calculator.app', '/System/Applications/Notes.app', '/Users'];
for (var k = 0; k < paths.length; k++) {
  var p = paths[k], t = now();
  try {
    var im = ws.iconForFile(p);
    var t1 = now() - t;
    var cg = im.CGImageForProposedRect($(), $(), $());
    var t2 = now() - t;
    if (cg.isNil && cg.isNil()) { console.log(p + ' iconForFile ' + t1 + ' ms, CGImage nil after ' + t2 + ' ms'); continue; }
    var rep = $.NSBitmapImageRep.alloc.initWithCGImage(cg);
    var png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
    var w = $.CGImageGetWidth(cg), h = $.CGImageGetHeight(cg);
    var c = rep.colorAtXY(Math.floor(w / 2), Math.floor(h / 2));
    console.log(p + ' iconForFile ' + t1 + ' ms, CGImage ' + w + 'x' + h + ' after ' + t2 + ' ms, png ' + png.length + ' B, centre alpha ' + c.alphaComponent.toFixed(2) + ' rgb ' + c.redComponent.toFixed(2) + ',' + c.greenComponent.toFixed(2) + ',' + c.blueComponent.toFixed(2));
  } catch (e) { console.log(p + ' threw ' + e); }
}
EOF
/bin/chmod 644 /tmp/icd.render.js
( T 330 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/osascript -l JavaScript /tmp/icd.render.js ) &
R=$!
/bin/sleep 8
for name in iconservicesagent iconservicesd Dock; do
	for pid in $(/usr/bin/pgrep -x $name); do
		echo "icdiag: -- sample $name $pid"
		T 90 /bin/sh -c "/usr/bin/sample $pid 2 -mayDie | /usr/bin/head -160"
	done
done
wait $R
echo "icdiag: -- processes again"
T 20 /bin/sh -c '/bin/ps -axo pid,ppid,user,etime,time,stat,args | /usr/bin/grep -i -E "icon|osascript" | /usr/bin/grep -v grep'
echo "icdiag: -- m27aot log after"
T 20 /bin/sh -c '/usr/bin/tail -40 /tmp/m27aot.log'
echo "icdiag: -- stderr/trace files after the render test"
cat > /tmp/icd.sum.sh <<'EOF'
for f in /tmp/icdiag.*.err; do
  echo "== $f lines $(/usr/bin/wc -l < "$f") bytes $(/usr/bin/stat -f %z "$f")"
  echo "-- non-trace lines (first 40)"; /usr/bin/grep -a -v -E '^m27aot-(trace|ret)' "$f" | /usr/bin/head -40 | /usr/bin/cut -c1-300
  echo "-- import names, top 25"; /usr/bin/grep -a '^m27aot-trace' "$f" | /usr/bin/awk '{print $4}' | /usr/bin/sort | /usr/bin/uniq -c | /usr/bin/sort -rn | /usr/bin/head -25
  echo "-- selectors (s1) of interest"; /usr/bin/grep -a -o 's1 "[^"]*"' "$f" | /usr/bin/sort | /usr/bin/uniq -c | /usr/bin/sort -rn | /usr/bin/grep -a -i -E 'gener|image|render|metal|device|store|cache|error|fail|descriptor|reply|texture|gpu|isicon|xpc|connection' | /usr/bin/head -70
  echo "-- tail 50"; /usr/bin/tail -50 "$f" | /usr/bin/cut -c1-300
done
EOF
T 120 /bin/sh /tmp/icd.sum.sh
echo "icdiag: ==== icon probe done $(/bin/date)"

# ---- part 2: System Settings launch (added by the run; same throwaway overlay) ----
echo "icdiag: ==== settings probe $(/bin/date)"
SS="/System/Applications/System Settings.app"
SSB="$SS/Contents/MacOS/System Settings"
cat > /tmp/icd.ss.bundle.sh <<'EOF'
A="/System/Applications/System Settings.app"
/bin/ls -la "$A" "$A/Contents" "$A/Contents/MacOS" 2>&1
/usr/bin/plutil -p "$A/Contents/Info.plist" 2>&1 | /usr/bin/grep -E "CFBundleExecutable|CFBundleIdentifier|LSMinimumSystemVersion|CFBundleShortVersionString"
echo "magic:"; /usr/bin/head -c 8 "$A/Contents/MacOS/System Settings" | /usr/bin/xxd 2>&1
/usr/bin/file "$A/Contents/MacOS/System Settings" 2>&1
echo "plugins/prefpanes dirs:"; /bin/ls "$A/Contents" "$A/Contents/PlugIns" "$A/Contents/Frameworks" 2>&1 | /usr/bin/head -40
echo "other settings related:"; /bin/ls -d /System/Library/ExtensionKit/Extensions/*Settings* /System/Library/ExtensionKit/Extensions/*Preferences* /System/Library/PreferencePanes 2>&1 | /usr/bin/head -20
EOF
echo "icdiag: -- bundle on disk"
T 40 /bin/sh /tmp/icd.ss.bundle.sh
echo "icdiag: -- dyld bind smoke test (M27AOT_LOADONLY=1: dyld binds every import, runs initializers, exits before main), as root"
TR 60 /usr/bin/env M27AOT_LOADONLY=1 "$SSB"
echo "icdiag: -- launchservices knows it?"
T 40 /bin/sh -c '/bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/lsappinfo find bundleid=com.apple.systempreferences 2>&1; /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/lsappinfo find name="System Settings" 2>&1'
M0=$(/usr/bin/wc -l < /tmp/m27aot.log 2>/dev/null || echo 0)
M0=$((M0 + 0))
echo "icdiag: -- open -a \"System Settings\" as uid 501 (m27aot.log line mark $M0)"
TR 120 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/open -a "System Settings"
for s in 5 10 20 30; do
	/bin/sleep $s
	echo "icdiag: -- +${s}s after open -a: processes"
	T 20 /bin/sh -c '/bin/ps -axo pid,ppid,user,etime,time,stat,args | /usr/bin/grep -i -E "System Settings|systemsettings|SystemSettings|Preferences" | /usr/bin/grep -v grep'
done
if ! /usr/bin/pgrep -x "System Settings" >/dev/null; then
	echo "icdiag: -- not running after open -a, trying open by path"
	TR 120 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/open "$SS"
	/bin/sleep 20
	echo "icdiag: -- trying open by bundle id"
	TR 120 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/open -b com.apple.systempreferences
	/bin/sleep 20
	T 20 /bin/sh -c '/bin/ps -axo pid,ppid,user,etime,time,stat,args | /usr/bin/grep -i -E "System Settings|systemsettings|SystemSettings" | /usr/bin/grep -v grep'
fi
for pid in $(/usr/bin/pgrep -x "System Settings"); do
	echo "icdiag: -- sample System Settings $pid"
	T 90 /bin/sh -c "/usr/bin/sample $pid 2 -mayDie | /usr/bin/head -140"
done
echo "icdiag: -- launchservices state"
T 40 /bin/sh -c '/bin/launchctl asuser 501 /usr/bin/sudo -u anathema /usr/bin/lsappinfo list 2>&1 | /usr/bin/grep -i -B2 -A14 "settings" | /usr/bin/head -60'
echo "icdiag: -- crash reports"
T 20 /bin/sh -c '/bin/ls -lat /Library/Logs/DiagnosticReports /Users/anathema/Library/Logs/DiagnosticReports 2>&1 | /usr/bin/head -30'
T 30 /bin/sh -c 'for f in $(/bin/ls -t /Library/Logs/DiagnosticReports/*Settings* /Users/anathema/Library/Logs/DiagnosticReports/*Settings* 2>/dev/null | /usr/bin/head -2); do echo "== $f"; /usr/bin/head -60 "$f" | /usr/bin/cut -c1-300; done'
echo "icdiag: -- m27aot.log new lines since the mark (first 120)"
T 20 /bin/sh -c "/usr/bin/tail -n +$((M0 + 1)) /tmp/m27aot.log 2>&1 | /usr/bin/head -120 | /usr/bin/cut -c1-300"
echo "icdiag: -- unified log mentions (last 8 min)"
cat > /tmp/icd.ss.log.sh <<'EOF'
/usr/bin/log show --last 8m --style compact --predicate 'process == "System Settings" OR process == "launchservicesd" OR process == "lsd" OR eventMessage CONTAINS[c] "System Settings" OR eventMessage CONTAINS[c] "systempreferences"' 2>&1 | /usr/bin/tail -70 | /usr/bin/cut -c1-300
EOF
T 100 /bin/sh /tmp/icd.ss.log.sh
/usr/bin/pkill -x "System Settings"
/bin/sleep 3
echo "icdiag: -- direct exec of the binary as uid 501 (stderr and exit status captured, 45 s watchdog)"
cat > /tmp/icd.ss.direct.sh <<'EOF'
cd /tmp
"/System/Applications/System Settings.app/Contents/MacOS/System Settings" > /tmp/icd.ss.direct.out 2>&1
echo "exit status $?" >> /tmp/icd.ss.direct.out
EOF
/bin/chmod 644 /tmp/icd.ss.direct.sh
/bin/rm -f /tmp/icd.ss.direct.out
TR 45 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /bin/sh /tmp/icd.ss.direct.sh
T 20 /bin/sh -c '/bin/ls -la /tmp/icd.ss.direct.out; /usr/bin/head -60 /tmp/icd.ss.direct.out | /usr/bin/cut -c1-300'
T 20 /bin/sh -c '/bin/ps -axo pid,ppid,user,etime,time,stat,args | /usr/bin/grep -i -E "System Settings" | /usr/bin/grep -v grep'
/usr/bin/pkill -x "System Settings"
/bin/sleep 3
echo "icdiag: -- same, with the m27aot import trace on (to a file; summary below)"
cat > /tmp/icd.ss.trace.sh <<'EOF'
cd /tmp
M27AOT_TRACE="0 10000000" M27AOT_TRACE_STDERR=1 "/System/Applications/System Settings.app/Contents/MacOS/System Settings" > /tmp/icd.ss.trace.out 2>&1
echo "exit status $?" >> /tmp/icd.ss.trace.out
EOF
/bin/chmod 644 /tmp/icd.ss.trace.sh
/bin/rm -f /tmp/icd.ss.trace.out
TR 45 /bin/launchctl asuser 501 /usr/bin/sudo -u anathema /bin/sh /tmp/icd.ss.trace.sh
/usr/bin/pkill -x "System Settings"
cat > /tmp/icd.ss.sum.sh <<'EOF'
f=/tmp/icd.ss.trace.out
echo "== $f lines $(/usr/bin/wc -l < "$f") bytes $(/usr/bin/stat -f %z "$f")"
echo "-- non-trace lines (first 40)"; /usr/bin/grep -a -v -E '^m27aot-(trace|ret)' "$f" | /usr/bin/head -40 | /usr/bin/cut -c1-300
echo "-- import names, top 25"; /usr/bin/grep -a '^m27aot-trace' "$f" | /usr/bin/awk '{print $4}' | /usr/bin/sort | /usr/bin/uniq -c | /usr/bin/sort -rn | /usr/bin/head -25
echo "-- tail 60"; /usr/bin/tail -60 "$f" | /usr/bin/cut -c1-300
EOF
T 120 /bin/sh /tmp/icd.ss.sum.sh
echo "icdiag: -- m27aot.log new lines since the mark (last 60)"
T 20 /bin/sh -c "/usr/bin/tail -n +$((M0 + 1)) /tmp/m27aot.log 2>&1 | /usr/bin/tail -60 | /usr/bin/cut -c1-300"
echo "icdiag: ==== settings probe done"
echo "icdiag: ==== done $(/bin/date)"
/bin/sleep 60
echo "icdiag: halting the guest"
/sbin/shutdown -h now

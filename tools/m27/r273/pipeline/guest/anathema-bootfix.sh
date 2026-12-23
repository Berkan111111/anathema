#!/bin/sh
# anathema-bootfix: run by com.anathema.bootfix (root) at boot and when loginwindow's preferences change.
PATH=/usr/bin:/bin:/usr/sbin:/sbin
say() { echo "anathema-bootfix: $*" > /dev/console; }

# 1. Test builds with autologin only: never come up locked. loginwindow notes a locked screen in this key and locks
#    the auto-login session of every later boot ("loginUserIsAutoLoginUser ... screenWasLocked"). A machine without an
#    auto-login user (every shipped build) is left alone: its lock screen and login window stay as Apple has them.
P=/Library/Preferences/com.apple.loginwindow
defaults read $P autoLoginUser >/dev/null 2>&1 &&
[ "$(defaults read $P autoLoginUserScreenLocked 2>/dev/null)" = 1 ] && {
	defaults write $P autoLoginUserScreenLocked -bool false; say "cleared autoLoginUserScreenLocked"; }

# the rest once per boot
[ -e /var/run/anathema-bootfix.done ] && exit 0

# 2. No display, disk or system sleep by itself: the idle lock starts from them. Asked for (pmset sleepnow, the menu)
#    system sleep works where the drivers do. The kernel refuses it until it is told that the system has booted, which
#    loginwindow does; a headless machine has none.
pmset -a displaysleep 0 disksleep 0 sleep 0 >/dev/null 2>&1
launchctl print system/com.apple.loginwindow >/dev/null 2>&1 || pmset boot >/dev/null 2>&1

# 3. dyld looks for the x86_64 shared cache where a real 27 keeps it and prints "open() failed due to 2" at every
#    program start before it falls back to /System/Library/dyld.
L=/System/Cryptexes/Rosetta/System/Library
[ -e $L/dyld ] || { mkdir -p $L && ln -s /System/Library/dyld $L/dyld && say "linked $L/dyld"; }

# 4. The Data volume, if the boot task did not mount it (see anathema-datavol).
n=0; until diskutil list >/dev/null 2>&1 || [ $n -ge 60 ]; do n=$((n+1)); sleep 1; done
/usr/local/sbin/anathema-datavol
: > /var/run/anathema-bootfix.done

# 5. Without Metal QuartzCore's software renderer draws the web pages of Safari, Mail, Help and others, and it loses
#    groups: text with CSS opacity, images with a blend mode, some filters are missing. Apple's own fault, 27.3 on a Mac
#    has it too when Metal is refused. WebKit's own switch makes it draw into bitmaps instead, which is right and costs
#    no more. With Metal the key goes away again; the graphics driver may name its Metal plug-in only after a while.
G=/Library/Preferences/.GlobalPreferences; K=WebKitDebugAcceleratedDrawingEnabled
metal() { ioreg -rd1 -k MetalPluginName | grep -q '"MetalPluginName"' && ! sysctl -n kern.bootargs | grep -Eq '(^| )anametal=1( |$)'; }
n=0
until metal; do
	[ "$(defaults read $G $K 2>/dev/null)" = 0 ] || { defaults write $G $K -bool false; chmod 644 $G.plist; say "no Metal: WebKit draws into bitmaps"; }
	n=$((n+1)); [ $n -ge 30 ] && exit 0; sleep 2
done
[ "$(defaults read $G $K 2>/dev/null)" = 0 ] && { defaults delete $G $K; say "Metal: WebKit draws as Apple has it"; }
exit 0

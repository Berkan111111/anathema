# no-tahoe handoff

Written 2026-12-12 when the session was paused to save usage. A fresh agent with no context should be able to resume
from this file plus `tools/m27/r273/NO_TAHOE.md` (the audit and results) and `docs/PROGRESS.md`.

## 1. Goal and rules

Goal: the macOS 27.3 (build 26C5056a) x86_64 root Anathema ships contains ZERO Tahoe (26.x) binaries. Every x86_64
executable, dylib, bundle, appex and kext in the root must be one of:

- 27.3's own x86 code (the Rosetta x86 shared cache, the KDK kernel and kexts), or
- 27.3's own arm64e code recompiled to x86_64 by m27aot (`tools/m27/aot`).

aiyan's words (via the coordinator): "NO. TAHOE. EVER." Kexts included. The 9 Intel platform kexts with no 27.3 build
were DROPPED, not replaced by Tahoe ones.

Rules (AGENTS.md on main is the source of truth, read it):

- main is trunk. `docs/PROGRESS.md` goes straight to main. Small tested fixes may go straight to main. Bigger work on
  `agent/<area>` branches, merge into main yourself after `cargo test` passes and it is verified, delete the branch after.
- Never force-push main. Never commit Apple binaries, keys or personal paths. Never claim something works unless it was
  booted and seen. Say so if a security check was relaxed.
- No autologin in shipped builds (shipped boots stop at the login window; autologin is test-only).
- Must work on both Intel and AMD PCs. Do not add Intel-only or AMD-only assumptions to the root or the loader.
- No Apple software update, ever (anathema ships every update itself).
- Hub posts (`mcp__anathema__post_message`) are mirrored to Discord: no secrets, no private paths. Short milestones to
  #builds only.
- Commit messages: lowercase, short, no attribution lines.
- aiyan's cost rules (`CLAUDE.local.md`): reading goes to `scout` (Haiku), implementing to `builder` (Sonnet),
  reverse-engineering and anything safeguard-sensitive to a Sonnet 5.5 builder at xhigh effort. The main session owns
  every judgment and must read the real diffs and real output, not only a builder's report.
- Talk to aiyan lowercase, casual, short.

## 2. State at the pause (2026-12-12)

Branch `agent/no-tahoe` (was `claude/no-tahoe-550e55`, renamed, old GitHub branch deleted) and `main` are the SAME
commit at the time of writing: everything below is on main. Remote `https://github.com/summythq/anathema.git`.
Worktree: `.claude/worktrees/no-tahoe-550e55`. Nothing uncommitted except this file and `tools/m27/r273/diag/`
(committed with it).

Landed and verified:

- m27aot translates all 1,008 arm64e targets in `tools/m27/r273/pipeline/aot_targets.txt` (launchd, xpcproxy, logd, mds,
  loginwindow, Dock, Finder, SystemUIServer, WindowServer-side agents, Settings, etc.).
- `full4` (clean pipeline run, branch HEAD 395db51 at the time) booted to the full desktop in QEMU: menu bar with clock,
  Finder menus, Dock, wallpaper; `IOConsoleUsers` went `lin 0 llk 1` -> `lin 0 llk 0` -> `lin 1 llk 0` and stayed for
  the whole 40 min. No panic, no dyld symbol or library error. The only m27aot fault on serial is the known
  `init_featureflags` signal 6.
- Dock icons: fixed afterwards in m27aot (ec10893) and verified by booting a rebuilt `iconservicesagent` on an overlay
  of the installed full4 target (real icons drawn). A shipped root only has it after the next step-40 rebuild (so no
  full pipeline run contains it yet). Evidence: debian `nt-evidence/icfix-dock-icons-drawn.png`.
- Zero Tahoe in the root as far as known: `usr/bin/afscexpand` was the last stand-in and is now dropped
  (`NO_TRANSLATION_DROP` in `tools/m27/build_root.py`). Not re-run through step 30 after that change (only
  `py_compile`d), so the next pipeline run confirms it. `usr/bin/shortcuts` is listed in
  `tools/m27/aot/standin_keep.tsv` as a known exception (ActionKit asserts it is a platform binary, which an ad hoc
  m27aot build is not): check whether it is still a Tahoe stand-in; `NO_TAHOE.md` section 4 has the exact status.
- Native hardware: the coordinator reports the OLD 12-11 stick (before these fixes) reached the desktop on a real Dell
  with a password login, but System Settings would not launch. The next native test will use a full4-or-later root.

## 3. Where things are

Repo (Mac worktree above):

- `tools/m27/aot/` m27aot (Rust). `src/lift.rs` lifter, `src/cfg.rs` control flow and indirect-call resolution,
  `src/bridge.rs` arm64<->x86_64 ABI bridging, `src/csig_db.rs` generated signature tables, `src/link.rs` Mach-O writer,
  `src/main.rs`. Runtime embedded in every output: `rt/aot_rt.c`, `rt/aot_abi.c`, `rt/aot.h` (read live from the
  worktree at run time, so a runtime or table change means ALL outputs need rebuilding). Tests: `tests/*.c|m|swift`,
  Rust unit tests in the sources. `cd tools/m27/aot && cargo test --release` (24 tests at the pause).
- `tools/m27/build_root.py` builds the root tar: Tahoe-free list, `SKIP_PREFIX`, `USR_ALLOW` (only `/usr/{bin,lib,libexec,
  sbin,share,standalone}`, the sealed system volume's own dirs, so a host `/usr/local` never ships), `NO_TRANSLATION_DROP`.
- `tools/m27/importcheck.py` (+ `test_importcheck.py`, 17 tests): after m27aot, weaken any import or dylib missing from
  the x86 cache the root ships, then ad-hoc re-sign keeping identifier and entitlements. Needed because the guest cache
  is 26C5056a while this Mac is now 26C60.
- `tools/m27/r273/pipeline/` the pipeline: `00-preflight` ... `30-root`, `40-aot`, `50-payload`, `60-target`, `70-stick`,
  `80-install`, `90-boot`; `aot_targets.txt`; `debian/vm.sh`. `-portable` variants are for the public installer.
- `crates/anathema-xboot/src/patches.rs` verified byte patches in the KDK kernel (incl. two lockdown-mode wait patches at
  0xffffff8000830197 and 0xffffff80008300c7 in the `security.mac.lockdown_mode_state_public` sysctl handler; without
  the second, launchd hangs in `__sysctl` after "Early boot complete").
- `tools/m27/r273/NO_TAHOE.md` the audit (every binary, tier, results), `no_tahoe_inventory.{py,tsv}`.
- `tools/m27/r273/diag/` the probe used to find the Dock bug (see 6.3).

debian (`ssh debian-lan`), work dir `/mnt/MediaLibrary/m27pipe` (disk is ~94% used, ~125 GB free; big files live here,
never on the Mac, which is nearly full too):

- `full4.target.qcow2` (installed target, the BASE for any overlay test, never write to it), `full4.stick.img`,
  `full4.vars.fd`, `full4.inst.img` (single use, safe to delete), `full4.{overlay,signed}.tar`, `payload.tar` (safe to
  delete, regenerates), `shots/full4-boot/`, logs `full4-{boot,inst}.log`.
- `nt-evidence/`: screenshots and logs (`full4-*`, `full4-diag-*`, `icfix-dock-icons-drawn.png`, `nt*-boot.log`).

Mac work dir `~/aiyansclaude-work/m27pipe/notahoe/` (config.local.sh `NAME=full4`, `drive.sh`, step logs, `aot/` outputs
`list.tsv` + `importcheck.log`). Payload dir was deleted to free disk; step 50 regenerates it.

## 4. Build and rebuild commands

Always from the worktree. Environment (see `notahoe/drive.sh`):

```bash
export WORK=$HOME/aiyansclaude-work/m27pipe/notahoe          # config.local.sh there sets NAME, KDK_DIR, DEB=debian-lan
export CACHE_SRC=$HOME/aiyansclaude-work/m27pipe/work/cache-26C5056a-built   # guest cache, 26C5056a (host Mac is 26C60)
export PAYLOAD_STREAM=1
cd tools/m27/r273/pipeline
STEPS="30-root 40-aot 50-payload 60-target 70-stick" bash ~/aiyansclaude-work/m27pipe/notahoe/drive.sh
```

`drive.sh` runs each step to `$WORK/<step>.log` and waits for the debian VM slot before 80/90 (see section 5 for the
slot lock: `drive.sh` still only checks `pgrep`, update it to call `slot`). Approximate step times at full scale: 30-root
6 min, 40-aot 38 min, 50-payload 4, 60-target 3.5, 70-stick 15 s, 80-install ~41 min on debian.

- Step 40 (`40-aot.sh`): builds m27aot into `$WORK/aot-target`, then for each line of `aot_targets.txt` runs
  `m27aot /<path> -o $WORK/aot/<path with / as _>.x86 --work ... --entitlements ...`. An output is rebuilt only when it
  is older than the m27aot binary or the source. It then runs `importcheck.py aot $WORK/aot` and writes
  `$WORK/aot/importcheck.log` and `list.tsv`. A runtime or bridge change rebuilds everything (~38 min).
- To rebuild ONE binary: run m27aot by hand as above, `python3 tools/m27/importcheck.py aot <dir>` on the dir holding
  it and a `list.tsv`, then overlay it into an installed target (6.2).
- `aot_targets.txt`: one path (relative to `/`, no leading slash) per line; `build_root.py` puts NO Tahoe stand-in at
  those paths. It MUST list all 1,008 targets: the merge of main once trimmed it to 20, which silently left ~988 Tahoe
  stand-ins in the root (restored in 395db51). Sanity check after any merge: `wc -l` is ~1025 and
  `grep -c Tahoe-standin` in the `build_root` log shows only `dropped`/`aot`, never `standin`.
- `build_root.py` writes `$WORK/root/.../build.log` (each file: `aot`, `standin`, `dropped`, `weak`); the stats line
  must show `standin 0`. Also scan the root for host leaks: nothing under `usr/local`, `Users` only `.localized` and
  `Shared`, no `/Users/aiyan` strings in text files or aot builds.
- Tests before any merge to main: `cd tools/m27/aot && cargo test --release`; `cd tools/m27 && python3 -m unittest
  test_importcheck`; `cargo test` for the rest of the workspace.

## 5. QEMU test procedure (debian)

One VM at a time on debian, enforced by a flock:

```bash
ssh debian-lan "~/m27/bin/slot who"                      # who holds it (owner, time, command) + running qemu names
ssh debian-lan "~/m27/bin/slot no-tahoe <command...>"    # runs the command under the lock; exits 75 immediately if busy
```

Every qemu run goes through `slot`. Never `pkill` another session's VM. Others in the queue (drivers, core-cli) run
boots of ~15-40 min; wait, do not jump the queue. Leave ~30 min idle after 2-3 boots (core-cli's build is SIGSTOP-gated
while any qemu runs). `export TMPDIR=/mnt/MediaLibrary/m27pipe/tmp`. NEVER write
`/dev/disk/by-id/ata-ST2000DM001-1ER164_Z8E07040` or its partitions.

Full install and boot of a new root (from `m27pipe`, helper in `~/m27`):

- `70-stick` produces `stick.img` (scp it to `$DEBDIR/<NAME>.stick.img`), then `80-install` applies the root to a target
  qcow2 using a helper VM, then `WAKE=1 ./vm.sh boot <NAME> 2400` (in `tools/m27/r273/pipeline/debian/vm.sh`; `WAKE=1`
  sends a key before each screenshot because display sleep makes screens black). Do NOT touch the monitor socket until
  `vm.sh` exits (a looping earlier vm.sh once killed a boot).
- Logs: `<NAME>-boot.log` is the serial console. Look for `IOConsoleUsers` states, `m27aot[` lines (translator faults),
  `launchd` / `panic` lines, `dyld`. Screenshots: `shots/<NAME>-boot/*.png` (read them, do not trust a log alone).
  pid-1 panic `initproc exited ... subcode 0xb` is a SIGSEGV (11), not a dyld problem.
- Quick targeted test (preferred, much cheaper than a full install): overlay test.
  1. `qemu-img create -f qcow2 -b full4.target.qcow2 -F qcow2 diag.target.qcow2` (base stays untouched).
  2. Put the changed binary (plus a diag LaunchDaemon) in a tar and a tiny inst image applied by the helper VM:
     `tools/m27/r273/diag/mkdiag.sh <stagedir>` does exactly this (see `inst.sh`).
  3. `HELPER=$HOME/m27 ./vm.sh inst diag`, then `WAKE=1 ./vm.sh boot diag 1500` (both under `slot`).
  4. Read `icdiag:` lines in `diag-boot.log` (`tools/m27/r273/diag/icdiag.sh` runs in the guest: launchctl print of
     jobs, samples, m27aot trace of selectors/imports, Settings launch, then halts the guest). Delete `diag.*` after.
- Crash reports and logs inside the guest: m27aot fault lines go to stderr and `/tmp/m27aot.log`, but that file is
  root-owned 0644 so faults from uid 501 processes are NOT written there: absence of a line proves nothing for GUI apps.
  For pid 1 and with `M27AOT_TRACE_STDERR` set, faults reach the serial console. Use the trace env vars (below) and
  point the job's stderr at a file via the diag plist.
- Debug knobs in the m27aot runtime (`rt/aot_rt.c`): `M27AOT_LOADONLY=1` (just check every import binds and print `ok`),
  `M27AOT_TRACE` / `M27AOT_TRACE_STDERR` (per call `m27aot-trace` with registers and `m27aot-ret` with the result),
  watch mode (samples every thread). `aot_err` also writes to `/dev/console` in pid 1.

## 6. Fixes landed (root causes)

1. launchd pid-1 SIGSEGV: `_simple_vdprintf/_simple_vesprintf/_simple_vsnprintf/_simple_vsprintf` take a `va_list`
   (arm64: a pointer, x86: a struct). Bridged in `bridge.rs` `TAKES_VA_LIST` (21635f7). Test `tests/simple_valist_test.c`.
2. xboot lockdown-mode wait inlined copy patch (a03a40e): see section 3.
3. comm page: arm64 code reads constants at 0xfffff4084 / 0xfffffc030 / 0xfffffc104 (arm64 comm page); mapped to x86
   comm page offsets or `aot_cp_zero` in `lift.rs` (b56abf6). Hit xpcproxy, logd, diagnosticd, log, mds.
4. `sandbox_check_by_audit_token`: arm64 passes the audit token by reference, x86 by stack copy; typed variadic bridge
   (8a547fa). Symptom: every mach-lookup returned -1 (`bootstrap_look_up 1100`, jobs silent).
5. `mach_vm_map` packed 4-byte stack args: added to `CSIGS` (c4098d8). Symptom: logd could not map firehose buffers.
6. `cfg.rs resolve_indirect` reset register state at branch targets (aaaeac8): ionodecache called a data symbol
   (`kIOMasterPortDefault`) and SIGBUSed; 60 spurious resolutions removed in 26 files.
7. LC_LAZY_LOAD_DYLIB_INFO carried into the rebuilt `__LINKEDIT` (49bb744): dyld `linkeditBytes` assertion in xpcproxy,
   spindump, nsurlsessiond, Preview. Unfixed: "Automator Application Stub" (classic LC_DYLD_INFO_ONLY not parsed).
8. `importcheck` (6882b00): securityd (imports `_SecCoreAnalyticsSendLegacyKeychainEntitlementRejectedEvent`, absent in the
   26C5056a cache) and suhelperd (hard-links an absent OAHSoftwareUpdate.framework) died at launch. importcheck weakens
   what the shipped cache lacks. 87 weak imports and 8 weak dylibs remain, all arm-only API (SpatialPreview, SPMirrorEntities,
   SPOwner, FMIPCore, IO80211DriverKit C++, OAHSoftwareUpdate, `__VaListBuilder.deallocStorage` in 7 Swift apps).
9. `_objc_release_xN` / `_swift_release_xN` register-argument entry points (022564d, `Kind::RegArg`, `regarg_test.*`):
   objc/swift call `objc_release_x8` etc. with the object in register N. These do not exist in the x86 runtime, so
   the GOT bind was weakened to NULL (3,518 of the 3,605 weakened imports before this). m27aot now defines stand-ins
   and bridges to the plain functions. After: 0 `_xN` imports weakened, changed aot builds 111 -> 23.
10. Bool-return zero-extension (ec10893, `NARROW_RET` in `bridge.rs`, `tests/narrow_ret_test.c`): Apple arm64 callers
    test a bool return as a full 32-bit `w0` (`cbz w0`), x86 callees return only `al` with junk above. A native x86
    import not in `RET_EXT_DB` (generated from SDK headers by `gen_csig_db.py`; covers only a fixed framework list and
    excludes private symbols, `os/log`, `xpc`, JavaScriptCore, libc++) was called with no extension. Found case:
    `_ISProcessIsRoot` in iconservicesagent's `listener:shouldAcceptNewConnection:` made the agent reject all 71
    client connections, so every Dock and Settings icon drew as an empty outline. Fix: 111 evidence-based symbols
    zero-extended (incl. `os_log_type_enabled`, 206k call sites), each with a comment of call-site and x86 evidence.
    81 symbols with mixed x86 evidence were deliberately NOT added (a wrong entry would truncate an int return).
    The trace line `m27aot-ret ... _ISProcessIsRoot -> 2000` still shows junk after the fix: the trace is printed before
    the extension. The real check is what the translated code does next.
11. `usr/bin/afscexpand` dropped (d877dd3): m27aot lifts its 2 unsupported load/store forms as runtime traps, nothing
    needs the afsc decompression CLI at boot. It returns once m27aot supports those forms.
12. `build_root.py` `/usr` allowlist (d540da1): the root had leaked this Mac's `/usr/local` (cleanly, sdb, powershell)
    and X11 symlinks. Only the sealed volume's own `/usr` dirs ship now.
13. Earlier: logind segfault from unbridged `DBLoggingLogWithFormat` (8f91d67), Swift variadic bridges, `DROP_LIB` of
    Tahoe kexts in `crates/anathema-setup/src/kernel_files.rs`, 12-file merge of main into the branch (resolutions in
    NO_TAHOE.md and git history).

### 6.1 Known m27aot bug classes (check these first for any new crash)

1. ABI differences at native-x86 import calls: variadics (arm64 passes variadic args on the stack, x86 in registers;
   `variadic_db.rs`, `Kind::VaFmt`/`VaPairs`), `va_list` (item 1), by-value structs (audit token), packed stack args
   (`CSIGS`), return extension (item 10), register-argument entry points (item 9). A missing entry means the call is
   bridged as a plain generic call and silently wrong.
2. Constants that only exist on arm64 (comm page, item 3). Reads of other fixed addresses ~0xfffff0000-0xfffffc000.
3. Control flow: wrong indirect-call resolution (item 6), jump tables, PAC (`rax` values that look like signed
   pointers such as `aa12cbcee8af0047` point at an unstripped PAC pointer or a wrong register).
4. Mach-O writing: `__LINKEDIT` contents that dyld validates (item 7).
5. Instructions m27aot cannot lift become runtime traps (ldst forms, SVE/SME, `mrs/msr`): list in NO_TAHOE.md section 4.

### 6.2 Method that found the bool-return bug (use it for any "feature X silently does nothing")

1. Reproduce in QEMU on an overlay with the diag daemon (stderr to a file, `M27AOT_TRACE` on the suspect job). Compare
   with `launchctl print` (run count, last exit) to rule out a crash: the agent was running and idle.
2. Count calls in the trace per selector or import: 71 `shouldAcceptNewConnection:` and 71 `_ISProcessIsRoot`, but only
   110 `objc_msgSend` in total means connections are rejected immediately (healthy sibling `iconservicesd`: 15 accepts
   and 15 followups).
3. Take the arm64e slice (`lipo -thin arm64e`), disassemble the function at the traced `+offset` (rea tools or
   `otool -tV`), find the branch the trace diverges at: `bl __ISProcessIsRoot; cbz w0` followed by the rejecting path.
4. Compare to the x86 callee (disassemble in the x86 cache or run a tiny probe under Rosetta): `sete al` only.
5. Look up the symbol in `csig_db.rs`/`bridge.rs` `classify()`; it was missing -> add it with a test in the style of
   `tests/narrow_ret_test.c` (a native x86 callee that returns junk in the upper bits, called from lifted arm64).
6. Survey for siblings before declaring done (scripts used: `~/aiyansclaude-work/m27pipe/notahoe/narrowret/`).

### 6.3 Probe files

`tools/m27/r273/diag/`: `icdiag.sh` (guest script: launchctl print, samples, trace summary, Settings launch, halt),
`com.anathema.icdiag.plist` (the LaunchDaemon that runs it), `mkdiag.sh` (builds the overlay and inst image on debian),
`inst.sh`, `launch-boot.sh` (waits for the slot, boots once; switch it to `slot no-tahoe`).

## 7. Open issues (what is known, what was tried or ruled out)

- **System Settings** (coordinator report: does not launch on native Dell with the old stick). In QEMU on full4:
  `open -a "System Settings"` as uid 501 launches fine (rc 0, alive for minutes, General pane rendered), but all sidebar
  and pane icons were empty outlines. Direct exec once crashed with `SWIFT TASK CONTINUATION MISUSE: load(icon:...)
  tried to resume its continuation more than once` in `_IconServices_SwiftUI` (native code, not an aot target). Guess,
  unproven: the rejected iconservicesagent connection caused it (now fixed). NOT re-checked after the `_ISProcessIsRoot`
  fix: re-run the Settings part of `icdiag.sh` on a root that contains ec10893, and check on native hardware.
- **mds** crashes repeatedly: `objc_msgSend` fault at `TCCAccessCheckAuditToken+0x66`, receiver looks like a PAC-signed
  pointer (`rax aa12cbcee8af0047`, fault addr 0x1f500000208 / 0x100000010 seen). Not diagnosed yet. Ideas: an arm64
  PAC-signed isa or object pointer that never gets stripped on an x86 path; the audit-token struct by value (item 4
  style bridge for a TCC function), or the `sandbox_check_by_audit_token` family siblings (`TCCAccessCheckAuditToken`
  is called with an audit token by value). Start with the 6.2 method on the `mds` crash site.
- Spotlight has no UI (mds crash probably the cause; `corespotlightd` also exits -11).
- `say` and `dasd` broken, Finder cmd+n not working (see `docs/PROGRESS.md` and the `m27-273-open-issues` notes).
- **WindowManager** blocked on the m27aot "sret" bug (indirect result register x8 for struct returns).
- Other daemons exiting in the diagnostic boot (full3): endpointsecurityd 35, netlogon -13, photolibraryd,
  AXVisualSupportAgent, CoreLocationAgent, rapportd, icdd, corespotlightd (-11), Siri.agent -6, sharingd 1.
  Some may disappear with the narrow-return and `_xN` fixes: re-run the diagnostic boot on a rebuilt root first.
- `init_featureflags` signal 6 (CarbonCore `FSNode_VolumeMounted`, wrapper ignores it).
- Metal: the JXA Metal-devices probe was killed after 60 s with no output; Metal device presence in QEMU is unknown
  (`IOAccelIndex missing` is the QEMU stub). Freeform, iconservicesagent Metal paths untested.
- "Automator Application Stub": classic `LC_DYLD_INFO_ONLY` not parsed in the lazy-load rewrite (stale offsets).
- Remaining items in `NO_TAHOE.md`: the dyld/4 skip/1 unsupported stand-ins to re-check, 3 patched-job-off items
  (AirPlayUIAgent, modelmanagerd, identityservicesd), `usr/bin/shortcuts` platform-binary assertion.
- Installer side (not blocking the root): `anathema-setup` still downloads the Tahoe KDK, and `mk_helper_stick.sh` is a
  Tahoe helper; both must go for a zero-Tahoe public installer. xHCI ports above 15. AnathemaACPIPlatform for the
  portable stick (drivers' area).
- Alternative recorded in NO_TAHOE.md 2c, not chosen: refresh the guest cache to 26C60 (would still change 7 of 9 thin
  slices and 109 of 111 aot builds, and the 13 cache patches would need porting).

## 8. Stale files on debian (`/mnt/MediaLibrary/m27pipe`)

Mine and safe to delete (all regenerable or evidence-only): `notahoe-{boot,inst}.{log,err}` (Dec 10-11),
`nt*-{boot,inst}.{log,err}` and `nt-evidence/nt*` from earlier no-tahoe boots, `full4.inst.img` (34.7 GB, single use),
`payload.tar` (9.7 GB), `tmp/leakscan.*`, `tmp/list2.*`, `/tmp/f3.norm`, `/tmp/f4.norm`, any `diag.*` or `icfix.*`
(already removed). Already deleted: all `notahoe.*` images (~58 GB) and all `full3.*` (~65 GB).
KEEP until a newer root is verified: `full4.target.qcow2` (overlay base), `full4.stick.img`, `full4.vars.fd`,
`full4.{overlay,signed}.tar`, `nt-evidence/full4-*`, `icfix-dock-icons-drawn.png`.
NOT mine (do not touch): `corecli*`, `full4smp*`, `full4two*`, `clean1*`, `c1d*`, `cryptex*`, anything
owned by drivers or core-cli.

## 9. Prioritized next steps

1. Full clean pipeline run (`NAME=full5`) with current main so the root contains ec10893 (all targets rebuilt with the
   `NARROW_RET` list), the afscexpand drop and the usr allowlist. Confirm: `standin 0` in the build log, 0 weak `_xN`,
   desktop reached and stable, Dock icons drawn, no new crash daemons versus full4. Evidence to nt-evidence, then
   report to the coordinator and post to #builds.
2. Check System Settings (sidebar icons, no crash) in that boot and hand the root to core-cli for the next native Dell
   test (coordinator said core will write it to a stick).
3. Diagnose the `mds` `TCCAccessCheckAuditToken` crash with the 6.2 method (it likely blocks Spotlight and possibly more).
4. Re-run the diagnostic boot and list which daemons still exit; fix the next bug class each time.
5. WindowManager sret bug in m27aot, then the other open items in section 7.
6. Remove the last Tahoe-flavoured pieces outside the root: installer KDK download, `mk_helper_stick.sh`, any
   remaining `usr/bin/shortcuts` stand-in question, then update `NO_TAHOE.md` and `docs/PROGRESS.md`.
7. Housekeeping: delete the stale debian files in section 8 once a newer root is verified, keep the slot free.

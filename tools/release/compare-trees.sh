#!/usr/bin/env bash
# Is what gets built from two checkouts the same, byte for byte? For a change that must change nothing, such as the move
# of the drivers into their submodule. Both trees are built at the same path, one after the other.
#
#   tools/release/compare-trees.sh BEFORE AFTER OUT
#
# BEFORE, AFTER   checkouts, submodules in place (a submodule from another address, or a plain checkout at
#                 tools/m27/kext, works the same: the files are read from the folder)
# OUT             a folder that does not exist yet, for the builds and the lists. Nothing is ever deleted.
#
# It compares, as far as this machine can:
#   1. every file of the two checkouts (always)
#   2. every kext, built from each (on a Mac; on Linux with SDK=FOLDER made by tools/m27/kext/fetch_kernel_headers.py)
#   3. a kernel collection linked from those kexts and Apple's Kernel Debug Kit (KDK=FOLDER that has System/Library).
#      KEXTS=OUT2 takes the kexts another machine built with this script instead of building them here.
#   4. with RUST=1: anathema-core, its licence text, the boot loader and the start menu (what engine-bundle.sh builds)
# and ends with 0 only if nothing that was built differs. What it could not compare it says.
set -euo pipefail
before=$(cd "${1:?usage: compare-trees.sh BEFORE AFTER OUT}" && pwd)
after=$(cd "${2:?}" && pwd)
[ ! -e "${3:?}" ] || { echo "compare-trees: $3 is there already, name a new folder" >&2; exit 1; }
mkdir -p "$3"
out=$(cd "$3" && pwd)
mkdir -p "$out/before" "$out/after"
sha() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
bad=0
skipped=

# ---- 1. the files ------------------------------------------------------------------------------------------------
tracked() { # the files git knows in a checkout, the drivers' included however they got there
    (
        cd "$1"
        git ls-files | { grep -vx 'tools/m27/kext' || true; }
        if [ -e tools/m27/kext/.git ]; then git -C tools/m27/kext ls-files | sed 's#^#tools/m27/kext/#'; fi
    ) | LC_ALL=C sort
}
for side in before after; do
    tree=${!side}
    [ -f "$tree/tools/m27/kext/README.md" ] || { echo "The drivers are missing in $tree (tools/m27/kext is empty). Run: git submodule update --init" >&2; exit 1; }
    tracked "$tree" >"$out/$side/files"
    (cd "$tree" && while IFS= read -r f; do
        if [ -L "$f" ]; then
            echo "link:$(readlink "$f")  $f"
        else
            x=-; [ ! -x "$f" ] || x=x
            echo "$x$(sha "$f" | cut -c1-64)  $f"
        fi
    done <"$out/$side/files") >"$out/$side/sources"
done
{ diff "$out/before/sources" "$out/after/sources" || true; } | sed -n 's/^[<>] [^ ]*  //p' | LC_ALL=C sort -u >"$out/changed-files"
echo "files: $(wc -l <"$out/before/files" | tr -d ' ') before, $(wc -l <"$out/after/files" | tr -d ' ') after, $(wc -l <"$out/changed-files" | tr -d ' ') differ (list: $out/changed-files)"
# of the drivers themselves only files that are new beside them may differ
changed_drivers=$(LC_ALL=C comm -12 <({ grep '^tools/m27/kext/' "$out/changed-files" || true; }) <({ grep '^tools/m27/kext/' "$out/before/files" || true; }))
if [ -n "$changed_drivers" ]; then
    echo "driver files that changed or are gone:"
    echo "$changed_drivers" | sed 's/^/  /'
else
    echo "driver files: every one of before is there unchanged"
fi

same() { # LABEL FOLDER: the same folder on both sides, file by file
    local side
    for side in before after; do
        (cd "$out/$side/$2" && find . -type f | LC_ALL=C sort | while IFS= read -r f; do echo "$(sha "$f" | cut -c1-64)  $f"; done) >"$out/$side/$2.sha"
    done
    if [ ! -s "$out/before/$2.sha" ]; then
        echo "$1: nothing was built"; bad=1
    elif diff "$out/before/$2.sha" "$out/after/$2.sha" >"$out/$2.diff"; then
        echo "$1: identical, $(wc -l <"$out/before/$2.sha" | tr -d ' ') files"
    else
        echo "$1: DIFFERENT (see $out/$2.diff)"; sed 's/^/  /' "$out/$2.diff"; bad=1
    fi
}
# every build happens in $out/work, so that paths are the same on both sides; afterwards it is moved aside
work=$out/work

# ---- 2. the kexts --------------------------------------------------------------------------------------------------
if [ -n "${KEXTS:-}" ]; then
    for side in before after; do cp -R "$KEXTS/$side/kexts" "$out/$side/kexts"; done
    same kexts kexts
elif { [ "$(uname)" = Darwin ] && command -v xcrun >/dev/null; } || [ -n "${SDK:-}" ]; then
    for side in before after; do
        mkdir -p "$work/fw/mt76" "$work/fw/qwx/WCN6855/hw2.0" "$work/fw/qwx/QCA6390/hw2.0" "$out/$side/kexts"
        (cd "${!side}" && { grep '^tools/m27/kext/' "$out/$side/files" || true; } | while IFS= read -r f; do mkdir -p "$work/$(dirname "$f")"; cp -p "$f" "$work/$f"; done)
        echo dummy >"$work/fw/iwlwifi-cc-a0-77.ucode"
        for n in WIFI_MT7961_patch_mcu_1_2_hdr WIFI_RAM_CODE_MT7961_1 WIFI_MT7922_patch_mcu_1_1_hdr WIFI_RAM_CODE_MT7922_1; do echo dummy >"$work/fw/mt76/$n.bin"; done
        for c in WCN6855 QCA6390; do for f in amss m3 board-2 regdb; do echo dummy >"$work/fw/qwx/$c/hw2.0/$f.bin"; done; done
        export IWL_FW="$work/fw/iwlwifi-cc-a0-77.ucode" MT76_FW_DIR="$work/fw/mt76" QWX_FW_DIR="$work/fw/qwx"
        export ZERO_AR_DATE=1 SOURCE_DATE_EPOCH=0
        for script in "$work"/tools/m27/kext/*/build.sh; do
            name=$(basename "$(dirname "$script")")
            case $name in portable | NVClean | AnathemaMetalNub | thirdparty-net) continue ;; esac
            if [ "$(uname)" = Darwin ]; then run=(bash "$script"); else run=(bash "$work/tools/m27/kext/portable/build.sh" "$(dirname "$script")"); fi
            "${run[@]}" >"$out/$side/$name.log" 2>&1 || { echo "kexts: $name did not build from $side (log: $out/$side/$name.log)"; bad=1; continue; }
            find "$(dirname "$script")" -maxdepth 2 -type d -name '*.kext' -exec cp -R {} "$out/$side/kexts/" \;
        done
        mv "$work" "$out/work-kexts-$side"
    done
    same kexts kexts
else
    skipped="$skipped kexts(no-Mac-and-no-SDK)"
fi

# ---- 3. the kernel collection --------------------------------------------------------------------------------------
if [ -n "${KDK:-}" ] && [ -d "$out/before/kexts" ]; then
    k=$KDK/System/Library
    for side in before after; do
        tree=${!side}
        mkdir -p "$work/ext_ana" "$work/ext_ovr" "$out/$side/collection"
        cp -R "$out/$side/kexts/." "$work/ext_ana/"
        python3 -I "$tree/tools/m27/r273/pipeline/gen_kext_overrides.py" "$work/ext_ovr" "$k/Extensions" "$k/Extensions" IOGraphicsFamily AppleGPUWrangler AppleGraphicsDeviceControl IOAcceleratorFamily2 CoreAnalyticsFamily IONetworkingFamily IOAudioFamily >/dev/null
        ids=$(python3 -I -c 'import glob, plistlib, sys; print(" ".join(sorted(plistlib.load(open(p, "rb"))["CFBundleIdentifier"] for p in glob.glob(sys.argv[1] + "/*.kext/Contents/Info.plist"))))' "$work/ext_ana")
        ovr=()
        for f in IOGraphicsFamily:com.apple.iokit.IOGraphicsFamily IOAcceleratorFamily2:com.apple.iokit.IOAcceleratorFamily2 AppleGPUWrangler:com.apple.AppleGPUWrangler AppleGraphicsDeviceControl:com.apple.AppleGraphicsDeviceControl CoreAnalyticsFamily:com.apple.iokit.CoreAnalyticsFamily IONetworkingFamily:com.apple.iokit.IONetworkingFamily IOAudioFamily:com.apple.iokit.IOAudioFamily; do
            [ ! -d "$work/ext_ovr/${f%:*}.kext" ] || ovr+=(--override "${f#*:}=$work/ext_ovr/${f%:*}.kext")
        done
        # shellcheck disable=SC2046,SC2086
        python3 "$tree/tools/kcbuild.py" --kernel "$k/Kernels/kernel" --ext "$work/ext_ana" --ext "$k/Extensions" ${ovr[@]+"${ovr[@]}"} \
            --strip com.apple.security.AppleImage4:AppleSecurityExtension --strip com.apple.kext.CoreTrust:AppleSecurityExtension \
            --codeless com.apple.driver.AppleMobileFileIntegrity --base 0xffffff8002000000 --out "$out/$side/collection/xkc.bin" \
            $(grep -v '^#' "$tree/tools/kc-roots.txt") $ids >"$out/$side/kcbuild.log" 2>&1 ||
            { echo "collection: not linked from $side (log: $out/$side/kcbuild.log)"; tail -5 "$out/$side/kcbuild.log"; bad=1; }
        mv "$work" "$out/work-collection-$side"
    done
    same collection collection
else
    skipped="$skipped kernel-collection(set-KDK)"
fi

# ---- 4. the programs that carry driver files -------------------------------------------------------------------------
if [ "${RUST:-0}" = 1 ]; then
    for side in before after; do
        mkdir -p "$work/tree" "$out/$side/programs"
        (cd "${!side}" && while IFS= read -r f; do mkdir -p "$work/tree/$(dirname "$f")"; cp -pP "$f" "$work/tree/$f"; done <"$out/$side/files")
        export RUSTFLAGS="--remap-path-prefix=$work/tree=/anathema --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
        if (cd "$work/tree" && CARGO_TARGET_DIR=$work/target cargo build -q --release --locked -p anathema-core && CARGO_TARGET_DIR=$work/target tools/build-loader.sh --locked -q &&
            cd tools/m27/gui/chooser && RUSTFLAGS="-Clink-arg=/Brepro -Clink-arg=/DEBUG:NONE $RUSTFLAGS" CARGO_TARGET_DIR=$work/target-menu cargo build -q --release --locked --target x86_64-unknown-uefi) >"$out/$side/cargo.log" 2>&1; then
            cp "$work/target/release/anathema-core" "$work/target/x86_64-unknown-uefi/release/anathema-xboot.efi" "$out/$side/programs/"
            cp "$work/target-menu/x86_64-unknown-uefi/release/anathema-start-menu.efi" "$out/$side/programs/"
            "$work/target/release/anathema-core" licenses >"$out/$side/licenses.txt"
        else
            echo "programs: did not build from $side (log: $out/$side/cargo.log)"; bad=1
        fi
        mv "$work" "$out/work-programs-$side"
    done
    same programs programs
    diff "$out/before/licenses.txt" "$out/after/licenses.txt" >"$out/licenses.diff" || echo "the licence text anathema-core carries differs (see $out/licenses.diff)"
else
    skipped="$skipped programs(set-RUST=1)"
fi

[ -z "$skipped" ] || echo "NOT COMPARED:$skipped"
if [ $bad = 0 ]; then echo "compare-trees: nothing built differs"; else echo "compare-trees: there are differences"; fi
exit $bad

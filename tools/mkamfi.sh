#!/bin/bash
# Builds crates/anathema-xboot/src/amfi_entitlement.bin from tools/amfi_entitlement.c (NAME=amfi_teamid: the team id
# rule, amfi_teamid.bin from amfi_teamid.c). With --check only compares: the blob is compiled code, so the match depends
# on the compiler (the committed one: clang 23; CC=... to choose another).
# NAME=amfi_trace: the interface call log (boot arg anx_amfi_trace=1), entry at 0x80. Extra compiler flags: AMFI_CFLAGS. -Oz, not -Os, for amfi_entitlement: its room is 0x7d0 bytes and the gated key
# families take space. Output elsewhere: OUT=file.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
NAME=${NAME:-amfi_entitlement}
BIN=$HERE/../crates/anathema-xboot/src/$NAME.bin
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
${CC:-clang} -target x86_64-unknown-linux-gnu $([ "$NAME" = amfi_entitlement ] && echo -Oz || echo -Os) -ffreestanding -fpie -fno-stack-protector -mno-red-zone \
  -mgeneral-regs-only -fcf-protection=none -fno-asynchronous-unwind-tables -fno-unwind-tables $AMFI_CFLAGS \
  -c "$HERE/$NAME.c" -o "$TMP/a.o"
python3 -I "$HERE/xcp/xcplink.py" "$TMP/a.o" "$TMP/a.bin" --at .head=0 $([ "$NAME" = amfi_trace ] && echo --at .text.entry=0x80) --max "${MAX:-$(case $NAME in amfi_teamid) echo 0x400;; amfi_trace) echo 0x800;; *) echo 0x7d0;; esac)}"
if [ "$1" = --check ]; then
  cmp "$TMP/a.bin" "$BIN" && echo "$NAME.bin matches $NAME.c"
else
  cp "$TMP/a.bin" "${OUT:-$BIN}"
  stat -c '%s bytes' "${OUT:-$BIN}" 2>/dev/null || stat -f '%z bytes' "${OUT:-$BIN}"
fi

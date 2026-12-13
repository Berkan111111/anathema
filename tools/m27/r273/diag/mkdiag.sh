#!/bin/bash
# on debian-lan, in /mnt/MediaLibrary/m27pipe: make diag.* from the stage dir $1 on top of full4's target
set -euo pipefail
S=$1; BASE=${2:-full4}
cd /mnt/MediaLibrary/m27pipe
rm -f diag.target.qcow2 diag.inst.img diag.vars.fd
qemu-img create -q -f qcow2 -b $BASE.target.qcow2 -F qcow2 diag.target.qcow2
rm -rf $S/root; mkdir -p $S/root/usr/local/bin $S/root/Library/LaunchDaemons
cp $S/icdiag.sh $S/root/usr/local/bin/; cp $S/com.anathema.icdiag.plist $S/root/Library/LaunchDaemons/
tar -C $S/root -cf $S/diag.tar .
LEN=$(( ($(stat -c %s $S/diag.tar) + 1048575) / 1048576 ))
sed "s/@LEN@/$LEN/" $S/inst.sh > $S/inst.sh.out
truncate -s $(( (LEN + 1) * 1048576 )) diag.inst.img
dd if=$S/inst.sh.out of=diag.inst.img conv=notrunc status=none
dd if=$S/diag.tar of=diag.inst.img bs=1M seek=1 conv=notrunc status=none
cp $BASE.stick.img diag.stick.img
ls -la diag.*

#!/bin/bash
# waits for the VM slot (never kills another VM), then runs the diag boot once
cd /mnt/MediaLibrary/m27pipe || exit 1
export TMPDIR=/mnt/MediaLibrary/m27pipe/tmp
echo "waiting for slot $(date +%T)"
while pgrep -f '^qemu-syste[m]' >/dev/null; do sleep 2; done
echo "slot free, boot $(date +%T)"
WAKE=1 HELPER=$HOME/m27 ./vm.sh boot diag ${1:-3000}
echo "vm.sh exit $? at $(date +%T)"

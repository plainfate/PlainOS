#!/bin/sh
# 验证 ISO 和 qcow2 两种格式也能用 UEFI 固件启动（各自一次 QEMU）。
set -u

ROOT=/mnt/d/plain
DIST=$ROOT/dist
FW=/usr/share/qemu/edk2-aarch64-code.fd
VARS=/usr/share/qemu/edk2-arm-vars.fd
fail=0

test_boot() {
    NAME=$1; LOG=$ROOT/logs/image-$NAME.log; shift
    echo "--- 启动 $NAME ---"
    cp "$VARS" /tmp/plainos-vars-$NAME.fd
    ( sleep 12; printf Z ) | timeout 120 qemu-system-aarch64 \
        -machine virt -cpu cortex-a72 -m 256M -smp 2 \
        -drive if=pflash,format=raw,unit=0,readonly=on,file="$FW" \
        -drive if=pflash,format=raw,unit=1,file=/tmp/plainos-vars-$NAME.fd \
        "$@" \
        -device virtio-net-device,netdev=n0 -netdev user,id=n0 \
        -nographic -semihosting-config enable=on,target=native \
        >"$LOG" 2>&1
    rc=$?
    echo "QEMU 退出码: $rc"
    for mark in "plainkernel UEFI loader" "loader: jumping to kernel" "hello world" "g12 ok"; do
        if grep -qF "$mark" "$LOG"; then echo "  [OK] $mark"; else echo "  [缺失] $mark"; fail=1; fi
    done
    if [ "$rc" -ne 0 ]; then fail=1; fi
}

# ISO：CD-ROM
cp "$DIST/plainos-v0.01-aarch64.iso" /tmp/plainos-test.iso
test_boot iso -drive file=/tmp/plainos-test.iso,format=raw,if=none,id=cd0 -device virtio-scsi-device -device scsi-cd,drive=cd0

# qcow2：磁盘
cp "$DIST/plainos-v0.01-aarch64.qcow2" /tmp/plainos-test.qcow2
test_boot qcow2 -drive file=/tmp/plainos-test.qcow2,format=qcow2,if=none,id=hd0 -device virtio-blk-device,drive=hd0

if [ "$fail" -eq 0 ]; then echo "ISO + qcow2 UEFI 启动：通过"; exit 0; fi
echo "ISO / qcow2 启动：未通过"
exit 1

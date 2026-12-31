#!/bin/sh
# 用 QEMU + edk2 aarch64 UEFI 固件启动 PlainOS 镜像（UEFI 可引导验证）。
set -u

ROOT=/mnt/d/plain
DIST=$ROOT/dist
DISK=$DIST/plainos-v0.01-aarch64.img
LOG=$ROOT/logs/image-boot.log
RUNLOG=$ROOT/logs/image-run.log
FW=/usr/share/qemu/edk2-aarch64-code.fd
VARS=/usr/share/qemu/edk2-arm-vars.fd
mkdir -p "$ROOT/logs"

if [ ! -f "$DISK" ]; then echo "缺镜像：$DISK"; exit 1; fi

# 用副本启动（G12 的 pfs 测试可能格式化磁盘，不要破坏 dist 里的镜像）
TESTDISK=/tmp/plainos-boot-test.img
VARSCOPY=/tmp/plainos-vars.fd
cp "$DISK" "$TESTDISK"
cp "$VARS" "$VARSCOPY"

echo "--- QEMU UEFI 启动 PlainOS 镜像 ---"
( sleep 12; printf Z ) | timeout 120 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 256M \
    -smp 2 \
    -drive if=pflash,format=raw,unit=0,readonly=on,file="$FW" \
    -drive if=pflash,format=raw,unit=1,file="$VARSCOPY" \
    -drive file="$TESTDISK",format=raw,if=none,id=hd0 \
    -device virtio-blk-device,drive=hd0 \
    -device virtio-net-device,netdev=n0 \
    -netdev user,id=n0 \
    -nographic \
    -semihosting-config enable=on,target=native \
    >"$LOG" 2>&1
rc=$?

echo "QEMU 退出码: $rc"
echo "--- 关键标记 ---"
fail=0
for mark in "plainkernel UEFI loader" "loader: opened" "loader: jumping to kernel" "hello world" "g12 ok"; do
    if grep -qF "$mark" "$LOG"; then echo "  [OK] $mark"; else echo "  [缺失] $mark"; fail=1; fi
done
echo "--- 日志最后 25 行 ---"
tail -n 25 "$LOG"
if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then echo "UEFI 镜像启动：通过"; exit 0; fi
echo "UEFI 镜像启动：未通过"
exit 1

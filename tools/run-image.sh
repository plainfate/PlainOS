#!/bin/sh
# G22：用 QEMU + edk2 aarch64 UEFI 固件启动 PlainOS 镜像（shell 版）。
# 启动后通过串口（stdin）发命令：ls / → apk add zlib → ls /usr/lib → exit。
# 连续启动两次，第二次复用同一块数据盘 —— 验证 apk 装的东西重启后还在。
set -u

ROOT=/mnt/d/plain
DIST=$ROOT/dist
DISK=$DIST/plainos-v0.01-aarch64.img
DATA=$DIST/plainos-v0.01-aarch64-data.img
LOG=$ROOT/logs/image-boot.log
LOG2=$ROOT/logs/image-boot2.log
FW=/usr/share/qemu/edk2-aarch64-code.fd
VARS=/usr/share/qemu/edk2-arm-vars.fd
mkdir -p "$ROOT/logs"

if [ ! -f "$DISK" ]; then echo "缺镜像：$DISK"; exit 1; fi
if [ ! -f "$DATA" ]; then echo "缺数据盘：$DATA"; exit 1; fi

TESTDISK=/tmp/plainos-boot-test.img
TESTDATA=/tmp/plainos-boot-data.img
VARSCOPY=/tmp/plainos-vars.fd
cp "$DISK" "$TESTDISK"
cp "$DATA" "$TESTDATA"
cp "$VARS" "$VARSCOPY"

# 一次启动：$1 = 日志文件；$2 = 命令脚本（每行 sleep N / printf 命令 交替）
boot_once() {
    LOGF=$1
    MODE=$2
    if [ "$MODE" = "install" ]; then
        (
            sleep 14
            printf 'echo IMAGE-SHELL-READY\n'
            sleep 1
            printf 'ls /\n'
            sleep 2
            printf 'apk add zlib\n'
            sleep 70
            printf 'ls /usr/lib\n'
            sleep 3
            printf 'exit\n'
            sleep 3
        ) | timeout 260 qemu-system-aarch64 \
            -machine virt -cpu cortex-a72 -m 256M -smp 2 \
            -drive if=pflash,format=raw,unit=0,readonly=on,file="$FW" \
            -drive if=pflash,format=raw,unit=1,file="$VARSCOPY" \
            -drive file="$TESTDISK",format=raw,if=none,id=hd0 \
            -device virtio-blk-device,drive=hd0 \
            -drive file="$TESTDATA",format=raw,if=none,id=hd1 \
            -device virtio-blk-device,drive=hd1 \
            -device virtio-net-device,netdev=n0 \
            -netdev user,id=n0 \
            -nographic -semihosting-config enable=on,target=native \
            >"$LOGF" 2>&1
    else
        (
            sleep 14
            printf 'ls /usr/lib\n'
            sleep 2
            printf 'echo SECOND-BOOT-DONE\n'
            sleep 1
            printf 'exit\n'
            sleep 3
        ) | timeout 120 qemu-system-aarch64 \
            -machine virt -cpu cortex-a72 -m 256M -smp 2 \
            -drive if=pflash,format=raw,unit=0,readonly=on,file="$FW" \
            -drive if=pflash,format=raw,unit=1,file="$VARSCOPY" \
            -drive file="$TESTDISK",format=raw,if=none,id=hd0 \
            -device virtio-blk-device,drive=hd0 \
            -drive file="$TESTDATA",format=raw,if=none,id=hd1 \
            -device virtio-blk-device,drive=hd1 \
            -device virtio-net-device,netdev=n0 \
            -netdev user,id=n0 \
            -nographic -semihosting-config enable=on,target=native \
            >"$LOGF" 2>&1
    fi
}

echo "--- 第 1 次 UEFI 启动（装 zlib，退出时存盘）---"
boot_once "$LOG" install
rc=$?
echo "QEMU 第 1 次退出码: $rc"
echo "--- 第 2 次 UEFI 启动（同一数据盘，看上次装的还在不在）---"
boot_once "$LOG2" check
rc2=$?
echo "QEMU 第 2 次退出码: $rc2"

echo "--- 关键标记（第 1 次）---"
fail=0
for mark in "plainkernel UEFI loader" "loader: opened" "loader: jumping to kernel" \
            "PlainOS v0.01 (aarch64) - plainkernel" "IMAGE-SHELL-READY" \
            "Installing musl" "Installing zlib" "OK: 836 KiB in 2 packages" \
            "libz.so.1.4" "shell: exit, saving state" "persist: saved "; do
    if grep -qF "$mark" "$LOG"; then echo "  [OK] $mark"; else echo "  [缺失] $mark"; fail=1; fi
done
echo "--- 关键标记（第 2 次：持久化）---"
for mark in "persist: loaded " "libz.so.1" "libz.so.1.4" "SECOND-BOOT-DONE" "shell: exit, saving state"; do
    if grep -qF "$mark" "$LOG2"; then echo "  [OK] $mark"; else echo "  [缺失] $mark"; fail=1; fi
done
echo "--- 反向检查 ---"
for bad in "kernel panic" "user task fault" "FAILED" "certificate not trusted"; do
    for lg in "$LOG" "$LOG2"; do
        if grep -qF "$bad" "$lg"; then echo "  [意外出现] $bad in $lg"; fail=1; fi
    done
done
echo "--- 第 2 次日志最后 12 行（去掉系统调用行）---"
grep -v '^linux: syscall' "$LOG2" | tail -n 12
if [ "$rc" -eq 0 ] && [ "$rc2" -eq 0 ] && [ "$fail" -eq 0 ]; then
    echo "UEFI 镜像启动（shell 模式 + 持久化）：通过"; exit 0
fi
echo "UEFI 镜像启动（shell 模式 + 持久化）：未通过"
exit 1

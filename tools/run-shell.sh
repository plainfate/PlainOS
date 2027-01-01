#!/bin/sh
# G22 验收：发行镜像版内核（feature shell）—— 开机直接进 busybox shell。
# 通过 stdin 给 QEMU 的串口发命令：先看 ls /，再 apk add zlib，最后 exit 关机。
set -u

ROOT=/mnt/d/plain
KERNEL=$ROOT/target/plainkernel-shell.elf
LOG=$ROOT/logs/shell-qemu.log
RUNLOG=$ROOT/logs/shell-run.log
DISK=/tmp/shell-disk.img
mkdir -p "$ROOT/logs"

if [ ! -f "$KERNEL" ]; then
    echo "找不到 shell 版内核：$KERNEL（先跑 tools/build-kernel-shell.sh）"
    exit 1
fi

: >"$RUNLOG"
say() {
    echo "$1"
    echo "$1" >>"$RUNLOG"
}

dd if=/dev/zero of="$DISK" bs=1M count=16 2>/dev/null

say "--- 启动 shell 版内核（-kernel target/plainkernel-shell.elf）---"
(
    sleep 6
    printf 'echo SHELL-READY\n'
    sleep 1
    printf 'ls /\n'
    sleep 2
    printf 'apk add zlib\n'
    sleep 45
    printf 'ls /usr/lib\n'
    sleep 2
    printf 'apk add which\n'
    sleep 30
    printf '/usr/bin/which ls\n'
    sleep 3
    printf 'echo WHICH-DONE\n'
    sleep 1
    printf 'exit\n'
    sleep 3
) | timeout 260 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 128M \
    -smp 2 \
    -device virtio-net-device,netdev=n0 \
    -netdev user,id=n0 \
    -drive file="$DISK",if=none,id=hd0,format=raw \
    -device virtio-blk-device,drive=hd0 \
    -nographic \
    -semihosting-config enable=on,target=native \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?
say "QEMU 退出码: $rc"

fail=0
say "--- shell 标记 ---"
for mark in "PlainOS v0.01 (aarch64) - plainkernel" "SHELL-READY" "Installing musl" "Installing zlib" "OK: 836 KiB in 2 packages" "libz.so.1.4" "Installing which" "WHICH-DONE" "shell: exit, saving state"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 反向检查 ---"
for bad in "kernel panic" "FAILED" "user task fault"; do
    if grep -qF "$bad" "$LOG"; then
        say "  [意外出现] $bad"
        fail=1
    fi
done
say "  （反向检查完成）"

say "--- shell 日志（非系统调用行）---"
grep -v '^linux: syscall' "$LOG" | tail -n 30 >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "shell 模式验收：通过"
    exit 0
fi
say "shell 模式验收：未通过"
grep -v '^linux: syscall' "$LOG" | tail -n 40
exit 1

#!/bin/sh
# G12 验收：用户态 virtio-blk 驱动 + 持久化文件系统 PLAINFS1。
# 同一块磁盘镜像跑两次 QEMU：第一次格式化并写入 hello.txt，第二次读回验证数据还在。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
DISK=/mnt/d/plain/logs/g12-disk.img
LOG1=/mnt/d/plain/logs/g12-qemu-1.log
LOG2=/mnt/d/plain/logs/g12-qemu-2.log
RUNLOG=/mnt/d/plain/logs/g12-run.log
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL"
    echo "请先运行 tools/build-kernel-arm64.sh"
    exit 1
fi

stale=0
for f in /mnt/d/plain/kernel-arm64/src/*.rs /mnt/d/plain/kernel-arm64/src/mm/*.rs \
         /mnt/d/plain/kernel-arm64/build.rs /mnt/d/plain/kernel-arm64/Cargo.toml \
         /mnt/d/plain/kernel-arm64/linker.ld /mnt/d/plain/Cargo.toml /mnt/d/plain/Cargo.lock \
         /mnt/d/plain/.cargo/config.toml /mnt/d/plain/user/pfs/src/main.rs \
         /mnt/d/plain/user/pfs/Cargo.toml /mnt/d/plain/user/pfs/build.rs \
         /mnt/d/plain/user/user.ld /mnt/d/plain/libuser/src/lib.rs \
         /mnt/d/plain/vendor/busybox.dynamic /mnt/d/plain/vendor/ld-musl-aarch64.so.1 \
         /mnt/d/plain/tools/build-kernel-arm64.sh; do
    if [ -f "$f" ] && [ "$f" -nt "$KERNEL" ]; then
        echo "产物已过期：$f 比内核产物新"
        stale=1
    fi
done
if [ "$stale" -ne 0 ]; then
    echo "请先运行 tools/build-kernel-arm64.sh"
    exit 1
fi

: >"$RUNLOG"
say() {
    echo "$1"
    echo "$1" >>"$RUNLOG"
}

say "--- 准备磁盘镜像（1 MiB，全 0）---"
dd if=/dev/zero of="$DISK" bs=1024 count=1024 2>/dev/null
say "磁盘镜像: $DISK ($(ls -l "$DISK" | awk '{print $5}') 字节)"
say "内核产物 sha256: $(sha256sum "$KERNEL" | cut -d' ' -f1)"

run_qemu() {
    LOG=$1
    ( sleep 3; printf Z ) | timeout 90 qemu-system-aarch64 \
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
}

say "--- 第一次启动 QEMU（G12：格式化 + 写入）---"
run_qemu "$LOG1"
rc1=$?
say "QEMU 第 1 次退出码: $rc1"
say "--- 第二次启动 QEMU（G12：读回）---"
run_qemu "$LOG2"
rc2=$?
say "QEMU 第 2 次退出码: $rc2"

fail=0
say "--- 第 1 次启动：G12 标记 ---"
for mark in "g12: pfs started" "pfs: up" "pfs: virtio-blk device found" \
            "pfs: formatting disk" "pfs: formatted" "pfs: wrote hello.txt" \
            "pfs: exit" "g12 ok"; do
    if grep -qF "$mark" "$LOG1"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 第 2 次启动：G12 标记（持久化） ---"
for mark in "g12: pfs started" "pfs: found existing filesystem" \
            "pfs: read hello from PLAINFS1" "pfs: persisted ok" \
            "pfs: exit" "g12 ok"; do
    if grep -qF "$mark" "$LOG2"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 第 2 次启动：G1–G11 关键标记不回归 ---"
for mark in "hello world" "g2 ok" "g3 ok" "g4 ok" "g5 ok" "g6 ok" "g7 ok" \
            "g9 ok" "g10 ok" "g11 ok" "hello from linux"; do
    if grep -qF "$mark" "$LOG2"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done
if grep -qxF "HELLO" "$LOG2"; then
    say "  [OK] G11 管道命令输出 HELLO"
else
    say "  [缺失] G11 管道命令输出"
    fail=1
fi

say "--- 反向检查：不应出现故障标记 ---"
for bad in "kernel panic" "unexpected" "FAILED" "user task fault" "pfs: block request timeout" "pfs: content mismatch"; do
    for lg in "$LOG1" "$LOG2"; do
        if grep -qF "$bad" "$lg"; then
            say "  [意外出现] $bad in $lg"
            fail=1
        fi
    done
done
say "  （反向检查完成）"

say "--- 第 2 次启动的内核输出（G12 相关） ---"
grep -E "g12|pfs:" "$LOG2" >>"$RUNLOG"

if [ "$rc1" -eq 0 ] && [ "$rc2" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G12 验收：通过"
    exit 0
fi
say "G12 验收：未通过"
say "--- 第 1 次日志最后 30 行 ---"
tail -n 30 "$LOG1" >>"$RUNLOG"
say "--- 第 2 次日志最后 30 行 ---"
tail -n 30 "$LOG2" >>"$RUNLOG"
exit 1

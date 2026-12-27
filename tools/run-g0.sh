#!/bin/sh
# 在 QEMU virt (aarch64) 上运行 plainkernel，做 G0 的最小启动冒烟检查并保存日志。
# G0 的验收标准（docs/DEVELOPMENT.md）：日志出现 `hello world`，退出码 0。
# G1 起内核输出更多标记；本脚本仍可作为“能启动”的冒烟测试，但正式验收用 run-g1.sh。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
LOG=/mnt/d/plain/logs/g0-qemu.log
RUNLOG=/mnt/d/plain/logs/g0-run.log
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL"
    echo "请先运行 tools/build-kernel-arm64.sh"
    exit 1
fi

# 防止跑旧二进制：源码或链接脚本比内核产物新时拒绝运行
stale=0
for f in /mnt/d/plain/kernel-arm64/src/main.rs /mnt/d/plain/kernel-arm64/src/console.rs \
         /mnt/d/plain/kernel-arm64/src/trap.rs /mnt/d/plain/kernel-arm64/src/gic.rs \
         /mnt/d/plain/kernel-arm64/src/timer.rs /mnt/d/plain/kernel-arm64/src/mm/mod.rs \
         /mnt/d/plain/kernel-arm64/src/mm/pagetable.rs \
         /mnt/d/plain/kernel-arm64/Cargo.toml /mnt/d/plain/kernel-arm64/linker.ld \
         /mnt/d/plain/Cargo.toml /mnt/d/plain/Cargo.lock \
         /mnt/d/plain/.cargo/config.toml /mnt/d/plain/plainmm/src/frame.rs \
         /mnt/d/plain/plainmm/src/lib.rs /mnt/d/plain/tools/build-kernel-arm64.sh; do
    if [ "$f" -nt "$KERNEL" ]; then
        echo "产物已过期：$f 比内核产物新"
        stale=1
    fi
done
if [ "$stale" -ne 0 ]; then
    echo "请先运行 tools/build-kernel-arm64.sh"
    exit 1
fi

# 验收日志：保存本次运行的完整判定结果（含退出码）
: >"$RUNLOG"
say() {
    echo "$1"
    echo "$1" >>"$RUNLOG"
}

say "--- 启动 QEMU（G0，arm64）---"
say "内核产物 sha256: $(sha256sum "$KERNEL" | cut -d' ' -f1)"
timeout 30 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 128M \
    -smp 1 \
    -nographic \
    -semihosting-config enable=on,target=native \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?

say "QEMU 退出码: $rc"
say "--- 检查启动标记 ---"
fail=0
for mark in "hello world"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 反向检查：不应出现故障标记 ---"
for bad in "kernel panic" "unexpected"; do
    if grep -qF "$bad" "$LOG"; then
        say "  [意外出现] $bad"
        fail=1
    else
        say "  [未出现，正常] $bad"
    fi
done

say "--- 内核输出 ---"
grep -E "hello world|plainkernel: arm64|g0 ok|kernel panic" "$LOG" >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G0 验收：通过"
    exit 0
fi
say "G0 验收：未通过"
say "--- 日志最后 20 行 ---"
tail -n 20 "$LOG" >>"$RUNLOG"
exit 1

#!/bin/sh
# 在 QEMU virt (RV64) 上运行 plainkernel M1，检查各阶段标记并保存日志。
set -u

KERNEL=/mnt/d/plain/target/riscv64gc-unknown-none-elf/release/plainkernel
LOG=/mnt/d/plain/logs/m1-qemu.log
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL"
    echo "请先运行 tools/build-kernel.sh"
    exit 1
fi

echo "--- 启动 QEMU（M1）---"
timeout 30 qemu-system-riscv64 \
    -machine virt \
    -m 128M \
    -smp 1 \
    -bios default \
    -nographic \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?

echo "QEMU 退出码: $rc"
echo "--- 检查启动标记 ---"
fail=0
for mark in "hello world" "frame allocator: initialized" "frame allocator: selftest ok" \
            "trap vector: installed" "paging: enabled (Sv39)" "trap: breakpoint ok" \
            "trap: page fault caught" "page fault test: ok" "m1 ok"; do
    if grep -qF "$mark" "$LOG"; then
        echo "  [OK] $mark"
    else
        echo "  [缺失] $mark"
        fail=1
    fi
done

echo "--- 反向检查：不应出现故障标记 ---"
for bad in "trap: unexpected" "kernel panic" "page fault test: FAILED"; do
    if grep -qF "$bad" "$LOG"; then
        echo "  [意外出现] $bad"
        fail=1
    else
        echo "  [未出现，正常] $bad"
    fi
done

echo "--- 内核输出 ---"
grep -E "hello world|frame allocator|trap vector|paging|trap:|page fault test|m1 ok|kernel panic" "$LOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    echo "M1 验收：通过"
    exit 0
fi
echo "M1 验收：未通过"
echo "--- 日志最后 20 行 ---"
tail -n 20 "$LOG"
exit 1

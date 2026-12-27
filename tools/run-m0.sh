#!/bin/sh
# 在 QEMU virt (RV64) 上运行 plainkernel M0，并保存启动日志。
set -u

KERNEL=/mnt/d/plain/target/riscv64gc-unknown-none-elf/release/plainkernel
LOG=/mnt/d/plain/logs/m0-qemu.log
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL"
    echo "请先运行 tools/build-kernel.sh"
    exit 1
fi

echo "--- 启动 QEMU ---"
# -machine virt: QEMU 的 RISC-V 虚拟平台
# -m 128M: 初始建议内存，待后续阶段验证调整
# -smp 1: 第一版单核
# -bios default: 使用 QEMU 自带的 OpenSBI 固件
# -nographic: 串口直连终端，不开图形窗口
timeout 30 qemu-system-riscv64 \
    -machine virt \
    -m 128M \
    -smp 1 \
    -bios default \
    -nographic \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?

echo "QEMU 退出码: $rc"
echo "--- 日志中的启动标记 ---"
grep -n "hello world" "$LOG" || echo "没有找到 hello world"
echo "--- 日志最后 8 行 ---"
tail -n 8 "$LOG"

if [ "$rc" -eq 0 ] && grep -q "hello world" "$LOG"; then
    echo "M0 验收：通过"
    exit 0
fi
echo "M0 验收：未通过"
exit 1

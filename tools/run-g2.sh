#!/bin/sh
# 在 QEMU virt (aarch64) 上运行 plainkernel G2，检查各阶段标记并保存日志。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
LOG=/mnt/d/plain/logs/g2-qemu.log
RUNLOG=/mnt/d/plain/logs/g2-run.log
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL"
    echo "请先运行 tools/build-kernel-arm64.sh"
    exit 1
fi

# 防止跑旧二进制：源码或链接脚本比内核产物新时拒绝运行
stale=0
for f in /mnt/d/plain/kernel-arm64/src/*.rs /mnt/d/plain/kernel-arm64/src/mm/*.rs \
         /mnt/d/plain/kernel-arm64/build.rs /mnt/d/plain/kernel-arm64/Cargo.toml \
         /mnt/d/plain/kernel-arm64/linker.ld /mnt/d/plain/Cargo.toml /mnt/d/plain/Cargo.lock \
         /mnt/d/plain/.cargo/config.toml /mnt/d/plain/plainmm/src/frame.rs \
         /mnt/d/plain/plainmm/src/lib.rs /mnt/d/plain/libuser/src/lib.rs \
         /mnt/d/plain/libuser/Cargo.toml \
         /mnt/d/plain/user/user.ld /mnt/d/plain/user/hello-a/src/main.rs \
         /mnt/d/plain/user/hello-b/src/main.rs \
         /mnt/d/plain/user/hello-a/Cargo.toml /mnt/d/plain/user/hello-b/Cargo.toml \
         /mnt/d/plain/user/hello-a/build.rs /mnt/d/plain/user/hello-b/build.rs \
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

say "--- 启动 QEMU（G2，arm64）---"
say "内核产物 sha256: $(sha256sum "$KERNEL" | cut -d' ' -f1)"
timeout 40 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 128M \
    -smp 1 \
    -nographic \
    -semihosting-config enable=on,target=native \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?

say "QEMU 退出码: $rc"
say "--- 检查标记 ---"
fail=0
for mark in "hello world" "frame allocator: initialized" "frame allocator: selftest ok" \
            "trap vector: installed" "paging: enabled (arm64, 4KiB, 4-level)" \
            "trap: breakpoint ok" "trap: page fault caught" "page fault test: ok" \
            "wx: text write blocked" "timer: irq ok" "g1 ok" \
            "tasks: created 2 user tasks" "tasks: switching to user mode" \
            "user A: hello" "user B: hello" "user A: exit" "user B: exit" \
            "all user tasks exited" "g2 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 反向检查：不应出现故障标记 ---"
for bad in "kernel panic" "unexpected" "FAILED" "user panic" "user task fault"; do
    if grep -qF "$bad" "$LOG"; then
        say "  [意外出现] $bad"
        fail=1
    else
        say "  [未出现，正常] $bad"
    fi
done

say "--- 检查用户程序输出次数 ---"
for pat in "user A: hello" "user B: hello"; do
    n=$(grep -cF "$pat" "$LOG")
    say "  $pat 出现 $n 次"
    if [ "$n" -ne 3 ]; then
        say "  [次数不对，期望 3]"
        fail=1
    fi
done

say "--- 内核输出 ---"
grep -E "hello world|plainkernel: arm64|boot exception level|frame allocator|trap vector|paging|trap:|page fault test|wx:|timer:|g1 ok|task|user |context switches|all user tasks|g2 ok|kernel panic|unexpected|FAILED" "$LOG" >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G2 验收：通过"
    exit 0
fi
say "G2 验收：未通过"
say "--- 日志最后 40 行 ---"
tail -n 40 "$LOG" >>"$RUNLOG"
exit 1

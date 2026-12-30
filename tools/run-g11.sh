#!/bin/sh
# 在 QEMU virt (aarch64) 上运行 plainkernel G11（Linux 兼容层 · busybox / shell），检查标记并保存日志。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
LOG=/mnt/d/plain/logs/g11-qemu.log
RUNLOG=/mnt/d/plain/logs/g11-run.log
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
         /mnt/d/plain/.cargo/config.toml /mnt/d/plain/plainmm/src/frame.rs \
         /mnt/d/plain/plainmm/src/lib.rs /mnt/d/plain/plainmm/src/paging.rs \
         /mnt/d/plain/plainmm/Cargo.toml /mnt/d/plain/libuser/src/lib.rs \
         /mnt/d/plain/user/notify-bad/src/main.rs \
         /mnt/d/plain/user/notify-bad/Cargo.toml /mnt/d/plain/user/notify-bad/build.rs \
         /mnt/d/plain/user/netd/src/main.rs /mnt/d/plain/user/net-alive/src/main.rs \
         /mnt/d/plain/user/netd/Cargo.toml /mnt/d/plain/user/net-alive/Cargo.toml \
         /mnt/d/plain/user/netd/build.rs /mnt/d/plain/user/net-alive/build.rs \
         /mnt/d/plain/kernel-arm64/src/linux.rs /mnt/d/plain/user/linux-hello/src/main.rs \
         /mnt/d/plain/user/linux-hello/Cargo.toml \
         /mnt/d/plain/target/aarch64-unknown-linux-musl/release/linux-hello.stripped \
         /mnt/d/plain/tools/build-linux-hello.sh /mnt/d/plain/tools/g10-strip.sh \
         /mnt/d/plain/vendor/busybox.static /mnt/d/plain/vendor/busybox.dynamic \
         /mnt/d/plain/vendor/ld-musl-aarch64.so.1 \
         /mnt/d/plain/tools/g11-fetch-busybox.sh \
         /mnt/d/plain/libuser/Cargo.toml /mnt/d/plain/user/user.ld \
         /mnt/d/plain/user/hello-a/src/main.rs /mnt/d/plain/user/hello-b/src/main.rs \
         /mnt/d/plain/user/ipc-a/src/main.rs /mnt/d/plain/user/ipc-b/src/main.rs \
         /mnt/d/plain/user/hello-a/Cargo.toml /mnt/d/plain/user/hello-b/Cargo.toml \
         /mnt/d/plain/user/ipc-a/Cargo.toml /mnt/d/plain/user/ipc-b/Cargo.toml \
         /mnt/d/plain/user/hello-a/build.rs /mnt/d/plain/user/hello-b/build.rs \
         /mnt/d/plain/user/ipc-a/build.rs /mnt/d/plain/user/ipc-b/build.rs \
         /mnt/d/plain/user/seriald/src/main.rs /mnt/d/plain/user/serial-client/src/main.rs \
         /mnt/d/plain/user/seriald/Cargo.toml /mnt/d/plain/user/serial-client/Cargo.toml \
         /mnt/d/plain/user/seriald/build.rs /mnt/d/plain/user/serial-client/build.rs \
         /mnt/d/plain/user/memfs/src/main.rs /mnt/d/plain/user/memfs-client/src/main.rs \
         /mnt/d/plain/user/memfs/Cargo.toml /mnt/d/plain/user/memfs-client/Cargo.toml \
         /mnt/d/plain/user/memfs/build.rs /mnt/d/plain/user/memfs-client/build.rs \
         /mnt/d/plain/user/notify-sender/src/main.rs /mnt/d/plain/user/notify-waiter/src/main.rs \
         /mnt/d/plain/user/prio/src/main.rs \
         /mnt/d/plain/user/notify-sender/Cargo.toml /mnt/d/plain/user/notify-waiter/Cargo.toml \
         /mnt/d/plain/user/prio/Cargo.toml \
         /mnt/d/plain/user/notify-sender/build.rs /mnt/d/plain/user/notify-waiter/build.rs \
         /mnt/d/plain/user/prio/build.rs \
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

say "--- 启动 QEMU（G11，arm64，-smp 2 + virtio-net）---"
say "内核产物 sha256: $(sha256sum "$KERNEL" | cut -d' ' -f1)"
( sleep 3; printf Z ) | timeout 40 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 128M \
    -smp 2 \
    -device virtio-net-device,netdev=n0 \
    -netdev user,id=n0 \
    -nographic \
    -semihosting-config enable=on,target=native \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?

say "QEMU 退出码: $rc"
say "--- 检查 G1/G2 旧标记（不回归） ---"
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

say "--- 检查 G3 标记 ---"
for mark in "ipc: endpoints created; ipc tasks started" \
            "ipc A: got pong" "ipc B: got ping" "ipc B: replied pong" \
            "ipc A: invalid handle ok" "ipc A: invalid length ok" \
            "ipc A: timeout ok" "ipc A: peer closed ok" \
            "ipc A: handle dup/close ok" "ipc A: bad pointer ok" \
            "ipc A: permission denied ok" "ipc A: rights enlarge denied ok" \
            "ipc A: double close ok" "ipc B: got ep2 message" \
            "ipc A: exit" "ipc B: exit" \
            "all ipc tasks exited" "g3 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G4 标记 ---"
for mark in "g4: seriald and client started" "seriald: up" \
            "serial-client: wrote hi" "serial-client: got Z from uart irq" \
            "serial-client: asked seriald to exit" "seriald: exit" \
            "serial-client: seriald gone ok" "serial-client: exit" \
            "g4 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G5 标记 ---"
for mark in "g5: memfs and client started" "memfs: up" \
            "memfs-client: create+write ok" "memfs-client: read back ok" \
            "memfs-client: overwrite ok" "memfs-client: list ok" \
            "memfs-client: delete ok" "memfs-client: deleted file not found ok" \
            "memfs-client: long name rejected ok" "memfs-client: big data rejected ok" \
            "memfs-client: asked memfs to exit" "memfs: exit" \
            "memfs-client: memfs gone ok" "memfs-client: exit" "g5 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G6 标记 ---"
for mark in "g6: notify tasks started" "notify-sender: sent 3" \
            "notify-waiter: got 3" "notify-waiter: timeout ok" \
            "notify-waiter: exit" "notify ok" \
            "notify-bad: invalid handle signal ok" "notify-bad: invalid handle wait ok" \
            "notify-bad: permission denied ok" "notify-bad: rights enlarge denied ok" \
            "notify-bad: bad priority rejected ok" "notify-bad: bad policy rejected ok" \
            "notify-bad: default priority ok" "notify-bad: closed handle rejected ok" \
            "notify-bad: exit" \
            "g6: priority policy started" "prio: 5" "prio: 3" "prio: 1" "g6 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 优先级顺序检查（Priority 策略应按 5 → 3 → 1 运行） ---"
l5=$(grep -nF "prio: 5" "$LOG" | head -1 | cut -d: -f1)
l3=$(grep -nF "prio: 3" "$LOG" | head -1 | cut -d: -f1)
l1=$(grep -nF "prio: 1" "$LOG" | head -1 | cut -d: -f1)
if [ -n "$l5" ] && [ -n "$l3" ] && [ -n "$l1" ] && [ "$l5" -lt "$l3" ] && [ "$l3" -lt "$l1" ]; then
    say "  [OK] 顺序 5 → 3 → 1（行号 $l5 < $l3 < $l1）"
else
    say "  [顺序不对] 5=$l5 3=$l3 1=$l1"
    fail=1
fi

say "--- 检查 G7 标记 ---"
for mark in "g7: starting secondary core" "core 1: up" \
            "g7: core 1 ticks =" "g7 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G9 标记 ---"
for mark in "g9: netd started" "netd: up" "netd: virtio-net device found" \
            "netd: virtio-mmio version 1" "netd: arp request sent" \
            "netd: got arp reply" "netd: arp reply from 10.0.2.2" \
            "netd: exit" "g9: netd exited" "g9: net-alive started" \
            "net-alive: running" "net-alive: exit" "g9 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G10 标记 ---"
for mark in "g10: linux-hello started" "task: created Linux task linux-hello" \
            "hello from linux" "g10 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G11 标记 ---"
for mark in "g11: busybox started" "task: created Linux task busybox" \
            "g11 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 检查 G11：动态 busybox 的 shell 复合命令输出（整行 + 顺序 bin → dev → etc → lib → proc → done） ---"
l1=$(grep -nxF "bin" "$LOG" | head -1 | cut -d: -f1)
l2=$(grep -nxF "dev" "$LOG" | head -1 | cut -d: -f1)
l3=$(grep -nxF "etc" "$LOG" | head -1 | cut -d: -f1)
l4=$(grep -nxF "lib" "$LOG" | head -1 | cut -d: -f1)
l5=$(grep -nxF "proc" "$LOG" | head -1 | cut -d: -f1)
l6=$(grep -nxF "done" "$LOG" | head -1 | cut -d: -f1)
if [ -n "$l1" ] && [ -n "$l2" ] && [ -n "$l3" ] && [ -n "$l4" ] && [ -n "$l5" ] && [ -n "$l6" ] \
   && [ "$l1" -lt "$l2" ] && [ "$l2" -lt "$l3" ] && [ "$l3" -lt "$l4" ] && [ "$l4" -lt "$l5" ] && [ "$l5" -lt "$l6" ]; then
    say "  [OK] shell 复合命令输出 bin → dev → etc → lib → proc → done（行号 $l1 < $l2 < $l3 < $l4 < $l5 < $l6）"
else
    say "  [缺失或顺序不对] bin=$l1 dev=$l2 etc=$l3 lib=$l4 proc=$l5 done=$l6"
    fail=1
fi

say "--- 检查 G11：fork/exec 系统调用确实被用到（clone 220 / execve 221 / wait4 260） ---"
for nr in 220 221 260; do
    if grep -qF "linux: syscall $nr " "$LOG"; then
        say "  [OK] 用到系统调用 $nr"
    else
        say "  [缺失] 系统调用 $nr 没出现"
        fail=1
    fi
done

say "--- 反向检查：不应出现故障标记 ---"
for bad in "kernel panic" "unexpected" "FAILED" "list FAILED (bad entries)" "user panic" "user task fault" "prio: unexpected"; do
    if grep -qF "$bad" "$LOG"; then
        say "  [意外出现] $bad"
        fail=1
    else
        say "  [未出现，正常] $bad"
    fi
done

say "--- 内核输出 ---"
grep -E "hello world|plainkernel: arm64|frame allocator|trap vector|paging|trap:|page fault test|wx:|timer:|g1 ok|task|user |context switches|all user tasks|g2 ok|ipc|all ipc tasks|g3 ok|kernel panic|unexpected|FAILED" "$LOG" >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G11 验收：通过"
    exit 0
fi
say "G11 验收：未通过"
say "--- 日志最后 50 行 ---"
tail -n 50 "$LOG" >>"$RUNLOG"
exit 1

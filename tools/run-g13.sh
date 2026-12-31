#!/bin/sh
# G13–G21 验收：内核 TCP/IP + socket + DNS + ramfs + apk 联网装软件 + 持久化。
#
# 第一次启动：G1–G19 全流程（apk add zlib 走 https 镜像、验签），退出前把 ramfs 存盘。
# 第二次启动：同一块持久化盘再开机，G20 检查 /usr/lib 里上次装的 libz 还在（PERSIST-OK）。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
LOG=/mnt/d/plain/logs/g13-qemu.log
LOG2=/mnt/d/plain/logs/g13-persist.log
RUNLOG=/mnt/d/plain/logs/g13-run.log
WWW=/tmp/g13-www
PORT=18080
PERSIST=/tmp/g13-persist.img
mkdir -p /mnt/d/plain/logs

if [ ! -f "$KERNEL" ]; then
    echo "找不到内核产物：$KERNEL（先跑 tools/build-kernel-arm64.sh）"
    exit 1
fi

: >"$RUNLOG"
say() {
    echo "$1"
    echo "$1" >>"$RUNLOG"
}

# 准备宿主 HTTP 服务（两次启动期间保持存活）
rm -rf "$WWW"
mkdir -p "$WWW"
printf 'hello from host http server\n' > "$WWW/hello.txt"
(cd "$WWW" && python3 -m http.server "$PORT" --bind 0.0.0.0 >/dev/null 2>&1) &
HTTPD=$!
sleep 1
say "宿主 HTTP 服务: 127.0.0.1:$PORT (pid $HTTPD)，内容 hello.txt"
curl -sS --max-time 5 "http://127.0.0.1:$PORT/hello.txt" | head -1 >>"$RUNLOG"

# G12 的 pfs 会格式化第一块盘：用临时盘，不碰 logs/g12-disk.img
dd if=/dev/zero of=/tmp/g13-disk.img bs=1024 count=1024 2>/dev/null
# 持久化盘（16 MiB）：第一次启动全新，第二次沿用同一文件
dd if=/dev/zero of="$PERSIST" bs=1M count=16 2>/dev/null

run_qemu() {
    LOGF=$1
    ( sleep 3; printf Z ) | timeout 300 qemu-system-aarch64 \
        -machine virt \
        -cpu cortex-a72 \
        -m 128M \
        -smp 2 \
        -device virtio-net-device,netdev=n0 \
        -netdev user,id=n0 \
        -drive file=/tmp/g13-disk.img,if=none,id=hd0,format=raw \
        -device virtio-blk-device,drive=hd0 \
        -drive file="$PERSIST",if=none,id=hd1,format=raw \
        -device virtio-blk-device,drive=hd1 \
        -nographic \
        -semihosting-config enable=on,target=native \
        -kernel "$KERNEL" >"$LOGF" 2>&1
}

say "--- 第一次启动（G1–G19：apk add zlib 走 https + 验签，退出前存盘）---"
run_qemu "$LOG"
rc=$?
say "QEMU 第 1 次退出码: $rc"

say "--- 第二次启动（G20：同一持久化盘，看上次装的文件还在不在）---"
run_qemu "$LOG2"
rc2=$?
say "QEMU 第 2 次退出码: $rc2"

kill "$HTTPD" 2>/dev/null
wait "$HTTPD" 2>/dev/null

fail=0
say "--- 第 1 次启动：G13–G19 标记 ---"
for mark in "net: up, mac " "g13: net-hello started" \
            "net-hello: connecting to 10.0.2.2:18080" \
            "net-hello: connected" \
            "net-hello: request sent" \
            "hello from host http server" \
            "net-hello: done" \
            "net-hello: ok" \
            "g13 ok" \
            "g14: busybox wget started" \
            "Connecting to 10.0.2.2:18080" \
            "writing to stdout" \
            "g14 ok" \
            "g15: busybox nslookup started" \
            "Non-authoritative answer:" \
            "canonical name" \
            "g15 ok" \
            "g16: ramfs write test started" \
            "ramfs-write-ok" \
            "t.txt" \
            "g16 ok" \
            "g17: apk --version started" \
            "g17 ok" \
            "g20: persist check started" \
            "PERSIST-MISSING" \
            "g20 ok" \
            "g18: apk add zlib started" \
            "Installing musl (1.2.6-r5)" \
            "Installing zlib (1.4-r0)" \
            "OK: 836 KiB in 2 packages" \
            "g18 ok" \
            "g19: verify installed files started" \
            "https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main" \
            "libz.so.1.4" \
            "g19 ok" \
            "persist: saved "; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 第 2 次启动：持久化标记 ---"
for mark in "persist: loaded " "g20: persist check started" "PERSIST-OK" "g20 ok" "g12 ok" "g19 ok"; do
    if grep -qF "$mark" "$LOG2"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 不回归：G1–G12 关键标记（第 1 次启动）---"
for mark in "hello world" "g2 ok" "g3 ok" "g4 ok" "g5 ok" "g6 ok" "g7 ok" \
            "g9 ok" "g10 ok" "g11 ok" "g12 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done
if grep -qxF "HELLO" "$LOG"; then
    say "  [OK] G11 管道输出 HELLO"
else
    say "  [缺失] G11 管道输出"
    fail=1
fi

say "--- 反向检查 ---"
for bad in "kernel panic" "FAILED" "net-hello: connect failed" "net-hello: read failed" "net: connect error" "user task fault" "certificate not trusted" "UNTRUSTED" "untrusted repository"; do
    for lg in "$LOG" "$LOG2"; do
        if grep -qF "$bad" "$lg"; then
            say "  [意外出现] $bad in $lg"
            fail=1
        fi
    done
done
say "  （反向检查完成）"

say "--- 持久化相关输出 ---"
grep -E "^persist:|^g20|PERSIST-" "$LOG" >>"$RUNLOG"
grep -E "^persist:|^g20|PERSIST-" "$LOG2" >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$rc2" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G13 验收：通过"
    exit 0
fi
say "G13 验收：未通过"
say "--- 第 1 次日志最后 40 行 ---"
tail -n 40 "$LOG" >>"$RUNLOG"
say "--- 第 2 次日志最后 40 行 ---"
tail -n 40 "$LOG2" >>"$RUNLOG"
exit 1

#!/bin/sh
# G13 验收：内核 TCP/IP（smoltcp + virtio-net）+ Linux socket 系统调用。
# 宿主（WSL）上起一个 HTTP 服务，QEMU 里未经修改的 Linux 程序 net-hello 用
# std::net::TcpStream 访问 10.0.2.2:18080，读回 hello.txt。
set -u

KERNEL=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
LOG=/mnt/d/plain/logs/g13-qemu.log
RUNLOG=/mnt/d/plain/logs/g13-run.log
WWW=/tmp/g13-www
PORT=18080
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

# 准备宿主 HTTP 服务
rm -rf "$WWW"
mkdir -p "$WWW"
printf 'hello from host http server\n' > "$WWW/hello.txt"
(cd "$WWW" && python3 -m http.server "$PORT" --bind 0.0.0.0 >/dev/null 2>&1) &
HTTPD=$!
sleep 1
say "宿主 HTTP 服务: 127.0.0.1:$PORT (pid $HTTPD)，内容 hello.txt"
curl -sS --max-time 5 "http://127.0.0.1:$PORT/hello.txt" | head -1 >>"$RUNLOG"

# G12 的 pfs 会格式化磁盘：用临时盘，不碰 logs/g12-disk.img
dd if=/dev/zero of=/tmp/g13-disk.img bs=1024 count=1024 2>/dev/null

say "--- QEMU 启动（带 virtio-net user 网络）---"
( sleep 3; printf Z ) | timeout 300 qemu-system-aarch64 \
    -machine virt \
    -cpu cortex-a72 \
    -m 128M \
    -smp 2 \
    -device virtio-net-device,netdev=n0 \
    -netdev user,id=n0 \
    -drive file=/tmp/g13-disk.img,if=none,id=hd0,format=raw \
    -device virtio-blk-device,drive=hd0 \
    -nographic \
    -semihosting-config enable=on,target=native \
    -kernel "$KERNEL" >"$LOG" 2>&1
rc=$?
kill "$HTTPD" 2>/dev/null
wait "$HTTPD" 2>/dev/null

say "QEMU 退出码: $rc"

fail=0
say "--- G13 网络标记 ---"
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
            "hello from host http server" \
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
            "g18: apk add zlib started" \
            "Installing musl (1.2.6-r5)" \
            "Installing zlib (1.4-r0)" \
            "OK: 836 KiB in 2 packages" \
            "g18 ok" \
            "g19: verify installed files started" \
            "https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main" \
            "libz.so.1.4" \
            "g19 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 不回归：G1–G12 关键标记 ---"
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
    if grep -qF "$bad" "$LOG"; then
        say "  [意外出现] $bad"
        fail=1
    fi
done
say "  （反向检查完成）"

say "--- 内核网络相关输出 ---"
grep -E "^net:|^g13|^net-hello" "$LOG" >>"$RUNLOG"

if [ "$rc" -eq 0 ] && [ "$fail" -eq 0 ]; then
    say "G13 验收：通过"
    exit 0
fi
say "G13 验收：未通过"
say "--- 日志最后 40 行 ---"
tail -n 40 "$LOG" >>"$RUNLOG"
tail -n 40 "$LOG"
exit 1

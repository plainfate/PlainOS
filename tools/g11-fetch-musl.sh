#!/bin/sh
# G11：下载 Alpine aarch64 的 musl 包与动态 busybox，检查动态链接所需文件。
set -u
BASE=https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main
cd /tmp/alpine-aarch64
MUSL=musl-1.2.6-r5.apk
if [ ! -f "$MUSL" ]; then
    curl -sS --max-time 120 -o "$MUSL" "$BASE/aarch64/$MUSL" && echo "got $MUSL $(ls -l $MUSL | awk '{print $5}')"
fi
mkdir -p musl && tar -xzf "$MUSL" -C musl 2>/dev/null
find musl -type f -o -type l | head -20
ls -l musl/lib 2>/dev/null | head
echo "--- busybox (dynamic) ---"
BB=busybox-1.37.0-r35.apk
if [ ! -f "$BB" ]; then
    curl -sS --max-time 120 -o "$BB" "$BASE/aarch64/$BB" && echo "got $BB $(ls -l $BB | awk '{print $5}')"
fi
mkdir -p bbd && tar -xzf "$BB" -C bbd 2>/dev/null
ls -l bbd/bin 2>/dev/null | head
readelf -l bbd/bin/busybox 2>/dev/null | grep -E 'INTERP|Requesting' | head -3
readelf -d bbd/bin/busybox 2>/dev/null | grep -E 'NEEDED' | head -5

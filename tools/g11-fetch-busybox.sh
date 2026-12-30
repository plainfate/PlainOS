#!/bin/sh
# G11：下载 aarch64 busybox-static 并检查 ELF。
set -u
BASE=https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main
mkdir -p /tmp/alpine-aarch64
cd /tmp/alpine-aarch64
VER=1.37.0-r35
PKG=busybox-static-$VER.apk
if [ ! -f "$PKG" ]; then
    curl -sS --max-time 120 -o "$PKG" "$BASE/aarch64/$PKG" && echo "downloaded $(ls -l $PKG | awk '{print $5}') bytes"
fi
mkdir -p bb && tar -xzf "$PKG" -C bb 2>/dev/null
find bb -name 'busybox*' -type f | head -5
BB=$(find bb -name 'busybox' -type f | head -1)
echo "BB=$BB"
ls -l "$BB"
file "$BB" 2>/dev/null | head -2
readelf -h "$BB" | grep -E 'Type|Machine|Entry'
readelf -l "$BB" | grep -E 'INTERP|LOAD' | head -8

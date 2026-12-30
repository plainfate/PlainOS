#!/bin/sh
# G11：探测 Alpine aarch64 包仓库是否可达（清华 TUNA 镜像）。
set -u
BASE=https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main
mkdir -p /tmp/alpine-aarch64
cd /tmp/alpine-aarch64
echo "--- fetch APKINDEX (aarch64) ---"
curl -sS --max-time 60 -o APKINDEX.tar.gz "$BASE/aarch64/APKINDEX.tar.gz" && echo "got index: $(ls -l APKINDEX.tar.gz | awk '{print $5}') bytes"
echo "--- extract ---"
tar -xzf APKINDEX.tar.gz 2>/dev/null || echo "extract failed"
ls -l APKINDEX 2>/dev/null | awk '{print $5}'
echo "--- busybox / apk-tools / musl entries ---"
grep -A12 -E '^P:(busybox|busybox-static|apk-tools|musl)$' APKINDEX 2>/dev/null | grep -E '^(P|V|D|S):' | head -40

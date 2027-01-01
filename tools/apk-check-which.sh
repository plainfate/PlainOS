#!/bin/sh
# 看 which 包里有什么文件（确认路径），以及它是否只依赖 musl。
set -u
cd /tmp/alpine-aarch64
curl -sS --max-time 60 -o which.apk "http://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64/which-2.23-r0.apk" && echo "got $(ls -l which.apk | awk '{print $5}') bytes"
rm -rf /tmp/whichpkg && mkdir -p /tmp/whichpkg
tar -xzf which.apk -C /tmp/whichpkg 2>&1 | tail -1 || true
find /tmp/whichpkg -type f | head -20
echo "--- file type ---"
file /tmp/whichpkg/usr/bin/which 2>/dev/null || true

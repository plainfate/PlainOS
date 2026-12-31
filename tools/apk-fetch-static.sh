#!/bin/sh
# 下载 apk-tools-static（Alpine v3.24 aarch64）并解出 apk.static。
set -eu
cd /tmp/alpine-aarch64
BASE=http://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64
echo "--- 下载 apk-tools-static ---"
curl -sS --max-time 120 -o apk-tools-static.apk "$BASE/apk-tools-static-3.0.15-r0.apk" && echo "got $(ls -l apk-tools-static.apk | awk '{print $5}') bytes"
echo "--- 解包（apk 包 = gzip tar，含 .PKGINFO、.SIGN、apk.static）---"
rm -rf /tmp/apkstatic && mkdir -p /tmp/apkstatic
tar -xzf apk-tools-static.apk -C /tmp/apkstatic 2>&1 | tail -2 || true
ls -l /tmp/apkstatic
file /tmp/apkstatic/apk.static 2>/dev/null || true
echo "--- 宿主上跑一下版本 ---"
/tmp/apkstatic/apk.static --version 2>&1 | head -3 || true

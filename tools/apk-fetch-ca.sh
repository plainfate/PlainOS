#!/bin/sh
# 看 ca-certificates-bundle 包的内容与大小。
set -u
cd /tmp/alpine-aarch64
BASE=http://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64
echo "--- 下载 ca-certificates-bundle ---"
curl -sS --max-time 60 -o ca-certificates-bundle.apk "$BASE/ca-certificates-bundle-20261020-r0.apk" && echo "got $(ls -l ca-certificates-bundle.apk | awk '{print $5}') bytes"
rm -rf /tmp/cab && mkdir -p /tmp/cab
tar -xzf ca-certificates-bundle.apk -C /tmp/cab 2>&1 | tail -1 || true
find /tmp/cab -type f | head -10
echo "--- cert bundle size ---"
ls -l /tmp/cab/etc/ssl/certs/ca-certificates.crt 2>/dev/null || ls -lR /tmp/cab | head -20
echo "--- apk keys package? ---"
curl -sS --max-time 30 -o /tmp/alpine-aarch64/APKINDEX.tmp "$BASE/APKINDEX.tar.gz" && tar -xzf /tmp/alpine-aarch64/APKINDEX.tmp -C /tmp/alpine-aarch64 2>/dev/null || true
awk '/^P:alpine-keys$/{f=1} f&&/^(P|V|S):/{print} f&&/^$/{exit}' /tmp/alpine-aarch64/APKINDEX

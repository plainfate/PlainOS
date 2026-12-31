#!/bin/sh
# 取出 alpine-keys 的公钥和 CA 证书，复制到 vendor/。
set -u
cd /tmp/alpine-aarch64
BASE=http://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64
curl -sS --max-time 60 -o alpine-keys.apk "$BASE/alpine-keys-2.6-r0.apk" && echo "keys pkg $(ls -l alpine-keys.apk | awk '{print $5}') bytes"
rm -rf /tmp/akeys && mkdir -p /tmp/akeys
tar -xzf alpine-keys.apk -C /tmp/akeys 2>&1 | tail -1 || true
find /tmp/akeys -type f | head -20
cp /tmp/cab/etc/ssl/certs/ca-certificates.crt /mnt/d/plain/vendor/ca-certificates.crt
mkdir -p /mnt/d/plain/vendor/apk-keys
cp /tmp/akeys/etc/apk/keys/*.pub /mnt/d/plain/vendor/apk-keys/ 2>/dev/null || cp /tmp/akeys/usr/share/apk/keys/*.pub /mnt/d/plain/vendor/apk-keys/ 2>/dev/null || true
ls -l /mnt/d/plain/vendor/apk-keys/ | head -12
ls -l /mnt/d/plain/vendor/ca-certificates.crt

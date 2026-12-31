#!/bin/sh
# 看 apk-tools 及其依赖包在 Alpine aarch64 仓库里的信息。
set -u
cd /tmp/alpine-aarch64
for p in apk-tools apk-tools-static libcrypto3 libssl3 libz ca-certificates-bundle ca-certificates libapk; do
    echo "=== $p ==="
    grep -A12 -E "^P:$p\$" APKINDEX | grep -E '^(P|V|S|D):' | head -5
done

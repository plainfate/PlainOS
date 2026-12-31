#!/bin/sh
# 查 apk-tools / musl 的许可证字段。
set -u
cd /tmp/alpine-aarch64
for p in apk-tools musl; do
    echo "=== $p ==="
    awk -v pkg="$p" '
        /^P:/ { name = substr($0, 3) }
        /^L:/ { lic = substr($0, 3) }
        /^$/ { if (name == pkg) { print lic; name = "" } }
    ' APKINDEX
done

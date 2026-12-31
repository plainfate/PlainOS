#!/bin/sh
# 看 Alpine main 仓库里哪些包小、无依赖，适合做 apk add 演示。
set -u
cd /tmp/alpine-aarch64
for p in hello libcap zlib nano; do
    echo "=== $p ==="
    awk -v pkg="$p" '
        /^P:/ { name = substr($0, 3) }
        /^V:/ { ver = substr($0, 3) }
        /^S:/ { size = substr($0, 3) }
        /^D:/ { dep = substr($0, 3) }
        /^$/ { if (name == pkg) { print "V=" ver " S=" size " D=" dep; name = "" } }
    ' APKINDEX
done

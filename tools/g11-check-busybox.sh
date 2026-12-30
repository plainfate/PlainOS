#!/bin/sh
# G11：检查 busybox.static 的 ELF。
set -u
BB=/tmp/alpine-aarch64/bb/bin/busybox.static
ls -l "$BB"
file "$BB" 2>/dev/null | head -2
readelf -h "$BB" | grep -E 'Type|Machine|Entry'
readelf -l "$BB" | grep -E 'INTERP|LOAD' | head -8
echo "--- dynamic? ---"
readelf -d "$BB" 2>&1 | head -3

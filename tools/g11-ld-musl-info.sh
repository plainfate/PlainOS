#!/bin/sh
# G11：看 ld-musl 的 ELF 结构。
set -u
LD=/tmp/alpine-aarch64/musl/lib/ld-musl-aarch64.so.1
readelf -h "$LD" | grep -E 'Type|Machine|Entry'
readelf -lW "$LD" | head -22
echo "--- dynamic ---"
readelf -dW "$LD" | head -14
echo "--- busybox dyn headers ---"
readelf -lW /tmp/alpine-aarch64/bbd/bin/busybox | head -20

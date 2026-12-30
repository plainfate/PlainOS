#!/bin/sh
# G11：看 busybox.static 的程序头和动态段（static-PIE 自重定位要用的）。
set -u
BB=/tmp/alpine-aarch64/bb/bin/busybox.static
readelf -lW "$BB" | head -30
echo "--- dynamic ---"
readelf -dW "$BB" | head -30
echo "--- first bytes at entry ---"
LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
"$LLVM/llvm-objdump" -d --start-address=0x4524 --stop-address=0x4560 "$BB" | tail -20

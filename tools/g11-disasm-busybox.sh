#!/bin/sh
# G11 调试：反汇编 busybox 指定地址附近（默认 0x4714）。
set -u
LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
BB=/tmp/alpine-aarch64/bb/bin/busybox.static
A=${1:-0x4714}
"$LLVM/llvm-objdump" -d --start-address=$((A-80)) --stop-address=$((A+80)) "$BB" | tail -40

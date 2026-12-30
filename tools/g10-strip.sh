#!/bin/sh
# 给 linux-hello 做 strip 副本（减小嵌入内核的体积）。宿主 strip 不认 aarch64，用 llvm-strip。
set -u
LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
cd /mnt/d/plain/target/aarch64-unknown-linux-musl/release
cp linux-hello linux-hello.stripped
"$LLVM/llvm-strip" linux-hello.stripped
ls -l linux-hello linux-hello.stripped
readelf -h linux-hello.stripped | grep -E 'Type|Entry'

#!/bin/sh
# G11：构建网络测试程序 net-hello（aarch64-unknown-linux-musl）并 strip。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 构建 net-hello（aarch64-unknown-linux-musl）---"
cargo build --release --target aarch64-unknown-linux-musl -p net-hello

LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
cd /mnt/d/plain/target/aarch64-unknown-linux-musl/release
cp net-hello net-hello.stripped
"$LLVM/llvm-strip" net-hello.stripped
ls -l net-hello net-hello.stripped
readelf -h net-hello.stripped | grep -E 'Type|Entry'

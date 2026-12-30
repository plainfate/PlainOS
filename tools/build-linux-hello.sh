#!/bin/sh
# G10：构建真正的静态 Linux 程序（aarch64-unknown-linux-musl 目标，走 musl 自带的静态链接）。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 构建 linux-hello（aarch64-unknown-linux-musl）---"
cargo build --release --target aarch64-unknown-linux-musl -p linux-hello

ELF=target/aarch64-unknown-linux-musl/release/linux-hello
ls -l "$ELF"
echo "--- ELF 头 ---"
readelf -h "$ELF" | grep -E 'Class|Machine|Type|Entry'
echo "--- 程序头 ---"
readelf -l "$ELF" | grep -E 'INTERP|LOAD|DYNAMIC' || true
echo "--- 动态段? ---"
readelf -d "$ELF" 2>&1 | head -5 || true

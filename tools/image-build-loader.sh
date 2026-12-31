#!/bin/sh
# 构建 UEFI 加载器（aarch64-unknown-uefi）。
set -eu
export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain
cargo build --release --target aarch64-unknown-uefi -p uefi-loader
ls -l target/aarch64-unknown-uefi/release/uefi-loader* 2>/dev/null | head
file target/aarch64-unknown-uefi/release/uefi-loader.exe 2>/dev/null || true
readelf -h target/aarch64-unknown-uefi/release/uefi-loader.exe 2>/dev/null | head -5 || true

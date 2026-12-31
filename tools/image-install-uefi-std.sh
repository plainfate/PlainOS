#!/bin/sh
# 手动下载并安装 aarch64-unknown-uefi 的 rust-std（rustup target add 卡住）。
set -eu
export PATH="/root/.cargo/bin:$PATH"
URL=https://mirrors.ustc.edu.cn/rust-static/dist/2026-12-24/rust-std-1.101.0-aarch64-unknown-uefi.tar.xz
OUT=/tmp/rust-std-uefi.tar.xz
echo "--- download ---"
if [ ! -f "$OUT" ]; then
    curl -sS --max-time 240 -o "$OUT" "$URL" && echo "downloaded $(ls -l $OUT | awk '{print $5}') bytes"
fi
echo "--- extract ---"
rm -rf /tmp/rust-std-uefi && mkdir -p /tmp/rust-std-uefi
tar -xJf "$OUT" -C /tmp/rust-std-uefi
find /tmp/rust-std-uefi -maxdepth 3 -type d | head -12

#!/bin/sh
# G22：构建“发行镜像”版内核（cargo feature shell：开机直接进 busybox shell）。
# 产物复制到 target/plainkernel-shell.elf，避免覆盖自测链的内核。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 构建 shell 版内核（--features shell）---"
cargo build --release --target aarch64-unknown-none -p plainkernel-aarch64 --features shell

cp target/aarch64-unknown-none/release/plainkernel-aarch64 target/plainkernel-shell.elf
ls -l target/plainkernel-shell.elf
readelf -h target/plainkernel-shell.elf | grep -E 'Entry'

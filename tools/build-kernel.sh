#!/bin/sh
# 构建 plainkernel 内核（当前 M1：内存与异常基础）。
# 注意：必须在工作区根目录、以支持固定版本的工具链执行。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 工具链 ---"
rustc --version
rustup show active-toolchain

echo "--- 构建内核（release）---"
cargo build --release --target riscv64gc-unknown-none-elf -p plainkernel

echo "--- 产物信息 ---"
ls -l target/riscv64gc-unknown-none-elf/release/plainkernel
echo "--- ELF 入口 ---"
readelf -h target/riscv64gc-unknown-none-elf/release/plainkernel | grep -E 'Class|Machine|Entry'

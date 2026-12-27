#!/bin/sh
# G0 环境安装：aarch64-unknown-none 目标 + qemu-system-aarch64。
# 国内镜像：Rust 组件走中科大 USTC；apk 走清华 TUNA（已配置）。
set -eu

export PATH="/root/.cargo/bin:$PATH"
export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup

echo "--- 安装 Rust 目标 aarch64-unknown-none ---"
rustup target add aarch64-unknown-none --toolchain 1.101.0

echo "--- 安装 qemu-system-aarch64 ---"
apk add --no-cache qemu-system-aarch64

echo "--- 确认 ---"
rustup target list --installed
ls -l /usr/bin/qemu-system-aarch64
qemu-system-aarch64 --version | head -1

#!/bin/sh
# 安装 aarch64-unknown-uefi 目标（UEFI 加载器用）。
set -eu
export PATH="/root/.cargo/bin:$PATH"
export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup
rustup target add aarch64-unknown-uefi --toolchain 1.101.0
rustup target list --installed

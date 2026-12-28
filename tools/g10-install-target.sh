#!/bin/sh
# G10：安装 aarch64-unknown-linux-musl 目标（走中科大镜像）。
set -eu

export PATH="/root/.cargo/bin:$PATH"
export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup

echo "--- 安装 aarch64-unknown-linux-musl ---"
rustup target add aarch64-unknown-linux-musl --toolchain 1.101.0
rustup target list --installed

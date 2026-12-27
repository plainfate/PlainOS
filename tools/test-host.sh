#!/bin/sh
# 在宿主（Alpine WSL2，x86_64）上运行纯逻辑库 plainmm 的单元测试。
# 说明：显式指定 x86_64-unknown-linux-musl 是为了与 Alpine 的宿主工具链一致；
# 该目标由 rustup 随宿主工具链安装，换环境时需确认它存在。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 宿主工具链 ---"
rustc --version

echo "--- 运行 plainmm 单元测试 ---"
cargo test -p plainmm --target x86_64-unknown-linux-musl

echo "--- 测试通过 ---"

#!/bin/sh
# 构建 plainkernel arm64 内核 + 内嵌的用户程序（G2 起）。
# 必须在工作区根目录、以支持固定版本的工具链执行。
set -eu

export PATH="/root/.cargo/bin:$PATH"
cd /mnt/d/plain

echo "--- 工具链 ---"
rustc --version
rustup show active-toolchain
rustup target list --installed | grep aarch64-unknown-none

echo "--- 构建用户程序（release，arm64）---"
cargo build --release --target aarch64-unknown-none -p user-hello-a -p user-hello-b -p user-ipc-a -p user-ipc-b -p user-seriald -p user-serial-client -p user-memfs -p user-memfs-client -p user-notify-sender -p user-notify-waiter -p user-notify-bad -p user-prio -p user-netd -p user-net-alive -p user-pfs

echo "--- 构建静态 Linux 程序（G10：aarch64-unknown-linux-musl）---"
sh tools/build-linux-hello.sh
sh tools/g10-strip.sh

echo "--- 构建内核（release，arm64）---"
cargo build --release --target aarch64-unknown-none -p plainkernel-aarch64

echo "--- 产物信息 ---"
ls -l target/aarch64-unknown-none/release/plainkernel-aarch64
echo "--- ELF 头 ---"
readelf -h target/aarch64-unknown-none/release/plainkernel-aarch64 | grep -E 'Class|Machine|Entry'

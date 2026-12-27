#!/bin/sh
# G0 环境检查：确认 Rust 工具链、已安装目标、QEMU arm64 是否就绪。
set -u

export PATH="/root/.cargo/bin:$PATH"

echo "--- rustc ---"
rustc --version
echo "--- 已安装目标 ---"
rustup target list --installed
echo "--- qemu ---"
ls /usr/bin/qemu-system-* 2>/dev/null
echo "--- apk qemu-system-aarch64 ---"
apk info -e qemu-system-aarch64 2>&1 || true
apk search qemu-system-aarch64 2>&1 | head -5

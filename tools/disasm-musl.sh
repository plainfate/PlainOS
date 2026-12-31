#!/bin/sh
# 看 ld-musl 在 0x61928 附近的指令（崩溃点 elr=0x28061928，基址 0x28000000）。
set -u
D=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
"$D/llvm-objdump" -d --start-address=0x61900 --stop-address=0x61960 /mnt/d/plain/vendor/ld-musl-aarch64.so.1 2>&1 | head -30
echo "--- symbols near ---"
"$D/llvm-nm" -n /mnt/d/plain/vendor/ld-musl-aarch64.so.1 2>/dev/null | awk '$1 <= "0000000000061928"' | tail -5

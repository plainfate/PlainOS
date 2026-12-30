#!/bin/sh
# G10 调试：反汇编指定地址附近（默认 0x25db50）。
set -u
LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
ELF=/mnt/d/plain/target/aarch64-unknown-linux-musl/release/linux-hello.stripped
A=${1:-0x25db50}
"$LLVM/llvm-objdump" -d --start-address=$((A-64)) --stop-address=$((A+64)) "$ELF" | tail -40

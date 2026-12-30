#!/bin/sh
# G10 调试：反汇编 linux-hello 入口附近。
set -u
LLVM=/root/.rustup/toolchains/1.101.0-x86_64-unknown-linux-musl/lib/rustlib/x86_64-unknown-linux-musl/bin
ELF=/mnt/d/plain/target/aarch64-unknown-linux-musl/release/linux-hello.stripped
"$LLVM/llvm-objdump" -d --start-address=0x2243a0 --stop-address=0x224420 "$ELF"
echo "--- symbols around _start ---"
"$LLVM/llvm-nm" "$ELF" 2>/dev/null | grep -iE ' (_start|__libc_start_main)$' | head

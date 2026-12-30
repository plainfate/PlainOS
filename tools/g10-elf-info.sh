#!/bin/sh
# 看 linux-hello 的 ELF 细节（只读）。
set -u
ELF=/mnt/d/plain/target/aarch64-unknown-linux-musl/release/linux-hello
echo "--- program headers (wide) ---"
readelf -lW "$ELF" | head -30
echo "--- section headers ---"
readelf -SW "$ELF" | grep -E '\.text|\.rodata|\.data|\.bss|\.tdata|\.tbss' | head
echo "--- size ---"
ls -l "$ELF"
which strip llvm-strip 2>/dev/null

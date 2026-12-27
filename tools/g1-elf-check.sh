#!/bin/sh
# G1 ELF 检查：段对齐、链接符号、ALLOC 段（防止孤儿段）。
set -u
ELF=/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64
echo "--- sections ---"
readelf -S "$ELF" | grep -E '\.text|\.rodata|\.data|\.bss'
echo "--- symbols ---"
readelf -s "$ELF" | grep -E 'vectors|__text_start|__text_end|__rodata_start|__rodata_end|__data_start|__data_end|__bss_start|__bss_end|_kernel_end'
echo "--- program headers ---"
readelf -l "$ELF" | grep -E 'LOAD|Entry'
echo "--- alloc sections check ---"
python3 /mnt/d/plain/tools/elf-alloc-check.py "$ELF"

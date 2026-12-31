#!/bin/sh
# 检查镜像格式相关工具。
set -u
for t in qemu-img xorriso mkisofs genisoimage tar gzip xz; do
    if command -v "$t" >/dev/null 2>&1; then echo "have $t"; else echo "MISSING $t"; fi
done
ls /usr/bin | grep -i -E 'qemu-img|iso' | head

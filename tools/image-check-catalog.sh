#!/bin/sh
# 看 ISO 的 El Torito boot catalog 的 platform id 字节。
set -u
ISO=/mnt/d/plain/dist/plainos-v0.01-aarch64.iso
# catalog at LBA 33 → offset 33*2048
dd if="$ISO" bs=2048 skip=33 count=1 2>/dev/null | od -A x -t x1z | head -8
echo "--- xorriso report ---"
xorriso -indev "$ISO" -report_el_torito as_mkisofs 2>&1 | tail -8

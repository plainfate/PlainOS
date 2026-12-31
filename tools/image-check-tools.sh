#!/bin/sh
# 检查做 FAT ESP 镜像要用的工具。
set -u
for t in mkfs.vfat mcopy mmd parted sfdisk sgdisk dd; do
    if command -v "$t" >/dev/null 2>&1; then echo "have $t"; else echo "MISSING $t"; fi
done
ls -l /usr/share/qemu/edk2-aarch64-code.fd /usr/share/qemu/edk2-arm-vars.fd 2>&1

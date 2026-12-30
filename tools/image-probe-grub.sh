#!/bin/sh
# 看 Alpine aarch64 仓库里有没有 grub / grub-efi-arm64 之类的包。
set -u
cd /tmp/alpine-aarch64
grep -A12 -E '^P:(grub|grub-efi-arm64|grub-efi-arm64-unsigned|dosfstools|mtools|parted|qemu-efi-aarch64|edk2-aarch64)$' APKINDEX | grep -E '^(P|V|S):' | head -40
echo "--- search grub ---"
grep -E '^P:grub' APKINDEX | head -20
echo "--- search efi ---"
grep -E '^P:.*efi' APKINDEX | head -20

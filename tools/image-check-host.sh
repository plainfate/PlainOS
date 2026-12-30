#!/bin/sh
# 检查：宿主有没有 grub-mkimage？QEMU 有没有 arm64 UEFI 固件？
set -u
which grub-mkimage 2>&1
apk info -e grub 2>&1 | head -2
echo "--- UEFI firmware ---"
ls -l /usr/share/qemu/*aarch64* /usr/share/qemu/*AA64* 2>/dev/null | head
ls /usr/share/qemu/ | head -30
echo "--- packages for grub ---"
apk search grub-mkimage 2>/dev/null | head
apk info -L grub 2>/dev/null | head -5

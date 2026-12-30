#!/bin/sh
# 看 grub arm64-efi 模块里有哪些加载器。
set -u
D=/tmp/alpine-aarch64/grubefi/usr/lib/grub/arm64-efi
ls "$D" | grep -E 'multiboot|linux|chain|efi_|load|elf|reloc|boot' | head -30

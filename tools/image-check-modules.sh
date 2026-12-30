#!/bin/sh
# 看 grub arm64-efi 模块目录里有没有我们需要的模块。
set -u
D=/tmp/alpine-aarch64/grubefi/usr/lib/grub/arm64-efi
ls "$D" | wc -l
for m in linux normal fat part_gpt search echo configfile boot linuxefi; do
    if [ -f "$D/$m.mod" ]; then echo "have $m.mod"; else echo "no $m.mod"; fi
done
ls -l "$D/linux.mod" 2>/dev/null

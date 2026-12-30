#!/bin/sh
# 下载 aarch64 的 grub-efi 包并看里面有什么（只读查看）。
set -u
BASE=https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main
cd /tmp/alpine-aarch64
echo "--- grub-efi entry ---"
grep -A14 -E '^P:grub-efi$' APKINDEX | grep -E '^(P|V|S|D):'
VER=$(grep -A14 -E '^P:grub-efi$' APKINDEX | grep '^V:' | head -1 | cut -d: -f2)
echo "VER=$VER"
PKG=grub-efi-$VER.apk
if [ ! -f "$PKG" ]; then
    curl -sS --max-time 180 -o "$PKG" "$BASE/aarch64/$PKG" && echo "downloaded $(ls -l $PKG | awk '{print $5}')"
fi
mkdir -p grubefi && tar -xzf "$PKG" -C grubefi 2>/dev/null
find grubefi -type f | head -40
echo "--- sizes ---"
find grubefi -name '*.efi' -exec ls -l {} \; 2>/dev/null | head

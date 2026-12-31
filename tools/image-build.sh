#!/bin/sh
# PlainOS v0.01 镜像构建（UEFI 可引导磁盘镜像）。
# 产物：
#   dist/plainos-v0.01-aarch64.img   可引导磁盘镜像（GPT + ESP FAT32，raw）
# 需要：mkfs.vfat、mmd、mcopy、parted、dd（Alpine 宿主，apk add dosfstools mtools parted）
set -eu

ROOT=/mnt/d/plain
# G22：默认用 shell 版内核（开机直接进 busybox shell + apk）；
# 想构建自测链版本就传环境变量 KERNEL_MODE=test。
if [ "${KERNEL_MODE:-shell}" = "test" ]; then
    KERNEL=$ROOT/target/aarch64-unknown-none/release/plainkernel-aarch64
else
    KERNEL=$ROOT/target/plainkernel-shell.elf
fi
LOADER=$ROOT/target/aarch64-unknown-uefi/release/uefi-loader.efi
DIST=$ROOT/dist
mkdir -p "$DIST"

if [ ! -f "$KERNEL" ]; then
    echo "缺内核：$KERNEL（先跑 tools/build-kernel-shell.sh 或 tools/build-kernel-arm64.sh）"
    exit 1
fi
if [ ! -f "$LOADER" ]; then echo "缺 UEFI 加载器：$LOADER（先跑 tools/image-build-loader.sh）"; exit 1; fi

ESP=$DIST/esp.img
DISK=$DIST/plainos-v0.01-aarch64.img
ESP_MB=64
DISK_MB=80

echo "--- 创建 FAT32 ESP 镜像（${ESP_MB} MiB）---"
dd if=/dev/zero of="$ESP" bs=1M count=$ESP_MB 2>/dev/null
mkfs.vfat -F 32 -n PLAINOS "$ESP" >/dev/null

echo "--- 放进 EFI/BOOT/BOOTAA64.EFI 与 plainkernel.elf ---"
mmd -i "$ESP" ::/EFI
mmd -i "$ESP" ::/EFI/BOOT
mcopy -i "$ESP" "$LOADER" ::/EFI/BOOT/BOOTAA64.EFI
mcopy -i "$ESP" "$KERNEL" ::/plainkernel.elf
mdir -i "$ESP" ::/EFI/BOOT

echo "--- 组装 GPT 磁盘镜像（${DISK_MB} MiB）---"
dd if=/dev/zero of="$DISK" bs=1M count=$DISK_MB 2>/dev/null
parted -s "$DISK" mklabel gpt
parted -s "$DISK" mkpart ESP fat32 1MiB 65MiB
parted -s "$DISK" set 1 esp on
dd if="$ESP" of="$DISK" bs=1M seek=1 conv=notrunc 2>/dev/null

echo "--- 产物 ---"
ls -l "$DISK" "$ESP"
# G22：持久化数据盘（16 MiB，ramfs 存盘用；第二次启动就能看到上次 apk 装的东西）
DATA=$DIST/plainos-v0.01-aarch64-data.img
dd if=/dev/zero of="$DATA" bs=1M count=16 2>/dev/null
ls -l "$DATA"
echo "--- 分区表 ---"
parted -s "$DISK" print 2>/dev/null | head -12

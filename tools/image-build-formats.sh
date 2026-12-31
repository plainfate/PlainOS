#!/bin/sh
# PlainOS v0.01：把 raw 磁盘镜像转成 qcow2，并做 UEFI 可引导 ISO + tar 包。
set -eu

ROOT=/mnt/d/plain
DIST=$ROOT/dist
RAW=$DIST/plainos-v0.01-aarch64.img
QCOW2=$DIST/plainos-v0.01-aarch64.qcow2
ISO=$DIST/plainos-v0.01-aarch64.iso
TAR=$DIST/plainos-v0.01-aarch64.tar.gz
KERNEL=$ROOT/target/aarch64-unknown-none/release/plainkernel-aarch64
LOADER=$ROOT/target/aarch64-unknown-uefi/release/uefi-loader.efi

if [ ! -f "$RAW" ]; then echo "缺 raw 镜像：$RAW"; exit 1; fi

echo "--- qcow2 ---"
qemu-img convert -f raw -O qcow2 "$RAW" "$QCOW2"
qemu-img info "$QCOW2" | head -6

echo "--- ISO（UEFI El Torito）---"
ISODIR=/tmp/plainos-iso-root
rm -rf "$ISODIR"
mkdir -p "$ISODIR"
# El Torito 的 EFI 引导镜像必须是一个 FAT 文件系统镜像（里面是 EFI/BOOT/BOOTAA64.EFI + plainkernel.elf）
cp "$DIST/esp.img" "$ISODIR/esp.img"
xorriso -as mkisofs -R -J -V PLAINOS -e esp.img -no-emul-boot -o "$ISO" "$ISODIR" 2>&1 | tail -3
ls -l "$ISO"

echo "--- tar 包 ---"
TARDIR=/tmp/plainos-tar
rm -rf "$TARDIR"
mkdir -p "$TARDIR"
cp "$RAW" "$TARDIR/plainos-v0.01-aarch64.img"
cat > "$TARDIR/README.txt" <<'EOF'
PlainOS v0.01 (aarch64, arm64)
================================
- plainos-v0.01-aarch64.img : 可引导磁盘镜像（GPT + ESP FAT32），用 QEMU UEFI 固件启动
- 启动：qemu-system-aarch64 -machine virt -cpu cortex-a72 -m 256M -smp 2 \
    -drive if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/qemu/edk2-aarch64-code.fd \
    -drive if=pflash,format=raw,unit=1,file=vars.fd \
    -drive file=plainos-v0.01-aarch64.img,format=raw,if=none,id=hd0 \
    -device virtio-blk-device,drive=hd0 -device virtio-net-device,netdev=n0 -netdev user,id=n0 -nographic
EOF
tar -czf "$TAR" -C "$TARDIR" .
ls -l "$TAR"

echo "--- 产物 ---"
ls -l "$DIST"
